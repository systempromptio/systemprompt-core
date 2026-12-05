//! Device credential consumer routes: enrollment, installation plans,
//! receipts and session bindings, declared as the two consumer route sets.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod authorization;
mod error;

pub use authorization::instance_serves;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method};
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, BuildFeature, ProvidedValue, ResponseContract, RouteCondition,
    RouteLimits, RouteSet, RouteSetBuilder, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, ProtectionLayer, RateLimit, RouteGroup,
    SharedRateScope,
};
use systemprompt_models::feedback::receipts::{ConsumerReceiptRequest, SessionBindingRequest};

use super::{ManagedConsumerState, contract};
use error::ConsumerHttpError;

const CONSUMER_BODY_LIMIT_BYTES: usize = 1024 * 1024;

const CONSUMER: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::ManagedDeviceCredential),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::ConsumerEvidence),
        body: BodyLimit::Bytes(CONSUMER_BODY_LIMIT_BYTES),
    },
);

fn consumer_set(base: ApiBase) -> RouteSetBuilder<ManagedConsumerState> {
    RouteSet::at::<ManagedConsumerState>(BasePath::Api(base), RouteGroup::Managed)
        .layer(ProtectionLayer::ConsumerOrigin)
        .normalised(
            ResponseContract::ManagedConsumer,
            |_state, request, next| contract::normalize(request, next),
        )
        .when(RouteCondition::Feature(BuildFeature::Bridge))
        .when(RouteCondition::Provided(ProvidedValue::ConsumerCatalog))
}

#[must_use]
pub fn consumer_routes() -> RouteSet {
    consumer_set(ApiBase::Consumer)
        .route(
            Method::GET,
            "/resources/{resource}/publications/{publication}/bundle",
            bundle,
            CONSUMER,
        )
        .route(Method::POST, "/receipts", receipt, CONSUMER)
        .route(Method::POST, "/session-bindings", bind_session, CONSUMER)
        .build()
}

#[must_use]
pub fn consumer_device_routes() -> RouteSet {
    consumer_set(ApiBase::ConsumerDevices)
        .route(Method::POST, "/enrollment", enroll, CONSUMER)
        .build()
}

async fn receipt(
    State(state): State<ManagedConsumerState>,
    headers: HeaderMap,
    Json(input): Json<ConsumerReceiptRequest>,
) -> Result<impl axum::response::IntoResponse, ConsumerHttpError> {
    let credential = authorization::credential(&headers)?;
    Box::pin(authorization::resource(
        &state,
        credential,
        &input.resource_id,
        &input.host,
    ))
    .await?;
    let hosts = state.services.config().host_catalog();
    Ok(Json(
        state
            .repository
            .record_consumer_receipt(credential, &input, &hosts)
            .await?,
    ))
}

async fn bind_session(
    State(state): State<ManagedConsumerState>,
    headers: HeaderMap,
    Json(input): Json<SessionBindingRequest>,
) -> Result<impl axum::response::IntoResponse, ConsumerHttpError> {
    let credential = authorization::credential(&headers)?;
    let resource = state
        .repository
        .consumer_receipt_resource(credential, &input.receipt_id)
        .await?;
    Box::pin(authorization::resource(
        &state,
        credential,
        &resource,
        &input.host,
    ))
    .await?;
    Ok(Json(
        state
            .repository
            .bind_consumer_session(credential, &input)
            .await?,
    ))
}

#[derive(serde::Serialize)]
struct Enrollment {
    device_id: systemprompt_identifiers::DeviceId,
    consumer_id: systemprompt_identifiers::UserId,
}

async fn enroll(
    State(state): State<ManagedConsumerState>,
    headers: HeaderMap,
) -> Result<impl axum::response::IntoResponse, ConsumerHttpError> {
    let credential = authorization::credential(&headers)?;
    let identity = authorization::authenticate_device(&state, credential).await?;
    Ok(Json(Enrollment {
        device_id: identity.device_id,
        consumer_id: identity.consumer_id,
    }))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BundleQuery {
    host: systemprompt_models::feedback::EvaluatorClient,
}

async fn bundle(
    State(state): State<ManagedConsumerState>,
    headers: HeaderMap,
    Path((resource, publication)): Path<(
        systemprompt_identifiers::ManagedResourceId,
        systemprompt_identifiers::PublicationId,
    )>,
    axum::extract::Query(query): axum::extract::Query<BundleQuery>,
) -> Result<impl axum::response::IntoResponse, ConsumerHttpError> {
    let credential = authorization::credential(&headers)?;
    Box::pin(authorization::resource(
        &state,
        credential,
        &resource,
        &query.host,
    ))
    .await?;
    let hosts = state.services.config().host_catalog();
    Ok(Json(
        state
            .repository
            .consumer_installation_plan(
                credential,
                &resource,
                &publication,
                systemprompt_marketplace::managed::consumer::PlanHost {
                    client: query.host,
                    catalog: &hosts,
                },
            )
            .await?,
    ))
}
