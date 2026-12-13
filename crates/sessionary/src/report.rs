//! Standalone report rendering; collected strings are always escaped text.

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::{Inventory, Session};

/// Render a tab-separated terminal inventory without terminal control codes.
pub fn text(inventory: &Inventory) -> String {
    let mut output = String::from(
        "AGENT\tSESSION\tLAST ACTIVITY (UTC)\tCREATED (UTC)\tSIZE (BYTES)\tUSER MESSAGES\tASSISTANT MESSAGES\tDIRECTORY\tDIRECTORY STATUS\tCURRENT BRANCH\tCHANGES\n",
    );
    for session in &inventory.sessions {
        let directory = session
            .git
            .as_ref()
            .map(|g| &g.root)
            .or(session.cwd.as_ref())
            .map_or_else(|| "unknown".into(), |p| p.display().to_string());
        let branch = session
            .git
            .as_ref()
            .map_or("unknown", |g| g.branch.as_deref().unwrap_or("detached"));
        let changes = session.git.as_ref().map_or_else(
            || {
                session
                    .git_error
                    .clone()
                    .unwrap_or_else(|| "not checked".into())
            },
            |g| {
                format!(
                    "S:{} M:{} ?:{} !:{}",
                    g.changes.staged,
                    g.changes.modified,
                    g.changes.untracked,
                    g.changes.conflicts
                )
            },
        );
        let fields = [
            session.provider.to_string(),
            session.title.clone(),
            session
                .last_activity
                .clone()
                .unwrap_or_else(|| "unknown".into()),
            session
                .created_at
                .clone()
                .unwrap_or_else(|| "unknown".into()),
            session
                .size_bytes
                .map_or_else(|| "unknown".into(), |n| n.to_string()),
            session.messages.user.to_string(),
            session.messages.assistant.to_string(),
            directory,
            session.directory_status.label().into(),
            branch.into(),
            changes,
        ];
        output.push_str(
            &fields
                .iter()
                .map(|s| crate::parse::clean(s, 1000))
                .collect::<Vec<_>>()
                .join("\t"),
        );
        output.push('\n');
    }
    let _ = writeln!(output, "{} session(s)", inventory.sessions.len());
    output
}

/// A report could not be created or written.
#[derive(Debug, thiserror::Error)]
#[error("could not write report {}: {source}", path.display())]
pub struct ReportError {
    path: PathBuf,
    source: std::io::Error,
}

/// Escape untrusted metadata for HTML text and quoted attributes.
pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Render a complete offline page with no external assets or requests.
pub fn html(inventory: &Inventory) -> String {
    let mut page = String::from(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Sessionary</title><style>",
    );
    page.push_str(include_str!("report.css"));
    page.push_str("</style><main><header><p class=\"eyebrow\">LOCAL SESSION INVENTORY</p><h1>Sessionary</h1><p>Find where you left off.</p></header>");
    let _ = write!(
        page,
        "<p class=\"meta\">Snapshot: <time datetime=\"{}\">{}</time>. Live status is unknown.</p>",
        escape(&inventory.generated_at),
        escape(&inventory.generated_at)
    );
    page.push_str("<section class=\"filters\" aria-label=\"Session filters\"><label>Search sessions<input id=\"search\" type=\"search\" placeholder=\"Title, repository, branch or ID\"></label><label>Agent<select id=\"provider\"><option value=\"\">All agents</option><option value=\"codex\">Codex</option><option value=\"claude\">Claude Code</option></select></label><label class=\"check\"><input id=\"dirty\" type=\"checkbox\"> Has uncommitted changes</label></section><p id=\"count\" role=\"status\" aria-live=\"polite\"></p>");
    if !inventory.warnings.is_empty() {
        page.push_str("<details open class=\"warnings\"><summary>Incomplete scan — some records could not be read</summary><ul>");
        for warning in &inventory.warnings {
            let _ = write!(page, "<li>{}</li>", escape(warning));
        }
        page.push_str("</ul></details>");
    }
    page.push_str("<div class=\"table-scroll\"><table><caption class=\"sr-only\">AI agent sessions, newest activity first</caption><thead><tr>");
    for (key, label) in [
        ("provider", "Agent"),
        ("title", "Session"),
        ("activity", "Last activity"),
        ("created", "Created"),
        ("size", "Session size"),
        ("messages", "Messages"),
        ("repo", "Repository / directory"),
        ("branch", "Current branch"),
        ("changes", "Changes"),
    ] {
        let sort = if key == "activity" {
            "descending"
        } else {
            "none"
        };
        let _ = write!(
            page,
            "<th scope=\"col\" aria-sort=\"{sort}\"><button data-sort=\"{key}\">{label} <span aria-hidden=\"true\">↕</span></button></th>"
        );
    }
    page.push_str("</tr></thead><tbody>");
    for session in &inventory.sessions {
        row(&mut page, session);
    }
    page.push_str("</tbody></table></div><p id=\"empty\" hidden>No sessions match these filters.</p><footer><p>Times use your browser’s local timezone. Created is the earliest recorded conversation or index creation time; incomplete history may start later. Size is logical bytes of discovered top-level conversation files, including duplicate copies; shared indexes, caches, subagents and external attachments are excluded. Message counts use the newest conversation file, exclude tool-only records and deduplicate message IDs when available. Partial scans may undercount messages.</p><p>Directory status checks the recorded working directory, even when Git is skipped; an existing directory may not be a Git worktree. Git status belongs to the worktree and cannot attribute edits to a session. Ahead/behind uses local upstream information; nothing was fetched.</p><p>This is a private metadata snapshot. Regenerate it to see newer activity. Keep exported reports out of version control.</p></footer></main><script>");
    page.push_str(include_str!("report.js"));
    page.push_str("</script></html>");
    page
}

fn row(page: &mut String, s: &Session) {
    let provider = s.provider.to_string();
    let root = s.git.as_ref().map(|g| &g.root).or(s.cwd.as_ref());
    let repo = root.map_or_else(
        || "Unknown directory".into(),
        |p| p.display().to_string(),
    );
    let branch = s.git.as_ref().map_or("Unknown", |g| {
        g.branch.as_deref().unwrap_or("Detached HEAD")
    });
    let total = s.git.as_ref().map_or(0, |g| g.changes.total());
    let _ = write!(
        page,
        "<tr data-provider=\"{provider}\" data-changes=\"{total}\" data-activity=\"{}\" data-created=\"{}\" data-size=\"{}\" data-messages=\"{}\"><td data-key=\"provider\"><span class=\"badge {provider}\">{provider}</span>{}</td><td data-key=\"title\"><strong>{}</strong><small>{}</small>",
        s.activity_ms.map_or_else(String::new, |n| n.to_string()),
        s.created_ms.map_or_else(String::new, |n| n.to_string()),
        s.size_bytes.map_or_else(String::new, |n| n.to_string()),
        s.messages.user + s.messages.assistant,
        if s.archived {
            "<small>Archived</small>"
        } else {
            ""
        },
        escape(&s.title),
        escape(&s.id)
    );
    resume_command(page, s, &provider);
    page.push_str("</td>");
    timestamp_cell(
        page,
        "activity",
        s.last_activity.as_deref(),
        s.activity_basis.as_deref(),
    );
    timestamp_cell(
        page,
        "created",
        s.created_at.as_deref(),
        s.created_basis.as_deref(),
    );
    let bytes = s
        .size_bytes
        .map_or_else(|| "Unknown".into(), |n| format!("{n} bytes"));
    let _ = write!(
        page,
        "<td data-key=\"size\" title=\"{bytes}\">{}</td><td data-key=\"messages\">{}<small>{} user · {} assistant</small></td><td data-key=\"repo\" class=\"path\">{}<small class=\"{}\">{}</small></td><td data-key=\"branch\">{}",
        size_label(s.size_bytes),
        s.messages.user + s.messages.assistant,
        s.messages.user,
        s.messages.assistant,
        escape(&repo),
        if s.directory_status == crate::DirectoryStatus::Missing {
            "dirty"
        } else {
            "muted"
        },
        s.directory_status.label(),
        escape(branch)
    );
    if let Some(recorded) = &s.recorded_branch {
        let _ = write!(page, "<small>Recorded: {}</small>", escape(recorded));
    }
    page.push_str("</td><td data-key=\"changes\">");
    if let Some(git) = &s.git {
        let c = &git.changes;
        let _ = write!(
            page,
            "<span class=\"{}\">{}</span><small>{} staged · {} modified<br>{} untracked · {} conflicts</small>",
            if total > 0 { "dirty" } else { "clean" },
            if total > 0 { "Uncommitted" } else { "Clean" },
            c.staged,
            c.modified,
            c.untracked,
            c.conflicts
        );
        if let (Some(ahead), Some(behind)) = (git.ahead, git.behind) {
            let _ =
                write!(page, "<small>↑{ahead} ↓{behind} (last known)</small>");
        }
    } else {
        let _ = write!(
            page,
            "<span class=\"muted\">{}</span>",
            escape(s.git_error.as_deref().unwrap_or("Git not checked"))
        );
    }
    page.push_str("</td></tr>");
}

fn resume_command(page: &mut String, s: &Session, provider: &str) {
    if s.id
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && s.id.len() <= 128
        && s.id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        let flag = if provider == "codex" {
            "resume"
        } else {
            "--resume"
        };
        let _ = write!(
            page,
            "<input class=\"resume\" readonly aria-label=\"Resume command for {}\" value=\"{provider} {flag} {}\">",
            escape(&s.title),
            escape(&s.id)
        );
    }
}

fn timestamp_cell(
    page: &mut String,
    key: &str,
    stamp: Option<&str>,
    basis: Option<&str>,
) {
    let stamp = stamp.unwrap_or("Unknown");
    let basis = match basis {
        Some("transcript") => "Conversation log",
        Some("index") => "Session index",
        _ => "No timestamp",
    };
    let _ = write!(
        page,
        "<td data-key=\"{key}\"><time datetime=\"{}\">{}</time><small>{basis}</small></td>",
        escape(stamp),
        escape(stamp)
    );
}

fn size_label(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return "Unknown".into();
    };
    for (unit, divisor) in
        [("GiB", 1_u64 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)]
    {
        if bytes >= divisor {
            return format!(
                "{}.{:01} {unit}",
                bytes / divisor,
                (bytes % divisor) * 10 / divisor
            );
        }
    }
    format!("{bytes} B")
}

/// Write a report, requiring explicit permission to replace existing files.
/// Newly created reports are owner-readable/writable on Unix.
pub fn write(
    path: &Path,
    inventory: &Inventory,
    overwrite: bool,
) -> Result<(), ReportError> {
    let operation = || -> Result<(), std::io::Error> {
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create(overwrite)
            .truncate(overwrite)
            .create_new(!overwrite);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path)?.write_all(html(inventory).as_bytes())
    };
    operation().map_err(|source| ReportError {
        path: path.into(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GitInfo, Provider};

    #[test]
    fn escapes_metadata_without_embedding_transcript_json_or_external_assets() {
        let mut session = Session::new(Provider::Codex, "bad;command".into());
        session.title = "</script><img src=x onerror=alert(1)> & \"'".into();
        session.git_error = Some("<error>".into());
        let inventory = Inventory {
            generated_at: "snapshot".into(),
            sessions: vec![session],
            warnings: vec!["<warning>".into()],
        };
        let html = html(&inventory);
        assert!(html.contains("&lt;/script&gt;&lt;img"));
        assert!(html.contains("&amp; &quot;&#39;"));
        assert!(!html.contains("<img"));
        assert!(!html.contains("codex resume bad"));
        assert!(html.contains("&lt;warning&gt;"));
        assert!(html.contains("&lt;error&gt;"));
        assert!(!html.contains("<script src="));
    }

    #[test]
    fn renders_git_counts_archives_and_safe_resume_commands() {
        let mut session = Session::new(Provider::Claude, "demo-id".into());
        session.archived = true;
        session.recorded_branch = Some("previous".into());
        let mut git = GitInfo {
            ahead: Some(2),
            behind: Some(1),
            ..GitInfo::default()
        };
        git.changes.untracked = 1;
        session.git = Some(git);
        let inventory = Inventory {
            generated_at: "snapshot".into(),
            sessions: vec![session],
            warnings: vec![],
        };
        let page = html(&inventory);
        for text in [
            "Archived",
            "claude --resume demo-id",
            "Uncommitted",
            "↑2 ↓1",
            "previous",
            "Detached HEAD",
        ] {
            assert!(page.contains(text), "missing {text}");
        }
    }

    #[test]
    fn never_turns_an_option_like_id_into_a_resume_command() {
        let session = Session::new(Provider::Codex, "--unsafe-option".into());
        let inventory = Inventory {
            generated_at: "snapshot".into(),
            sessions: vec![session],
            warnings: vec![],
        };
        assert!(
            !html(&inventory).contains("value=\"codex resume --unsafe-option")
        );
    }

    #[test]
    fn text_distinguishes_failed_git_inspection_from_skipping_it() {
        let mut failed = Session::new(Provider::Codex, "failed".into());
        failed.git_error = Some("\u{1b}[31mworking directory missing".into());
        let skipped = Session::new(Provider::Claude, "skipped".into());
        let inventory = Inventory {
            generated_at: "snapshot".into(),
            sessions: vec![failed, skipped],
            warnings: vec![],
        };
        let output = text(&inventory);
        assert!(output.contains("working directory missing"));
        assert_eq!(output.matches("not checked").count(), 1);
        assert!(!output.contains('\u{1b}'));
    }

    #[test]
    fn formats_sizes_and_directory_diagnostics_without_guessing() {
        for (size, label) in [
            (None, "Unknown"),
            (Some(0), "0 B"),
            (Some(1023), "1023 B"),
            (Some(1536), "1.5 KiB"),
            (Some(1 << 20), "1.0 MiB"),
            (Some(1 << 30), "1.0 GiB"),
        ] {
            assert_eq!(size_label(size), label);
        }
        assert_eq!(
            crate::DirectoryStatus::Inaccessible.label(),
            "Directory inaccessible"
        );
        assert_eq!(
            crate::DirectoryStatus::NotDirectory.label(),
            "Path is not a directory"
        );
    }

    #[test]
    fn refuses_accidental_overwrite_and_allows_explicit_regeneration() {
        let path = std::env::temp_dir()
            .join(format!("sessionary-report-{}.html", std::process::id()));
        let inventory = Inventory {
            generated_at: "snapshot".into(),
            sessions: vec![],
            warnings: vec![],
        };
        let _ = std::fs::remove_file(&path);
        write(&path, &inventory, false).unwrap();
        assert!(write(&path, &inventory, false).is_err());
        write(&path, &inventory, true).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        std::fs::remove_file(path).unwrap();
    }
}
