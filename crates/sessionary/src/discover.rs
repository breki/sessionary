pub(crate) mod cache;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use serde_json::Value;

use crate::{
    DirectoryStatus, Inventory, Provider, ScanOptions, ScanPhase, ScanProgress,
    Session, git, parse,
};

const MAX_RECORD: u64 = 8 * 1024 * 1024;

/// Read local provider histories without modifying stores or fetching Git.
pub fn scan(options: &ScanOptions) -> Inventory {
    scan_with_progress(options, |_| {})
}

/// Read local provider histories, reporting counters without private metadata.
/// Callbacks run synchronously as files and Git directories are processed.
pub fn scan_with_progress(
    options: &ScanOptions,
    progress: impl FnMut(&ScanProgress),
) -> Inventory {
    scan_cached(options, &mut cache::ParseCache::new(), progress)
}

pub(crate) fn scan_cached(
    options: &ScanOptions,
    cache: &mut cache::ParseCache,
    mut progress: impl FnMut(&ScanProgress),
) -> Inventory {
    let mut previous = std::mem::take(cache);
    let mut current = ScanProgress::default();
    progress(&current);
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let generated_at =
        Timestamp::from_second(i64::try_from(seconds).unwrap_or(i64::MAX))
            .unwrap_or_default()
            .to_string();
    let mut inventory = Inventory {
        generated_at,
        sessions: Vec::new(),
        warnings: Vec::new(),
    };
    let mut sessions = BTreeMap::new();
    for (provider, root) in [
        (Provider::Codex, &options.codex_home),
        (Provider::Claude, &options.claude_home),
    ] {
        if options.provider.is_some_and(|p| p != provider) {
            continue;
        }
        let directories = if provider == Provider::Codex {
            vec![
                (root.join("sessions"), false),
                (root.join("archived_sessions"), true),
            ]
        } else {
            vec![(root.join("projects"), false)]
        };
        let mut indices = Vec::new();
        for (dir, archived) in directories {
            for path in files(&dir, &mut inventory.warnings) {
                if path.file_name().is_some_and(|n| n == "sessions-index.json")
                {
                    indices.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "jsonl") {
                    continue;
                }
                current.phase = ScanPhase::Reading;
                progress(&current);
                let (session, reused) = cache::read(
                    cache,
                    &mut previous,
                    provider,
                    &path,
                    &mut inventory.warnings,
                );
                if let Some(mut session) = session {
                    session.archived = archived;
                    merge(&mut sessions, session);
                }
                if reused {
                    current.files_reused += 1;
                } else {
                    current.files_read += 1;
                }
                current.sessions_detected = sessions.len();
                progress(&current);
            }
        }
        if provider == Provider::Codex {
            let path = root.join("session_index.jsonl");
            if path.exists() {
                visit_lines(&path, &mut inventory.warnings, |value| {
                    enrich(&mut sessions, provider, value);
                    true
                });
            }
        }
        enrich_indices(
            &mut sessions,
            provider,
            &indices,
            &mut inventory.warnings,
        );
    }
    inventory.sessions = sessions.into_values().collect();
    complete(inventory, options, current, progress)
}

fn complete(
    mut inventory: Inventory,
    options: &ScanOptions,
    mut current: ScanProgress,
    mut progress: impl FnMut(&ScanProgress),
) -> Inventory {
    current.phase = ScanPhase::CheckingDirectories;
    progress(&current);
    for session in &mut inventory.sessions {
        session.directory_status = directory_status(session.cwd.as_deref());
    }
    inventory.sessions.sort_by(|a, b| {
        b.activity_ms
            .cmp(&a.activity_ms)
            .then_with(|| a.provider.cmp(&b.provider))
            .then_with(|| a.id.cmp(&b.id))
    });
    if !options.no_git {
        current.phase = ScanPhase::CheckingGit;
        git::attach(&mut inventory.sessions, |checked, total| {
            current.directories_checked = checked;
            current.directories_total = total;
            progress(&current);
        });
    }
    inventory.warnings.sort();
    inventory.warnings.dedup();
    current.phase = ScanPhase::Complete;
    progress(&current);
    inventory
}

// Read only enough metadata to identify potential copies of selected sessions.
// This never reads message bodies after identity, enriches indexes or runs Git.
pub(crate) fn source_paths(
    options: &ScanOptions,
    keys: &[String],
) -> (BTreeMap<String, BTreeSet<PathBuf>>, Vec<String>) {
    let mut sources: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut warnings = Vec::new();
    for (provider, root) in [
        (Provider::Codex, &options.codex_home),
        (Provider::Claude, &options.claude_home),
    ] {
        if options.provider.is_some_and(|p| p != provider)
            || !keys.iter().any(|k| k.starts_with(&format!("{provider}:")))
        {
            continue;
        }
        let dirs = if provider == Provider::Codex {
            vec![root.join("sessions"), root.join("archived_sessions")]
        } else {
            vec![root.join("projects")]
        };
        for dir in dirs {
            for path in files(&dir, &mut warnings) {
                if path.extension().is_none_or(|e| e != "jsonl") {
                    continue;
                }
                if let Some(session) = identity(provider, &path, &mut warnings)
                {
                    let key = format!("{}:{}", provider, session.id);
                    if keys.contains(&key) {
                        sources.entry(key).or_default().insert(path);
                    }
                }
            }
        }
    }
    (sources, warnings)
}

pub(crate) fn identity(
    provider: Provider,
    path: &Path,
    warnings: &mut Vec<String>,
) -> Option<Session> {
    let read = || -> Result<Option<Session>, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut session = None;
        for line in BufReader::new(file.take(MAX_RECORD)).lines().take(64) {
            let line = line.map_err(|e| e.to_string())?;
            if line.trim().is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(&line)
                .map_err(|_| "unrecognized conversation header".to_owned())?;
            if value.get("isSidechain").and_then(Value::as_bool) == Some(true)
                || value.pointer("/payload/source/subagent").is_some()
            {
                return Ok(None);
            }
            parse::record(provider, &value, &mut session);
            if session.is_some() {
                return Ok(session);
            }
        }
        Err("session identity not found in bounded header probe; refresh inventory".into())
    };
    match read() {
        Ok(session) => session,
        Err(error) => {
            warnings.push(format!("{}: {error}", path.display()));
            None
        }
    }
}

pub(crate) fn read_session(
    provider: Provider,
    path: &Path,
    warnings: &mut Vec<String>,
) -> Option<Session> {
    let mut session = None;
    let mut subagent = false;
    visit_lines(path, warnings, |value| {
        subagent = value.get("isSidechain").and_then(Value::as_bool)
            == Some(true)
            || value.pointer("/payload/source/subagent").is_some();
        if subagent {
            return false;
        }
        parse::record(provider, value, &mut session);
        true
    });
    if subagent {
        return None;
    }
    if let Some(s) = &mut session {
        s.sources.push(path.to_path_buf());
        s.message_ids.clear();
        s.size_bytes = match fs::metadata(path) {
            Ok(metadata) => Some(metadata.len()),
            Err(error) => {
                warnings.push(format!("{}: {error}", path.display()));
                None
            }
        };
    } else {
        warnings.push(format!(
            "{}: no recognized session metadata",
            path.display()
        ));
    }
    session
}

pub(crate) fn directory_status(path: Option<&Path>) -> DirectoryStatus {
    let Some(path) = path else {
        return DirectoryStatus::Unknown;
    };
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => DirectoryStatus::Available,
        Ok(_) => DirectoryStatus::NotDirectory,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            DirectoryStatus::Missing
        }
        Err(_) => DirectoryStatus::Inaccessible,
    }
}

fn enrich_indices(
    sessions: &mut BTreeMap<(Provider, String), Session>,
    provider: Provider,
    indices: &[PathBuf],
    warnings: &mut Vec<String>,
) {
    for path in indices {
        if let Some(value) = read_index(path, warnings) {
            if let Some(entries) =
                value.get("entries").and_then(Value::as_array)
            {
                for entry in entries {
                    enrich(sessions, provider, entry);
                }
            } else {
                warnings.push(format!(
                    "{}: unsupported session index",
                    path.display()
                ));
            }
        }
    }
}

pub(crate) fn merge(
    sessions: &mut BTreeMap<(Provider, String), Session>,
    mut session: Session,
) {
    let key = (session.provider, session.id.clone());
    if let Some(old) = sessions.remove(&key) {
        let mut sources = old.sources.clone();
        sources.extend(session.sources.iter().cloned());
        let size = old
            .size_bytes
            .zip(session.size_bytes)
            .and_then(|(a, b)| a.checked_add(b));
        let earliest = if old.created_ms.is_some()
            && (session.created_ms.is_none()
                || old.created_ms < session.created_ms)
        {
            (
                old.created_at.clone(),
                old.created_ms,
                old.created_basis.clone(),
            )
        } else {
            (
                session.created_at.clone(),
                session.created_ms,
                session.created_basis.clone(),
            )
        };
        let archived = old.archived && session.archived;
        let best_title = if old.title_rank > session.title_rank
            || (old.title_rank == session.title_rank
                && old.activity_ms > session.activity_ms)
        {
            (old.title.clone(), old.title_rank)
        } else {
            (session.title.clone(), session.title_rank)
        };
        if old.activity_ms > session.activity_ms {
            session = old;
        }
        (session.title, session.title_rank) = best_title;
        session.archived = archived;
        session.size_bytes = size;
        session.sources = sources;
        (
            session.created_at,
            session.created_ms,
            session.created_basis,
        ) = earliest;
    }
    sessions.insert(key, session);
}

fn enrich(
    sessions: &mut BTreeMap<(Provider, String), Session>,
    provider: Provider,
    value: &Value,
) {
    let id =
        parse::text(value, "id").or_else(|| parse::text(value, "sessionId"));
    if let Some(session) = id.and_then(|id| sessions.get_mut(&(provider, id))) {
        parse::enrich(session, value);
    }
}

fn files(root: &Path, warnings: &mut Vec<String>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = queue.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound && depth == 0 =>
            {
                continue;
            }
            Err(e) => {
                warnings.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    warnings.push(format!("{}: {e}", dir.display()));
                    continue;
                }
            };
            let path = entry.path();
            let kind = match entry.file_type() {
                Ok(kind) => kind,
                Err(e) => {
                    warnings.push(format!("{}: {e}", path.display()));
                    continue;
                }
            };
            if kind.is_file() {
                found.push(path);
            } else if kind.is_dir() && entry.file_name() != "subagents" {
                if depth < 24 {
                    queue.push((path, depth + 1));
                } else {
                    warnings.push(format!(
                        "{}: directory nesting limit reached",
                        path.display()
                    ));
                }
            }
        }
    }
    found.sort();
    found
}

fn visit_lines(
    path: &Path,
    warnings: &mut Vec<String>,
    mut visit: impl FnMut(&Value) -> bool,
) {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) => {
            warnings.push(format!("{}: {e}", path.display()));
            return;
        }
    };
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut malformed = 0;
    loop {
        line.clear();
        match reader
            .by_ref()
            .take(MAX_RECORD + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) => break,
            Ok(n) if u64::try_from(n).unwrap_or(u64::MAX) > MAX_RECORD => {
                warnings.push(format!(
                    "{}: record exceeds 8 MiB; scan incomplete",
                    path.display()
                ));
                break;
            }
            Ok(_) => match serde_json::from_slice::<Value>(&line) {
                Ok(value) => {
                    if !visit(&value) {
                        break;
                    }
                }
                Err(_) if line.iter().all(u8::is_ascii_whitespace) => (),
                Err(_) => malformed += 1,
            },
            Err(e) => {
                warnings.push(format!("{}: {e}", path.display()));
                break;
            }
        }
    }
    if malformed > 0 {
        warnings.push(format!(
            "{}: {malformed} malformed JSON record(s)",
            path.display()
        ));
    }
}

fn read_index(path: &Path, warnings: &mut Vec<String>) -> Option<Value> {
    let read = || -> Result<Value, String> {
        let mut bytes = Vec::new();
        File::open(path)
            .map_err(|e| e.to_string())?
            .take(MAX_RECORD + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_RECORD {
            return Err("index exceeds 8 MiB".into());
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| "malformed session index".into())
    };
    match read() {
        Ok(value) => Some(value),
        Err(e) => {
            warnings.push(format!("{}: {e}", path.display()));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Store(PathBuf);

    impl Store {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "sessionary-store-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn put(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, content).unwrap();
            path
        }
    }

    impl Drop for Store {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn options() -> ScanOptions {
        ScanOptions {
            codex_home: "tests/fixtures/codex".into(),
            claude_home: "tests/fixtures/claude".into(),
            no_git: true,
            provider: None,
        }
    }

    #[test]
    fn incremental_refresh_rechecks_git_without_reparsing_histories() {
        let store = Store::new();
        let repo = store.0.join("project");
        fs::create_dir(&repo).unwrap();
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        git(&["init", "-b", "main"]);
        store.put("sessions/demo.jsonl", serde_json::json!({"type":"session_meta", "payload":{"id":"demo", "cwd":repo}}).to_string().as_bytes());
        let options = ScanOptions {
            codex_home: store.0.clone(),
            claude_home: store.0.clone(),
            no_git: false,
            provider: Some(Provider::Codex),
        };
        let mut cache = cache::ParseCache::new();
        let before = scan_cached(&options, &mut cache, |_| {});
        assert_eq!(
            before.sessions[0].git.as_ref().unwrap().branch.as_deref(),
            Some("main")
        );
        fs::write(repo.join("new-file"), "local change").unwrap();
        git(&["symbolic-ref", "HEAD", "refs/heads/another"]);
        let mut counters = ScanProgress::default();
        let after = scan_cached(&options, &mut cache, |p| counters = p.clone());
        assert_eq!(counters.files_read, 0);
        assert_eq!(counters.files_reused, 1);
        let info = after.sessions[0].git.as_ref().unwrap();
        assert_eq!(info.branch.as_deref(), Some("another"));
        assert_eq!(info.changes.untracked, 1);
        fs::remove_dir_all(repo).unwrap();
        assert_eq!(
            scan_cached(&options, &mut cache, |_| {}).sessions[0]
                .directory_status,
            DirectoryStatus::Missing
        );
    }

    #[test]
    fn discovers_both_providers_and_keeps_title_changes_out_of_activity() {
        let inventory = scan(&options());
        assert!(inventory.warnings.is_empty(), "{:?}", inventory.warnings);
        assert_eq!(inventory.sessions.len(), 2);
        assert_eq!(inventory.sessions[0].title, "Review the CLI");
        assert_eq!(inventory.sessions[1].title, "Fix the parser");
        assert_eq!(
            inventory.sessions[1].last_activity.as_deref(),
            Some("2026-01-01T12:05:00.000Z")
        );
        assert!(
            !serde_json::to_string(&inventory)
                .unwrap()
                .contains("PRIVATE_TRANSCRIPT_MARKER")
        );
    }

    #[test]
    fn exposes_size_creation_messages_and_missing_directory_without_git() {
        let inventory = scan(&options());
        let value = serde_json::to_value(&inventory).unwrap();
        let codex = &value["sessions"][1];
        let path =
            "tests/fixtures/codex/sessions/2026/01/01/rollout-demo.jsonl";
        assert_eq!(codex["size_bytes"], fs::metadata(path).unwrap().len());
        assert_eq!(codex["created_at"], "2026-01-01T10:00:00.000Z");
        assert_eq!(codex["messages"]["user"], 1);
        assert_eq!(codex["messages"]["assistant"], 0);
        assert_eq!(codex["directory_status"], "missing");
        assert_eq!(value["sessions"][0]["messages"]["assistant"], 1);
    }

    #[test]
    fn duplicate_files_sum_storage_but_keep_newest_message_counts() {
        let store = Store::new();
        let old = b"{\"type\":\"session_meta\",\"timestamp\":\"2026-01-01T00:00:00Z\",\"payload\":{\"id\":\"demo\"}}\n";
        let new = b"{\"type\":\"session_meta\",\"timestamp\":\"2026-02-01T00:00:00Z\",\"payload\":{\"id\":\"demo\"}}\n{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":\"hello\"}}\n";
        store.put("sessions/demo.jsonl", old);
        store.put("archived_sessions/demo.jsonl", new);
        let inventory = scan(&ScanOptions {
            codex_home: store.0.clone(),
            claude_home: store.0.clone(),
            no_git: true,
            provider: Some(Provider::Codex),
        });
        assert_eq!(inventory.warnings, Vec::<String>::new());
        let s = &inventory.sessions[0];
        assert_eq!(
            s.size_bytes,
            Some(u64::try_from(old.len() + new.len()).unwrap())
        );
        assert_eq!(s.messages.user, 1);
        assert_eq!(s.created_at.as_deref(), Some("2026-01-01T00:00:00.000Z"));
        assert!(!s.archived);
    }

    #[test]
    fn completed_sessions_keep_counts_without_parser_deduplication_state() {
        let store = Store::new();
        let file = store.put("demo.jsonl", b"{\"type\":\"user\",\"sessionId\":\"demo\",\"uuid\":\"message-id\",\"message\":{\"content\":\"hello\"}}\n");
        let session =
            read_session(Provider::Claude, &file, &mut Vec::new()).unwrap();
        assert_eq!(session.messages.user, 1);
        assert_eq!(session.message_ids.len(), 0);
    }

    #[test]
    fn distinguishes_unknown_existing_missing_and_non_directory_paths() {
        let store = Store::new();
        let file = store.put("file", b"file");
        assert_eq!(directory_status(None), DirectoryStatus::Unknown);
        assert_eq!(
            directory_status(Some(&store.0)),
            DirectoryStatus::Available
        );
        assert_eq!(
            directory_status(Some(&file)),
            DirectoryStatus::NotDirectory
        );
        assert_eq!(
            directory_status(Some(&store.0.join("missing"))),
            DirectoryStatus::Missing
        );
    }

    #[test]
    fn absent_stores_are_empty_and_malformed_records_are_partial() {
        let mut opts = options();
        opts.provider = Some(Provider::Codex);
        opts.codex_home = "tests/fixtures/absent".into();
        assert!(scan(&opts).sessions.is_empty());
        opts.codex_home = "tests/fixtures/broken".into();
        assert_ne!(scan(&opts).warnings, Vec::<String>::new());
    }

    #[test]
    fn duplicate_ids_keep_newest_activity_and_active_archive_flag() {
        let mut sessions = BTreeMap::new();
        let mut old = Session::new(Provider::Codex, "demo".into());
        old.activity_ms = Some(20);
        old.archived = true;
        merge(&mut sessions, old);
        let mut active = Session::new(Provider::Codex, "demo".into());
        active.activity_ms = Some(10);
        merge(&mut sessions, active);
        assert_eq!(sessions.len(), 1);
        let session = sessions.values().next().unwrap();
        assert_eq!(session.activity_ms, Some(20));
        assert!(!session.archived);
    }

    #[test]
    fn merging_preserves_a_custom_title_from_older_metadata() {
        let mut sessions = BTreeMap::new();
        let mut old = Session::new(Provider::Claude, "demo".into());
        old.activity_ms = Some(10);
        parse::title(&mut old, "Custom name", 3);
        merge(&mut sessions, old);
        let mut newer = Session::new(Provider::Claude, "demo".into());
        newer.activity_ms = Some(20);
        merge(&mut sessions, newer);
        let s = sessions.values().next().unwrap();
        assert_eq!(s.activity_ms, Some(20));
        assert_eq!(s.title, "Custom name");
    }

    #[test]
    fn reads_claude_index_metadata_and_excludes_sidechains_and_unknown_files() {
        let store = Store::new();
        store.put(
            "projects/demo/main.jsonl",
            b"{\"type\":\"user\",\"sessionId\":\"demo\"}\n",
        );
        store.put("projects/demo/side.jsonl", b"{\"type\":\"user\",\"sessionId\":\"side\",\"isSidechain\":true}\n");
        store.put("projects/demo/subagents/ignored.jsonl", b"invalid");
        store.put("projects/demo/notes.txt", b"ignored");
        store.put("projects/demo/sessions-index.json", br#"{"entries":[{"sessionId":"demo","summary":"Legacy title","projectPath":"project","modified":"2026-01-01T00:00:00Z"},{"sessionId":"missing"},{}]}"#);
        let inventory = scan(&ScanOptions {
            codex_home: store.0.clone(),
            claude_home: store.0.clone(),
            no_git: false,
            provider: Some(Provider::Claude),
        });
        assert!(inventory.warnings.is_empty(), "{:?}", inventory.warnings);
        assert_eq!(inventory.sessions.len(), 1);
        assert_eq!(inventory.sessions[0].title, "Legacy title");
        assert_eq!(
            inventory.sessions[0].activity_basis.as_deref(),
            Some("index")
        );
        assert!(inventory.sessions[0].git_error.is_some());
    }

    #[test]
    fn reports_bad_indices_without_exposing_their_contents() {
        let store = Store::new();
        let bad = store.put("bad.json", b"PRIVATE_TRANSCRIPT_MARKER");
        let unsupported = store.put("unsupported.json", b"{}");
        let directory = store.0.join("directory");
        fs::create_dir(&directory).unwrap();
        let mut warnings = Vec::new();
        assert!(read_index(&bad, &mut warnings).is_none());
        assert!(read_index(&store.0.join("missing"), &mut warnings).is_none());
        assert!(read_index(&directory, &mut warnings).is_none());
        enrich_indices(
            &mut BTreeMap::new(),
            Provider::Claude,
            &[bad, unsupported],
            &mut warnings,
        );
        assert!(warnings.iter().any(|w| w.contains("unsupported")));
        assert!(!warnings.join(" ").contains("PRIVATE_TRANSCRIPT_MARKER"));
    }

    #[test]
    fn bounds_record_sizes_and_recovers_after_malformed_lines() {
        let store = Store::new();
        let large = store.put(
            "large.jsonl",
            &vec![b'1'; usize::try_from(MAX_RECORD + 1).unwrap()],
        );
        let lines =
            store.put("lines.jsonl", b"\nPRIVATE_TRANSCRIPT_MARKER\n{}\n{}\n");
        let directory = store.0.join("directory");
        fs::create_dir(&directory).unwrap();
        let mut warnings = Vec::new();
        visit_lines(&large, &mut warnings, |_| {
            panic!("oversized record visited")
        });
        assert!(read_index(&large, &mut warnings).is_none());
        visit_lines(&store.0.join("missing"), &mut warnings, |_| true);
        visit_lines(&directory, &mut warnings, |_| true);
        let mut seen = 0;
        visit_lines(&lines, &mut warnings, |_| {
            seen += 1;
            false
        });
        assert_eq!(seen, 1);
        assert!(warnings.iter().any(|w| w.contains("exceeds")));
        assert!(warnings.iter().any(|w| w.contains("malformed")));
        assert!(!warnings.join(" ").contains("PRIVATE_TRANSCRIPT_MARKER"));
    }

    #[test]
    fn warns_about_unrecognized_histories_and_excessive_nesting() {
        let store = Store::new();
        let file = store.put("ordinary-file", b"not a directory");
        let mut warnings = Vec::new();
        assert_eq!(files(&file, &mut warnings), Vec::<PathBuf>::new());
        let nested = (0..27).map(|_| "d").collect::<Vec<_>>().join("/");
        store.put(&format!("projects/{nested}/deep.jsonl"), b"{}");
        store.put("projects/demo/unknown.jsonl", b"{}\n");
        let inventory = scan(&ScanOptions {
            codex_home: store.0.clone(),
            claude_home: store.0.clone(),
            no_git: true,
            provider: None,
        });
        assert!(inventory.warnings.iter().any(|w| w.contains("nesting")));
        assert!(
            inventory
                .warnings
                .iter()
                .any(|w| w.contains("no recognized"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_links_inside_provider_stores() {
        let store = Store::new();
        let outside = Store::new();
        outside.put("private.jsonl", b"must not read");
        std::os::unix::fs::symlink(&outside.0, store.0.join("link")).unwrap();
        assert_eq!(files(&store.0, &mut Vec::new()), Vec::<PathBuf>::new());
    }
}
