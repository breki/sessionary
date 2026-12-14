use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path};

use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

use super::{Error, Result};

pub(crate) fn random_id() -> Result<String> {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).map_err(|e| Error::Invalid(e.to_string()))?;
    let mut id = String::with_capacity(48);
    for byte in bytes {
        write!(id, "{byte:02x}").expect("writing a String");
    }
    Ok(id)
}

// Refuse links in every existing component. The tool assumes other processes
// running as this OS user do not maliciously replace directories mid-operation.
pub(super) fn checked(path: &Path) -> Result<()> {
    let absolute = std::path::absolute(path)?;
    let mut current = std::path::PathBuf::new();
    for component in absolute.components() {
        if component == Component::ParentDir {
            return Err(Error::Invalid(
                "parent traversal is not allowed".into(),
            ));
        }
        current.push(component);
        // A Windows drive/UNC prefix needs its root separator before it
        // names a filesystem path; a bare verbatim prefix cannot be read.
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&current) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(Error::Invalid(
                    "symbolic links are not allowed".into(),
                ));
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub(super) fn directory(path: &Path) -> Result<()> {
    checked(path)?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    if !path.is_dir() {
        return Err(Error::Invalid("expected a directory".into()));
    }
    Ok(())
}

pub(super) fn private_file(path: &Path) -> Result<File> {
    checked(path)?;
    let mut options = OpenOptions::new();
    options.write(true).read(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}

pub(super) fn lock(path: &Path) -> Result<File> {
    checked(path)?;
    let file = if path.exists() {
        OpenOptions::new().read(true).write(true).open(path)?
    } else {
        private_file(path)?
    };
    file.try_lock().map_err(|_| {
        Error::Invalid(
            "another Sessionary instance owns this state or provider store"
                .into(),
        )
    })?;
    Ok(file)
}

pub(super) fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    checked(path)?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(Error::Invalid("state file exceeds 8 MiB".into()));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    checked(path)?;
    let temp = path.with_extension(format!("{}.tmp", random_id()?));
    let result = (|| {
        let mut file = private_file(&temp)?;
        file.write_all(&serde_json::to_vec(value)?)?;
        file.sync_all()?;
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    pub size: u64,
    modified: std::time::SystemTime,
}

pub(super) fn stamp(path: &Path) -> Result<Stamp> {
    checked(path)?;
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(Error::Invalid(
            "expected a regular conversation file".into(),
        ));
    }
    Ok(Stamp {
        size: metadata.len(),
        modified: metadata.modified()?,
    })
}

pub(super) fn digest(path: &Path) -> Result<(u64, String)> {
    checked(path)?;
    let mut file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(Error::Invalid(
            "expected a regular conversation file".into(),
        ));
    }
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buffer = [0; 8192];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        size += u64::try_from(n).unwrap_or(u64::MAX);
    }
    Ok((size, format!("{:x}", hash.finalize())))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn accepts_canonical_windows_paths_and_missing_children() {
        let root = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert!(
            matches!(root.components().next(), Some(Component::Prefix(p)) if p.kind().is_verbatim())
        );
        checked(&root).unwrap();
        checked(&root.join("sessionary-absent-fixture")).unwrap();
    }
}
