//! Bounded on-demand conversation excerpts, never inventory/cache content.

use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::{Provider, Session, discover, parse};

use super::{Error, Manager, Result, key, storage};

const MAX_TAIL: u64 = 8 * 1024 * 1024;
const MAX_TEXT: usize = 8_000;

/// Recent user/assistant messages in chronological file order.
#[derive(Debug, Serialize)]
pub struct Conversation {
    /// Bounded text messages, with tools and reasoning omitted.
    pub messages: Vec<ConversationMessage>,
    /// Excerpt limitations or unreadable duplicate-copy diagnostics.
    pub warnings: Vec<String>,
}

/// Plain conversation text; images are represented by a placeholder.
#[derive(Debug, Serialize)]
pub struct ConversationMessage {
    /// User or assistant.
    pub role: String,
    /// Recorded timestamp, if present.
    pub timestamp: Option<String>,
    /// Literal text suitable for rendering with textContent.
    pub text: String,
    /// Whether this message exceeded the per-message character limit.
    pub truncated: bool,
    #[serde(skip)]
    id: Option<String>,
    #[serde(skip)]
    parts: BTreeSet<String>,
}

impl Manager {
    /// Read only a known active session's recent messages, without scanning
    /// inventory, Git or unrelated conversations. Limit must be 1..=100.
    pub fn conversation(
        &self,
        selected: &str,
        limit: usize,
    ) -> Result<Conversation> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid(
                "message count must be between 1 and 100".into(),
            ));
        }
        let session = self
            .inventory
            .as_ref()
            .and_then(|i| i.sessions.iter().find(|s| key(s) == selected))
            .ok_or_else(|| {
                Error::Invalid(
                    "session is unavailable; load or refresh inventory".into(),
                )
            })?;
        let mut best = None;
        let mut errors = Vec::new();
        for path in &session.sources {
            match self.read_conversation(session, path, limit) {
                Ok((activity, preview)) => {
                    if best.as_ref().is_none_or(|(old, _)| activity > *old) {
                        best = Some((activity, preview));
                    }
                }
                Err(error) => errors.push(error.to_string()),
            }
        }
        let (_, mut preview) = best.ok_or_else(|| {
            Error::Invalid(format!(
                "Conversation unavailable: {}",
                errors.join("; ")
            ))
        })?;
        preview.warnings.extend(errors);
        Ok(preview)
    }

    fn read_conversation(
        &self,
        session: &Session,
        path: &Path,
        limit: usize,
    ) -> Result<(Option<jiff::Timestamp>, Conversation)> {
        let relative =
            path.strip_prefix(self.root(session.provider))
                .map_err(|_| {
                    Error::Invalid(
                        "conversation is outside its provider store".into(),
                    )
                })?;
        let allowed = match session.provider {
            Provider::Codex => {
                relative.starts_with("sessions")
                    || relative.starts_with("archived_sessions")
            }
            Provider::Claude => relative.starts_with("projects"),
        };
        if !allowed {
            return Err(Error::Invalid("invalid conversation location".into()));
        }
        let stamp = storage::stamp(path)?;
        let mut warnings = Vec::new();
        if discover::identity(session.provider, path, &mut warnings)
            .is_none_or(|s| s.id != session.id)
        {
            return Err(Error::Invalid(
                "conversation identity changed; refresh inventory".into(),
            ));
        }
        let result = read_tail(session, File::open(path)?, limit)?;
        if storage::stamp(path)? != stamp {
            return Err(Error::Invalid(
                "conversation changed while reading; try again".into(),
            ));
        }
        Ok(result)
    }
}

fn read_tail(
    session: &Session,
    mut file: File,
    limit: usize,
) -> Result<(Option<jiff::Timestamp>, Conversation)> {
    let start = file.metadata()?.len().saturating_sub(MAX_TAIL);
    file.seek(SeekFrom::Start(start))?;
    let mut reader = BufReader::new(file.take(MAX_TAIL));
    let mut line = Vec::new();
    let mut warnings = Vec::new();
    if start > 0 {
        reader.read_until(b'\n', &mut line)?;
        warnings.push("Only the final 8 MiB of this conversation was read; earlier messages may be omitted.".into());
    }
    let mut messages = VecDeque::new();
    let mut activity = None;
    let mut malformed = 0;
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let value: Value = if let Ok(value) = serde_json::from_slice(&line) {
            value
        } else {
            malformed += usize::from(!line.iter().all(u8::is_ascii_whitespace));
            continue;
        };
        if value["isSidechain"] == true
            || value
                .get("sessionId")
                .and_then(Value::as_str)
                .is_some_and(|id| id != session.id)
        {
            continue;
        }
        if parse::is_activity(
            session.provider,
            value["type"].as_str().unwrap_or(""),
        ) && let Some(stamp) = value["timestamp"]
            .as_str()
            .and_then(|s| s.parse::<jiff::Timestamp>().ok())
        {
            activity = Some(
                activity.map_or(stamp, |old: jiff::Timestamp| old.max(stamp)),
            );
        }
        append(&mut messages, session.provider, &value, limit);
    }
    if malformed > 0 {
        warnings.push(format!("Skipped {malformed} malformed record(s); the preview may be incomplete."));
    }
    Ok((
        activity,
        Conversation {
            messages: messages.into(),
            warnings,
        },
    ))
}

fn append(
    messages: &mut VecDeque<ConversationMessage>,
    provider: Provider,
    value: &Value,
    limit: usize,
) {
    let Some((role, body, id)) = parse::message_data(provider, value) else {
        return;
    };
    let content = &body["content"];
    let text = if let Some(text) = content.as_str() {
        text.to_owned()
    } else {
        content
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| match part["type"].as_str() {
                Some("text" | "input_text" | "output_text") => {
                    part["text"].as_str()
                }
                Some("image" | "input_image") => Some("[Image]"),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if text.is_empty() {
        return;
    }
    let truncated = text.chars().count() > MAX_TEXT;
    let text: String = text.chars().take(MAX_TEXT).collect();
    if let Some(previous) = messages
        .iter_mut()
        .find(|m| m.role == role && id.is_some() && m.id == id)
    {
        // Providers can repeat or extend the same message while streaming.
        if previous.parts.insert(text.clone()) {
            let combined = if text.starts_with(&previous.text) {
                text
            } else {
                format!("{}\n{text}", previous.text)
            };
            previous.truncated |=
                truncated || combined.chars().count() > MAX_TEXT;
            previous.text = combined.chars().take(MAX_TEXT).collect();
        }
        return;
    }
    messages.push_back(ConversationMessage {
        role: role.into(),
        timestamp: parse::text(value, "timestamp"),
        parts: BTreeSet::from([text.clone()]),
        text,
        truncated,
        id,
    });
    if messages.len() > limit {
        messages.pop_front();
    }
}
