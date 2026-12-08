use systemprompt_gateway_entry::http::bridge::manifest::role_mcp::addressed_for_caller;
use systemprompt_identifiers::{ContextId, McpServerId, ValidatedUrl};
use systemprompt_models::bridge::manifest::ManagedMcpServer;
use systemprompt_models::sessions::role_purpose;

const EXTERNAL: &str = "https://preview.example.com";
const INTERNAL: &str = "http://localhost:8080";

fn server(name: &str, url: &str) -> ManagedMcpServer {
    ManagedMcpServer {
        id: McpServerId::try_new(name).expect("valid McpServerId"),
        name: McpServerId::try_new(name).expect("valid McpServerId"),
        url: ValidatedUrl::try_new(url).expect("valid ValidatedUrl"),
        transport: Some("http".to_owned()),
        headers: None,
        oauth: Some(true),
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

fn servers() -> Vec<ManagedMcpServer> {
    vec![
        server("crm", "https://preview.example.com/api/v1/mcp/crm/mcp"),
        server("vendor", "https://mcp.vendor.example/api/v1/mcp/vendor/mcp"),
        server("docs", "https://preview.example.com/docs/mcp"),
    ]
}

fn urls(servers: &[ManagedMcpServer]) -> Vec<&str> {
    servers.iter().map(|s| s.url.as_str()).collect()
}

fn role() -> String {
    role_purpose(&ContextId::try_new("ab7171b0-4ee6-451d-b153-99b84a26c4d4").expect("context id"))
}

#[test]
fn a_role_reaches_the_instance_servers_at_its_internal_url() {
    let purpose = role();
    let addressed = addressed_for_caller(servers(), Some(&purpose), EXTERNAL, INTERNAL);
    assert_eq!(
        urls(&addressed),
        vec![
            "http://localhost:8080/api/v1/mcp/crm/mcp",
            "https://mcp.vendor.example/api/v1/mcp/vendor/mcp",
            "https://preview.example.com/docs/mcp",
        ]
    );
}

#[test]
fn a_caller_with_no_purpose_keeps_every_address() {
    let addressed = addressed_for_caller(servers(), None, EXTERNAL, INTERNAL);
    assert_eq!(urls(&addressed), urls(&servers()));
}

#[test]
fn a_caller_with_another_purpose_keeps_every_address() {
    let addressed = addressed_for_caller(servers(), Some("cowork"), EXTERNAL, INTERNAL);
    assert_eq!(urls(&addressed), urls(&servers()));
}

#[test]
fn a_trailing_slash_on_either_url_is_ignored() {
    let purpose = role();
    let addressed = addressed_for_caller(
        servers(),
        Some(&purpose),
        "https://preview.example.com/",
        "http://localhost:8080/",
    );
    assert_eq!(
        addressed[0].url.as_str(),
        "http://localhost:8080/api/v1/mcp/crm/mcp"
    );
}
