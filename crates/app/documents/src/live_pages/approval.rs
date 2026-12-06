//! Spending a viewer's one-shot approval of exactly one call: the approval
//! is deleted as it is used, so it admits that call once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::documents::live_pages::{CallRequest, LivePageCode};

use super::{ApprovalKey, CallKey, LivePageCall, LivePageRefusal};

pub(super) async fn spend_approval(
    call: LivePageCall<'_>,
    request: &CallRequest,
    key: &CallKey,
    why: &'static str,
) -> Result<(), LivePageRefusal> {
    let needed = || LivePageRefusal::new(LivePageCode::ApprovalRequired, why);
    let id = request.approval.clone().ok_or_else(needed)?;
    let approval = ApprovalKey {
        id,
        call: key.clone(),
    };
    let spent = call
        .store
        .delete_approval(&approval)
        .await
        .map_err(|error| LivePageRefusal::internal(&error))?;
    if spent { Ok(()) } else { Err(needed()) }
}
