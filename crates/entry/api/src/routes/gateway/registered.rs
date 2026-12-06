//! Capability route groups admitted onto the gateway surface.
//!
//! A core member that serves part of the bridge-facing surface contributes
//! it with `Contributions::gateway_route`: `gateway-http` its inference,
//! bridge and release routes, `identity-http` the bridge credential exchange
//! and `files-http` the bridge Drive feed at their own-prefixes claims, a
//! capability (the bridge inbox) under a gateway path conferral. The facade
//! admits it and the kernel re-check refuses anything that is not a listed
//! gateway-route shape, a route under a built-in gateway prefix outside its
//! owner's own-prefixes claim, or a disabled member's route
//! ([`gateway_routes`]). What this module adds is the gateway's own
//! verification: every admitted route not declared handler-verified is placed
//! behind the gateway credential check, which authenticates the bridge bearer
//! and attaches the caller's [`GatewayPrincipal`] to
//! the request before the handler runs; a
//! request whose credential is missing or rejected never reaches it. The
//! server protects each route with its admitted spec (handler-verified by the
//! gateway credential, its own rate-limit scope and budget with the bearer
//! window) and merges it inside the gateway access log.
//!
//! A request that also presents an `sp_device_` credential in
//! `x-systemprompt-device-credential` has it checked by the sealed
//! [`DynDeviceCredentials`] view: the principal names the device only when
//! the credential belongs to an active device of the same user the bearer
//! names, and a credential that does not is refused as the bearer would be.
//! Without that header, or on an instance that composes no device check, the
//! principal names no device and every device-scoped route refuses it. A
//! refused device credential is logged once with the user, the device when
//! one was found, and the reason (`malformed`, `unknown_or_revoked`,
//! `other_user`); neither the credential nor its digest is logged, and the
//! response carries only the `invalid_device_credential` key.
//!
//! Only routes admitted here carry a [`GatewayPrincipal`], stamped by
//! `verified` from a bearer the kernel's request authenticator accepted;
//! nothing else in the server constructs one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::IntoResponse;
use systemprompt_extension::router::{DynDeviceCredentials, GatewayPrincipal, GatewayVerification};
use systemprompt_extension::{Admitted, RouteProtection};
use systemprompt_identifiers::headers::{
    DEVICE_CREDENTIAL, DEVICE_CREDENTIAL_MAX_LEN, DEVICE_CREDENTIAL_PREFIX,
};
use systemprompt_identifiers::{DeviceId, JwtToken, UserId};
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_runtime::Kernel;
use systemprompt_security::extraction::extract_credential;

use crate::kernel::ApiHttpError;
use crate::services::middleware::{MountError, gateway_routes};

#[derive(Debug)]
pub(crate) struct RegisteredGatewayRoutes {
    pub(crate) protection: RouteProtection,
    pub(crate) router: Router,
}

pub(crate) fn admitted_gateway_routes(
    admitted: &Admitted,
    kernel: &Kernel,
    authenticator: &DynRequestAuthenticator,
) -> Result<Vec<RegisteredGatewayRoutes>, MountError> {
    Ok(gateway_routes(admitted, kernel)?
        .into_iter()
        .map(|mounted| RegisteredGatewayRoutes {
            protection: mounted.protection,
            router: match mounted.verification {
                GatewayVerification::Kernel => {
                    verified(mounted.router, authenticator, devices(kernel))
                },
                GatewayVerification::Handler => mounted.router,
            },
        })
        .collect())
}

fn devices(kernel: &Kernel) -> Option<DynDeviceCredentials> {
    kernel.state().find::<DynDeviceCredentials>().cloned()
}

fn verified(
    router: Router,
    authenticator: &DynRequestAuthenticator,
    devices: Option<DynDeviceCredentials>,
) -> Router {
    let authenticator = Arc::clone(authenticator);
    router.layer(axum::middleware::from_fn(
        move |mut request: Request, next: Next| {
            let authenticator = Arc::clone(&authenticator);
            let devices = devices.clone();
            async move {
                let headers = request.headers().clone();
                match principal(&authenticator, devices.as_ref(), &headers).await {
                    Ok(principal) => {
                        request.extensions_mut().insert(principal);
                        next.run(request).await
                    },
                    Err(error) => error.into_response(),
                }
            }
        },
    ))
}

async fn principal(
    authenticator: &DynRequestAuthenticator,
    devices: Option<&DynDeviceCredentials>,
    headers: &HeaderMap,
) -> Result<GatewayPrincipal, ApiHttpError> {
    let credential = extract_credential(headers).ok_or_else(|| {
        ApiHttpError::from(
            ApiError::unauthorized("Missing Authorization or x-api-key credential")
                .with_error_key("missing_credential"),
        )
    })?;
    let (_claims, user) = authenticator
        .decode_for_gateway(&JwtToken::new(credential))
        .await
        .map_err(|source| {
            ApiHttpError::from(
                ApiError::unauthorized("Bridge credential rejected")
                    .with_error_key("invalid_credential")
                    .with_source(source),
            )
        })?;
    let device_id = match (devices, headers.get(DEVICE_CREDENTIAL)) {
        (Some(devices), Some(presented)) => Some(device_of(devices, presented, &user.id).await?),
        _ => None,
    };
    Ok(GatewayPrincipal::__from_kernel(user.id, device_id))
}

#[derive(Debug, Clone, Copy)]
enum DeviceRefusal {
    Malformed,
    UnknownOrRevoked,
    OtherUser,
}

impl DeviceRefusal {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::UnknownOrRevoked => "unknown_or_revoked",
            Self::OtherUser => "other_user",
        }
    }
}

async fn device_of(
    devices: &DynDeviceCredentials,
    presented: &HeaderValue,
    user: &UserId,
) -> Result<DeviceId, ApiHttpError> {
    let Some(token) = presented.to_str().ok().filter(|token| {
        token.starts_with(DEVICE_CREDENTIAL_PREFIX) && token.len() <= DEVICE_CREDENTIAL_MAX_LEN
    }) else {
        return Err(device_rejected(user, None, DeviceRefusal::Malformed));
    };
    let device = devices.verify_device(token).await.map_err(|source| {
        ApiHttpError::from(
            ApiError::service_unavailable("Device credential check failed").with_source(source),
        )
    })?;
    match device {
        Some(device) if device.consumer_id == *user => Ok(device.device_id),
        Some(device) => Err(device_rejected(
            user,
            Some(&device.device_id),
            DeviceRefusal::OtherUser,
        )),
        None => Err(device_rejected(user, None, DeviceRefusal::UnknownOrRevoked)),
    }
}

fn device_rejected(
    user: &UserId,
    device: Option<&DeviceId>,
    reason: DeviceRefusal,
) -> ApiHttpError {
    tracing::info!(
        user_id = %user,
        device_id = device.map(DeviceId::as_str),
        reason = reason.as_str(),
        "device credential rejected"
    );
    ApiHttpError::from(
        ApiError::unauthorized("Device credential rejected")
            .with_error_key("invalid_device_credential"),
    )
}
