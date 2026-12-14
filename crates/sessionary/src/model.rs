use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Provider whose local history contains a session.
#[derive(
    Clone,
    Copy,
    Debug,
    Eq,
    Hash,
    Ord,
    PartialEq,
    PartialOrd,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// Codex CLI and compatible local session stores.
    Codex,
    /// Claude Code local project histories.
    Claude,
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        })
    }
}

/// Explicit store roots and collection preferences.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ScanOptions {
    /// Codex home, containing sessions and its title index.
    pub codex_home: PathBuf,
    /// Claude configuration root, containing projects.
    pub claude_home: PathBuf,
    /// Skip all Git subprocesses.
    pub no_git: bool,
    /// Restrict discovery to a single provider, or scan both.
    pub provider: Option<Provider>,
}

/// A point-in-time inventory; warnings indicate incomplete collection.
#[derive(Clone, Debug, Serialize)]
pub struct Inventory {
    /// UTC snapshot generation time, distinct from session activity.
    pub generated_at: String,
    /// Sessions sorted by most recent conversation activity.
    pub sessions: Vec<Session>,
    /// Read/format errors; raw conversation content is never included.
    pub warnings: Vec<String>,
}

/// Current phase of an inventory scan, without private session metadata.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanPhase {
    /// Finding conversation files in provider stores.
    #[default]
    Discovering,
    /// Parsing discovered top-level conversation files.
    Reading,
    /// Checking recorded working-directory availability.
    CheckingDirectories,
    /// Inspecting Git state for distinct working directories.
    CheckingGit,
    /// All inventory checks have finished.
    Complete,
}

/// Live scan counters. Detected sessions are distinct provider/session pairs.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ScanProgress {
    /// Work currently underway.
    pub phase: ScanPhase,
    /// Distinct recognized top-level sessions processed so far.
    pub sessions_detected: usize,
    /// Conversation files read, including duplicate or unsupported histories.
    pub files_read: usize,
    /// Conversation files whose metadata was reused without parsing.
    pub files_reused: usize,
    /// Distinct working directories whose Git inspection finished.
    pub directories_checked: usize,
    /// Distinct recorded working directories to inspect for Git state.
    pub directories_total: usize,
}

/// Whether the recorded working directory can currently be used.
#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryStatus {
    /// No directory was recorded.
    #[default]
    Unknown,
    /// The directory exists; this alone does not establish a Git worktree.
    Available,
    /// The recorded path no longer exists.
    Missing,
    /// The path exists but is not a directory.
    NotDirectory,
    /// The filesystem could not determine the path's state.
    Inaccessible,
}

impl DirectoryStatus {
    /// Human-readable description suitable for a report.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown directory",
            Self::Available => "Directory exists",
            Self::Missing => "Missing working directory",
            Self::NotDirectory => "Path is not a directory",
            Self::Inaccessible => "Directory inaccessible",
        }
    }
}

/// Conversation messages, excluding tool-only records and duplicate IDs.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Messages {
    /// Recorded user messages.
    pub user: u64,
    /// Recorded assistant messages.
    pub assistant: u64,
}

/// Metadata for one stored top-level conversation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    /// Source provider.
    pub provider: Provider,
    /// Stable provider identifier.
    pub id: String,
    /// Provider title, or an explicit untitled fallback.
    pub title: String,
    /// Last recorded working directory.
    pub cwd: Option<PathBuf>,
    /// Filesystem state, checked even when Git inspection is disabled.
    pub directory_status: DirectoryStatus,
    /// Logical bytes across discovered top-level conversation files.
    /// Excludes shared indexes, caches, subagents and external attachments.
    pub size_bytes: Option<u64>,
    /// Earliest recorded conversation or index creation time, in UTC.
    pub created_at: Option<String>,
    /// Timestamp provenance: conversation log or session index.
    pub created_basis: Option<String>,
    /// Counts from the selected newest conversation file, not duplicate copies.
    pub messages: Messages,
    /// Last observed conversation timestamp in UTC.
    pub last_activity: Option<String>,
    /// Whether activity came from the transcript or an index fallback.
    pub activity_basis: Option<String>,
    /// Branch recorded historically; separate from current checkout.
    pub recorded_branch: Option<String>,
    /// True for a Codex archived-session record.
    pub archived: bool,
    /// Live status is unknown when observing history without hooks.
    #[serde(skip_deserializing, default = "unknown_status")]
    pub status: &'static str,
    /// Current worktree state, when Git inspection succeeded.
    pub git: Option<GitInfo>,
    /// Missing directory, non-repository or Git inspection error.
    pub git_error: Option<String>,
    #[serde(skip)]
    pub(crate) activity_ms: Option<i64>,
    #[serde(skip)]
    pub(crate) created_ms: Option<i64>,
    #[serde(skip)]
    pub(crate) message_ids: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) title_rank: u8,
    #[serde(skip)]
    pub(crate) sources: Vec<PathBuf>,
}

fn unknown_status() -> &'static str {
    "unknown"
}

impl Session {
    pub(crate) fn new(provider: Provider, id: String) -> Self {
        Self {
            provider,
            id,
            title: "Untitled session".into(),
            cwd: None,
            directory_status: DirectoryStatus::Unknown,
            size_bytes: None,
            created_at: None,
            created_basis: None,
            messages: Messages::default(),
            last_activity: None,
            activity_basis: None,
            recorded_branch: None,
            archived: false,
            status: "unknown",
            git: None,
            git_error: None,
            activity_ms: None,
            created_ms: None,
            message_ids: BTreeSet::new(),
            title_rank: 0,
            sources: Vec::new(),
        }
    }
}

/// Counts describe a worktree and do not attribute edits to a session.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Changes {
    /// Files with staged changes.
    pub staged: usize,
    /// Files with unstaged tracked changes.
    pub modified: usize,
    /// Untracked files, excluding ignored files.
    pub untracked: usize,
    /// Unmerged entries.
    pub conflicts: usize,
}

impl Changes {
    pub(crate) fn total(&self) -> usize {
        self.staged + self.modified + self.untracked + self.conflicts
    }
}

/// Current state of one distinct Git worktree.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GitInfo {
    /// Canonical worktree root reported by Git.
    pub root: PathBuf,
    /// Current branch, or None for detached HEAD.
    pub branch: Option<String>,
    /// Current commit, or None for an unborn branch.
    pub head: Option<String>,
    /// Current local file-change counts.
    pub changes: Changes,
    /// Commits ahead of locally recorded upstream, without fetching.
    pub ahead: Option<u64>,
    /// Commits behind locally recorded upstream, without fetching.
    pub behind: Option<u64>,
}
