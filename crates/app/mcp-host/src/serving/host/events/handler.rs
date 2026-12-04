//! `events/list` and the opening of `events/stream`: authentication, the
//! caller's access to the event type, argument validation and the stream cap,
//! all before any stream opens.
//!
//! An event type is granted to the callers its toolset's access admits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use rmcp::ErrorData as McpError;
use rmcp::model::{CustomRequest, CustomResult};
use rmcp::service::{RequestContext, RoleServer};
use systemprompt_identifiers::headers;
use systemprompt_models::RequestContext as SysRequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_models::mcp::{EventSubscription, ResolvedAccess, ToolsetEventType};
use systemprompt_traits::{BoxedSource, LiveCaller};

use systemprompt_extension::mcp::McpAccessOutcome;

use super::super::server::ToolsetServer;
use super::stream::OpenStream;
use super::wire::{self, StreamParams};

const ANONYMOUS_HOLDER: &str = "anonymous";

impl ToolsetServer {
    pub(in crate::serving::host) async fn serve_events(
        &self,
        request: CustomRequest,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CustomResult, McpError> {
        if self.inner.events.is_empty() {
            return Err(wire::method_not_found(&request.method));
        }
        match request.method.as_str() {
            wire::LIST_METHOD => self.list_events(&ctx).await,
            wire::STREAM_METHOD => self.stream_events(&request, ctx).await,
            other => Err(wire::method_not_found(other)),
        }
    }

    async fn list_events(
        &self,
        ctx: &RequestContext<RoleServer>,
    ) -> Result<CustomResult, McpError> {
        let context = self.authenticate(wire::LIST_METHOD, ctx).await?;
        let mut visible: Vec<&ToolsetEventType> = Vec::new();
        for hosted in self.inner.events.iter() {
            if self.event_permitted(hosted.toolset, &context).await {
                visible.push(&hosted.event);
            }
        }
        Ok(wire::list_result(&visible))
    }

    async fn stream_events(
        &self,
        request: &CustomRequest,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CustomResult, McpError> {
        let params: StreamParams = request
            .params_as()
            .map_err(|error| {
                tracing::debug!(error = %error, "events/stream params rejected");
                McpError::invalid_params("events/stream params are malformed", None)
            })?
            .ok_or_else(|| McpError::invalid_params("events/stream requires params", None))?;
        let context = self.authenticate(&params.name, &ctx).await?;
        if named_otherwise(&ctx, &params.name) {
            return Err(wire::header_mismatch(&params.name));
        }
        let Some(hosted) = self.inner.events.get(&params.name) else {
            return Err(wire::not_found(&params.name));
        };
        if !self.event_permitted(hosted.toolset, &context).await {
            let reason = format!("event '{}' is not granted to this caller", params.name);
            tracing::warn!(server = %self.inner.server_id, event = %params.name, "event access denied");
            self.record(
                &params.name,
                Some(&context),
                McpAccessOutcome::Forbidden { reason: &reason },
            )
            .await;
            return Err(wire::forbidden(&params.name));
        }
        let caller = self.attest_open(&params.name, &context).await?;
        let Some(hub) = self.events.as_deref() else {
            return Err(wire::push_unsupported());
        };
        self.inner.toolsets[hosted.toolset].validate_subscription(&EventSubscription {
            name: &params.name,
            arguments: &params.arguments,
            user: context.user.as_ref(),
        })?;
        let holder = context
            .user
            .as_ref()
            .map_or(ANONYMOUS_HOLDER, |user| user.id.as_str());
        let service_account =
            caller.service_account || matches!(context.user_type(), UserType::Service);
        let slot = hub
            .acquire(holder, service_account)
            .map_err(wire::subscriptions_exhausted)?;
        self.record(&params.name, Some(&context), McpAccessOutcome::Subscribed)
            .await;
        let stream = OpenStream {
            server: self,
            hub,
            toolset: hosted.toolset,
            params: &params,
            context: &context,
        };
        let closed = stream.run(&ctx).await;
        drop(slot);
        Ok(closed)
    }

    async fn attest_open(
        &self,
        event: &str,
        context: &SysRequestContext,
    ) -> Result<LiveCaller, McpError> {
        match self.attest_caller(context).await {
            Ok(Some(caller)) => Ok(caller),
            Ok(None) => {
                tracing::warn!(server = %self.inner.server_id, event = %event, "event stream refused: credential no longer valid");
                self.record(
                    event,
                    Some(context),
                    McpAccessOutcome::Forbidden {
                        reason: "credential no longer valid",
                    },
                )
                .await;
                Err(wire::credential_invalid())
            },
            Err(error) => {
                tracing::warn!(server = %self.inner.server_id, event = %event, error = %error, "event stream refused: the caller could not be attested");
                Err(McpError::internal_error(
                    "the caller could not be attested",
                    None,
                ))
            },
        }
    }

    async fn attest_caller(
        &self,
        context: &SysRequestContext,
    ) -> Result<Option<LiveCaller>, BoxedSource> {
        let Some(user) = context.user.as_ref() else {
            return Ok(Some(LiveCaller {
                service_account: false,
            }));
        };
        self.inner
            .authz
            .liveness
            .attest(&user.id, context.session_id())
            .await
    }

    pub(super) async fn caller_live(
        &self,
        context: &SysRequestContext,
    ) -> Result<bool, BoxedSource> {
        Ok(self.attest_caller(context).await?.is_some())
    }

    pub(super) async fn event_permitted(
        &self,
        toolset: usize,
        context: &SysRequestContext,
    ) -> bool {
        let services = self.inner.authz.services.config();
        let Some(deployment) = services.mcp_servers.get(self.inner.server_id.as_str()) else {
            return false;
        };
        let Some(owner) = self.inner.toolsets.get(toolset) else {
            return false;
        };
        let Some(reference) = deployment
            .enabled_toolsets()
            .find(|reference| reference.id == owner.id())
        else {
            return false;
        };
        let access = ResolvedAccess::resolve(None, reference.access.as_ref());
        let groups = if access.needs_groups() {
            self.caller_groups(context).await
        } else {
            Vec::new()
        };
        access.permits(context.user.as_ref(), &groups)
    }
}

fn named_otherwise(ctx: &RequestContext<RoleServer>, name: &str) -> bool {
    ctx.extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.headers.get(headers::MCP_NAME))
        .is_some_and(|header| header.as_bytes() != name.as_bytes())
}
