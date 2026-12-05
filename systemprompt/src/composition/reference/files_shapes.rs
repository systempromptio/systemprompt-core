//! The `files-http` member's route shapes.
//!
//! At `/api/v1/issues`: the user routes under the `issues` rate scope on the
//! content budget. At `/s`: the anonymous public-link open under the
//! `documents` rate scope on the content budget. At
//! `/api/v1/document-folders`: the folder routes behind a person's UI session
//! under the `documents` rate scope on the content budget. At
//! `/api/v1/documents`: the document routes handler-verified by the download
//! token, under the shared documents rate scope and the configured document
//! body limit, with a person's UI session as the gate's inner user tier. At
//! `/api/v1/uploads`: the upload routes handler-verified by the upload token
//! under the `documents` rate scope on the content budget (the part `PUT`
//! bounded by the part size), with a person's UI session as the inner tier.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::PrivilegedShape;
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, BodyLimit, NamedBodyLimit, RouteLimits, RouteShape,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, RateBudget, RateLimit, RouteGroup, SharedRateScope,
};

use super::core_id::CoreId;
use super::parts::{limits, shape};

const DOCUMENT_LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::shared(SharedRateScope::Documents),
    body: BodyLimit::Named(NamedBodyLimit::DocumentContent),
};

const UPLOAD_RATE: RateLimit = RateLimit::new("documents", RateBudget::Content);

const UPLOAD_PART_LIMITS: RouteLimits = RouteLimits {
    rate: UPLOAD_RATE,
    body: BodyLimit::Named(NamedBodyLimit::UploadPart),
};

const fn files_shape(base: ApiBase, allowance: Allowance, shape: RouteShape) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::FilesHttp.id(),
        base: BaseRef::Path(BasePath::Api(base)),
        group: RouteGroup::ContentAndMisc,
        allowance,
        shape,
        routes: None,
    }
}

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
    files_shape(
        ApiBase::Documents,
        Allowance::HandlerVerified(HandlerVerifier::DocumentDownloadToken),
        shape(
            AuthzPolicy::handler_verified(HandlerVerifier::DocumentDownloadToken),
            ContextKind::HandlerResolved,
            DOCUMENT_LIMITS,
        ),
    ),
    files_shape(
        ApiBase::Documents,
        Allowance::UiSession,
        shape(AuthzPolicy::user(), ContextKind::UserUi, DOCUMENT_LIMITS),
    ),
    files_shape(
        ApiBase::Uploads,
        Allowance::HandlerVerified(HandlerVerifier::DocumentUploadToken),
        shape(
            AuthzPolicy::handler_verified(HandlerVerifier::DocumentUploadToken),
            ContextKind::HandlerResolved,
            limits(UPLOAD_RATE),
        ),
    ),
    files_shape(
        ApiBase::Uploads,
        Allowance::HandlerVerified(HandlerVerifier::DocumentUploadToken),
        shape(
            AuthzPolicy::handler_verified(HandlerVerifier::DocumentUploadToken),
            ContextKind::HandlerResolved,
            UPLOAD_PART_LIMITS,
        ),
    ),
    files_shape(
        ApiBase::Uploads,
        Allowance::UiSession,
        shape(
            AuthzPolicy::user(),
            ContextKind::UserUi,
            limits(UPLOAD_RATE),
        ),
    ),
];
