use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Error, Manager, Result, key, storage, validate_keys};
use crate::{DirectoryStatus, Provider, scan};

/// Per-session outcome; a batch can succeed partially.
#[derive(Debug, Serialize)]
pub struct Outcome {
    /// Session or trash identifier.
    pub id: String,
    /// Failure detail, or None after successful completion.
    pub error: Option<String>,
}

/// A short-lived move preparation with private file metadata.
#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    /// Opaque confirmation identifier, invalidated after use or refresh.
    pub id: String,
    /// Individual sessions in this prepared move.
    pub entries: Vec<TrashEntry>,
    /// Total conversation-file bytes selected.
    pub size_bytes: u64,
    #[serde(skip)]
    created: i64,
    #[serde(skip)]
    sources: BTreeMap<String, Vec<PlannedFile>>,
}

#[derive(Clone, Debug)]
struct PlannedFile {
    relative: PathBuf,
    stamp: storage::Stamp,
}

/// Recoverable files for one provider session, or a proposed move.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TrashEntry {
    /// Opaque trash identifier.
    pub id: String,
    /// Provider-scoped original identifier.
    pub key: String,
    /// Source provider.
    pub provider: Provider,
    /// Original session title.
    pub title: String,
    /// UTC time the operation was prepared.
    pub trashed_at: String,
    /// Logical conversation-file bytes.
    pub size_bytes: u64,
    #[serde(skip)]
    files: Vec<StoredFile>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct StoredFile {
    relative: PathBuf,
    size: u64,
    hash: String,
}

// Manifest serialization deliberately differs from the public API: source
// paths and fingerprints stay on disk, never in the browser response.
#[derive(Deserialize, Serialize)]
struct Manifest {
    entry: TrashEntry,
    files: Vec<StoredFile>,
}

impl Manager {
    /// Prepare an explicitly authorized move, refusing incomplete scans.
    pub fn preview(&mut self, keys: &[String]) -> Result<Plan> {
        validate_keys(keys)?;
        self.plan = None;
        let inventory = self
            .inventory
            .get_or_insert_with(|| scan(&self.options))
            .clone();
        if !inventory.warnings.is_empty() {
            return Err(Error::Invalid(
                "scan is incomplete; resolve warnings before removal".into(),
            ));
        }
        let mut entries = Vec::new();
        let mut sources = BTreeMap::new();
        for selected in keys {
            let s = inventory
                .sessions
                .iter()
                .find(|s| key(s) == *selected)
                .ok_or_else(|| {
                    Error::Invalid(
                        "session no longer exists; refresh first".into(),
                    )
                })?;
            if !self.locked_roots.contains(self.root(s.provider)) {
                return Err(Error::Invalid("provider store appeared after startup; restart the app before removal".into()));
            }
            let mut files = Vec::new();
            for path in &s.sources {
                let relative = path
                    .strip_prefix(self.root(s.provider))
                    .map_err(|_| {
                        Error::Invalid(
                            "file is outside its provider store".into(),
                        )
                    })?
                    .to_path_buf();
                files.push(PlannedFile {
                    relative,
                    stamp: storage::stamp(path)?,
                });
            }
            if files.is_empty() {
                return Err(Error::Invalid("no conversation files".into()));
            }
            entries.push(TrashEntry {
                id: storage::random_id()?,
                key: selected.clone(),
                provider: s.provider,
                title: s.title.clone(),
                trashed_at: jiff::Timestamp::now().to_string(),
                size_bytes: files.iter().map(|f| f.stamp.size).sum(),
                files: Vec::new(),
            });
            sources.insert(selected.clone(), files);
        }
        let plan = Plan {
            id: storage::random_id()?,
            size_bytes: entries.iter().map(|e| e.size_bytes).sum(),
            entries,
            created: jiff::Timestamp::now().as_second(),
            sources,
        };
        self.plan = Some(plan.clone());
        Ok(plan)
    }

    /// Prepare only sessions whose recorded directories are still missing.
    /// Selection and incomplete-inventory checks also apply.
    pub fn preview_missing(&mut self, keys: &[String]) -> Result<Plan> {
        let plan = self.preview(keys)?;
        self.check_missing_directories(keys, true)?;
        Ok(plan)
    }

    /// Prepare session keys selected through path rows. Recheck any recorded
    /// missing directories, while allowing explicitly selected existing paths.
    pub fn preview_paths(&mut self, keys: &[String]) -> Result<Plan> {
        let plan = self.preview(keys)?;
        self.check_missing_directories(keys, false)?;
        Ok(plan)
    }

    fn check_missing_directories(
        &mut self,
        keys: &[String],
        all: bool,
    ) -> Result<()> {
        let inventory =
            self.inventory.as_ref().expect("preview loaded inventory");
        for selected in keys {
            let session = inventory
                .sessions
                .iter()
                .find(|s| key(s) == *selected)
                .expect("preview validated session keys");
            if !all && session.directory_status != DirectoryStatus::Missing {
                continue;
            }
            if session.directory_status != DirectoryStatus::Missing
                || crate::discover::directory_status(session.cwd.as_deref())
                    != DirectoryStatus::Missing
            {
                self.plan = None;
                return Err(Error::Invalid(format!(
                    "{selected}: working directory is no longer missing; refresh inventory"
                )));
            }
        }
        Ok(())
    }

    /// Move prepared files to recoverable trash, checking content again.
    /// Caller must explicitly authorize the move. Selected provider sessions
    /// must already be closed.
    pub fn trash(
        &mut self,
        plan_id: &str,
        confirmed: bool,
    ) -> Result<Vec<Outcome>> {
        if !confirmed {
            return Err(Error::Invalid(
                "close provider sessions and acknowledge before removal".into(),
            ));
        }
        let plan = self.plan.as_ref().filter(|p| p.id == plan_id).ok_or_else(
            || Error::Invalid("prepare this selection again".into()),
        )?;
        if jiff::Timestamp::now().as_second() - plan.created > 600 {
            return Err(Error::Invalid(
                "move preparation expired; prepare this selection again".into(),
            ));
        }
        self.invalidate_inventory()?;
        let plan = self.plan.take().expect("plan checked above");
        let keys: Vec<_> = plan.entries.iter().map(|e| e.key.clone()).collect();
        let (actual, warnings) =
            crate::discover::source_paths(&self.options, &keys);
        let results = plan.entries.into_iter().map(|mut entry| {
            let files = &plan.sources[&entry.key];
            let expected: BTreeSet<_> = files.iter().map(|f| self.root(entry.provider).join(&f.relative)).collect();
            let result = (|| {
                if !warnings.is_empty() { return Err(Error::Invalid("session discovery is incomplete; refresh inventory".into())); }
                if actual.get(&entry.key) != Some(&expected) {
                    return Err(Error::Invalid("session files changed; refresh and try again".into()));
                }
                for file in files {
                    let path = self.root(entry.provider).join(&file.relative);
                    verify_stamp(&path, &file.stamp)?;
                    let (size, hash) = storage::digest(&path)?;
                    verify_stamp(&path, &file.stamp)?;
                    entry.files.push(StoredFile { relative: file.relative.clone(), size, hash });
                }
                self.move_entry(&entry, files)
            })();
            // Include every prepared path even if a partial failure occurred
            // before all fingerprints were prepared.
            self.reconcile(&entry, files.iter().map(|f| f.relative.clone()).collect());
            Outcome { id: entry.key, error: result.err().map(|e| e.to_string()) }
        }).collect();
        self.save_inventory();
        Ok(results)
    }

    fn move_entry(
        &self,
        entry: &TrashEntry,
        files: &[PlannedFile],
    ) -> Result<()> {
        self.invalidate_inventory()?;
        let root = self.root(entry.provider);
        let dir = root.join(".sessionary-trash").join(&entry.id);
        storage::directory(&dir)?;
        storage::save(
            &dir.join("manifest.json"),
            &Manifest {
                entry: entry.clone(),
                files: entry.files.clone(),
            },
        )?;
        // Publish the recovery manifest before moving any conversation file.
        for (i, file) in files.iter().enumerate() {
            let source = root.join(&file.relative);
            verify_stamp(&source, &file.stamp)?;
            fs::rename(&source, dir.join(i.to_string()))?;
        }
        Ok(())
    }

    fn reconcile(&mut self, entry: &TrashEntry, paths: Vec<PathBuf>) {
        let root = self.root(entry.provider).to_path_buf();
        for path in &paths {
            self.parsed.remove(&root.join(path));
        }
        let Some(inventory) = &mut self.inventory else {
            return;
        };
        let old_git = inventory
            .sessions
            .iter()
            .find(|s| key(s) == entry.key)
            .and_then(|s| s.git.clone());
        let mut sessions = BTreeMap::new();
        for relative in paths {
            let path = root.join(&relative);
            if !path.exists() {
                continue;
            }
            if let Err(error) = storage::checked(&path) {
                inventory.warnings.push(error.to_string());
                continue;
            }
            if let Some(mut session) = crate::discover::read_session(
                entry.provider,
                &path,
                &mut inventory.warnings,
            ) {
                if key(&session) != entry.key {
                    inventory.warnings.push("a prepared path now belongs to another session; refresh inventory".into());
                    continue;
                }
                session.archived = relative.starts_with("archived_sessions");
                crate::discover::merge(&mut sessions, session);
            }
        }
        inventory.sessions.retain(|s| key(s) != entry.key);
        for mut session in sessions.into_values() {
            session.title.clone_from(&entry.title);
            session.directory_status =
                crate::discover::directory_status(session.cwd.as_deref());
            session.git.clone_from(&old_git);
            inventory.sessions.push(session);
        }
        inventory.sessions.sort_by(|a, b| {
            b.activity_ms
                .cmp(&a.activity_ms)
                .then_with(|| a.provider.cmp(&b.provider))
                .then_with(|| a.id.cmp(&b.id))
        });
        inventory.warnings.sort();
        inventory.warnings.dedup();
    }

    pub(super) fn trash_entries(&self) -> Result<Vec<TrashEntry>> {
        let mut entries = Vec::new();
        for provider in [Provider::Codex, Provider::Claude] {
            if self.options.provider.is_some_and(|p| p != provider) {
                continue;
            }
            let dir = self.root(provider).join(".sessionary-trash");
            storage::checked(&dir)?;
            if !dir.exists() {
                continue;
            }
            for child in fs::read_dir(dir)? {
                let child = child?;
                if !child.file_type()?.is_dir() {
                    continue;
                }
                let path = child.path().join("manifest.json");
                storage::checked(&path)?;
                if !path.exists() {
                    // A crash before publishing a manifest cannot have moved
                    // conversation files. Leave abandoned temp files alone.
                    for pending in fs::read_dir(child.path())? {
                        let pending = pending?;
                        if !pending.file_type()?.is_file()
                            || pending
                                .path()
                                .extension()
                                .is_none_or(|e| e != "tmp")
                        {
                            return Err(Error::Invalid("trash files have no recovery manifest; preserve them for manual recovery".into()));
                        }
                    }
                    continue;
                }
                let manifest: Manifest = storage::load(&path)?;
                let mut entry = manifest.entry;
                if entry.provider != provider
                    || child.file_name() != entry.id.as_str()
                    || !valid_id(&entry.id)
                {
                    return Err(Error::Invalid(
                        "invalid trash manifest identity".into(),
                    ));
                }
                for file in &manifest.files {
                    validate_relative(&file.relative, provider)?;
                }
                entry.files = manifest.files;
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| b.trashed_at.cmp(&a.trashed_at));
        Ok(entries)
    }

    /// Restore selected trashed files without replacing any existing path.
    pub fn restore(&mut self, ids: &[String]) -> Result<Vec<Outcome>> {
        self.finish_trash(ids, false)
    }

    /// Permanently remove files from selected trash entries only.
    pub fn purge(&mut self, ids: &[String]) -> Result<Vec<Outcome>> {
        self.finish_trash(ids, true)
    }

    fn finish_trash(
        &mut self,
        ids: &[String],
        purge: bool,
    ) -> Result<Vec<Outcome>> {
        validate_keys(ids)?;
        let entries = self.trash_entries()?;
        if ids.iter().any(|id| !entries.iter().any(|e| e.id == *id)) {
            return Err(Error::Invalid(
                "unknown trash selection; refresh first".into(),
            ));
        }
        if !purge {
            self.invalidate_inventory()?;
        }
        let results = ids
            .iter()
            .map(|id| {
                let entry = entries
                    .iter()
                    .find(|e| e.id == *id)
                    .expect("validated selection");
                let result = self.finish_entry(entry, purge);
                if !purge {
                    self.reconcile(
                        entry,
                        entry
                            .files
                            .iter()
                            .map(|f| f.relative.clone())
                            .collect(),
                    );
                }
                Outcome {
                    id: id.clone(),
                    error: result.err().map(|e| e.to_string()),
                }
            })
            .collect();
        if !purge {
            self.save_inventory();
        }
        Ok(results)
    }

    fn finish_entry(&self, entry: &TrashEntry, purge: bool) -> Result<()> {
        if !purge {
            self.invalidate_inventory()?;
        }
        let root = self.root(entry.provider);
        let dir = root.join(".sessionary-trash").join(&entry.id);
        storage::checked(&dir)?;
        let allowed: BTreeSet<_> = (0..entry.files.len())
            .map(|i| std::ffi::OsString::from(i.to_string()))
            .chain(std::iter::once(std::ffi::OsString::from("manifest.json")))
            .collect();
        for child in fs::read_dir(&dir)? {
            let child = child?;
            if !allowed.contains(&child.file_name())
                || !child.file_type()?.is_file()
            {
                return Err(Error::Invalid("unexpected trash contents; files and recovery manifest retained".into()));
            }
        }
        for (i, file) in entry.files.iter().enumerate() {
            let source = dir.join(i.to_string());
            storage::checked(&source)?;
            if !source.exists() {
                continue;
            } // Already restored, or never moved.
            verify(&source, file)?;
            if !purge {
                let target = root.join(&file.relative);
                storage::checked(&target)?;
                // Hard-link creation fails atomically when the target exists.
                // Both paths are on the same filesystem by construction.
                fs::hard_link(&source, &target)?;
            }
            fs::remove_file(source)?;
        }
        fs::remove_file(dir.join("manifest.json"))?;
        fs::remove_dir(dir)?;
        Ok(())
    }
}

fn verify_stamp(
    path: &std::path::Path,
    expected: &storage::Stamp,
) -> Result<()> {
    if storage::stamp(path)? != *expected {
        return Err(Error::Invalid(
            "conversation changed; refresh and try again".into(),
        ));
    }
    Ok(())
}

fn verify(path: &std::path::Path, expected: &StoredFile) -> Result<()> {
    let (size, hash) = storage::digest(path)?;
    if size != expected.size || hash != expected.hash {
        return Err(Error::Invalid(
            "conversation changed; refresh and try again".into(),
        ));
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    id.len() == 48 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_relative(path: &std::path::Path, provider: Provider) -> Result<()> {
    let allowed = match provider {
        Provider::Codex => ["sessions", "archived_sessions"].as_slice(),
        Provider::Claude => ["projects"].as_slice(),
    };
    if path
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
        || !path
            .components()
            .next()
            .is_some_and(|c| allowed.iter().any(|name| c.as_os_str() == *name))
        || path.extension().is_none_or(|e| e != "jsonl")
    {
        return Err(Error::Invalid(
            "invalid original conversation path".into(),
        ));
    }
    Ok(())
}
