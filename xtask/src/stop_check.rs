use std::io::Read;
use std::process::Command;

use crate::helpers::workspace_root;

/// Interpret the stop-hook payload and run its fast checks.
pub fn run() -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("could not read stop payload: {e}"))?;
    execute(&input, has_rust_changes, |args| {
        let status = Command::new("cargo")
            .args(args)
            .current_dir(workspace_root())
            .status()
            .map_err(|e| format!("could not run cargo {args:?}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("cargo {args:?} failed: {status}"))
        }
    })
}

fn execute(
    input: &str,
    changed: impl FnOnce() -> Result<bool, String>,
    mut stage: impl FnMut(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    let payload: serde_json::Value = serde_json::from_str(input)
        .map_err(|e| format!("invalid stop payload: {e}"))?;
    if !payload.is_object() {
        return Err("stop payload must be a JSON object".into());
    }
    match payload.get("stop_hook_active") {
        Some(serde_json::Value::Bool(true)) => return Ok(()),
        None | Some(serde_json::Value::Bool(false)) => (),
        Some(_) => return Err("stop_hook_active must be Boolean".into()),
    }
    if changed()? {
        for args in [
            &["xtask", "fmt", "--check"][..],
            &["xtask", "clippy"][..],
            &["xtask", "doc"][..],
            &["xtask", "test"][..],
        ] {
            stage(args)?;
        }
    }
    Ok(())
}

fn has_rust_changes() -> Result<bool, String> {
    for args in [
        &[
            "diff",
            "--name-only",
            "--diff-filter=ACMR",
            "HEAD",
            "--",
            "*.rs",
        ][..],
        &["ls-files", "--others", "--exclude-standard", "--", "*.rs"][..],
    ] {
        let output = Command::new("git")
            .args(args)
            .current_dir(workspace_root())
            .output()
            .map_err(|e| format!("could not inspect Rust changes: {e}"))?;
        if !output.status.success() {
            return Err("git could not inspect Rust changes".into());
        }
        if !output.stdout.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_payload_false_runs_all_fast_checks() {
        let mut stages = Vec::new();
        execute(
            "{\"stop_hook_active\":false}",
            || Ok(true),
            |args| {
                stages.push(args.join(" "));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            stages,
            [
                "xtask fmt --check",
                "xtask clippy",
                "xtask doc",
                "xtask test"
            ]
        );
    }

    #[test]
    fn stop_payload_true_skips_git_and_cargo() {
        execute(
            "{\"stop_hook_active\":true}",
            || panic!("git called"),
            |_| panic!("cargo called"),
        )
        .unwrap();
    }

    #[test]
    fn stop_payload_missing_and_unchanged_do_not_run_checks() {
        execute("{}", || Ok(false), |_| panic!("cargo called")).unwrap();
    }

    #[test]
    fn stop_payload_invalid_input_and_stage_failure_are_errors() {
        for input in ["{", "[]", "{\"stop_hook_active\":\"true\"}"] {
            assert!(execute(input, || Ok(true), |_| Ok(())).is_err());
        }
        let mut stages = 0;
        assert!(
            execute(
                "{}",
                || Ok(true),
                |_| {
                    stages += 1;
                    Err("check failed".into())
                }
            )
            .is_err()
        );
        assert_eq!(stages, 1);
        assert!(
            execute("{}", || Err("git failed".into()), |_| Ok(())).is_err()
        );
    }
}
