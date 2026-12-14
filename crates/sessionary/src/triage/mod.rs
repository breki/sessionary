//! Cached inventory and reversible conversation-file removal.

mod cache;
mod conversation;
mod storage;
mod trash;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{Inventory, Provider, ScanOptions, ScanProgress, Session};
pub use conversation::{Conversation, ConversationMessage};
pub(crate) use storage::random_id;
use storage::{checked, directory, lock};
pub use trash::{Outcome, Plan, TrashEntry};

/// A triage operation failed before any per-session work could be attempted.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A filesystem operation failed.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Local state is malformed.
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    /// An operation was unsafe or its input was stale.
    #[error("{0}")]
    Invalid(String),
}
/// Result of a local triage operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Session metadata keyed for explicit Trash operations.
#[derive(Debug, Serialize)]
pub struct Item {
    /// Provider-scoped identifier accepted by mutation endpoints.
    pub key: String,
    /// Collected metadata without conversation bodies or source paths.
    pub session: Session,
}

/// Current workspace, including recoverable trash and partial-scan warnings.
#[derive(Debug, Serialize)]
pub struct View {
    /// Whether this response reuses the saved or in-memory snapshot.
    pub cached: bool,
    /// Nonfatal persistence failure, separate from incomplete scan warnings.
    pub cache_warning: Option<String>,
    /// Scan timestamp in UTC.
    pub generated_at: String,
    /// Active sessions.
    pub sessions: Vec<Item>,
    /// Recoverable conversation files.
    pub trash: Vec<TrashEntry>,
    /// Diagnostics; removal is disabled during an incomplete scan.
    pub warnings: Vec<String>,
}

/// Owns the state/store locks for one local triage workspace.
pub struct Manager {
    options: ScanOptions,
    state: PathBuf,
    _locks: Vec<File>,
    locked_roots: BTreeSet<PathBuf>,
    plan: Option<Plan>,
    inventory: Option<Inventory>,
    parsed: crate::discover::cache::ParseCache,
    cache_warning: Option<String>,
}

impl Manager {
    /// Open private state and exclusively lock all enabled existing stores.
    /// Missing stores remain empty and are never created by this operation.
    pub fn open(mut options: ScanOptions, state: &Path) -> Result<Self> {
        directory(state)?;
        let state = state.canonicalize()?;
        let mut locks = vec![lock(&state.join("lock"))?];
        let mut roots = BTreeSet::new();
        for (provider, root) in [
            (Provider::Codex, &mut options.codex_home),
            (Provider::Claude, &mut options.claude_home),
        ] {
            if options.provider.is_some_and(|p| p != provider) {
                continue;
            }
            checked(root)?;
            *root = std::path::absolute(&*root)?;
            if root.exists() {
                *root = root.canonicalize()?;
                if roots.insert(root.clone()) {
                    let trash = root.join(".sessionary-trash");
                    directory(&trash)?;
                    locks.push(lock(&trash.join("lock"))?);
                }
            }
        }
        let mut manager = Self {
            options,
            state,
            _locks: locks,
            locked_roots: roots,
            plan: None,
            inventory: None,
            parsed: BTreeMap::new(),
            cache_warning: None,
        };
        manager.load_inventory();
        Ok(manager)
    }

    fn root(&self, provider: Provider) -> &Path {
        match provider {
            Provider::Codex => &self.options.codex_home,
            Provider::Claude => &self.options.claude_home,
        }
    }

    /// Refresh metadata and recoverable trash.
    pub fn view(&mut self) -> Result<View> {
        self.view_with_progress(|_| {})
    }

    /// Refresh the inventory while reporting live scan counters.
    pub fn view_with_progress(
        &mut self,
        progress: impl FnMut(&ScanProgress),
    ) -> Result<View> {
        self.inventory = Some(crate::discover::scan_cached(
            &self.options,
            &mut self.parsed,
            progress,
        ));
        self.plan = None;
        self.save_inventory();
        let mut view = self.cached_view()?;
        view.cached = false;
        Ok(view)
    }

    /// Load a saved snapshot, scanning with progress only on a cache miss.
    pub fn load_with_progress(
        &mut self,
        progress: impl FnMut(&ScanProgress),
    ) -> Result<View> {
        if self.inventory.is_some() {
            self.cached_view()
        } else {
            self.view_with_progress(progress)
        }
    }

    /// Reuse the last scan without rereading histories.
    /// Before the first scan, this initializes an inventory once.
    pub fn cached_view(&mut self) -> Result<View> {
        if self.inventory.is_none() {
            return self.view();
        }
        let inventory =
            self.inventory.as_ref().expect("inventory loaded").clone();
        let sessions = inventory
            .sessions
            .into_iter()
            .map(|session| Item {
                key: key(&session),
                session,
            })
            .collect();
        Ok(View {
            cached: true,
            cache_warning: self.cache_warning.clone(),
            generated_at: inventory.generated_at,
            sessions,
            trash: self.trash_entries()?,
            warnings: inventory.warnings,
        })
    }
}

fn key(session: &Session) -> String {
    format!("{}:{}", session.provider, session.id)
}

fn validate_keys(keys: &[String]) -> Result<()> {
    let unique: BTreeSet<_> = keys.iter().collect();
    if keys.is_empty() || keys.len() > 1000 || unique.len() != keys.len() {
        return Err(Error::Invalid("select 1–1000 distinct sessions".into()));
    }
    Ok(())
}
