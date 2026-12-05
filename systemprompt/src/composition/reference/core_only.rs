//! The core-only types: each type only its one named core member may provide
//! or build in a slot. The kernel refuses it from any other member.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::CoreOnlyType;
use systemprompt_extension::router::{DynDocumentsKernel, DynGatewayOperations};
use systemprompt_models::auth::DynTokenRevocations;

pub(super) const CORE_ONLY_TYPES: &[CoreOnlyType] = &[
    CoreOnlyType::of::<DynTokenRevocations>("oauth"),
    CoreOnlyType::of::<DynGatewayOperations>("gateway"),
    CoreOnlyType::of::<DynDocumentsKernel>("documents"),
];
