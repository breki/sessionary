//! Loopback-only authenticated web interface for local triage.

mod stream;

use std::io::{self, Read};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::Path;
use std::process::Command;

use serde::Deserialize;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::{
    ScanOptions,
    triage::{Error, Manager, Result},
};

const HTML: &str = include_str!("web.html");
// One script request avoids parallel deferred-script fetch stalls in Firefox.
// Source modules stay separate; embedding requires no frontend build tools.
const JS: &str = concat!(
    include_str!("web/routes.js"),
    "\n",
    include_str!("web/paths.js"),
    "\n",
    include_str!("web/overview.js"),
    "\n",
    include_str!("web/conversation.js"),
    "\n",
    include_str!("web/session.js"),
    "\n",
    include_str!("web.js"),
);
const ROUTES: &str = include_str!("web/routes.js");
const PATHS: &str = include_str!("web/paths.js");
const CONVERSATION: &str = include_str!("web/conversation.js");
const CSS: &str = include_str!("web.css");
const ICON: &str = include_str!("web.svg");

/// Start a loopback-only server. A random fragment token authenticates APIs.
/// The URL is printed to stdout; optionally open the system browser.
pub fn serve(
    options: ScanOptions,
    state: &Path,
    port: u16,
    open: bool,
) -> Result<()> {
    let mut app = App::bind(options, state, port)?;
    let url = format!("{}/#{}", app.origin, app.token);
    println!("{url}");
    if open {
        open_browser(&url);
    }
    for request in app.server.incoming_requests() {
        let _ = handle(request, &mut app.manager, &app.origin, &app.token);
    }
    Ok(())
}

struct App {
    manager: Manager,
    server: Server,
    origin: String,
    token: String,
}

impl App {
    fn bind(options: ScanOptions, state: &Path, port: u16) -> Result<Self> {
        let manager = Manager::open(options, state)?;
        let server = Server::http(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let address = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| Error::Invalid("expected TCP server".into()))?;
        Ok(Self {
            manager,
            server,
            origin: format!("http://{address}"),
            token: crate::triage::random_id()?,
        })
    }
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let result = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let result = Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let result = Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = result {
        eprintln!("Could not open browser: {e}; open the printed URL.");
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    confirm: bool,
    #[serde(default = "preview_limit")]
    limit: usize,
}

fn preview_limit() -> usize {
    10
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn trusted(request: &Request, origin: &str) -> bool {
    header(request, "Host") == origin.strip_prefix("http://")
        && header(request, "Sec-Fetch-Site")
            .is_none_or(|v| v == "same-origin" || v == "none")
}

fn handle(
    mut request: Request,
    manager: &mut Manager,
    origin: &str,
    token: &str,
) -> io::Result<()> {
    if request.method() == &Method::Get
        && matches!(request.url(), "/api/scan" | "/api/load")
        && trusted(&request, origin)
        && header(&request, "X-Sessionary-Token") == Some(token)
    {
        let cached = request.url() == "/api/load";
        return stream::scan(request, manager, cached);
    }
    let response = respond(&mut request, manager, origin, token);
    request.respond(response)
}

fn respond(
    request: &mut Request,
    manager: &mut Manager,
    origin: &str,
    token: &str,
) -> Response<std::io::Cursor<Vec<u8>>> {
    if !trusted(request, origin) {
        return response(
            403,
            "text/plain",
            b"Cross-site request or invalid Host".to_vec(),
        );
    }
    let path = request.url().to_string();
    if request.method() == &Method::Get {
        let route = path.split('?').next().unwrap_or(&path);
        let asset = match route {
            "/" | "/sessions" | "/session" | "/paths" | "/trash" => {
                Some(("text/html; charset=utf-8", HTML))
            }
            "/routes.js" => Some(("text/javascript; charset=utf-8", ROUTES)),
            "/paths.js" => Some(("text/javascript; charset=utf-8", PATHS)),
            "/conversation.js" => {
                Some(("text/javascript; charset=utf-8", CONVERSATION))
            }
            "/app.js" => Some(("text/javascript; charset=utf-8", JS)),
            "/app.css" => Some(("text/css; charset=utf-8", CSS)),
            "/favicon.svg" => Some(("image/svg+xml", ICON)),
            _ => None,
        };
        if let Some((mime, body)) = asset {
            return response(200, mime, body.as_bytes().to_vec());
        }
    }
    if header(request, "X-Sessionary-Token") != Some(token) {
        return response(
            403,
            "text/plain",
            b"Open the complete URL printed by Sessionary".to_vec(),
        );
    }
    let result = if request.method() == &Method::Get && path == "/api/view" {
        manager
            .view()
            .and_then(|v| serde_json::to_value(v).map_err(Into::into))
    } else if request.method() == &Method::Post && path.starts_with("/api/") {
        if header(request, "Origin") != Some(origin)
            || header(request, "Content-Type") != Some("application/json")
        {
            return response(
                403,
                "text/plain",
                b"Same-origin JSON required".to_vec(),
            );
        }
        if request.body_length().is_none_or(|n| n > 64 * 1024) {
            return response(
                413,
                "text/plain",
                b"Body too large or unbounded".to_vec(),
            );
        }
        let mut bytes = Vec::new();
        match request
            .as_reader()
            .take(64 * 1024 + 1)
            .read_to_end(&mut bytes)
        {
            Ok(_) if bytes.len() <= 64 * 1024 => {
                serde_json::from_slice::<Action>(&bytes)
                    .map_err(Error::from)
                    .and_then(|action| dispatch(manager, &path, &action))
            }
            _ => Err(Error::Invalid("could not read bounded request".into())),
        }
    } else {
        return response(404, "text/plain", b"Not found".to_vec());
    };
    match result {
        Ok(value) => {
            response(200, "application/json", value.to_string().into_bytes())
        }
        Err(error) => response(
            409,
            "application/json",
            json!({"error": error.to_string()}).to_string().into_bytes(),
        ),
    }
}

fn dispatch(
    manager: &mut Manager,
    path: &str,
    action: &Action,
) -> Result<Value> {
    match path {
        "/api/conversation" if action.keys.len() == 1 => {
            Ok(serde_json::to_value(
                manager.conversation(&action.keys[0], action.limit)?,
            )?)
        }
        "/api/trash-session"
        | "/api/trash-selected"
        | "/api/trash-missing"
        | "/api/trash-paths"
            if action.confirm
                && (path != "/api/trash-session" || action.keys.len() == 1) =>
        {
            let plan = if path == "/api/trash-missing" {
                manager.preview_missing(&action.keys)?
            } else if path == "/api/trash-paths" {
                manager.preview_paths(&action.keys)?
            } else {
                manager.preview(&action.keys)?
            };
            let results = manager.trash(&plan.id, true)?;
            Ok(json!({"results": results, "view": manager.cached_view()?}))
        }
        "/api/restore" => {
            let results = manager.restore(&action.keys)?;
            Ok(json!({"results": results, "view": manager.cached_view()?}))
        }
        "/api/purge" if action.confirm => {
            let results = manager.purge(&action.keys)?;
            Ok(json!({"results": results, "view": manager.cached_view()?}))
        }
        _ => Err(Error::Invalid("unknown or unconfirmed operation".into())),
    }
}

fn response(
    code: u16,
    mime: &str,
    body: Vec<u8>,
) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut response =
        Response::from_data(body).with_status_code(StatusCode(code));
    for header in response_headers(mime) {
        response.add_header(header);
    }
    response
}

fn response_headers(mime: &str) -> Vec<Header> {
    [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
        (
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ].into_iter().map(|(name, value)| {
        Header::from_bytes(name, value).expect("static valid header")
    }).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::Duration;

    use super::*;

    struct Fixture {
        root: std::path::PathBuf,
        app: App,
    }
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "sessionary-http-{}",
                crate::triage::random_id().unwrap()
            ));
            fs::create_dir_all(root.join("codex/sessions")).unwrap();
            // Exercise strict storage guards with a physical fixture root.
            let root = root.canonicalize().unwrap();
            fs::write(
                root.join("codex/sessions/demo.jsonl"),
                "{\"type\":\"session_meta\",\"payload\":{\"id\":\"demo\"}}\n",
            )
            .unwrap();
            let app = App::bind(
                ScanOptions {
                    codex_home: root.join("codex"),
                    claude_home: root.join("absent"),
                    no_git: true,
                    provider: None,
                },
                &root.join("state"),
                0,
            )
            .unwrap();
            Self { root, app }
        }
        fn request(
            &mut self,
            method: &str,
            path: &str,
            headers: &str,
            body: &str,
        ) -> (u16, String) {
            let address = self.app.server.server_addr().to_ip().unwrap();
            let wire = format!(
                "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            let client = std::thread::spawn(move || {
                let mut stream = TcpStream::connect(address).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                stream.write_all(wire.as_bytes()).unwrap();
                let mut response = String::new();
                stream.read_to_string(&mut response).unwrap();
                response
            });
            let request = self
                .app
                .server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            handle(
                request,
                &mut self.app.manager,
                &self.app.origin,
                &self.app.token,
            )
            .unwrap();
            let wire = client.join().unwrap();
            let status =
                wire.split_whitespace().nth(1).unwrap().parse().unwrap();
            (status, wire)
        }
        fn authenticated(
            &mut self,
            method: &str,
            path: &str,
            body: &Value,
        ) -> (u16, Value) {
            let headers = format!(
                "X-Sessionary-Token: {}\r\nOrigin: {}\r\nContent-Type: application/json\r\n",
                self.app.token, self.app.origin
            );
            let (status, wire) =
                self.request(method, path, &headers, &body.to_string());
            (
                status,
                serde_json::from_str(wire.split_once("\r\n\r\n").unwrap().1)
                    .unwrap(),
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn serves_only_inert_assets_and_guards_all_metadata_routes() {
        let mut f = Fixture::new();
        for (path, content) in [
            ("/", "Sessionary"),
            ("/app.js", "use strict"),
            ("/app.css", "color-scheme"),
            ("/favicon.svg", "<svg"),
        ] {
            let (status, wire) = f.request("GET", path, "", "");
            assert_eq!(status, 200);
            assert!(wire.contains(content));
            assert!(wire.contains("no-store"));
            assert!(wire.contains("frame-ancestors 'none'"));
        }
        assert_eq!(f.request("GET", "/api/view", "", "").0, 403);
        assert_eq!(
            f.request("GET", "/", "Sec-Fetch-Site: cross-site\r\n", "")
                .0,
            403
        );
        let token = f.app.token.clone();
        assert_eq!(
            f.request(
                "GET",
                "/api/view",
                &format!("X-Sessionary-Token: {token}\r\n"),
                ""
            )
            .0,
            200
        );
        assert_eq!(
            f.request(
                "GET",
                "/missing",
                &format!("X-Sessionary-Token: {token}\r\n"),
                ""
            )
            .0,
            404
        );
        assert_eq!(f.request("POST", "/api/mark", &format!("X-Sessionary-Token: {token}\r\nOrigin: https://example.invalid\r\nContent-Type: application/json\r\n"), "{}").0, 403);
        let headers = format!(
            "X-Sessionary-Token: {token}\r\nOrigin: {}\r\nContent-Type: application/json\r\n",
            f.app.origin
        );
        assert_eq!(f.request("POST", "/api/mark", &headers, "not-json").0, 409);
        assert_eq!(
            f.request("POST", "/api/mark", &headers, &"x".repeat(65_537))
                .0,
            413
        );
    }

    #[test]
    fn conversation_preview_is_authenticated_scoped_and_not_in_inventory() {
        let mut f = Fixture::new();
        let (_, inventory) = f.authenticated("GET", "/api/view", &json!({}));
        assert!(!inventory.to_string().contains("PRIVATE_PREVIEW_TEXT"));
        let file = f.root.join("codex/sessions/demo.jsonl");
        let mut body = fs::read_to_string(&file).unwrap();
        for index in 0..10 {
            body.push_str(&json!({"type":"response_item", "payload":{"type":"message", "role":"user", "content":format!("Older {index}")}}).to_string());
            body.push('\n');
        }
        for (role, text) in
            [("user", "Earlier"), ("assistant", "PRIVATE_PREVIEW_TEXT")]
        {
            body.push_str(&json!({"type":"response_item", "payload":{"type":"message", "role":role, "content":[{"type":"text", "text":text}]}}).to_string());
            body.push('\n');
        }
        fs::write(&file, body).unwrap();
        let action = json!({"keys":["codex:demo"], "limit":1});
        assert_eq!(
            f.request("POST", "/api/conversation", "", &action.to_string())
                .0,
            403
        );
        let (status, preview) =
            f.authenticated("POST", "/api/conversation", &action);
        assert_eq!(status, 200);
        assert_eq!(preview["messages"].as_array().unwrap().len(), 1);
        assert_eq!(preview["messages"][0]["role"], "assistant");
        assert_eq!(preview["messages"][0]["text"], "PRIVATE_PREVIEW_TEXT");
        let (_, defaults) = f.authenticated(
            "POST",
            "/api/conversation",
            &json!({"keys":["codex:demo"]}),
        );
        assert_eq!(defaults["messages"].as_array().unwrap().len(), 10);
        assert_eq!(defaults["messages"][0]["text"], "Older 2");
        for action in [
            json!({"keys":["codex:demo"], "limit":0}),
            json!({"keys":["codex:demo"], "limit":101}),
            json!({"keys":["../../demo"]}),
            json!({"keys":[]}),
        ] {
            assert_eq!(
                f.authenticated("POST", "/api/conversation", &action).0,
                409
            );
        }
        let cache =
            fs::read_to_string(f.root.join("state/inventory.json")).unwrap();
        assert!(!cache.contains("PRIVATE_PREVIEW_TEXT"));
    }

    #[test]
    fn scan_stream_is_authenticated_and_contains_live_counters_then_a_view() {
        let mut f = Fixture::new();
        assert_eq!(f.request("GET", "/api/scan", "", "").0, 403);
        assert_eq!(f.request("GET", "/api/load", "", "").0, 403);
        let headers = format!("X-Sessionary-Token: {}\r\n", f.app.token);
        let (status, wire) = f.request("GET", "/api/load", &headers, "");
        assert_eq!(status, 200);
        assert!(wire.contains("application/x-ndjson"));
        assert!(wire.contains("no-store"));
        let events = stream_events(&wire);
        assert_eq!(events[0]["progress"]["sessions_detected"], 0);
        assert!(
            events
                .iter()
                .any(|e| e["progress"]["sessions_detected"] == 1)
        );
        assert_eq!(
            events.last().unwrap()["view"]["sessions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(!events.iter().any(|e| e.get("error").is_some()));
        let (_, wire) = f.request("GET", "/api/load", &headers, "");
        let events = stream_events(&wire);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["view"]["cached"], true);
        // A state error is sent as a terminal event, never a partial success.
        let entry = f.root.join("codex/.sessionary-trash").join("a".repeat(48));
        fs::create_dir(entry.clone()).unwrap();
        fs::write(entry.join("manifest.json"), "broken manifest").unwrap();
        let (_, wire) = f.request("GET", "/api/scan", &headers, "");
        assert!(stream_events(&wire).last().unwrap().get("error").is_some());
    }

    fn stream_events(wire: &str) -> Vec<Value> {
        let mut remaining = wire.split_once("\r\n\r\n").unwrap().1;
        let mut body = String::new();
        loop {
            let (length, rest) = remaining.split_once("\r\n").unwrap();
            let length = usize::from_str_radix(length, 16).unwrap();
            if length == 0 {
                break;
            }
            body.push_str(&rest[..length]);
            remaining = &rest[length + 2..];
        }
        body.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn path_row_removal_accepts_existing_paths_and_rechecks_missing_ones() {
        let mut f = Fixture::new();
        let missing = f.root.join("missing-project");
        let present = f.root.join("present-project");
        fs::create_dir(&present).unwrap();
        for (id, cwd) in [("demo", &missing), ("other", &present)] {
            fs::write(
                f.root.join(format!("codex/sessions/{id}.jsonl")),
                json!({"type":"session_meta", "payload":{"id":id, "cwd":cwd}})
                    .to_string(),
            )
            .unwrap();
        }
        f.authenticated("GET", "/api/view", &json!({}));
        let action =
            json!({"keys":["codex:demo", "codex:other"], "confirm":true});
        assert_eq!(
            f.authenticated(
                "POST",
                "/api/trash-paths",
                &json!({"keys":["codex:demo"]})
            )
            .0,
            409
        );
        fs::create_dir(&missing).unwrap();
        assert_eq!(f.authenticated("POST", "/api/trash-paths", &action).0, 409);
        assert!(f.root.join("codex/sessions/demo.jsonl").exists());
        assert!(f.root.join("codex/sessions/other.jsonl").exists());
        fs::remove_dir(&missing).unwrap();
        let (status, result) =
            f.authenticated("POST", "/api/trash-paths", &action);
        assert_eq!(status, 200);
        assert_eq!(result["view"]["sessions"].as_array().unwrap().len(), 0);
        assert_eq!(result["view"]["trash"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn missing_path_removal_rechecks_directories_and_protects_other_sessions() {
        let mut f = Fixture::new();
        let missing = f.root.join("missing-project");
        let present = f.root.join("present-project");
        fs::create_dir(&present).unwrap();
        for (id, cwd) in [("demo", &missing), ("other", &present)] {
            fs::write(
                f.root.join(format!("codex/sessions/{id}.jsonl")),
                json!({"type":"session_meta", "payload":{"id":id, "cwd":cwd}})
                    .to_string(),
            )
            .unwrap();
        }
        f.authenticated("GET", "/api/view", &json!({}));
        let selected = json!({"keys":["codex:demo"], "confirm":true});
        for action in [
            json!({"keys":["codex:demo"]}),
            json!({"keys":["codex:other"], "confirm":true}),
            json!({"keys":["codex:demo", "codex:other"], "confirm":true}),
        ] {
            assert_eq!(
                f.authenticated("POST", "/api/trash-missing", &action).0,
                409
            );
        }
        fs::create_dir(&missing).unwrap();
        assert_eq!(
            f.authenticated("POST", "/api/trash-missing", &selected).0,
            409
        );
        assert!(f.root.join("codex/sessions/demo.jsonl").exists());
        fs::remove_dir(&missing).unwrap();
        let (status, result) =
            f.authenticated("POST", "/api/trash-missing", &selected);
        assert_eq!(status, 200);
        assert!(result["results"][0]["error"].is_null());
        assert_eq!(result["view"]["sessions"].as_array().unwrap().len(), 1);
        assert_eq!(result["view"]["trash"].as_array().unwrap().len(), 1);
        assert!(f.root.join("codex/sessions/other.jsonl").exists());
    }

    #[test]
    fn bulk_path_removal_requires_confirmation_and_valid_keys() {
        let mut f = Fixture::new();
        fs::write(
            f.root.join("codex/sessions/other.jsonl"),
            r#"{"type":"session_meta","payload":{"id":"other"}}"#,
        )
        .unwrap();
        f.authenticated("GET", "/api/view", &json!({}));
        let keys = json!(["codex:demo", "codex:other"]);
        for action in [
            json!({"keys":keys}),
            json!({"keys":[], "confirm":true}),
            json!({"keys":["codex:demo", "missing"], "confirm":true}),
            json!({"keys":["codex:demo", "codex:demo"], "confirm":true}),
        ] {
            assert_eq!(
                f.authenticated("POST", "/api/trash-selected", &action).0,
                409
            );
        }
        assert!(f.root.join("codex/sessions/demo.jsonl").exists());
        let (status, result) = f.authenticated(
            "POST",
            "/api/trash-selected",
            &json!({"keys":keys, "confirm":true}),
        );
        assert_eq!(status, 200);
        assert_eq!(result["view"]["sessions"].as_array().unwrap().len(), 0);
        assert_eq!(result["view"]["trash"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn page_routes_load_directly_and_immediate_trash_requires_explicit_single_selection()
     {
        let mut f = Fixture::new();
        for path in [
            "/",
            "/paths",
            "/paths?path=work%2Fexample&sort=size",
            "/session?session=codex%3Ademo",
            "/sessions?q=example",
            "/trash?session=example",
        ] {
            assert_eq!(f.request("GET", path, "", "").0, 200);
        }
        f.authenticated("GET", "/api/view", &json!({}));
        for action in [
            json!({"keys":["codex:demo"]}),
            json!({"keys":[],"confirm":true}),
            json!({"keys":["codex:demo", "codex:other"],"confirm":true}),
        ] {
            assert_eq!(
                f.authenticated("POST", "/api/trash-session", &action).0,
                409
            );
        }
        let (status, result) = f.authenticated(
            "POST",
            "/api/trash-session",
            &json!({"keys":["codex:demo"],"confirm":true}),
        );
        assert_eq!(status, 200);
        assert!(result["results"][0]["error"].is_null());
        assert_eq!(result["view"]["sessions"].as_array().unwrap().len(), 0);
        assert!(!f.root.join("codex/sessions/demo.jsonl").exists());
    }

    #[test]
    fn authenticated_workflow_is_direct_trash_with_explicit_purge() {
        let mut f = Fixture::new();
        f.authenticated("GET", "/api/view", &json!({}));
        for retired in ["/api/mark", "/api/preview", "/api/trash"] {
            assert_eq!(
                f.authenticated(
                    "POST",
                    retired,
                    &json!({"keys":["codex:demo"],"confirm":true})
                )
                .0,
                409
            );
        }
        let (_, moved) = f.authenticated(
            "POST",
            "/api/trash-session",
            &json!({"keys":["codex:demo"],"confirm":true}),
        );
        let id = moved["view"]["trash"][0]["id"].as_str().unwrap();
        let (status, restored) =
            f.authenticated("POST", "/api/restore", &json!({"keys":[id]}));
        assert_eq!(status, 200);
        assert_eq!(restored["view"]["sessions"].as_array().unwrap().len(), 1);
        let (_, moved) = f.authenticated(
            "POST",
            "/api/trash-session",
            &json!({"keys":["codex:demo"],"confirm":true}),
        );
        let id = moved["view"]["trash"][0]["id"].as_str().unwrap();
        assert_eq!(
            f.authenticated("POST", "/api/purge", &json!({"keys":[id]}))
                .0,
            409
        );
        let (status, purged) = f.authenticated(
            "POST",
            "/api/purge",
            &json!({"keys":[id],"confirm":true}),
        );
        assert_eq!(status, 200);
        assert_eq!(purged["view"]["trash"].as_array().unwrap().len(), 0);
        assert_eq!(f.authenticated("POST", "/api/unknown", &json!({})).0, 409);
        assert_eq!(
            f.authenticated(
                "POST",
                "/api/trash-session",
                &json!({"keys":["codex:demo"],"extra":true})
            )
            .0,
            409
        );
    }
}
