//! The fetch tool's relay: with an endpoint each GET goes to the instance's
//! fetch route as a JSON request carrying the session's credential, every
//! redirect hop is relayed again, and a refusal comes back as invalid input;
//! with none the tool opens the page itself and the instance is never asked.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_engine::run::Endpoint;
use systemprompt_engine::tools::{
    FetchConfig, FetchRelay, FetchTool, OutputLimits, Tool, ToolError, ToolOutput,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::tools::support::{invalid_message, recorded};

const HI_BASE64: &str = "PHA+aGk8L3A+";

struct FakeRelay {
    endpoint: Option<Endpoint>,
    asked: AtomicUsize,
}

#[async_trait]
impl FetchRelay for FakeRelay {
    async fn endpoint(&self) -> Result<Option<Endpoint>, ToolError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Ok(self.endpoint.clone())
    }
}

fn relay_to(base: Option<&str>) -> Arc<FakeRelay> {
    let endpoint = base.map(|base| {
        let mut endpoint = Endpoint::new(url::Url::parse(base).unwrap());
        endpoint
            .headers
            .push(("authorization".to_owned(), "Bearer role-token".to_owned()));
        endpoint
    });
    Arc::new(FakeRelay {
        endpoint,
        asked: AtomicUsize::new(0),
    })
}

async fn read_request(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let read = stream.read(&mut buffer).await.unwrap();
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
        let text = String::from_utf8_lossy(&request).to_string();
        let Some(end) = text.find("\r\n\r\n") else {
            continue;
        };
        let length = text[..end]
            .lines()
            .find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .map(|value| value.trim().parse::<usize>().unwrap())
            })
            .unwrap_or(0);
        if request.len() >= end + 4 + length {
            break;
        }
    }
    String::from_utf8_lossy(&request).to_string()
}

async fn bound() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    (listener, format!("http://{address}"))
}

async fn serve(listener: TcpListener, replies: Vec<(&str, String)>) -> Vec<String> {
    let mut seen = Vec::new();
    for (content_type, body) in replies {
        let (mut stream, _) = listener.accept().await.unwrap();
        seen.push(read_request(&mut stream).await);
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
    }
    seen
}

fn json_replies(replies: Vec<Value>) -> Vec<(&'static str, String)> {
    replies
        .into_iter()
        .map(|reply| ("application/json", reply.to_string()))
        .collect()
}

async fn relayed(replies: Vec<Value>, url: &str) -> (Result<ToolOutput, ToolError>, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let (listener, origin) = bound().await;
    let base = format!("{origin}/v1");
    tokio::join!(
        fetch_with(dir.path(), relay_to(Some(base.as_str())), url),
        serve(listener, json_replies(replies)),
    )
}

fn body_of(request: &str) -> Value {
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

async fn fetch_with(
    root: &Path,
    relay: Arc<FakeRelay>,
    url: &str,
) -> Result<ToolOutput, ToolError> {
    let (ctx, _) = recorded(root);
    let tool = FetchTool::new(
        FetchConfig::new(format!("harness/{}", systemprompt_engine::VERSION)),
        OutputLimits::default(),
    )
    .with_relay(relay);
    tool.run(json!({"url": url, "format": "html"}), &ctx).await
}

#[tokio::test]
async fn a_relayed_fetch_posts_the_url_to_the_instance_fetch_route() {
    let (output, seen) = relayed(
        vec![json!({
            "outcome": "page",
            "final_url": "https://example.org/page",
            "status": 200,
            "content_type": "text/html",
            "body": HI_BASE64,
        })],
        "https://example.org/page",
    )
    .await;
    assert_eq!(output.unwrap().output, "<p>hi</p>");
    assert_eq!(seen.len(), 1);
    assert!(seen[0].starts_with("POST /v1/fetch "), "{}", seen[0]);
    assert!(
        seen[0]
            .to_ascii_lowercase()
            .contains("authorization: bearer role-token"),
        "{}",
        seen[0]
    );
    let body = body_of(&seen[0]);
    assert_eq!(body["url"], "https://example.org/page");
    assert_eq!(body["timeout_secs"], 30);
    assert!(body["accept"].as_str().unwrap().starts_with("text/html"));
}

#[tokio::test]
async fn every_redirect_hop_is_relayed_as_a_new_fetch() {
    let (output, seen) = relayed(
        vec![
            json!({"outcome": "redirect", "location": "/next"}),
            json!({
                "outcome": "page",
                "final_url": "https://example.org/next",
                "status": 200,
                "content_type": "text/html",
                "body": HI_BASE64,
            }),
        ],
        "https://example.org/start",
    )
    .await;
    assert_eq!(output.unwrap().output, "<p>hi</p>");
    assert_eq!(seen.len(), 2);
    assert_eq!(body_of(&seen[1])["url"], "https://example.org/next");
}

#[tokio::test]
async fn a_destination_the_instance_refuses_is_invalid_input() {
    let (output, _seen) = relayed(
        vec![json!({
            "outcome": "refused",
            "message": "https://10.0.0.1/ is not a destination the instance fetches",
        })],
        "https://10.0.0.1/",
    )
    .await;
    let error = output.unwrap_err();
    assert!(
        invalid_message(&error).contains("not a destination the instance fetches"),
        "{error}"
    );
}

#[tokio::test]
async fn a_page_the_instance_saw_fail_is_reported_with_its_status() {
    let (output, _seen) = relayed(
        vec![json!({
            "outcome": "page",
            "final_url": "https://example.org/gone",
            "status": 404,
            "content_type": "text/plain",
            "body": "",
        })],
        "https://example.org/gone",
    )
    .await;
    let error = output.unwrap_err();
    assert!(error.to_string().contains("404"), "{error}");
}

#[tokio::test]
async fn with_no_relay_endpoint_the_tool_opens_the_page_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (listener, origin) = bound().await;
    let relay = relay_to(None);
    let url = format!("{origin}/page");
    let (output, seen) = tokio::join!(
        fetch_with(dir.path(), Arc::clone(&relay), &url),
        serve(listener, vec![("text/html", "<p>hi</p>".to_owned())]),
    );
    assert_eq!(output.unwrap().output, "<p>hi</p>");
    assert_eq!(relay.asked.load(Ordering::SeqCst), 1);
    assert!(seen[0].starts_with("GET /page "), "{}", seen[0]);
}
