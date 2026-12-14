use std::path::PathBuf;

use jiff::{Timestamp, fmt::temporal::DateTimePrinter};
use serde_json::Value;

use crate::{Provider, Session};

pub(crate) fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

pub(crate) fn clean(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

pub(crate) fn activity(session: &mut Session, stamp: &str, basis: &str) {
    if basis == "transcript" {
        created(session, stamp, basis);
    }
    if let Ok(date) = stamp.parse::<Timestamp>() {
        let ms = date.as_millisecond();
        if session.activity_ms.is_none_or(|old| ms > old) {
            session.activity_ms = Some(ms);
            session.last_activity = Some(
                DateTimePrinter::new()
                    .precision(Some(3))
                    .timestamp_to_string(&date),
            );
            session.activity_basis = Some(basis.into());
        }
    }
}

fn created(session: &mut Session, stamp: &str, basis: &str) {
    if let Ok(date) = stamp.parse::<Timestamp>() {
        let ms = date.as_millisecond();
        if session.created_ms.is_none_or(|old| ms < old) {
            session.created_ms = Some(ms);
            session.created_at = Some(
                DateTimePrinter::new()
                    .precision(Some(3))
                    .timestamp_to_string(&date),
            );
            session.created_basis = Some(basis.into());
        }
    }
}

pub(crate) fn message_data(
    provider: Provider,
    value: &Value,
) -> Option<(&str, &Value, Option<String>)> {
    let (role, body, id) = match provider {
        Provider::Codex => {
            if value["type"] != "response_item"
                || value["payload"]["type"] != "message"
            {
                return None;
            }
            let body = &value["payload"];
            (body["role"].as_str().unwrap_or(""), body, text(body, "id"))
        }
        Provider::Claude => (
            value["type"].as_str().unwrap_or(""),
            &value["message"],
            text(&value["message"], "id").or_else(|| text(value, "uuid")),
        ),
    };
    if !matches!(role, "user" | "assistant") {
        return None;
    }
    let content = &body["content"];
    let conversational = content.as_str().is_some_and(|s| !s.is_empty())
        || content.as_array().is_some_and(|parts| {
            parts.iter().any(|part| {
                matches!(
                    part["type"].as_str(),
                    Some(
                        "text"
                            | "input_text"
                            | "output_text"
                            | "image"
                            | "input_image"
                    )
                )
            })
        });
    conversational.then_some((role, body, id))
}

fn message(provider: Provider, value: &Value, s: &mut Session) {
    let Some((role, _, id)) = message_data(provider, value) else {
        return;
    };
    if id.is_some_and(|id| !s.message_ids.insert(format!("{role}:{id}"))) {
        return;
    }
    if role == "user" {
        s.messages.user += 1;
    } else {
        s.messages.assistant += 1;
    }
}

pub(crate) fn title(session: &mut Session, value: &str, rank: u8) {
    let value = clean(value.trim(), 160);
    if !value.is_empty() && rank >= session.title_rank {
        session.title = value;
        session.title_rank = rank;
    }
}

pub(crate) fn is_activity(provider: Provider, kind: &str) -> bool {
    match provider {
        Provider::Codex => {
            matches!(kind, "session_meta" | "response_item" | "event_msg")
        }
        Provider::Claude => {
            matches!(kind, "user" | "assistant" | "progress" | "attachment")
        }
    }
}

pub(crate) fn record(
    provider: Provider,
    value: &Value,
    session: &mut Option<Session>,
) {
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    let meta = if provider == Provider::Codex
        && matches!(kind, "session_meta" | "turn_context")
    {
        value.get("payload").unwrap_or(&Value::Null)
    } else {
        value
    };
    let id = match provider {
        Provider::Codex if kind == "session_meta" => text(meta, "id"),
        Provider::Claude => text(value, "sessionId"),
        Provider::Codex => None,
    };
    if session.is_none()
        && let Some(id) = id
    {
        *session = Some(Session::new(provider, id));
    }
    let Some(s) = session else { return };
    message(provider, value, s);
    if provider == Provider::Codex
        && kind == "session_meta"
        && let Some(stamp) = text(meta, "timestamp")
    {
        created(s, &stamp, "transcript");
    }
    if let Some(cwd) = text(meta, "cwd") {
        s.cwd = Some(PathBuf::from(cwd));
    }
    let branch = if provider == Provider::Codex {
        meta.get("git").and_then(|v| text(v, "branch"))
    } else {
        text(meta, "gitBranch")
    };
    if let Some(branch) = branch {
        s.recorded_branch = Some(branch);
    }
    if is_activity(provider, kind)
        && let Some(stamp) = text(value, "timestamp")
    {
        activity(s, &stamp, "transcript");
    }
    for (field, rank) in [("summary", 1), ("aiTitle", 2), ("customTitle", 3)] {
        if matches!(kind, "summary" | "ai-title" | "custom-title")
            && let Some(value) = text(meta, field)
        {
            title(s, &value, rank);
        }
    }
}

pub(crate) fn enrich(session: &mut Session, value: &Value) {
    if let Some(stamp) =
        text(value, "created").or_else(|| text(value, "created_at"))
    {
        created(session, &stamp, "index");
    }
    for key in ["summary", "thread_name", "customTitle"] {
        if let Some(value) = text(value, key) {
            title(session, &value, 1);
        }
    }
    if session.cwd.is_none() {
        session.cwd = text(value, "projectPath").map(PathBuf::from);
    }
    if session.last_activity.is_none()
        && let Some(stamp) =
            text(value, "modified").or_else(|| text(value, "updated_at"))
    {
        activity(session, &stamp, "index");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_offsets_and_ignores_invalid_or_older_timestamps() {
        let mut s = Session::new(Provider::Codex, "demo".into());
        for date in ["2026-01-01T12:00:00+02:00", "bad", "2026-01-01T09:00:00Z"]
        {
            activity(&mut s, date, "transcript");
        }
        assert_eq!(
            s.last_activity.as_deref(),
            Some("2026-01-01T10:00:00.000Z")
        );
    }

    #[test]
    fn counts_conversation_messages_without_tools_events_or_stream_duplicates()
    {
        let mut s = None;
        for value in [
            json!({"type":"user","sessionId":"demo","timestamp":"2026-01-02T00:00:00Z","uuid":"u1","message":{"content":"hello"}}),
            json!({"type":"user","sessionId":"demo","uuid":"u1","message":{"content":"hello"}}),
            json!({"type":"user","sessionId":"demo","message":{"content":[{"type":"tool_result"}]}}),
            json!({"type":"assistant","sessionId":"demo","timestamp":"2026-01-01T00:00:00Z","message":{"id":"a1","content":[{"type":"text","text":"hi"}]}}),
            json!({"type":"assistant","sessionId":"demo","message":{"id":"a1","content":[{"type":"text","text":"more"}]}}),
            json!({"type":"assistant","sessionId":"demo","message":{"content":[{"type":"tool_use"}]}}),
        ] {
            record(Provider::Claude, &value, &mut s);
        }
        let value = serde_json::to_value(s.unwrap()).unwrap();
        assert_eq!(value["messages"]["user"], 1);
        assert_eq!(value["messages"]["assistant"], 1);
        assert_eq!(value["created_at"], "2026-01-01T00:00:00.000Z");

        let mut s = None;
        for value in [
            json!({"type":"session_meta","payload":{"id":"demo","timestamp":"2026-01-01T00:00:00Z"}}),
            json!({"type":"event_msg","payload":{"type":"user_message","message":"hello"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text"}]}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text"}]}}),
            json!({"type":"response_item","payload":{"type":"function_call"}}),
        ] {
            record(Provider::Codex, &value, &mut s);
        }
        let value = serde_json::to_value(s.unwrap()).unwrap();
        assert_eq!(value["messages"]["user"], 1);
        assert_eq!(value["messages"]["assistant"], 1);
        assert_eq!(value["created_at"], "2026-01-01T00:00:00.000Z");
    }

    #[test]
    fn custom_titles_win_and_index_renames_do_not_change_activity() {
        let mut s = Session::new(Provider::Claude, "demo".into());
        title(&mut s, " \u{1b}Custom\n title ", 3);
        activity(&mut s, "2026-01-01T10:00:00Z", "transcript");
        enrich(
            &mut s,
            &json!({"summary":"older", "modified":"2026-02-01T00:00:00Z"}),
        );
        assert_eq!(s.title, "Custom title");
        assert_eq!(
            s.last_activity.as_deref(),
            Some("2026-01-01T10:00:00.000Z")
        );
        title(&mut s, "\n", 3);
        assert_eq!(s.title, "Custom title");
    }

    #[test]
    fn indices_only_fill_missing_metadata() {
        let mut s = Session::new(Provider::Codex, "demo".into());
        enrich(
            &mut s,
            &json!({"thread_name":"Demo", "projectPath":"project", "updated_at":"2026-01-01T00:00:00Z"}),
        );
        assert_eq!(s.title, "Demo");
        assert_eq!(s.activity_basis.as_deref(), Some("index"));
        assert_eq!(s.cwd, Some(PathBuf::from("project")));
    }

    #[test]
    fn ignores_records_without_identity_and_keeps_transcript_content_private() {
        let mut s = None;
        record(Provider::Codex, &json!({"type":"unknown"}), &mut s);
        assert!(s.is_none());
        record(
            Provider::Codex,
            &json!({"type":"session_meta","payload":{"id":"demo","cwd":"project","git":{"branch":"main"}}}),
            &mut s,
        );
        record(
            Provider::Codex,
            &json!({"type":"unknown","payload":{"cwd":"ignored"}}),
            &mut s,
        );
        let s = s.unwrap();
        assert_eq!(s.recorded_branch.as_deref(), Some("main"));
        assert_eq!(s.cwd, Some(PathBuf::from("project")));
        assert_eq!(s.title, "Untitled session");
    }

    #[test]
    fn turn_context_updates_directory_without_changing_conversation_activity() {
        let mut s = None;
        record(
            Provider::Codex,
            &json!({"type":"session_meta","timestamp":"2026-01-01T10:00:00Z","payload":{"id":"demo","cwd":"original"}}),
            &mut s,
        );
        record(
            Provider::Codex,
            &json!({"type":"turn_context","timestamp":"2026-02-01T00:00:00Z","payload":{"cwd":"latest"}}),
            &mut s,
        );
        let s = s.unwrap();
        assert_eq!(s.cwd, Some(PathBuf::from("latest")));
        assert_eq!(
            s.last_activity.as_deref(),
            Some("2026-01-01T10:00:00.000Z")
        );
    }
}
