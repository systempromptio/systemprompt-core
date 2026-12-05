//! The reservation table a test composition root hands the kernel: the
//! reference table, with every core-standing member it admits listed as a
//! core member id.
//!
//! The kernel refuses a core member its table does not list
//! (`KernelError::UnlistedCoreMember`). A test that admits a probe under core
//! standing is its own composition root, so it hands a table that lists the
//! probe, built through the constructor the facade's root uses, with every
//! other row the reference table's.

use systemprompt::composition::{reservations, CORE_MEMBER_IDS};
use systemprompt_extension::reserved::{
    InstallProvider, ReservationParts, Reservations, INSTALL_CONFERRALS, KERNEL_CLI_PATHS,
    KERNEL_PATHS, KERNEL_SHAPES,
};

pub fn reservations_listing<'a>(core_ids: impl IntoIterator<Item = &'a str>) -> Reservations {
    let reference = reservations();
    let mut unlisted: Vec<&'static str> = Vec::new();
    for id in core_ids {
        if !reference.is_core_id(id) && !unlisted.contains(&id) {
            unlisted.push(Box::leak(id.to_owned().into_boxed_str()));
        }
    }
    if unlisted.is_empty() {
        return reference;
    }
    Reservations::__from_facade(ReservationParts {
        paths: leaked(reference.paths().skip(KERNEL_PATHS.len()).copied()),
        shapes: leaked(reference.shapes().skip(KERNEL_SHAPES.len()).copied()),
        cli: leaked(reference.cli().skip(KERNEL_CLI_PATHS.len()).copied()),
        gateway_prefixes: leaked(reference.gateway_prefixes().copied()),
        conferrals: leaked(reference.conferrals().copied()),
        core_only: leaked(reference.core_only().copied()),
        install_providers: leaked(
            INSTALL_CONFERRALS
                .iter()
                .filter(|row| !row.kernel_issued())
                .filter_map(|&row| {
                    reference
                        .install_provider(row)
                        .map(|provider| InstallProvider { row, provider })
                }),
        ),
        core_ids: leaked(CORE_MEMBER_IDS.iter().copied().chain(unlisted)),
        condition_rows: leaked(reference.condition_rows().copied()),
    })
}

fn leaked<T>(rows: impl Iterator<Item = T>) -> &'static [T] {
    Vec::leak(rows.collect())
}
