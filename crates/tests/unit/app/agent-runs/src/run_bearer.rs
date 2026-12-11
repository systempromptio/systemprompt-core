use std::collections::BTreeMap;

use systemprompt_agent_runs::{AgentRunsError, McpServerSpec, RunRequest};

const TOKEN: &str = "run-mcp-token-xyz";

fn request_with(spec: McpServerSpec) -> RunRequest {
    let mut req = crate::codex_cli::request();
    req.mcp_servers = BTreeMap::from([
        ("issues".to_owned(), spec),
        (
            "plain".to_owned(),
            McpServerSpec::Http {
                url: "https://other.test/mcp".to_owned(),
                headers: BTreeMap::new(),
                run_bearer: false,
            },
        ),
    ]);
    req
}

fn asking(headers: BTreeMap<String, String>) -> McpServerSpec {
    McpServerSpec::Http {
        url: "https://gw.test/api/v1/mcp/issues/mcp".to_owned(),
        headers,
        run_bearer: true,
    }
}

fn headers_of<'a>(req: &'a RunRequest, name: &str) -> &'a BTreeMap<String, String> {
    match req.mcp_servers.get(name) {
        Some(McpServerSpec::Http { headers, .. }) => headers,
        other => panic!("expected an http server, got {other:?}"),
    }
}

#[test]
fn a_server_asking_for_the_run_bearer_gets_the_runs_mcp_token() {
    let req = request_with(asking(BTreeMap::from([(
        "X-Trace".to_owned(),
        "1".to_owned(),
    )])));
    let bound = req.bind_run_bearer(Some(TOKEN)).expect("bound");
    let headers = headers_of(&bound, "issues");
    assert_eq!(
        headers.get("Authorization").map(String::as_str),
        Some("Bearer run-mcp-token-xyz")
    );
    assert_eq!(headers.get("X-Trace").map(String::as_str), Some("1"));
    assert!(headers_of(&bound, "plain").is_empty());
}

#[test]
fn a_run_with_no_mcp_token_refuses_a_server_asking_for_the_run_bearer() {
    let req = request_with(asking(BTreeMap::new()));
    let err = req.bind_run_bearer(None).expect_err("no token");
    assert!(
        matches!(&err, AgentRunsError::RunBearerUnavailable { server } if server == "issues"),
        "got {err:?}"
    );
}

#[test]
fn a_caller_authorization_header_beside_the_run_bearer_is_refused() {
    let req = request_with(asking(BTreeMap::from([(
        "authorization".to_owned(),
        "Bearer caller".to_owned(),
    )])));
    let err = req.bind_run_bearer(Some(TOKEN)).expect_err("ambiguous");
    assert!(
        matches!(&err, AgentRunsError::RunBearerConflict { server } if server == "issues"),
        "got {err:?}"
    );
}

#[test]
fn the_stored_request_keeps_the_flag_and_never_the_token() {
    let req = request_with(asking(BTreeMap::new()));
    let _bound = req.bind_run_bearer(Some(TOKEN)).expect("bound");
    let stored = serde_json::to_string(&req).expect("serialise");
    assert!(!stored.contains(TOKEN));
    assert!(headers_of(&req, "issues").is_empty());
    let back: RunRequest = serde_json::from_str(&stored).expect("parse");
    assert!(matches!(
        back.mcp_servers.get("issues"),
        Some(McpServerSpec::Http {
            run_bearer: true,
            ..
        })
    ));
}

#[test]
fn a_stored_http_spec_without_the_flag_still_parses() {
    let spec: McpServerSpec =
        serde_json::from_str(r#"{"type":"http","url":"https://m.test/mcp"}"#).expect("parse");
    assert!(matches!(
        spec,
        McpServerSpec::Http {
            run_bearer: false,
            ..
        }
    ));
}

#[test]
fn a_server_named_by_path_is_mounted_at_the_executors_instance_address() {
    let req = request_with(McpServerSpec::Http {
        url: "/api/v1/mcp/issues/mcp".to_owned(),
        headers: BTreeMap::new(),
        run_bearer: false,
    });
    let placed = req.at_instance("http://gateway.runner:8080/");
    let url_of = |name: &str| match placed.mcp_servers.get(name) {
        Some(McpServerSpec::Http { url, .. }) => url.clone(),
        other => panic!("expected an http server, got {other:?}"),
    };
    assert_eq!(
        url_of("issues"),
        "http://gateway.runner:8080/api/v1/mcp/issues/mcp"
    );
    assert_eq!(url_of("plain"), "https://other.test/mcp");
}
