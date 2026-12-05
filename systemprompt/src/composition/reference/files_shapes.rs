//! The `files-http` member's route shapes.
//!
//! At `/api/v1/issues`: the user routes under the `issues` rate scope on the
//! content budget. At `/s`: the anonymous public-link open under the
//! `documents` rate scope on the content budget. At
//! `/api/v1/document-folders`: the folder routes behind a person's UI session
//! under the `documents` rate scope on the content budget.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::PrivilegedShape;
use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteGroup};

use super::core_id::CoreId;
use super::parts::{limits, shape};

pub(super) const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: CoreId::FilesHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Issues)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::User,
            limits(RateLimit::new("issues", RateBudget::Content)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::FilesHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::PublicDocumentLinks)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("documents", RateBudget::Content)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::FilesHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::DocumentFolders)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::UiSession,
        shape: shape(
            AuthzPolicy::user(),
            ContextKind::UserUi,
            limits(RateLimit::new("documents", RateBudget::Content)),
        ),
        routes: None,
    },
];
