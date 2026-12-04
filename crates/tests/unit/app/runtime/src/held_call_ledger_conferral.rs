//! The agent-runs member provides the held-call ledger sealed under the
//! `held-call-ledger` conferral row, held by the kernel: the kernel's MCP
//! proxy reads it, and no member's command or the runtime state does.

use std::sync::Arc;

use systemprompt_extension::reserved::{ConferralRow, CoreId, SEALED_CONFERRALS};
use systemprompt_extension::{Resolved, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_database_url};
use systemprompt_traits::DynHeldCallLedger;

async fn context() -> Arc<AppContext> {
    ensure_test_bootstrap();
    systemprompt_test_fixtures::test_app_context(&test_database_url()).await
}

#[test]
fn the_row_names_agent_runs_as_provider_and_the_kernel_as_holder() {
    let entry = ConferralRow::HeldCallLedger.entry();
    assert_eq!(entry.provider, "agent_runs");
    assert_eq!(entry.holder, CoreId::Kernel);
    assert!(
        SEALED_CONFERRALS
            .iter()
            .any(|listed| listed.row == ConferralRow::HeldCallLedger)
    );
}

#[tokio::test]
async fn the_ledger_is_sealed_conferred_on_the_kernel_and_read_by_no_member() {
    let ctx = context().await;
    let kernel = ctx.kernel().as_ref();
    let state = kernel.state();
    assert!(state.is_sealed::<DynHeldCallLedger>());
    let conferred = state
        .conferral_of::<DynHeldCallLedger>()
        .expect("the ledger is conferred");
    assert_eq!(conferred.row, ConferralRow::HeldCallLedger.name());
    assert_eq!(conferred.holder.as_str(), CoreId::Kernel.id());
    assert!(
        state.get::<DynHeldCallLedger>().is_ok(),
        "the kernel reads it"
    );

    for owner in ["agent_runs_api", "mcp-http", "gateway-http", "an-install"] {
        let owner = ExtensionId::new(owner);
        assert!(
            Resolved::__member_command_owned(kernel, state, &owner, StandingTag::Core)
                .optional::<DynHeldCallLedger>()
                .is_none(),
            "{owner} reads no ledger"
        );
    }
    assert!(kernel.runtime_state().find::<DynHeldCallLedger>().is_none());
}
