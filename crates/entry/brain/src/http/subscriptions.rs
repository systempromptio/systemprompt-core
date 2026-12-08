//! The subscription routes: the audiences view, one subject's topics, one
//! topic's subscribers and the write that subscribes, mutes or resets one
//! topic. The service authorizes each; a person's role is read here from the
//! role directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query};
use axum::{Extension, Json};
use systemprompt_identifiers::{TopicId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::BaseRoles;
use systemprompt_models::brain::{
    AudienceKind, AudienceView, Subscriber, SubscriptionWrite, SubscriptionsView,
    TopicSubscribersView,
};

use super::read_params::SubscriptionParams;
use super::{BrainHttpError, OpenBrain};

pub(super) async fn audiences(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
) -> Result<Json<Vec<AudienceView>>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let mut views = service.audiences(&caller).await?;
    let directory = &(*state).roles;
    for view in &mut views {
        if view.kind == AudienceKind::Person {
            let user = UserId::new(view.subject.id.clone());
            view.role = directory
                .roles_of(&user)
                .await?
                .map(|roles| main_role(&roles));
        }
    }
    Ok(Json(views))
}

pub(super) async fn subscriptions(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<SubscriptionParams>,
) -> Result<Json<SubscriptionsView>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let subject = match params.subject {
        Some(raw) => raw.parse::<Subscriber>().map_err(|e| {
            BrainHttpError::from(
                ApiError::validation_error(e.to_string(), Vec::new())
                    .with_error_key("invalid_subject"),
            )
        })?,
        None => Subscriber::user(&caller.user_id),
    };
    Ok(Json(service.subscriptions(&caller, &subject).await?))
}

pub(super) async fn topic(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Path(topic): Path<TopicId>,
) -> Result<Json<TopicSubscribersView>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    Ok(Json(service.topic_subscribers(&caller, &topic).await?))
}

pub(super) async fn set(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Json(body): Json<SubscriptionWrite>,
) -> Result<Json<SubscriptionsView>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    Ok(Json(service.set_subscription(&caller, &body).await?))
}

fn main_role(roles: &[String]) -> String {
    roles
        .iter()
        .find(|role| role.as_str() != BaseRoles::USER)
        .or_else(|| roles.first())
        .cloned()
        .unwrap_or_default()
}
