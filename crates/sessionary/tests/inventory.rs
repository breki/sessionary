use assert_cmd::Command;
use predicates::prelude::*;

fn cli() -> Command {
    let mut cmd = Command::cargo_bin("sessionary").unwrap();
    cmd.args([
        "--codex-home",
        "tests/fixtures/codex",
        "--claude-home",
        "tests/fixtures/claude",
        "--no-git",
    ]);
    cmd
}

#[test]
fn inventories_both_providers_without_copying_transcript_content() {
    let result = cli().args(["list", "--json"]).assert().success();
    let body = String::from_utf8_lossy(&result.get_output().stdout);
    assert!(body.contains("Fix the parser"), "{body}");
    assert!(body.contains("Review the CLI"), "{body}");
    assert!(!body.contains("PRIVATE_TRANSCRIPT_MARKER"), "{body}");
    assert!(!body.contains("Hello from"), "{body}");
}

#[test]
fn text_inventory_and_provider_filter_work() {
    cli()
        .args(["list", "--provider", "codex"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Fix the parser"))
        .stdout(predicate::str::contains("Review the CLI").not());
}

#[test]
fn emits_standalone_html_to_stdout() {
    cli()
        .args(["report", "--output", "-"])
        .assert()
        .success()
        .stdout(predicate::str::contains("<!doctype html>"))
        .stdout(predicate::str::contains("Fix the parser"))
        .stdout(predicate::str::contains("aria-sort"));
}

#[test]
fn malformed_records_are_reported_with_partial_results() {
    cli()
        .args(["--codex-home", "tests/fixtures/broken", "list", "--json"])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("Review the CLI"))
        .stdout(predicate::str::contains("warnings"))
        .stderr(predicate::str::contains("incomplete"));
}

#[test]
fn cli_help_and_version_remain_available() {
    Command::cargo_bin("sessionary")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("report"));
    Command::cargo_bin("sessionary")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("sessionary"));
}

#[test]
fn a_single_provider_needs_only_its_own_root() {
    for (provider, flag, path) in [
        ("codex", "--codex-home", "tests/fixtures/codex"),
        ("claude", "--claude-home", "tests/fixtures/claude"),
    ] {
        let mut cmd = Command::cargo_bin("sessionary").unwrap();
        for key in ["HOME", "USERPROFILE", "CODEX_HOME", "CLAUDE_CONFIG_DIR"] {
            cmd.env_remove(key);
        }
        cmd.args([
            "--no-git",
            "--provider",
            provider,
            flag,
            path,
            "list",
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"));
    }
}

#[test]
fn git_inspection_ignores_inherited_repository_and_index_overrides() {
    use std::{fs, path::PathBuf, process};
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let scratch = Scratch(
        std::env::temp_dir()
            .join(format!("sessionary-git-env-{}-{nonce}", process::id())),
    );
    let repo = scratch.0.join("real");
    let other = scratch.0.join("other");
    let plain = scratch.0.join("plain");
    let home = scratch.0.join("codex");
    for dir in [&repo, &other, &plain, &home.join("sessions")] {
        fs::create_dir_all(dir).unwrap();
    }
    for dir in [&repo, &other] {
        assert!(
            process::Command::new("git")
                .args(["init", "-b", "main"])
                .current_dir(dir)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    fs::write(repo.join("staged"), "staged").unwrap();
    assert!(
        process::Command::new("git")
            .args(["add", "--", "staged"])
            .current_dir(&repo)
            .output()
            .unwrap()
            .status
            .success()
    );
    for (id, cwd) in [("real", &repo), ("plain", &plain)] {
        let value = serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":cwd}});
        fs::write(
            home.join("sessions").join(format!("{id}.jsonl")),
            value.to_string(),
        )
        .unwrap();
    }
    for override_repository in [true, false] {
        let mut cmd = Command::cargo_bin("sessionary").unwrap();
        cmd.arg("--codex-home")
            .arg(&home)
            .args(["--provider", "codex", "list", "--json"])
            .env("GIT_INDEX_FILE", other.join(".git/index"));
        if override_repository {
            cmd.env("GIT_DIR", other.join(".git"))
                .env("GIT_WORK_TREE", &other);
        }
        let result = cmd.assert().success();
        let data: serde_json::Value =
            serde_json::from_slice(&result.get_output().stdout).unwrap();
        let sessions = data["sessions"].as_array().unwrap();
        let real = sessions.iter().find(|s| s["id"] == "real").unwrap();
        assert_eq!(
            fs::canonicalize(real["git"]["root"].as_str().unwrap()).unwrap(),
            fs::canonicalize(&repo).unwrap()
        );
        assert_eq!(real["git"]["changes"]["staged"], 1);
        let plain = sessions.iter().find(|s| s["id"] == "plain").unwrap();
        assert!(plain["git"].is_null());
        assert!(plain["git_error"].is_string());
    }
}
