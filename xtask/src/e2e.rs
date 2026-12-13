use std::process::Command;

use crate::helpers::workspace_root;

/// Run the report's browser tests without any application server.
pub fn run() -> Result<String, String> {
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let status = Command::new(npm)
        .args(["run", "test:e2e"])
        .current_dir(workspace_root())
        .status()
        .map_err(|e| format!("could not start browser tests: {e}"))?;
    if status.success() {
        Ok("report browser tests passed".into())
    } else {
        Err(format!("browser tests failed: {status}"))
    }
}
