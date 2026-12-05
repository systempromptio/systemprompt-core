//! The agent-runs member provides the held-call ledger sealed under the
//! `held-call-ledger` conferral row, held by the kernel: the kernel's MCP
//! proxy reads it, and no member's command or the runtime state does. The
//! same ledger as the document routes' `DriveHeldWrites` is sealed under the
//! `drive-held-writes` row: the files surface's route state reads it, and no
//! other member, no install-standing holder and no runtime state does.

use std::sync::Arc;

use systemprompt_extension::reserved::{ConferralRow, CoreId, SEALED_CONFERRALS};
use systemprompt_extension::{Resolved, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_database_url};
use systemprompt_traits::{DriveHeldWrites, DynHeldCallLedger};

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

#[test]
fn the_drive_writes_row_names_agent_runs_as_provider_and_the_files_surface_as_holder() {
    let entry = ConferralRow::DriveHeldWrites.entry();
    assert_eq!(entry.provider, "agent_runs");
    assert_eq!(entry.holder, CoreId::FilesHttp);
    assert!(
        SEALED_CONFERRALS
            .iter()
            .any(|listed| listed.row == ConferralRow::DriveHeldWrites)
    );
}

#[tokio::test]
async fn the_drive_writes_ledger_is_read_by_the_files_surface_alone() {
    let ctx = context().await;
    let kernel = ctx.kernel().as_ref();
    let state = kernel.state();
    assert!(state.is_sealed::<DriveHeldWrites>());
    let files = ExtensionId::new(CoreId::FilesHttp.id());
    assert!(
        kernel
            .route_scoped(&files, StandingTag::Core, &[])
            .optional::<DriveHeldWrites>()
            .is_some(),
        "the files surface reads the drive writes ledger"
    );
    assert!(
        kernel
            .route_scoped(&files, StandingTag::Install, &[])
            .optional::<DriveHeldWrites>()
            .is_none(),
        "an install-standing holder reads nothing"
    );
    for owner in ["agent_runs_api", "mcp-http", "gateway-http", "an-install"] {
        let owner = ExtensionId::new(owner);
        assert!(
            kernel
                .route_scoped(&owner, StandingTag::Core, &[])
                .optional::<DriveHeldWrites>()
                .is_none(),
            "{owner} reads no drive writes ledger"
        );
    }
    assert!(kernel.runtime_state().find::<DriveHeldWrites>().is_none());
}
