use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sessionary::{Provider, ScanOptions, triage::Manager};

struct Store(PathBuf);
impl Store {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "sessionary-triage-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        // macOS temporary directories may have symlinked ancestors.
        let root = root.canonicalize().unwrap();
        for (dir, body) in [
            (
                "codex/sessions/demo.jsonl",
                r#"{"type":"session_meta","timestamp":"2025-01-01T00:00:00Z","payload":{"id":"demo","cwd":"missing-example"}}"#,
            ),
            (
                "claude/projects/example/demo.jsonl",
                r#"{"type":"user","sessionId":"demo","timestamp":"2025-01-01T00:00:00Z","message":{"content":"hello"}}"#,
            ),
        ] {
            let path = root.join(dir);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("{body}\n")).unwrap();
        }
        Self(root)
    }
    fn manager(&self) -> Manager {
        Manager::open(
            ScanOptions {
                codex_home: self.0.join("codex"),
                claude_home: self.0.join("claude"),
                no_git: true,
                provider: None,
            },
            &self.0.join("state"),
        )
        .unwrap()
    }
}
impl Drop for Store {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn legacy_decisions_no_longer_block_direct_trash() {
    let store = Store::new();
    fs::create_dir(store.0.join("state")).unwrap();
    fs::write(
        store.0.join("state/decisions.json"),
        r#"{"codex:demo":{"mark":"keep","note":"old choice"}}"#,
    )
    .unwrap();
    let mut manager = store.manager();
    manager.view().unwrap();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_none());
    let view = serde_json::to_value(manager.cached_view().unwrap()).unwrap();
    assert!(view["sessions"][0].get("decision").is_none());
    assert!(store.0.join("state/decisions.json").exists());
}

#[test]
fn trash_restore_and_purge_are_provider_scoped() {
    let store = Store::new();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    let results = manager.trash(&plan.id, true).unwrap();
    assert!(results[0].error.is_none());
    assert!(!store.0.join("codex/sessions/demo.jsonl").exists());
    assert!(store.0.join("claude/projects/example/demo.jsonl").exists());
    let view = manager.view().unwrap();
    assert_eq!(view.trash.len(), 1);
    let id = view.trash[0].id.clone();
    manager.restore(&[id]).unwrap();
    assert!(store.0.join("codex/sessions/demo.jsonl").exists());
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    manager.trash(&plan.id, true).unwrap();
    let id = manager.view().unwrap().trash[0].id.clone();
    manager.purge(&[id]).unwrap();
    assert!(manager.view().unwrap().trash.is_empty());
}

#[test]
fn changed_files_and_unacknowledged_removal_are_rejected() {
    let store = Store::new();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash(&plan.id, false).is_err());
    fs::write(store.0.join("codex/sessions/demo.jsonl"), "changed").unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_some());
    assert!(store.0.join("codex/sessions/demo.jsonl").exists());
}

#[test]
fn restore_never_overwrites_a_recreated_session() {
    let store = Store::new();
    let mut manager = store.manager();
    let plan = manager.preview(&["claude:demo".into()]).unwrap();
    manager.trash(&plan.id, true).unwrap();
    let path = store.0.join("claude/projects/example/demo.jsonl");
    fs::write(&path, "new session").unwrap();
    let id = manager.view().unwrap().trash[0].id.clone();
    assert!(manager.restore(&[id]).unwrap()[0].error.is_some());
    assert_eq!(fs::read_to_string(path).unwrap(), "new session");
    assert_eq!(manager.view().unwrap().trash.len(), 1);
}

#[test]
fn unknown_ids_partial_stores_and_concurrent_managers_are_rejected() {
    let store = Store::new();
    let mut manager = store.manager();
    assert!(manager.preview(&["codex:../../other".into()]).is_err());
    assert!(
        Manager::open(
            ScanOptions {
                codex_home: store.0.join("codex"),
                claude_home: store.0.join("claude"),
                no_git: true,
                provider: Some(Provider::Codex)
            },
            &store.0.join("state")
        )
        .is_err()
    );
    fs::write(store.0.join("codex/sessions/broken.jsonl"), "broken").unwrap();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_some());
    manager.view().unwrap();
    assert!(manager.preview(&["codex:demo".into()]).is_err());
}

#[test]
fn duplicate_copies_move_and_restore_together_without_touching_indexes() {
    let store = Store::new();
    let original = store.0.join("codex/sessions/demo.jsonl");
    fs::create_dir(store.0.join("codex/archived_sessions")).unwrap();
    let duplicate = store.0.join("codex/archived_sessions/copy.jsonl");
    fs::copy(&original, &duplicate).unwrap();
    let index = store.0.join("codex/session_index.jsonl");
    let metadata = "{\"id\":\"demo\",\"thread_name\":\"Useful title\"}\n";
    fs::write(&index, metadata).unwrap();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert_eq!(plan.size_bytes, fs::metadata(&original).unwrap().len() * 2);
    manager.trash(&plan.id, true).unwrap();
    assert!(!original.exists());
    assert!(!duplicate.exists());
    assert_eq!(fs::read_to_string(&index).unwrap(), metadata);
    let id = manager.view().unwrap().trash[0].id.clone();
    drop(manager);
    let mut manager = store.manager();
    assert!(manager.restore(&[id]).unwrap()[0].error.is_none());
    assert!(original.exists());
    assert!(duplicate.exists());
    assert_eq!(
        manager.view().unwrap().sessions[0].session.title,
        "Useful title"
    );
}

#[test]
fn invalid_requests_are_atomic_and_new_copies_invalidate_review() {
    let store = Store::new();
    let mut manager = store.manager();
    assert!(manager.preview(&[]).is_err());
    assert!(
        manager
            .preview(&["codex:demo".into(), "unknown".into()])
            .is_err()
    );
    assert!(
        manager
            .preview(&["codex:demo".into(), "codex:demo".into()])
            .is_err()
    );
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash("wrong-plan", true).is_err());
    fs::copy(
        store.0.join("codex/sessions/demo.jsonl"),
        store.0.join("codex/sessions/copy.jsonl"),
    )
    .unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_some());
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    manager.view().unwrap();
    assert!(manager.trash(&plan.id, true).is_err());
    assert!(manager.restore(&["unknown".into()]).is_err());
    assert!(manager.purge(&["unknown".into()]).is_err());
}

#[cfg(unix)]
#[test]
fn links_in_provider_files_trash_and_state_are_rejected() {
    use std::os::unix::fs::symlink;
    let store = Store::new();
    let path = store.0.join("codex/sessions/demo.jsonl");
    let original = fs::read(&path).unwrap();
    let external = store.0.join("external.jsonl");
    fs::write(&external, &original).unwrap();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&external, &path).unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_some());
    assert_eq!(fs::read(&external).unwrap(), original);
    drop(manager);
    let linked_state = store.0.join("linked-state");
    symlink(store.0.join("state"), &linked_state).unwrap();
    let options = ScanOptions {
        codex_home: store.0.join("codex"),
        claude_home: store.0.join("claude"),
        no_git: true,
        provider: None,
    };
    assert!(Manager::open(options, &linked_state).is_err());
}

#[test]
fn batch_failures_do_not_hide_successful_moves() {
    let store = Store::new();
    let mut manager = store.manager();
    let plan = manager
        .preview(&["codex:demo".into(), "claude:demo".into()])
        .unwrap();
    let path = store.0.join("codex/sessions/demo.jsonl");
    let mut content = fs::read_to_string(&path).unwrap();
    content.push_str(
        "{\"type\":\"event_msg\",\"timestamp\":\"2026-01-01T00:00:00Z\"}\n",
    );
    fs::write(&path, content).unwrap();
    let results = manager.trash(&plan.id, true).unwrap();
    assert!(results[0].error.is_some());
    assert!(results[1].error.is_none());
    assert_eq!(manager.view().unwrap().trash.len(), 1);
}

#[test]
fn unexpected_trash_files_do_not_destroy_recovery_metadata() {
    let store = Store::new();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    manager.trash(&plan.id, true).unwrap();
    let id = manager.view().unwrap().trash[0].id.clone();
    let dir = store.0.join("codex/.sessionary-trash").join(&id);
    fs::write(dir.join("unexpected"), "preserve me").unwrap();
    assert!(
        manager.purge(std::slice::from_ref(&id)).unwrap()[0]
            .error
            .is_some()
    );
    assert!(dir.join("manifest.json").exists());
    assert!(dir.join("0").exists());
    fs::remove_file(dir.join("unexpected")).unwrap();
    assert!(manager.restore(&[id]).unwrap()[0].error.is_none());
}

#[test]
fn interrupted_duplicate_moves_remain_restorable_after_restart() {
    let store = Store::new();
    fs::copy(
        store.0.join("codex/sessions/demo.jsonl"),
        store.0.join("codex/sessions/copy.jsonl"),
    )
    .unwrap();
    let mut manager = store.manager();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    manager.trash(&plan.id, true).unwrap();
    let id = manager.view().unwrap().trash[0].id.clone();
    let dir = store.0.join("codex/.sessionary-trash").join(&id);
    // Simulate interruption after only the first source moved. Source ordering
    // is lexical, so the second numbered file corresponds to demo.jsonl.
    fs::rename(dir.join("1"), store.0.join("codex/sessions/demo.jsonl"))
        .unwrap();
    drop(manager);
    let mut manager = store.manager();
    assert!(manager.restore(&[id]).unwrap()[0].error.is_none());
    assert!(store.0.join("codex/sessions/demo.jsonl").exists());
    assert!(store.0.join("codex/sessions/copy.jsonl").exists());
}

#[test]
fn a_crash_before_manifest_creation_does_not_block_the_workspace() {
    let store = Store::new();
    let mut manager = store.manager();
    let abandoned =
        store.0.join("codex/.sessionary-trash").join("a".repeat(48));
    fs::create_dir(&abandoned).unwrap();
    assert!(manager.view().unwrap().trash.is_empty());
    fs::write(
        abandoned.join("manifest.temporary.tmp"),
        "unfinished manifest",
    )
    .unwrap();
    assert!(manager.view().unwrap().trash.is_empty());
    fs::write(
        abandoned.join("0"),
        "unrecognized content must remain protected",
    )
    .unwrap();
    assert!(manager.view().is_err());
}

#[test]
fn stores_created_after_startup_require_restart_before_removal() {
    let store = Store::new();
    let late = store.0.join("late-codex");
    let mut manager = Manager::open(
        ScanOptions {
            codex_home: late.clone(),
            claude_home: store.0.join("claude"),
            no_git: true,
            provider: None,
        },
        &store.0.join("state"),
    )
    .unwrap();
    fs::create_dir_all(late.join("sessions")).unwrap();
    fs::copy(
        store.0.join("codex/sessions/demo.jsonl"),
        late.join("sessions/demo.jsonl"),
    )
    .unwrap();
    assert!(manager.preview(&["codex:demo".into()]).is_err());
}

#[test]
fn cached_view_reuses_inventory_without_rereading_histories() {
    let store = Store::new();
    let mut manager = store.manager();
    let before = manager.view().unwrap();
    fs::write(
        store.0.join("codex/sessions/demo.jsonl"),
        "not valid history anymore",
    )
    .unwrap();
    let cached = manager.cached_view().unwrap();
    assert_eq!(cached.generated_at, before.generated_at);
    assert_eq!(cached.sessions.len(), 2);
    assert_eq!(cached.warnings, Vec::<String>::new());
    // Explicit refresh and removal still inspect current store contents.
    assert_ne!(manager.view().unwrap().warnings, Vec::<String>::new());
    assert!(manager.preview(&["codex:demo".into()]).is_err());
}

#[test]
fn inventory_progress_counts_distinct_sessions_and_finishes_after_git_checks() {
    use sessionary::{ScanPhase, scan_with_progress};
    let store = Store::new();
    fs::copy(
        store.0.join("codex/sessions/demo.jsonl"),
        store.0.join("codex/sessions/copy.jsonl"),
    )
    .unwrap();
    let options = ScanOptions {
        codex_home: store.0.join("codex"),
        claude_home: store.0.join("claude"),
        no_git: false,
        provider: None,
    };
    let mut updates = Vec::new();
    let inventory = scan_with_progress(&options, |p| updates.push(p.clone()));
    assert_eq!(updates.first().unwrap().sessions_detected, 0);
    assert!(updates.iter().any(|p| p.sessions_detected == 1));
    assert!(updates.iter().any(|p| p.phase == ScanPhase::CheckingGit));
    let last = updates.last().unwrap();
    assert_eq!(last.phase, ScanPhase::Complete);
    assert_eq!(last.sessions_detected, inventory.sessions.len());
    assert_eq!(last.files_read, 3);
    assert_eq!(last.directories_checked, last.directories_total);
    assert_eq!(last.sessions_detected, 2);
    assert!(!serde_json::to_string(&updates).unwrap().contains("demo"));
}

#[test]
fn removal_review_uses_the_loaded_selection_and_leaves_other_histories_unread()
{
    let store = Store::new();
    let other = store.0.join("codex/sessions/other.jsonl");
    fs::write(
        &other,
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"other\"}}\n",
    )
    .unwrap();
    let mut manager = store.manager();
    manager.view().unwrap();
    // An unrelated history's body must not be reparsed during this operation.
    let mut bytes = fs::read(&other).unwrap();
    bytes.extend_from_slice(b"malformed unrelated tail\n");
    fs::write(&other, bytes).unwrap();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert_eq!(plan.entries.len(), 1);
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_none());
    let cached = manager.cached_view().unwrap();
    assert!(!cached.sessions.iter().any(|s| s.key == "codex:demo"));
    assert!(cached.sessions.iter().any(|s| s.key == "codex:other"));
    assert_eq!(cached.trash.len(), 1);
    assert_eq!(cached.warnings, Vec::<String>::new());
    let id = cached.trash[0].id.clone();
    assert!(manager.restore(&[id]).unwrap()[0].error.is_none());
    assert!(
        manager
            .cached_view()
            .unwrap()
            .sessions
            .iter()
            .any(|s| s.key == "codex:demo")
    );
}

#[test]
fn inventory_survives_restart_and_refresh_reuses_only_unchanged_files() {
    let store = Store::new();
    let mut manager = store.manager();
    let first = serde_json::to_value(manager.view().unwrap()).unwrap();
    drop(manager);
    // A restart loads the saved snapshot even if a history has since changed.
    let codex = store.0.join("codex/sessions/demo.jsonl");
    fs::write(&codex, "malformed\n").unwrap();
    let mut manager = store.manager();
    let saved = serde_json::to_value(manager.cached_view().unwrap()).unwrap();
    assert_eq!(saved["sessions"], first["sessions"]);
    let mut counters = Vec::new();
    let refreshed = manager
        .view_with_progress(|p| {
            counters.push(serde_json::to_value(p).unwrap());
        })
        .unwrap();
    assert_eq!(refreshed.sessions.len(), 1);
    assert!(refreshed.warnings.iter().any(|w| w.contains("malformed")));
    assert_eq!(counters.last().unwrap()["files_reused"], 1);
    assert_eq!(counters.last().unwrap()["files_read"], 1);
    drop(manager);
    let cache =
        fs::read_to_string(store.0.join("state/inventory.json")).unwrap();
    assert!(!cache.contains("hello"));
    // A broken cache is disposable; it must not prevent startup or a fresh scan.
    fs::write(store.0.join("state/inventory.json"), "broken").unwrap();
    let mut manager = store.manager();
    assert_eq!(manager.cached_view().unwrap().sessions.len(), 1);
}

#[test]
fn trash_and_restore_persist_the_updated_inventory() {
    let store = Store::new();
    let mut manager = store.manager();
    manager.view().unwrap();
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash(&plan.id, true).unwrap()[0].error.is_none());
    drop(manager);
    let mut manager = store.manager();
    let view = manager.cached_view().unwrap();
    assert_eq!(view.sessions.len(), 1);
    assert_eq!(view.trash.len(), 1);
    assert!(
        manager.restore(&[view.trash[0].id.clone()]).unwrap()[0]
            .error
            .is_none()
    );
    drop(manager);
    let mut manager = store.manager();
    assert_eq!(manager.cached_view().unwrap().sessions.len(), 2);
    assert!(manager.cached_view().unwrap().trash.is_empty());
}

#[test]
fn incremental_refresh_tracks_copies_indexes_additions_and_deletions() {
    let store = Store::new();
    let mut manager = store.manager();
    manager.view().unwrap();
    drop(manager);
    let source = store.0.join("codex/sessions/demo.jsonl");
    let copy = store.0.join("codex/archived_sessions/copy.jsonl");
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::copy(&source, &copy).unwrap();
    let added = store.0.join("codex/sessions/added.jsonl");
    fs::write(
        &added,
        r#"{"type":"session_meta","payload":{"id":"added"}}"#,
    )
    .unwrap();
    fs::write(
        store.0.join("codex/session_index.jsonl"),
        r#"{"id":"demo","thread_name":"New indexed title"}"#,
    )
    .unwrap();
    let mut manager = store.manager();
    let mut last = serde_json::Value::Null;
    let view = manager
        .view_with_progress(|p| last = serde_json::to_value(p).unwrap())
        .unwrap();
    assert_eq!(last["files_reused"], 2);
    assert_eq!(last["files_read"], 2);
    assert_eq!(view.sessions.len(), 3);
    let demo = view
        .sessions
        .iter()
        .find(|i| i.key == "codex:demo")
        .unwrap();
    assert_eq!(demo.session.title, "New indexed title");
    assert_eq!(
        demo.session.size_bytes,
        Some(fs::metadata(&source).unwrap().len() * 2)
    );
    fs::remove_file(source).unwrap();
    fs::remove_file(added).unwrap();
    fs::remove_file(store.0.join("codex/session_index.jsonl")).unwrap();
    let view = manager.view().unwrap();
    assert_eq!(view.sessions.len(), 2);
    let demo = view
        .sessions
        .iter()
        .find(|i| i.key == "codex:demo")
        .unwrap();
    assert!(demo.session.archived);
    assert_eq!(demo.session.title, "Untitled session");
    assert_eq!(
        demo.session.size_bytes,
        Some(fs::metadata(copy).unwrap().len())
    );
}

#[test]
fn incompatible_inventory_cache_is_discarded() {
    let store = Store::new();
    store.manager().view().unwrap();
    let path = store.0.join("state/inventory.json");
    let original: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (field, value) in [
        ("schema", serde_json::json!(999)),
        ("version", serde_json::json!("old")),
        (
            "options",
            serde_json::json!({"codex_home":"another-store", "claude_home":"another-store", "no_git":true, "provider":null}),
        ),
    ] {
        let mut saved = original.clone();
        saved[field] = value;
        fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        assert!(!store.manager().cached_view().unwrap().cached);
    }
}

#[cfg(unix)]
#[test]
fn cache_is_private_and_save_failure_does_not_break_inventory() {
    use std::os::unix::fs::PermissionsExt;
    let store = Store::new();
    let mut manager = store.manager();
    manager.view().unwrap();
    let path = store.0.join("state/inventory.json");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let view = manager.view().unwrap();
    assert_eq!(view.sessions.len(), 2);
    assert!(view.cache_warning.unwrap().contains("could not be saved"));
    let plan = manager.preview(&["codex:demo".into()]).unwrap();
    assert!(manager.trash(&plan.id, true).is_err());
    assert!(store.0.join("codex/sessions/demo.jsonl").exists());
}

#[test]
fn conversation_preview_filters_tools_and_combines_streamed_claude_text() {
    let store = Store::new();
    let mut manager = store.manager();
    assert!(manager.conversation("claude:demo", 20).is_err());
    manager.view().unwrap();
    let file = store.0.join("claude/projects/example/demo.jsonl");
    let mut body = fs::read_to_string(&file).unwrap();
    let records = [
        serde_json::json!({"type":"assistant", "sessionId":"demo", "message":{"id":"a1", "content":[{"type":"thinking", "thinking":"hidden reasoning"}, {"type":"text", "text":"first"}]}}),
        serde_json::json!({"type":"assistant", "sessionId":"demo", "message":{"id":"a1", "content":[{"type":"text", "text":"first"}]}}),
        serde_json::json!({"type":"assistant", "sessionId":"demo", "message":{"id":"a1", "content":[{"type":"text", "text":"second"}]}}),
        serde_json::json!({"type":"assistant", "sessionId":"demo", "message":{"id":"a1", "content":[{"type":"text", "text":"fir"}]}}),
        serde_json::json!({"type":"user", "sessionId":"demo", "message":{"content":[{"type":"tool_result", "content":"hidden output"}]}}),
        serde_json::json!({"type":"assistant", "sessionId":"another", "message":{"content":"wrong session"}}),
        serde_json::json!({"type":"user", "sessionId":"demo", "isSidechain":true, "message":{"content":"subagent"}}),
        serde_json::json!({"type":"user", "sessionId":"demo", "timestamp":"2026-02-01T10:00:00Z", "message":{"content":[{"type":"image", "source":{"data":"SECRET_IMAGE_DATA"}}]}}),
    ];
    for value in records {
        body.push_str(&value.to_string());
        body.push('\n');
    }
    fs::write(file, body).unwrap();

    let preview = manager.conversation("claude:demo", 20).unwrap();
    assert_eq!(preview.messages.len(), 3);
    assert_eq!(preview.messages[1].text, "first\nsecond\nfir");
    assert_eq!(preview.messages[2].text, "[Image]");
    assert_eq!(
        preview.messages[2].timestamp.as_deref(),
        Some("2026-02-01T10:00:00Z")
    );
    let json = serde_json::to_string(&preview).unwrap();
    for secret in ["hidden", "wrong session", "subagent", "SECRET_IMAGE_DATA"] {
        assert!(!json.contains(secret));
    }
}

#[test]
fn conversation_preview_chooses_newest_copy_and_rejects_replaced_sources() {
    let store = Store::new();
    let original = store.0.join("codex/sessions/demo.jsonl");
    let archive = store.0.join("codex/archived_sessions/demo.jsonl");
    fs::create_dir_all(archive.parent().unwrap()).unwrap();
    let base = fs::read_to_string(&original).unwrap();
    fs::write(&original, format!("{base}{}\n", serde_json::json!({"type":"response_item", "timestamp":"2026-02-01T00:00:00Z", "payload":{"type":"message", "role":"assistant", "id":"a1", "content":"newest"}}))).unwrap();
    fs::write(&archive, format!("{base}{}\n", serde_json::json!({"type":"response_item", "timestamp":"2026-01-01T00:00:00Z", "payload":{"type":"message", "role":"user", "content":"older"}}))).unwrap();
    let mut archived = fs::read_to_string(&archive).unwrap();
    archived.push_str(&serde_json::json!({"type":"custom-title", "timestamp":"2027-01-01T00:00:00Z", "customTitle":"Renamed"}).to_string());
    fs::write(&archive, archived).unwrap();
    let mut manager = store.manager();
    manager.view().unwrap();
    // Even the inventory itself is now stale; preview reads only this session.
    fs::write(store.0.join("claude/projects/example/demo.jsonl"), "bad")
        .unwrap();
    assert_eq!(
        manager.conversation("codex:demo", 10).unwrap().messages[0].text,
        "newest"
    );
    fs::write(
        &original,
        r#"{"type":"session_meta","payload":{"id":"another"}}"#,
    )
    .unwrap();
    let fallback = manager.conversation("codex:demo", 10).unwrap();
    assert_eq!(fallback.messages[0].text, "older");
    assert!(
        fallback
            .warnings
            .iter()
            .any(|w| w.contains("identity changed"))
    );
    fs::remove_file(archive).unwrap();
    assert!(manager.conversation("codex:demo", 10).is_err());
    assert!(manager.conversation("unknown", 10).is_err());
}

#[test]
fn conversation_preview_bounds_large_logs_and_labels_incomplete_text() {
    let store = Store::new();
    let file = store.0.join("codex/sessions/demo.jsonl");
    let base = fs::read_to_string(&file).unwrap();
    fs::write(file, format!("{base}{}\n{}\n\nmalformed\n", " ".repeat(8 * 1024 * 1024), serde_json::json!({"type":"response_item", "payload":{"type":"message", "role":"assistant", "content":[{"type":"output_text", "text":"λ".repeat(9000)}, {"type":"input_image", "image_url":"https://example.invalid/image"}]}}))).unwrap();
    let mut manager = store.manager();
    manager.view().unwrap();
    let preview = manager.conversation("codex:demo", 1).unwrap();
    assert_eq!(preview.messages[0].text.chars().count(), 8000);
    assert!(preview.messages[0].truncated);
    assert!(preview.warnings.iter().any(|w| w.contains("8 MiB")));
    assert!(preview.warnings.iter().any(|w| w.contains("malformed")));
}

#[cfg(unix)]
#[test]
fn conversation_preview_refuses_symlinked_sources() {
    let store = Store::new();
    let mut manager = store.manager();
    manager.view().unwrap();
    let path = store.0.join("codex/sessions/demo.jsonl");
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(
        store.0.join("claude/projects/example/demo.jsonl"),
        path,
    )
    .unwrap();
    assert!(manager.conversation("codex:demo", 10).is_err());
}

#[test]
fn conversation_preview_rejects_invalid_paths_from_a_saved_snapshot() {
    let store = Store::new();
    store.manager().view().unwrap();
    let cache = store.0.join("state/inventory.json");
    let original: serde_json::Value =
        serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
    for path in [
        store.0.join("outside.jsonl"),
        store.0.join("codex/private.jsonl"),
        store.0.join("codex/sessions/../private.jsonl"),
    ] {
        let mut saved = original.clone();
        let session = saved["sessions"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s["session"]["provider"] == "codex")
            .unwrap();
        session["sources"] = serde_json::json!([path]);
        fs::write(&cache, serde_json::to_vec(&saved).unwrap()).unwrap();
        let manager = store.manager();
        assert!(manager.conversation("codex:demo", 10).is_err());
    }
}
