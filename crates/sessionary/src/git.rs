use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{GitInfo, Session};

pub(crate) fn attach(
    sessions: &mut [Session],
    mut progress: impl FnMut(usize, usize),
) {
    let total = sessions
        .iter()
        .filter_map(|s| s.cwd.as_ref())
        .collect::<HashSet<_>>()
        .len();
    let mut checked = 0;
    progress(checked, total);
    let mut directories = HashMap::new();
    let mut worktrees = HashMap::new();
    for session in sessions {
        let Some(cwd) = &session.cwd else {
            session.git_error = Some("no working directory recorded".into());
            continue;
        };
        let result = directories.entry(cwd.clone()).or_insert_with(|| {
            let result = inspect(cwd, &mut worktrees);
            checked += 1;
            progress(checked, total);
            result
        });
        match result {
            Ok(info) => session.git = Some(info.clone()),
            Err(error) => session.git_error = Some(error.clone()),
        }
    }
}

fn command(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    // Repository-local variables (git rev-parse --local-env-vars) can be
    // inherited from hooks or alternate-index tooling. Each session must
    // resolve its repository and index from its own working directory.
    for key in [
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_OBJECT_DIRECTORY",
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_IMPLICIT_WORK_TREE",
        "GIT_GRAFT_FILE",
        "GIT_INDEX_FILE",
        "GIT_NO_REPLACE_OBJECTS",
        "GIT_REPLACE_REF_BASE",
        "GIT_PREFIX",
        "GIT_SHALLOW_FILE",
        "GIT_COMMON_DIR",
        "GIT_NAMESPACE",
    ] {
        command.env_remove(key);
    }
    let output = command
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("could not run Git: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn inspect(
    cwd: &Path,
    worktrees: &mut HashMap<PathBuf, Result<GitInfo, String>>,
) -> Result<GitInfo, String> {
    if !cwd.is_dir() {
        return Err("working directory missing or inaccessible".into());
    }
    let bytes = command(cwd, &["rev-parse", "--show-toplevel"])?;
    let root = String::from_utf8(bytes)
        .map_err(|_| "Git reported a non-UTF-8 worktree path".to_owned())?;
    let root = PathBuf::from(root.trim_end_matches(['\r', '\n']));
    worktrees
        .entry(root.clone())
        .or_insert_with(|| {
            let data = command(
                &root,
                &[
                    "status",
                    "--porcelain=v2",
                    "--branch",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=none",
                ],
            )?;
            let mut info = parse(&data)?;
            info.root = root;
            Ok(info)
        })
        .clone()
}

fn parse(data: &[u8]) -> Result<GitInfo, String> {
    let mut info = GitInfo::default();
    let mut records = data.split(|b| *b == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        if record.starts_with(b"# ") {
            let text = String::from_utf8_lossy(record);
            if let Some(head) = text.strip_prefix("# branch.oid ") {
                if head != "(initial)" {
                    info.head = Some(head.into());
                }
            } else if let Some(branch) = text.strip_prefix("# branch.head ") {
                if branch != "(detached)" {
                    info.branch = Some(branch.into());
                }
            } else if let Some(counts) = text.strip_prefix("# branch.ab ") {
                let mut values = counts.split_whitespace();
                info.ahead = values
                    .next()
                    .and_then(|v| v.strip_prefix('+'))
                    .and_then(|v| v.parse().ok());
                info.behind = values
                    .next()
                    .and_then(|v| v.strip_prefix('-'))
                    .and_then(|v| v.parse().ok());
            }
        } else {
            match record[0] {
                b'1' | b'2' if record.len() >= 4 && record[1] == b' ' => {
                    info.changes.staged += usize::from(record[2] != b'.');
                    info.changes.modified += usize::from(record[3] != b'.');
                    if record[0] == b'2' && records.next().is_none() {
                        return Err("incomplete Git rename record".into());
                    }
                }
                b'u' => info.changes.conflicts += 1,
                b'?' => info.changes.untracked += 1,
                b'!' => (),
                _ => return Err("unrecognized Git status record".into()),
            }
        }
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_changes_renames_conflicts_and_local_upstream_counts() {
        let info = parse(b"# branch.oid abc\0# branch.head feature/demo\0# branch.ab +2 -3\0\
1 M. ignored fields file\0\
1 .M ignored fields file\0\
2 RM ignored fields new\0? old filename\0\
u UU ignored conflict\0? new file\0! ignored\0").unwrap();
        assert_eq!(info.branch.as_deref(), Some("feature/demo"));
        assert_eq!(info.head.as_deref(), Some("abc"));
        assert_eq!((info.ahead, info.behind), (Some(2), Some(3)));
        assert_eq!(info.changes.staged, 2);
        assert_eq!(info.changes.modified, 2);
        assert_eq!(info.changes.untracked, 1);
        assert_eq!(info.changes.conflicts, 1);
    }

    #[test]
    fn handles_unborn_detached_and_bad_status() {
        let info = parse(
            b"# branch.oid (initial)\0# branch.head main\0# unknown future\0",
        )
        .unwrap();
        assert!(info.head.is_none());
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert!(
            parse(b"# branch.head (detached)\0")
                .unwrap()
                .branch
                .is_none()
        );
        assert!(parse(b"2 R. no original\0").is_err());
        assert!(parse(b"x invalid\0").is_err());
        let info = parse(b"# branch.ab invalid missing\0").unwrap();
        assert!(info.ahead.is_none());
    }

    #[test]
    fn inspects_a_real_worktree_once_and_preserves_missing_directory_errors() {
        let root = std::env::temp_dir()
            .join(format!("sessionary-git-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(
            Command::new("git")
                .args(["init", "-b", "main"])
                .current_dir(&root)
                .output()
                .unwrap()
                .status
                .success()
        );
        std::fs::write(root.join("tracked"), "staged").unwrap();
        assert!(command(&root, &["add", "--", "tracked"]).is_ok());
        std::fs::write(root.join("tracked"), "modified").unwrap();
        std::fs::write(root.join("new"), "untracked").unwrap();
        let mut cache = HashMap::new();
        let info = inspect(&root, &mut cache).unwrap();
        assert_eq!(info.changes.staged, 1);
        assert_eq!(info.changes.modified, 1);
        assert_eq!(info.changes.untracked, 1);
        inspect(&root, &mut cache).unwrap();
        assert_eq!(cache.len(), 1);
        assert!(inspect(&root.join("missing"), &mut cache).is_err());
        let mut session = Session::new(crate::Provider::Codex, "demo".into());
        attach(std::slice::from_mut(&mut session), |_, _| {});
        assert!(session.git_error.is_some());
        session.cwd = Some(root.clone());
        attach(std::slice::from_mut(&mut session), |_, _| {});
        assert!(session.git.is_some());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
