//! The messaging route shapes: Slack's and Teams' handler-verified routes,
//! each present only with its feature and empty without it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "slack")]
pub(super) mod slack {
    use systemprompt_extension::reserved::{AGENTS_RATE, PrivilegedShape};
    use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
    use systemprompt_extension::{AuthzPolicy, ContextKind, HandlerVerifier, RouteGroup};

    use super::super::core_id::CoreId;
    use super::super::parts::{limits, shape};

    pub(crate) const SHAPES: &[PrivilegedShape] = &[PrivilegedShape {
        owner: CoreId::Slack.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Slack)),
        group: RouteGroup::Messaging,
        allowance: Allowance::HandlerVerified(HandlerVerifier::SlackSignature),
        shape: shape(
            AuthzPolicy::handler_verified(HandlerVerifier::SlackSignature),
            ContextKind::HandlerResolved,
            limits(AGENTS_RATE),
        ),
        routes: None,
    }];
}

#[cfg(not(feature = "slack"))]
pub(super) mod slack {
    pub(crate) const SHAPES: &[systemprompt_extension::reserved::PrivilegedShape] = &[];
}

#[cfg(feature = "teams")]
pub(super) mod teams {
    use systemprompt_extension::reserved::{AGENTS_RATE, PrivilegedShape};
    use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
    use systemprompt_extension::{AuthzPolicy, ContextKind, HandlerVerifier, RouteGroup};

    use super::super::core_id::CoreId;
    use super::super::parts::{limits, shape};

    pub(crate) const SHAPES: &[PrivilegedShape] = &[PrivilegedShape {
        owner: CoreId::Teams.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Teams)),
        group: RouteGroup::Messaging,
        allowance: Allowance::HandlerVerified(HandlerVerifier::TeamsBotToken),
        shape: shape(
            AuthzPolicy::handler_verified(HandlerVerifier::TeamsBotToken),
            ContextKind::HandlerResolved,
            limits(AGENTS_RATE),
        ),
        routes: None,
    }];
}

#[cfg(not(feature = "teams"))]
pub(super) mod teams {
    pub(crate) const SHAPES: &[systemprompt_extension::reserved::PrivilegedShape] = &[];
}
