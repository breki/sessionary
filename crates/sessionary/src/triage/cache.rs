//! Disposable private inventory snapshots.

use serde::{Deserialize, Serialize};

use crate::discover::cache::{ParseCache, SavedSession};
use crate::{Inventory, ScanOptions};

use super::{Manager, Result, storage};

#[derive(Deserialize, Serialize)]
struct Snapshot {
    schema: u32,
    version: String,
    options: ScanOptions,
    generated_at: String,
    sessions: Vec<SavedSession>,
    warnings: Vec<String>,
    parsed: ParseCache,
}

impl Manager {
    pub(super) fn load_inventory(&mut self) {
        let saved: Result<Snapshot> =
            storage::load(&self.state.join("inventory.json"));
        if let Ok(saved) = saved
            && saved.schema == 1
            && saved.version == crate::version()
            && saved.options == self.options
        {
            self.inventory = Some(Inventory {
                generated_at: saved.generated_at,
                sessions: saved.sessions.into_iter().map(Into::into).collect(),
                warnings: saved.warnings,
            });
            self.parsed = saved.parsed;
        }
    }

    pub(super) fn save_inventory(&mut self) {
        let Some(inventory) = &self.inventory else {
            return;
        };
        let snapshot = Snapshot {
            schema: 1,
            version: crate::version().into(),
            options: self.options.clone(),
            generated_at: inventory.generated_at.clone(),
            sessions: inventory
                .sessions
                .iter()
                .cloned()
                .map(Into::into)
                .collect(),
            warnings: inventory.warnings.clone(),
            parsed: std::mem::take(&mut self.parsed),
        };
        let result =
            storage::save(&self.state.join("inventory.json"), &snapshot);
        self.parsed = snapshot.parsed;
        self.cache_warning = result
            .err()
            .map(|e| format!("Inventory cache could not be saved: {e}"));
    }

    // Invalidate before any move, including partially failed operations. A
    // crash must never leave a saved snapshot claiming moved files exist.
    pub(super) fn invalidate_inventory(&self) -> Result<()> {
        let path = self.state.join("inventory.json");
        storage::checked(&path)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}
