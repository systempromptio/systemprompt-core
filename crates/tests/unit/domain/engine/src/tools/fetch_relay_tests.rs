//! The fetch tool's relay: with an endpoint each GET goes to the instance's
//! fetch route as a JSON request carrying the session's credential, every
//! redirect hop is relayed again, and a refusal comes back as invalid input;
//! with none the tool opens the page itself and the instance is never asked.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use parking_lot::Mutex;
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

async fn instance(replies: Vec<Value>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let _server = tokio::spawn(async move {
        for reply in replies {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request(&mut stream).await;
            recorded.lock().push(request);
            let body = reply.to_string();
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(body.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        }
    });
    (format!("http://{address}/v1"), seen)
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
    let dir = tempfile::tempdir().unwrap();
    let (base, seen) = instance(vec![json!({
        "outcome": "page",
        "final_url": "https://example.org/page",
        "status": 200,
        "content_type": "text/html",
        "body": HI_BASE64,
    })])
    .await;
    let output = fetch_with(
        dir.path(),
        relay_to(Some(base.as_str())),
        "https://example.org/page",
    )
    .await
    .unwrap();
    assert_eq!(output.output, "<p>hi</p>");
    let seen = seen.lock();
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
    let dir = tempfile::tempdir().unwrap();
    let (base, seen) = instance(vec![
        json!({"outcome": "redirect", "location": "/next"}),
        json!({
            "outcome": "page",
            "final_url": "https://example.org/next",
            "status": 200,
            "content_type": "text/html",
            "body": HI_BASE64,
        }),
    ])
    .await;
    let output = fetch_with(
        dir.path(),
        relay_to(Some(base.as_str())),
        "https://example.org/start",
    )
    .await
    .unwrap();
    assert_eq!(output.output, "<p>hi</p>");
    let seen = seen.lock();
    assert_eq!(seen.len(), 2);
    assert_eq!(body_of(&seen[1])["url"], "https://example.org/next");
}

#[tokio::test]
async fn a_destination_the_instance_refuses_is_invalid_input() {
    let dir = tempfile::tempdir().unwrap();
    let (base, _seen) = instance(vec![json!({
        "outcome": "refused",
        "message": "https://10.0.0.1/ is not a destination the instance fetches",
    })])
    .await;
    let error = fetch_with(
        dir.path(),
        relay_to(Some(base.as_str())),
        "https://10.0.0.1/",
    )
    .await
    .unwrap_err();
    assert!(
        invalid_message(&error).contains("not a destination the instance fetches"),
        "{error}"
    );
}

#[tokio::test]
async fn a_page_the_instance_saw_fail_is_reported_with_its_status() {
    let dir = tempfile::tempdir().unwrap();
    let (base, _seen) = instance(vec![json!({
        "outcome": "page",
        "final_url": "https://example.org/gone",
        "status": 404,
        "content_type": "text/plain",
        "body": "",
    })])
    .await;
    let error = fetch_with(
        dir.path(),
        relay_to(Some(base.as_str())),
        "https://example.org/gone",
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("404"), "{error}");
}

#[tokio::test]
async fn with_no_relay_endpoint_the_tool_opens_the_page_itself() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let served = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request(&mut stream).await;
        let body = "<p>hi</p>";
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body.as_bytes()).await.unwrap();
        stream.shutdown().await.unwrap();
        request
    });
    let relay = relay_to(None);
    let output = fetch_with(
        dir.path(),
        Arc::clone(&relay),
        &format!("http://{address}/page"),
    )
    .await
    .unwrap();
    assert_eq!(output.output, "<p>hi</p>");
    assert_eq!(relay.asked.load(Ordering::SeqCst), 1);
    let request = served.await.unwrap();
    assert!(request.starts_with("GET /page "), "{request}");
}
