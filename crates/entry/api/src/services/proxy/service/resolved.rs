//! The proxy's path for a service this node runs: resolve it, authorise the
//! caller, scope the context it names, govern a remote role's call, and hand
//! the request to the managed forwarder.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::body::Body;
use axum::extract::Request;
use axum::response::Response;
use std::sync::Arc;
use systemprompt_database::ServiceModule;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::TokenAuthority;
use systemprompt_runtime::AppContext;

use super::super::auth::AccessValidator;
use super::super::backend::ProxyError;
use super::super::resolver::ServiceResolver;
use super::target::unknown_service_error;
use super::{ManagedRequest, ProxyService, ProxyTarget, context_owner, role_call};

impl ProxyService {
    pub(super) async fn proxy_resolved(
        &self,
        target: ProxyTarget<'_>,
        request: Request<Body>,
        ctx: &AppContext,
    ) -> Result<Response<Body>, ProxyError> {
        let ProxyTarget {
            service_name,
            path,
            kind: proxy_kind,
        } = target;
        let service = ServiceResolver::resolve(
            proxy_kind.module(),
            service_name,
            ctx,
            self.backends.as_deref(),
        )
        .await
        .map_err(|err| unknown_service_error(service_name, proxy_kind, &request, ctx, err))?;

        let req_ctx = request.extensions().get::<RequestContext>().cloned();
        let authenticated_user = AccessValidator::validate(
            request.headers(),
            service_name,
            &service,
            ctx,
            req_ctx.as_ref(),
        )
        .await?;
        let req_ctx = if service.module_name == ServiceModule::Mcp {
            let scope = context_owner::ensure_owned(
                ctx,
                service_name,
                request.headers(),
                authenticated_user.as_ref(),
                req_ctx.as_ref(),
            )
            .await?;
            req_ctx.map(|context| scope.apply(context))
        } else {
            req_ctx
        };

        let request = match role_call::gate(
            ctx,
            service_name,
            service.module_name == ServiceModule::Mcp,
            req_ctx.as_ref(),
            request,
        )
        .await?
        {
            role_call::RoleGate::Forward(request) => request,
            role_call::RoleGate::Answer(response) => return Ok(response),
        };

        let tokens = Arc::clone(ctx.kernel().state().get::<Arc<dyn TokenAuthority>>()?);
        self.proxy_managed(
            ManagedRequest {
                service: &service,
                service_name,
                path,
                user: authenticated_user,
                req_ctx,
                tokens: tokens.as_ref(),
            },
            request,
        )
        .await
    }
}
