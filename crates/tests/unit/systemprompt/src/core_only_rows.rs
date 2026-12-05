//! The core-only types are rows of the reservation table the composition
//! hands the kernel: the handoff check refuses a row whose provider is not a
//! core id, a type listed twice and a type the kernel does not list, and the
//! kernel refuses a core-only type from every member but the provider the
//! table names; a type the table gives no provider is refused from everyone.

use systemprompt::composition::reservations;
use systemprompt_extension::reserved::{
    CoreOnlyType, ReservationError, ReservationParts, Reservations,
};
use systemprompt_extension::router::DynGatewayOperations;
use systemprompt_extension::{ProvideError, Resolved, StandingTag};
use systemprompt_runtime::KernelError;

use crate::handoff_checks::{handoff, kernel_refusal, member};

const CORE_IDS: &[&str] = &["gateway", "agent-http"];

const FOREIGN_PROVIDER: &[CoreOnlyType] =
    &[CoreOnlyType::of::<DynGatewayOperations>("probe-install")];

const LISTED_TWICE: &[CoreOnlyType] = &[
    CoreOnlyType::of::<DynGatewayOperations>("gateway"),
    CoreOnlyType::of::<DynGatewayOperations>("agent-http"),
];

const UNLISTED_TYPE: &[CoreOnlyType] = &[CoreOnlyType::of::<String>("gateway")];

const HELD_BY_AGENT_HTTP: &[CoreOnlyType] =
    &[CoreOnlyType::of::<DynGatewayOperations>("agent-http")];

fn table(core_only: &'static [CoreOnlyType]) -> Reservations {
    Reservations::__from_facade(ReservationParts {
        core_only,
        core_ids: CORE_IDS,
        ..ReservationParts::default()
    })
}

fn gateway_operations(_: &Resolved<'_>) -> Result<DynGatewayOperations, ProvideError> {
    Err(ProvideError::Withheld)
}

#[test]
fn the_reference_table_lists_each_core_only_type_once_under_a_core_provider() {
    let table = reservations()
        .checked()
        .expect("the reference table is well formed");
    let providers: Vec<&str> = table.core_only().map(|row| row.provider).collect();
    assert_eq!(providers, ["oauth", "gateway", "documents"]);
}

#[test]
fn a_core_only_row_naming_a_non_core_provider_is_refused_at_the_handoff() {
    let refused = ReservationError::CoreOnlyProviderNotCore {
        ty: std::any::type_name::<DynGatewayOperations>(),
        id: "probe-install",
    };
    assert_eq!(table(FOREIGN_PROVIDER).checked().err(), Some(refused));
    let error = kernel_refusal(&handoff(Vec::new(), table(FOREIGN_PROVIDER)));
    assert!(
        matches!(error, KernelError::Reservations(found) if found == refused),
        "{error:?}"
    );
}

#[test]
fn a_core_only_type_listed_twice_is_refused() {
    assert_eq!(
        table(LISTED_TWICE).checked().err(),
        Some(ReservationError::DuplicateCoreOnlyType(
            std::any::type_name::<DynGatewayOperations>()
        ))
    );
}

#[test]
fn a_core_member_the_table_does_not_name_cannot_provide_a_core_only_type() {
    let forged = member("agent-http", StandingTag::Core, |c| {
        c.provide_sealed(gateway_operations);
    });
    let error = kernel_refusal(&handoff(vec![forged], reservations()));
    assert!(
        matches!(
            &error,
            KernelError::CoreOnlyProvide { owner, provider, .. }
                if owner.as_str() == "agent-http" && *provider == "gateway"
        ),
        "{error:?}"
    );
}

#[test]
fn a_core_only_row_naming_a_type_the_kernel_does_not_list_is_refused() {
    assert_eq!(
        table(UNLISTED_TYPE).checked().err(),
        Some(ReservationError::UnlistedCoreOnlyType(
            std::any::type_name::<String>()
        ))
    );
}

fn refused_with_no_provider(id: &'static str, standing: StandingTag) {
    let candidate = member(id, standing, |c| {
        c.provide_sealed(gateway_operations);
    });
    let error = kernel_refusal(&handoff(vec![candidate], table(&[])));
    assert!(
        matches!(
            &error,
            KernelError::CoreOnlyProvide { owner, provider, .. }
                if owner.as_str() == id && provider.is_empty()
        ),
        "{error:?}"
    );
}

#[test]
fn a_core_member_cannot_provide_a_core_only_type_the_table_gives_no_provider() {
    refused_with_no_provider("gateway", StandingTag::Core);
}

#[test]
fn an_install_cannot_provide_a_core_only_type_the_table_gives_no_provider() {
    refused_with_no_provider("probe-install", StandingTag::Install);
}

#[test]
fn the_reference_table_admits_its_named_gateway_provider() {
    let listed = member("gateway", StandingTag::Core, |c| {
        c.provide_sealed(gateway_operations);
    });
    let result = crate::probe::kernel().resolve(&handoff(vec![listed], reservations()));
    assert!(
        !matches!(result, Err(KernelError::CoreOnlyProvide { .. })),
        "the reference table names gateway as the provider"
    );
}

#[test]
fn the_kernel_reads_the_provider_from_the_table_it_is_handed() {
    let listed = member("agent-http", StandingTag::Core, |c| {
        c.provide_sealed(gateway_operations);
    });
    let mut kernel = crate::probe::kernel();
    if let Err(error) = kernel.resolve(&handoff(vec![listed], table(HELD_BY_AGENT_HTTP))) {
        assert!(
            !matches!(error, KernelError::CoreOnlyProvide { .. }),
            "the table names agent-http as the provider: {error:?}"
        );
    }
}
