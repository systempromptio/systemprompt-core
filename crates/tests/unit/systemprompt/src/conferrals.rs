use std::sync::Arc;

use systemprompt::composition::reservations;
use systemprompt::{CompositionError, reference};
use systemprompt_extension::admitted::{AdmittedMember, AdmittedParts};
use systemprompt_extension::contribute::{ContributionSink, Contributions};
use systemprompt_extension::reserved::{
    ConferralName, HELD_CALL_LEDGER_ROW, KERNEL_OWNER, OWNER_REASSIGNMENTS_ROW, Reservations,
};
use systemprompt_extension::{Admitted, ExtensionMetadata, ProvideError, Resolved, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_provider_contracts::{Conferred, Dependencies};
use systemprompt_runtime::KernelError;

use crate::probe::{Probe, build, build_with, kernel, kernel_with};

#[derive(Clone)]
struct Sealed;

fn conferred(provider: &str, holder: &str, row: &'static str) -> Dependencies {
    let mut state = Dependencies::default().with_sealed(reservations());
    state
        .provide_conferred(
            &ExtensionId::new(provider),
            Arc::new(Sealed),
            Conferred {
                holder: ExtensionId::new(holder),
                row,
            },
        )
        .expect("one conferred value");
    state
}

fn route_reads(state: Dependencies, owner: &str, standing: StandingTag) -> bool {
    let kernel = kernel_with(state);
    let owner = ExtensionId::new(owner);
    kernel
        .route_scoped(&owner, standing, &[])
        .get::<Sealed>()
        .is_ok()
}

const ENGINES_ROW: ConferralName = ConferralName::new("gateway-engines");
const ENGINES: &str = ENGINES_ROW.as_str();

#[test]
fn a_listed_conferral_is_read_by_its_core_holder_and_its_provider_only() {
    let listed = || conferred("gateway", "gateway-http", ENGINES);
    assert!(route_reads(listed(), "gateway-http", StandingTag::Core));
    assert!(route_reads(listed(), "gateway", StandingTag::Core));
    for owner in ["files-http", "identity-http", "users", "an-install"] {
        assert!(!route_reads(listed(), owner, StandingTag::Core), "{owner}");
    }
}

#[test]
fn an_install_standing_holder_reads_no_conferral() {
    let listed = conferred("gateway", "gateway-http", ENGINES);
    assert!(!route_reads(listed, "gateway-http", StandingTag::Install));
}

#[test]
fn a_conferral_whose_row_does_not_name_its_provider_holder_or_itself_is_read_by_no_one() {
    let forged_provider = conferred("an-install", "gateway-http", ENGINES);
    assert!(!route_reads(
        forged_provider,
        "gateway-http",
        StandingTag::Core
    ));
    let forged_holder = conferred("gateway", "files-http", ENGINES);
    assert!(!route_reads(forged_holder, "files-http", StandingTag::Core));
    let forged_row = conferred("gateway", "gateway-http", "made-up-row");
    assert!(!route_reads(forged_row, "gateway-http", StandingTag::Core));
}

#[test]
fn a_conferral_is_withheld_from_member_commands_and_runtime_contexts() {
    let kernel = kernel_with(conferred("gateway", "gateway-http", ENGINES));
    assert!(
        Resolved::__member_command(&kernel, kernel.state())
            .optional::<Sealed>()
            .is_none()
    );
    assert!(kernel.runtime_state().find::<Sealed>().is_none());
}

fn provider_member(id: &'static str, standing: StandingTag, row: ConferralName) -> AdmittedMember {
    let owner = ExtensionId::new(id);
    let mut sink = ContributionSink::default();
    Contributions::__new(owner.clone(), &mut sink)
        .provide_conferred(row, |_: &Resolved<'_>| -> Result<Sealed, ProvideError> {
            Ok(Sealed)
        });
    AdmittedMember {
        secret_grants: Vec::new(),
        owner,
        metadata: ExtensionMetadata {
            id,
            name: id,
            version: "0.0.1",
        },
        standing,
        sink,
    }
}

fn handoff(member: AdmittedMember, table: Reservations) -> Admitted {
    Admitted::__from_facade(AdmittedParts {
        reservations: table,
        members: vec![member],
        ..AdmittedParts::default()
    })
}

fn refused_at_admission(id: &'static str, row: ConferralName) {
    let error = build_with(Probe::new(id, move |c| {
        c.provide_conferred(row, |_: &Resolved<'_>| -> Result<Sealed, ProvideError> {
            Ok(Sealed)
        });
    }))
    .expect_err("admission refuses a conferral row the table does not give the member");
    assert!(
        matches!(
            &error,
            CompositionError::UnlistedConferral { owner, row: refused }
                if owner.as_str() == id && *refused == row.as_str()
        ),
        "unexpected error: {error:?}"
    );
}

fn refused_by_the_kernel(admitted: &Admitted, id: &str, row: ConferralName) {
    let error = kernel()
        .resolve(admitted)
        .expect_err("the kernel re-checks every conferred provide");
    assert!(
        matches!(
            &error,
            KernelError::UnlistedConferral { owner, row: refused }
                if owner.as_str() == id && *refused == row.as_str()
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn an_install_providing_under_a_conferral_row_is_refused_at_admission() {
    refused_at_admission("probe-conferral-forger", ENGINES_ROW);
}

#[test]
fn a_member_other_than_agent_runs_providing_the_held_call_ledger_is_refused_at_admission() {
    refused_at_admission("probe-ledger-forger", HELD_CALL_LEDGER_ROW);
}

const CONSUMER_CATALOG_ROW: ConferralName = ConferralName::new("consumer-catalog");

#[test]
fn an_install_providing_the_consumer_catalog_is_refused_at_admission() {
    refused_at_admission("probe-catalog-forger", CONSUMER_CATALOG_ROW);
}

#[test]
fn a_core_member_other_than_gateway_http_providing_the_consumer_catalog_is_refused_by_the_kernel() {
    let member = provider_member("marketplace-http", StandingTag::Core, CONSUMER_CATALOG_ROW);
    let admitted = handoff(member, reservations());
    refused_by_the_kernel(&admitted, "marketplace-http", CONSUMER_CATALOG_ROW);
}

#[test]
fn a_forged_handoff_giving_the_catalog_provider_install_standing_is_refused_by_the_kernel() {
    let member = provider_member("gateway-http", StandingTag::Install, CONSUMER_CATALOG_ROW);
    let admitted = handoff(member, reservations());
    refused_by_the_kernel(&admitted, "gateway-http", CONSUMER_CATALOG_ROW);
}

#[test]
fn a_provide_under_a_row_the_table_lacks_is_refused_at_admission() {
    refused_at_admission("probe-made-up-row", ConferralName::new("made-up-row"));
}

#[test]
fn a_forged_handoff_providing_under_another_members_row_is_refused_by_the_kernel() {
    let member = provider_member("probe-conferral-forger", StandingTag::Core, ENGINES_ROW);
    let admitted = handoff(member, reservations());
    refused_by_the_kernel(&admitted, "probe-conferral-forger", ENGINES_ROW);
}

#[test]
fn a_forged_handoff_giving_the_ledger_provider_install_standing_is_refused_by_the_kernel() {
    let member = provider_member("agent_runs", StandingTag::Install, HELD_CALL_LEDGER_ROW);
    let admitted = handoff(member, reservations());
    refused_by_the_kernel(&admitted, "agent_runs", HELD_CALL_LEDGER_ROW);
}

#[test]
fn a_forged_handoff_without_the_reservation_table_confers_nothing() {
    let member = provider_member("gateway", StandingTag::Core, ENGINES_ROW);
    let admitted = handoff(member, Reservations::default());
    refused_by_the_kernel(&admitted, "gateway", ENGINES_ROW);
}

#[test]
fn a_conferred_value_is_read_by_no_one_when_the_state_holds_no_reservation_table() {
    let mut state = Dependencies::default();
    state
        .provide_conferred(
            &ExtensionId::new("gateway"),
            Arc::new(Sealed),
            Conferred {
                holder: ExtensionId::new("gateway-http"),
                row: ENGINES,
            },
        )
        .expect("one conferred value");
    assert!(!route_reads(state, "gateway-http", StandingTag::Core));
}

#[test]
fn the_held_call_ledger_is_read_by_no_member_route_set() {
    let listed = || conferred("agent_runs", "kernel", LEDGER);
    for owner in ["agent_runs_api", "mcp-http", "gateway-http", "an-install"] {
        assert!(!route_reads(listed(), owner, StandingTag::Core), "{owner}");
    }
}

const LEDGER: &str = HELD_CALL_LEDGER_ROW.as_str();

#[test]
fn every_conferral_row_names_the_kernel_or_a_core_provider_of_the_reference_composition_and_another_holder()
 {
    let admitted = build(reference()).expect("the reference composition admits");
    for entry in reservations().conferrals() {
        assert_ne!(entry.provider, entry.holder, "{}", entry.row);
        if entry.provider == KERNEL_OWNER {
            continue;
        }
        assert_eq!(
            admitted
                .built()
                .standing_of(&ExtensionId::new(entry.provider)),
            Some(StandingTag::Core),
            "{}",
            entry.row
        );
    }
}

#[derive(Clone)]
struct OtherSealed;

const REASSIGNMENTS: &str = OWNER_REASSIGNMENTS_ROW.as_str();

fn kernel_conferred(holder: &str, row: &'static str) -> Dependencies {
    Dependencies::default()
        .with_sealed(reservations())
        .with_sealed_conferred(
            Sealed,
            Conferred {
                holder: ExtensionId::new(holder),
                row,
            },
        )
        .with_sealed(OtherSealed)
}

fn command_reads<T: Clone + Send + Sync + 'static>(
    state: Dependencies,
    owner: &str,
    standing: StandingTag,
) -> bool {
    let kernel = kernel_with(state);
    let owner = ExtensionId::new(owner);
    Resolved::__member_command_owned(&kernel, kernel.state(), &owner, standing)
        .optional::<T>()
        .is_some()
}

#[test]
fn an_identity_http_command_reads_its_conferral_row_and_no_other_sealed_value() {
    let state = || kernel_conferred("identity-http", REASSIGNMENTS);
    assert!(command_reads::<Sealed>(
        state(),
        "identity-http",
        StandingTag::Core
    ));
    assert!(!command_reads::<OtherSealed>(
        state(),
        "identity-http",
        StandingTag::Core
    ));
}

#[test]
fn an_install_command_reads_no_conferred_value() {
    let state = || kernel_conferred("identity-http", REASSIGNMENTS);
    assert!(!command_reads::<Sealed>(
        state(),
        "identity-http",
        StandingTag::Install
    ));
    assert!(!command_reads::<Sealed>(
        state(),
        "an-install",
        StandingTag::Install
    ));
    assert!(!command_reads::<OtherSealed>(
        state(),
        "an-install",
        StandingTag::Install
    ));
}

#[test]
fn a_command_whose_owner_is_not_the_row_holder_reads_no_conferred_value() {
    for owner in ["gateway-http", "files-http", "users", "agent-http"] {
        let state = kernel_conferred("identity-http", REASSIGNMENTS);
        assert!(
            !command_reads::<Sealed>(state, owner, StandingTag::Core),
            "{owner}"
        );
    }
}

#[test]
fn an_identity_http_command_reads_only_the_rows_naming_identity_http() {
    assert!(!command_reads::<Sealed>(
        conferred("gateway", "gateway-http", ENGINES),
        "identity-http",
        StandingTag::Core
    ));
    assert!(!command_reads::<Sealed>(
        kernel_conferred("identity-http", ENGINES),
        "identity-http",
        StandingTag::Core
    ));
    assert!(!command_reads::<Sealed>(
        kernel_conferred("gateway-http", REASSIGNMENTS),
        "gateway-http",
        StandingTag::Core
    ));
}
