//! Local session discovery, Git snapshots and offline HTML reports.

mod discover;
mod git;
mod model;
mod parse;
pub mod report;
pub mod triage;
pub mod web;

pub use discover::{scan, scan_with_progress};
pub use model::{
    Changes, DirectoryStatus, GitInfo, Inventory, Messages, Provider,
    ScanOptions, ScanPhase, ScanProgress, Session,
};

/// Returns the version string from Cargo.toml.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert_ne!(version(), "");
    }
}
