//! Local session discovery, Git snapshots and offline HTML reports.

mod discover;
mod git;
mod model;
mod parse;
pub mod report;

pub use discover::scan;
pub use model::{
    Changes, DirectoryStatus, GitInfo, Inventory, Messages, Provider,
    ScanOptions, Session,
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
