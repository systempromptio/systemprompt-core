use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use systemprompt_device::accounts::{
    Accounts, AccountsConfig, Browser, BrowserError, FileAccountStore,
};
use systemprompt_device::client::HttpClient;
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_device::secure::{MemorySealer, Sealer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

pub(crate) const TOKEN: &str = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1MSIsImV4cCI6MTg5MzQ1NjAwMCwic2Vzc2lvbl9pZCI6InNlc3MtMSJ9.c2ln";
pub(crate) const PAT: &str = "sp-live-test-token";
pub(crate) const CODE: &str = "abc123def456";
pub(crate) const PLAIN_CODE: &str = "plain987zyx654";
pub(crate) const UI_CODE: &str = "ui-code-1";
pub(crate) const UI_TOKEN: &str = "ui-token-1";
pub(crate) const UI_TOKEN_RENEWED: &str = "ui-token-2";
pub(crate) const REFRESH: &str = "refresh-token-1";
pub(crate) const REFRESH_ROTATED: &str = "refresh-token-2";
pub(crate) const UI_CLIENT: &str = "desktop-ui";
const PUBKEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

struct Request {
    method: String,
    path: String,
    authorization: Option<String>,
    body: String,
    if_match: Option<String>,
}

pub(crate) struct FakeInstance {
    pub(crate) url: String,
    pub(crate) refuse_pat: Arc<AtomicBool>,
    pub(crate) manifest_refusal: Arc<Mutex<Option<&'static str>>>,
    task: JoinHandle<()>,
}

impl Drop for FakeInstance {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeInstance {
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let refuse_pat = Arc::new(AtomicBool::new(false));
        let manifest_refusal = Arc::new(Mutex::new(None));
        let refusing = Arc::clone(&refuse_pat);
        let withholding = Arc::clone(&manifest_refusal);
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let refusing = Arc::clone(&refusing);
                let withholding = Arc::clone(&withholding);
                tokio::spawn(async move { serve(stream, &refusing, &withholding).await });
            }
        });
        Self {
            url,
            refuse_pat,
            manifest_refusal,
            task,
        }
    }
}

async fn serve(
    mut stream: TcpStream,
    refuse_pat: &AtomicBool,
    manifest_refusal: &Mutex<Option<&'static str>>,
) {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        let read = stream.read(&mut chunk).await.unwrap();
        if read == 0 {
            return;
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8(buffer[..head_end].to_vec()).unwrap();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap().split(' ');
    let method = first.next().unwrap().to_owned();
    let target = first.next().unwrap().to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .map_or(0, |(_, value)| value.parse().unwrap());
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk).await.unwrap();
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let request = Request {
        method,
        path: target.split('?').next().unwrap().to_owned(),
        authorization: headers
            .iter()
            .find(|(name, _)| name == "authorization")
            .map(|(_, value)| value.clone()),
        if_match: headers
            .iter()
            .find(|(name, _)| name == "if-match")
            .map(|(_, value)| value.clone()),
        body: String::from_utf8(body).unwrap(),
    };
    let refusal = *manifest_refusal.lock().unwrap();
    let (status, json) = answer(&request, refuse_pat.load(Ordering::SeqCst), refusal);
    let text = json.to_string();
    let challenge: String = challenge(&request)
        .iter()
        .map(|value| format!("WWW-Authenticate: {value}\r\n"))
        .collect();
    let response = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{challenge}Content-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    stream.write_all(response.as_bytes()).await.unwrap();
    stream.shutdown().await.ok();
}

const STEP_UP_CHALLENGE: &str = "Bearer error=\"insufficient_user_authentication\", error_description=\"A more recent authentication is required\", max_age=300";
const STEP_UP_AMONG_OTHERS: &str = "DPoP algs=\"ES256 PS256\", Bearer realm=\"sp\", error = \"insufficient_user_authentication\", max_age=\"600\"";
const INVALID_TOKEN: &str =
    "Bearer error=\"invalid_token\", error_description=\"The access token expired\"";

fn challenge(request: &Request) -> Vec<String> {
    let renewed = request.authorization.as_deref() == Some(&*format!("Bearer {UI_TOKEN_RENEWED}"));
    let Some(document) = request.path.strip_prefix("/api/v1/documents/") else {
        return Vec::new();
    };
    let lines: &[&str] = match document {
        "doc-recent" | "doc-step-403" => &[STEP_UP_CHALLENGE],
        "doc-recent-among" => &[STEP_UP_AMONG_OTHERS],
        "doc-expired" if !renewed => &[INVALID_TOKEN],
        "doc-revoked" => &[INVALID_TOKEN],
        "doc-renew-then-recent" if renewed => &[STEP_UP_CHALLENGE],
        "doc-renew-then-recent" => &[INVALID_TOKEN],
        "doc-two-codes" => &[
            "Bearer error=\"insufficient_user_authentication\", max_age=60, Bearer error=\"invalid_token\"",
        ],
        "doc-dpop-only" => &["DPoP error=\"insufficient_user_authentication\", max_age=60"],
        "doc-basic-only" => &["Basic realm=\"sp\", error=\"insufficient_user_authentication\""],
        "doc-unterminated" => &["Bearer error=\"insufficient_user_authentication, max_age=60"],
        "doc-non-ascii" => &[
            "Bearer error=\"insufficient_user_authentication\", error_description=\"zu alt \u{e4}\"",
        ],
        "doc-split-lines" => &[
            "DPoP algs=\"ES256\"",
            "Bearer error=\"insufficient_user_authentication\"",
            "max_age=120",
        ],
        "doc-step-no-age" => &["Bearer error=\"insufficient_user_authentication\""],
        "doc-step-bad-age" => &["Bearer error=\"insufficient_user_authentication\", max_age=soon"],
        "doc-step-age-elsewhere" => &[
            "DPoP max_age=999, Bearer realm=\"a\", max_age=998, Bearer error=\"insufficient_user_authentication\"",
        ],
        "doc-huge" => {
            return vec![format!(
                "Bearer error=\"insufficient_user_authentication\", error_description=\"{}\", max_age=30",
                "x".repeat(40 * 1024)
            )];
        },
        _ => &[],
    };
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn answer(
    request: &Request,
    refuse_pat: bool,
    manifest_refusal: Option<&'static str>,
) -> (u16, serde_json::Value) {
    let bearer =
        |value: &str| request.authorization.as_deref() == Some(&*format!("Bearer {value}"));
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/v1/auth/bridge/capabilities") => {
            (200, serde_json::json!({ "modes": ["pat", "session"] }))
        },
        ("GET", "/api/v1/health") => (
            200,
            serde_json::json!({ "status": "ok", "version": "0.90.0" }),
        ),
        ("POST", "/v1/auth/bridge/session-pat") if request.body.contains(CODE) => {
            (200, serde_json::json!({ "pat": PAT, "ui_code": UI_CODE }))
        },
        ("POST", "/v1/auth/bridge/session-pat") if request.body.contains(PLAIN_CODE) => {
            (200, serde_json::json!({ "pat": PAT }))
        },
        ("POST", "/api/v1/core/oauth/token") => ui_token(&request.body),
        ("POST", "/api/v1/core/oauth/revoke") if bearer(UI_TOKEN) || bearer(UI_TOKEN_RENEWED) => {
            (200, serde_json::json!({}))
        },
        ("GET", "/api/v1/documents") if bearer(UI_TOKEN) || bearer(UI_TOKEN_RENEWED) => {
            (200, serde_json::json!({ "documents": [] }))
        },
        ("PUT", "/api/v1/documents/doc-1/content")
            if bearer(UI_TOKEN) || bearer(UI_TOKEN_RENEWED) =>
        {
            if request.if_match.as_deref() == Some("\"00000000-0000-4000-8000-000000000001\"") {
                (200, serde_json::json!({ "revision": { "id": "rev-2" } }))
            } else {
                (409, serde_json::json!({ "code": "stale_base" }))
            }
        },
        ("GET", "/api/v1/documents/doc-expired") if bearer(UI_TOKEN_RENEWED) => {
            (200, serde_json::json!({ "id": "doc-expired" }))
        },
        (_, "/api/v1/documents/doc-step-403") => (403, serde_json::json!({ "error": "forbidden" })),
        (_, "/api/v1/documents/doc-no-challenge") => {
            (401, serde_json::json!({ "error": "unauthorized" }))
        },
        (_, path) if !challenge(request).is_empty() && path.starts_with("/api/v1/documents/") => {
            (401, serde_json::json!({ "error": "unauthorized" }))
        },
        ("POST", "/v1/auth/bridge/pat") if bearer(PAT) && !refuse_pat => (
            200,
            serde_json::json!({ "token": TOKEN, "ttl": 3600, "headers": { "x-session-id": "sess-1" } }),
        ),
        ("GET", "/v1/bridge/whoami") if bearer(TOKEN) => (
            200,
            serde_json::json!({ "user_id": "user-1", "email": "dev@example.test", "roles": ["user"] }),
        ),
        ("GET", "/v1/bridge/pubkey") => (200, serde_json::json!({ "pubkey": PUBKEY })),
        ("GET", "/v1/bridge/manifest") if manifest_refusal.is_some() => (
            403,
            serde_json::json!({ "code": "403", "message": "refused", "error_key": manifest_refusal }),
        ),
        ("GET", "/v1/bridge/manifest") => (503, serde_json::json!({ "message": "down" })),
        ("POST", _) => (
            401,
            serde_json::json!({ "error_key": "invalid_credential" }),
        ),
        _ => (404, serde_json::json!({})),
    }
}

fn ui_token(form: &str) -> (u16, serde_json::Value) {
    let has = |pair: &str| form.split('&').any(|field| field == pair);
    let verified = form.split('&').any(|field| {
        field
            .strip_prefix("code_verifier=")
            .is_some_and(|v| v.len() >= 43)
    });
    let public_client = has(&format!("client_id={UI_CLIENT}"));
    if public_client
        && has("grant_type=authorization_code")
        && has(&format!("code={UI_CODE}"))
        && verified
    {
        return (
            200,
            serde_json::json!({ "access_token": UI_TOKEN, "token_type": "Bearer", "expires_in": 900, "refresh_token": REFRESH }),
        );
    }
    if public_client
        && has("grant_type=refresh_token")
        && has(&format!("refresh_token={REFRESH}"))
        && has(&format!("device_pat={PAT}"))
    {
        return (
            200,
            serde_json::json!({ "access_token": UI_TOKEN_RENEWED, "token_type": "Bearer", "expires_in": 900, "refresh_token": REFRESH_ROTATED }),
        );
    }
    (400, serde_json::json!({ "error": "invalid_grant" }))
}

#[derive(Debug, Default)]
pub(crate) struct FakeBrowser {
    pub(crate) opened: Mutex<Vec<Url>>,
    pub(crate) answer_with: Option<&'static str>,
}

impl Browser for FakeBrowser {
    fn open(&self, url: &Url) -> Result<(), BrowserError> {
        self.opened.lock().unwrap().push(url.clone());
        let Some(code) = self.answer_with else {
            return Ok(());
        };
        let redirect = url
            .query_pairs()
            .find(|(key, _)| key == "redirect")
            .map(|(_, value)| value.into_owned());
        let Some(redirect) = redirect else {
            return Ok(());
        };
        let redirect = Url::parse(&redirect).unwrap();
        let port = redirect.port().unwrap();
        let target = format!(
            "{}?{}&code={code}",
            redirect.path(),
            redirect.query().unwrap_or("")
        );
        tokio::spawn(async move {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
            stream.write_all(request.as_bytes()).await.unwrap();
            let mut answer = Vec::new();
            stream.read_to_end(&mut answer).await.ok();
        });
        Ok(())
    }
}

pub(crate) fn config(
    path: &Path,
    sealer: Arc<dyn Sealer>,
    browser: Arc<FakeBrowser>,
) -> AccountsConfig {
    AccountsConfig {
        http: HttpClient::new(
            "harness-tests/0",
            systemprompt_identifiers::HostId::new("harness"),
        )
        .unwrap(),
        sealer,
        store: Arc::new(FileAccountStore::new(path)),
        product: "Harness Tests".to_owned(),
        install_id: InstallId::new("install-1"),
        browser,
        device_name: "Harness Tests on WS-1".to_owned(),
    }
}

pub(crate) fn open(path: &Path, sealer: Arc<dyn Sealer>, browser: Arc<FakeBrowser>) -> Accounts {
    Accounts::open(config(path, sealer, browser)).unwrap()
}

pub(crate) fn open_plain(path: &Path) -> Accounts {
    open(path, Arc::new(MemorySealer::for_tests()), Arc::default())
}

pub(crate) fn store_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("state").join("accounts.json")
}

pub(crate) fn write_store(path: &Path, store: &serde_json::Value) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, serde_json::to_vec_pretty(store).unwrap()).unwrap();
}

pub(crate) fn account(id: &str, label: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "label": label,
        "url": format!("https://{id}.example.com"),
        "added_at": "2030-03-17T17:46:40Z",
    })
}
