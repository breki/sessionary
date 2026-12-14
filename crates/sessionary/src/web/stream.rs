use std::io::{self, Write};

use serde_json::{Value, json};
use tiny_http::Request;

use crate::triage::Manager;

// tiny_http buffers ordinary chunked responses. Its raw writer lets each
// newline-delimited progress event be framed and flushed immediately.
pub(super) fn scan(
    request: Request,
    manager: &mut Manager,
    cached: bool,
) -> io::Result<()> {
    let mut writer = request.into_writer();
    write!(
        writer,
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\nDate: {}\r\n",
        jiff::Timestamp::now().strftime("%a, %d %b %Y %H:%M:%S GMT")
    )?;
    for header in super::response_headers("application/x-ndjson") {
        write!(writer, "{header}\r\n")?;
    }
    writer.write_all(b"\r\n")?;
    writer.flush()?;
    let mut failure = None;
    let progress = |progress: &crate::ScanProgress| {
        if failure.is_none() {
            failure = event(&mut writer, &json!({"progress": progress})).err();
        }
    };
    let view = if cached {
        manager.load_with_progress(progress)
    } else {
        manager.view_with_progress(progress)
    };
    if let Some(error) = failure {
        return Err(error);
    }
    let value =
        match view.and_then(|v| serde_json::to_value(v).map_err(Into::into)) {
            Ok(view) => json!({"view": view}),
            Err(error) => json!({"error": error.to_string()}),
        };
    event(&mut writer, &value)?;
    writer.write_all(b"0\r\n\r\n")?;
    writer.flush()
}

fn event(writer: &mut impl Write, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    write!(writer, "{:x}\r\n", bytes.len())?;
    writer.write_all(&bytes)?;
    writer.write_all(b"\r\n")?;
    writer.flush()
}
