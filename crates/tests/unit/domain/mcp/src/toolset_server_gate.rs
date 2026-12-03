use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CustomRequest, CustomResult, ListResourcesResult,
    ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse,
    ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, ServiceExt};
use systemprompt_identifiers::McpServerId;
use systemprompt_mcp_host::serving::host::ToolsetServer;
use systemprompt_mcp_host::serving::middleware::{
    HopAdmissionError, HopRejection, HopVerifier, admit_request,
};
use systemprompt_test_fixtures::FIXTURE_EXTERNAL_URL;

#[derive(Clone)]
struct Gate {
    server: ToolsetServer,
    server_id: McpServerId,
    headers: Vec<(String, String)>,
}

impl Gate {
    fn inject(&self, context: &mut RequestContext<RoleServer>) {
        let mut builder = http::Request::builder()
            .uri("http://localhost/mcp")
            .header("x-session-id", "s-host")
            .header("x-trace-id", "t-host")
            .header("x-agent-name", "agent-host");
        for (name, value) in &self.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let (mut parts, ()) = builder.body(()).expect("request").into_parts();
        let verifier = HopVerifier::new(
            systemprompt_test_fixtures::test_signing_keys()
                .keyring()
                .clone(),
            FIXTURE_EXTERNAL_URL,
            self.server_id.clone(),
        );
        match admit_request(&verifier, &parts.headers, &mut parts.extensions) {
            Ok(_) | Err(HopAdmissionError::Rejected(HopRejection::Missing)) => {},
            Err(error) => panic!("hop admission failed: {error}"),
        }
        context.extensions.insert(parts);
    }
}

impl ServerHandler for Gate {
    fn get_info(&self) -> ServerConfig {
        self.server.get_info()
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        mut context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        self.inject(&mut context);
        self.server.list_tools(request, context).await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        mut context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        self.inject(&mut context);
        self.server.call_tool(request, context).await
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        mut context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        self.inject(&mut context);
        self.server.list_resources(request, context).await
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        mut context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        self.inject(&mut context);
        self.server.read_resource(request, context).await
    }

    async fn on_custom_request(
        &self,
        request: CustomRequest,
        mut context: RequestContext<RoleServer>,
    ) -> Result<CustomResult, McpError> {
        self.inject(&mut context);
        self.server.on_custom_request(request, context).await
    }
}

pub(crate) async fn connect(
    server: &ToolsetServer,
    headers: Vec<(String, String)>,
) -> rmcp::service::RunningService<rmcp::RoleClient, ()> {
    connect_with(server, headers, ()).await
}

pub(crate) async fn connect_with<C: rmcp::ClientHandler>(
    server: &ToolsetServer,
    headers: Vec<(String, String)>,
    client: C,
) -> rmcp::service::RunningService<rmcp::RoleClient, C> {
    let (server_io, client_io) = tokio::io::duplex(16384);
    let gate = Gate {
        server: server.clone(),
        server_id: McpServerId::new(crate::toolset_server_live::SERVER),
        headers,
    };
    tokio::spawn(async move {
        if let Ok(running) = gate.serve(server_io).await {
            let _ = running.waiting().await;
        }
    });
    client.serve(client_io).await.expect("client handshake")
}
