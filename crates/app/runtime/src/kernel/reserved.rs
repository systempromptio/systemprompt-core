//! The kernel's own resolution steps over the admitted members.
//!
//! They are the reservation of the types only the kernel inserts, the refusal
//! of a core-only type (the token revocation store, `oauth` alone; the gateway
//! operations, `gateway` alone; the documents kernel work, `documents` alone:
//! the API calls both with the kernel's own resolution; and the issuer of each
//! install conferral the kernel does not issue itself, the provider the
//! handoff's reservation table names alone) provided by any other member, the
//! refusal of a provided conferral issuer the kernel seeds, the refusal of a
//! conferred provide whose row the handoff's reservation table does not give
//! its provider, and the gateway guard set it builds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;
use std::sync::Arc;

use systemprompt_extension::contribute::ProvideEntry;
use systemprompt_extension::reserved::{INSTALL_CONFERRALS, InstallConferral, Reservations};
use systemprompt_extension::{
    AdmittedOwnerReassignments, AudienceResolvers, BuiltState, ConferralDeclarations,
    GatewayGuards, MemberResolved, Resolved, SecretDeclarations, StandingTag,
};
use systemprompt_governance::authz::SubjectProviderSet;
use systemprompt_governance::policy::PolicyCatalog;

use systemprompt_extension::router::{DynDocumentsKernel, DynGatewayOperations};
use systemprompt_models::auth::DynTokenRevocations;

use super::KernelError;

const fn kernel_inserted() -> [TypeId; 11] {
    [
        TypeId::of::<Reservations>(),
        TypeId::of::<Arc<ConferralDeclarations>>(),
        InstallConferral::MemberCipher.issuer_type_id(),
        InstallConferral::ShareTokens.issuer_type_id(),
        InstallConferral::ScopedTokens.issuer_type_id(),
        TypeId::of::<Arc<SecretDeclarations>>(),
        TypeId::of::<Arc<AudienceResolvers>>(),
        TypeId::of::<Arc<AdmittedOwnerReassignments>>(),
        TypeId::of::<Arc<SubjectProviderSet>>(),
        TypeId::of::<Arc<PolicyCatalog>>(),
        TypeId::of::<Arc<GatewayGuards>>(),
    ]
}

pub(super) fn refuse_kernel_types(built: &BuiltState) -> Result<(), KernelError> {
    let reserved = kernel_inserted();
    for member in built.members() {
        let provided = member
            .sink
            .provides()
            .iter()
            .map(|entry| (entry.type_id(), entry.type_name()));
        let slot_built = member
            .sink
            .slots()
            .iter()
            .map(|record| (record.built().type_id(), record.built().type_name()));
        if let Some((_, ty)) = provided
            .chain(slot_built)
            .find(|(id, _)| reserved.contains(id))
        {
            return Err(KernelError::ReservedType {
                owner: member.owner.clone(),
                ty,
            });
        }
    }
    Ok(())
}

const KERNEL_CORE_ONLY: [(TypeId, &str); 3] = [
    (TypeId::of::<DynTokenRevocations>(), "oauth"),
    (TypeId::of::<DynGatewayOperations>(), "gateway"),
    (TypeId::of::<DynDocumentsKernel>(), "documents"),
];

const UNISSUED_PROVIDER: &str = "";

fn core_only_provides(reservations: Reservations) -> Vec<(TypeId, &'static str)> {
    let issuers = INSTALL_CONFERRALS
        .iter()
        .filter(|row| !row.kernel_issued())
        .map(|row: &InstallConferral| {
            (
                row.issuer_type_id(),
                reservations
                    .install_provider(*row)
                    .unwrap_or(UNISSUED_PROVIDER),
            )
        });
    KERNEL_CORE_ONLY.into_iter().chain(issuers).collect()
}

pub(super) fn refuse_core_only_provides(
    built: &BuiltState,
    reservations: Reservations,
) -> Result<(), KernelError> {
    let core_only = core_only_provides(reservations);
    for member in built.members() {
        let open_entries = member
            .sink
            .provides()
            .iter()
            .map(|entry| (entry.type_id(), entry.type_name()));
        let slot_built = member
            .sink
            .slots()
            .iter()
            .map(|record| (record.built().type_id(), record.built().type_name()));
        for (type_id, type_name) in open_entries.chain(slot_built) {
            let Some(&(_, provider)) = core_only.iter().find(|(id, _)| *id == type_id) else {
                continue;
            };
            if member.owner.as_str() != provider || member.standing != StandingTag::Core {
                return Err(KernelError::CoreOnlyProvide {
                    owner: member.owner.clone(),
                    ty: type_name,
                    provider,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn refuse_unlisted_conferrals(
    built: &BuiltState,
    reservations: Reservations,
) -> Result<(), KernelError> {
    for member in built.members() {
        for row in member
            .sink
            .provides()
            .iter()
            .filter_map(ProvideEntry::conferral)
        {
            let listed = reservations
                .conferral(row.as_str())
                .is_some_and(|entry| entry.provider == member.owner.as_str());
            if !listed || member.standing != StandingTag::Core {
                return Err(KernelError::UnlistedConferral {
                    owner: member.owner.clone(),
                    row: row.as_str(),
                });
            }
        }
    }
    Ok(())
}

pub(super) fn refuse_unlisted_core_members(
    built: &BuiltState,
    reservations: Reservations,
) -> Result<(), KernelError> {
    match built.members().find(|member| {
        member.standing == StandingTag::Core && !reservations.is_core_id(member.owner.as_str())
    }) {
        Some(member) => Err(KernelError::UnlistedCoreMember {
            owner: member.owner.clone(),
        }),
        None => Ok(()),
    }
}

pub(super) fn gateway_guards(
    built: &BuiltState,
    r: &Resolved<'_>,
) -> Result<GatewayGuards, KernelError> {
    let mut installed = Vec::new();
    for member in built.members() {
        for factory in member.sink.gateway_guards() {
            let scope = member.scope();
            let guard = factory
                .build(&MemberResolved::within(r, &scope))
                .map_err(|source| KernelError::GatewayGuard {
                    owner: member.owner.clone(),
                    source,
                })?;
            installed.push((member.owner.clone(), guard));
        }
    }
    Ok(GatewayGuards::new(installed))
}
