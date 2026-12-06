//! The kernel and the CLI registry check the reservation table a handoff
//! carries before using it, and refuse a core-standing member the table does
//! not list; the install-issuer providers come from the table; a kernel row the
//! table lacks confers its value on no one; a command holds the identity plane
//! only when its owner is the stamped core member granted it.

use std::collections::HashSet;
use std::sync::Arc;

use systemprompt::composition::reservations;
use systemprompt_cli::kernel::{CommandRegistry, RegistryError, kernel_commands};
use systemprompt_extension::admitted::{
    AdmittedCommand, AdmittedMember, AdmittedParts, DeclaredCommandParts,
};
use systemprompt_extension::cli::CommandDecl;
use systemprompt_extension::contribute::{ContributionSink, Contributions};
use systemprompt_extension::reserved::{
    ConferralName, GatewayPrefix, ReservationError, ReservationParts, Reservations, SealedConferral,
};
use systemprompt_extension::{
    Admitted, AdmittedOwnerReassignments, DeclaredCommands, ExtensionMetadata, ProvideError,
    Resolved, StandingTag,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_runtime::KernelError;
use systemprompt_traits::{DynConferralIssuer, GitSourceSync};

use crate::cli_probe::ProbeGroup;
use crate::probe::{core_owner, kernel};

const CORE_IDS: &[&str] = &["gateway", "gateway-http"];

const DUPLICATED: &[SealedConferral] = &[
    SealedConferral::new(ConferralName::new("probe-row"), "gateway", "gateway-http"),
    SealedConferral::new(ConferralName::new("probe-row"), "gateway", "gateway-http"),
];

const FOREIGN_HOLDER: &[SealedConferral] = &[SealedConferral::new(
    ConferralName::new("probe-row"),
    "gateway",
    "probe-install",
)];

const FOREIGN_PROVIDER: &[SealedConferral] = &[SealedConferral::new(
    ConferralName::new("probe-row"),
    "probe-install",
    "gateway-http",
)];

const SELF_HELD: &[SealedConferral] = &[SealedConferral::new(
    ConferralName::new("probe-row"),
    "gateway",
    "gateway",
)];

const FOREIGN_PREFIX_OWNER: &[GatewayPrefix] = &[GatewayPrefix::new("probe-install", "/")];

fn table(conferrals: &'static [SealedConferral]) -> Reservations {
    Reservations::__from_facade(ReservationParts {
        conferrals,
        core_ids: CORE_IDS,
        ..ReservationParts::default()
    })
}

pub(crate) fn member(
    id: &'static str,
    standing: StandingTag,
    contribute: impl FnOnce(&mut Contributions<'_>),
) -> AdmittedMember {
    let owner = ExtensionId::new(id);
    let mut sink = ContributionSink::default();
    contribute(&mut Contributions::__new(owner.clone(), &mut sink));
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

pub(crate) fn handoff(members: Vec<AdmittedMember>, reservations: Reservations) -> Admitted {
    Admitted::__from_facade(AdmittedParts {
        reservations,
        members,
        ..AdmittedParts::default()
    })
}

pub(crate) fn kernel_refusal(admitted: &Admitted) -> KernelError {
    kernel()
        .resolve(admitted)
        .expect_err("the kernel refuses the handoff")
}

#[test]
fn the_reference_table_passes_the_handoff_check_with_unique_row_names() {
    let table = reservations()
        .checked()
        .expect("the reference table is well formed");
    let rows: Vec<&str> = table.conferrals().map(|entry| entry.row).collect();
    let unique: HashSet<&str> = rows.iter().copied().collect();
    assert_eq!(
        unique.len(),
        rows.len(),
        "a conferral row name is listed twice"
    );
}

#[test]
fn a_duplicate_conferral_row_is_refused() {
    assert_eq!(
        table(DUPLICATED).checked().err(),
        Some(ReservationError::DuplicateConferralRow("probe-row"))
    );
}

#[test]
fn a_holder_that_is_not_a_core_id_is_refused() {
    assert_eq!(
        table(FOREIGN_HOLDER).checked().err(),
        Some(ReservationError::ConferralOwnerNotCore {
            row: "probe-row",
            id: "probe-install"
        })
    );
}

#[test]
fn a_provider_that_is_not_a_core_id_is_refused() {
    assert_eq!(
        table(FOREIGN_PROVIDER).checked().err(),
        Some(ReservationError::ConferralOwnerNotCore {
            row: "probe-row",
            id: "probe-install"
        })
    );
}

#[test]
fn a_row_whose_provider_is_its_holder_is_refused() {
    assert_eq!(
        table(SELF_HELD).checked().err(),
        Some(ReservationError::ConferralSelfHeld("probe-row"))
    );
}

#[test]
fn a_gateway_prefix_held_by_a_non_core_id_is_refused_at_the_handoff() {
    let foreign = Reservations::__from_facade(ReservationParts {
        gateway_prefixes: FOREIGN_PREFIX_OWNER,
        core_ids: CORE_IDS,
        ..ReservationParts::default()
    });
    let refused = ReservationError::GatewayPrefixOwnerNotCore {
        prefix: "/",
        id: "probe-install",
    };
    assert_eq!(foreign.checked().err(), Some(refused));
    let error = kernel_refusal(&handoff(Vec::new(), foreign));
    assert!(
        matches!(error, KernelError::Reservations(found) if found == refused),
        "{error:?}"
    );
}

#[test]
fn the_kernel_refuses_a_malformed_table() {
    let error = kernel_refusal(&handoff(Vec::new(), table(DUPLICATED)));
    assert!(
        matches!(
            error,
            KernelError::Reservations(ReservationError::DuplicateConferralRow("probe-row"))
        ),
        "{error:?}"
    );
}

#[test]
fn the_cli_registry_refuses_a_malformed_table() {
    let declared = DeclaredCommands::__from_facade(DeclaredCommandParts {
        commands: Vec::new(),
        reservations: table(SELF_HELD),
    });
    let error = CommandRegistry::build(&declared, &kernel_commands())
        .expect_err("the registry refuses the table");
    assert!(
        matches!(
            error,
            RegistryError::Reservations(ReservationError::ConferralSelfHeld("probe-row"))
        ),
        "{error:?}"
    );
}

#[test]
fn a_core_standing_member_the_table_does_not_list_is_refused() {
    let forged = member("probe-core", StandingTag::Core, |_| {});
    let error = kernel_refusal(&handoff(vec![forged], reservations()));
    assert!(
        matches!(&error, KernelError::UnlistedCoreMember { owner } if owner.as_str() == "probe-core"),
        "{error:?}"
    );
}

#[test]
fn an_install_issuer_provided_by_another_core_member_is_refused() {
    let forged = member("agent-http", StandingTag::Core, |c| {
        c.provide(
            |_: &Resolved<'_>| -> Result<DynConferralIssuer<dyn GitSourceSync>, ProvideError> {
                Err(ProvideError::Withheld)
            },
        );
    });
    let error = kernel_refusal(&handoff(vec![forged], reservations()));
    assert!(
        matches!(
            &error,
            KernelError::CoreOnlyProvide { owner, provider, .. }
                if owner.as_str() == "agent-http" && *provider == "managed_resources"
        ),
        "{error:?}"
    );
}

#[test]
fn a_kernel_row_the_table_lacks_confers_its_value_on_no_one() {
    let mut kernel = kernel();
    kernel
        .resolve(&handoff(Vec::new(), Reservations::default()))
        .expect("an empty handoff resolves");
    let state = kernel.state();
    assert!(state.is_sealed::<Arc<AdmittedOwnerReassignments>>());
    assert!(
        state
            .conferral_of::<Arc<AdmittedOwnerReassignments>>()
            .is_none()
    );
}

#[test]
fn a_command_of_an_install_or_a_non_identity_core_member_holds_no_identity_plane() {
    for owner in ["probe-install", "cloud"] {
        let declared = DeclaredCommands::__from_facade(DeclaredCommandParts {
            reservations: reservations(),
            commands: vec![AdmittedCommand {
                owner: ExtensionId::new(owner),
                core: core_owner(owner),
                decl: CommandDecl::group::<ProbeGroup>(),
            }],
        });
        let registry = CommandRegistry::build(&declared, &kernel_commands())
            .expect("an unreserved group registers");
        let matches = systemprompt_cli::args::command(&registry)
            .expect("the group attaches")
            .try_get_matches_from(["systemprompt", "probe-tools", "status"])
            .expect("the command parses");
        let resolved = registry
            .resolve(&matches)
            .expect("the command resolves")
            .expect("the command is a contributed command");
        assert!(!resolved.identity_plane, "{owner}");
    }
}
