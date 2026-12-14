//! Parsed conversation metadata only; never stores transcript records.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{Provider, Session};

// Keep internal parser fields out of public report/API serialization.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct SavedSession {
    session: Session,
    activity_ms: Option<i64>,
    created_ms: Option<i64>,
    title_rank: u8,
    sources: Vec<PathBuf>,
}

impl From<Session> for SavedSession {
    fn from(session: Session) -> Self {
        Self {
            activity_ms: session.activity_ms,
            created_ms: session.created_ms,
            title_rank: session.title_rank,
            sources: session.sources.clone(),
            session,
        }
    }
}

impl From<SavedSession> for Session {
    fn from(saved: SavedSession) -> Self {
        let mut session = saved.session;
        session.activity_ms = saved.activity_ms;
        session.created_ms = saved.created_ms;
        session.title_rank = saved.title_rank;
        session.sources = saved.sources;
        session
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Fingerprint {
    size: u64,
    modified: SystemTime,
}

impl Fingerprint {
    fn read(path: &Path) -> Option<Self> {
        let metadata = std::fs::symlink_metadata(path).ok()?;
        metadata.is_file().then_some(Self {
            size: metadata.len(),
            modified: metadata.modified().ok()?,
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Parsed {
    fingerprint: Fingerprint,
    provider: Provider,
    session: Option<SavedSession>,
    warnings: Vec<String>,
}

pub(crate) type ParseCache = BTreeMap<PathBuf, Parsed>;

pub(super) fn read(
    cache: &mut ParseCache,
    previous: &mut ParseCache,
    provider: Provider,
    path: &Path,
    warnings: &mut Vec<String>,
) -> (Option<Session>, bool) {
    let before = Fingerprint::read(path);
    if let Some(old) = previous.remove(path)
        && old.provider == provider
        && before.as_ref() == Some(&old.fingerprint)
    {
        let session = old.session.clone().map(Into::into);
        warnings.extend(old.warnings.iter().cloned());
        cache.insert(path.into(), old);
        return (session, true);
    }
    let mut errors = Vec::new();
    let session = super::read_session(provider, path, &mut errors);
    if let Some(fingerprint) = before
        && Some(&fingerprint) == Fingerprint::read(path).as_ref()
    {
        cache.insert(
            path.into(),
            Parsed {
                fingerprint,
                provider,
                session: session.clone().map(Into::into),
                warnings: errors.clone(),
            },
        );
    }
    warnings.extend(errors);
    (session, false)
}
