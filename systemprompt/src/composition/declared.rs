//! Every member's declarations before the profile is applied, and their
//! admission against it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;

use systemprompt_extension::admitted::{AdmittedMember, AdmittedParts, DeclaredCommandParts};
use systemprompt_extension::contribute::ContributionSink;
use systemprompt_extension::{AbsentDependency, Admitted, DeclaredCommands, MemberWithheld};
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::ExtensionsConfig;

#[cfg(feature = "cli")]
use systemprompt_extension::admitted::AdmittedCommand;
#[cfg(feature = "api")]
use systemprompt_extension::admitted::{AdmittedGatewayRoute, AdmittedRouteSet};

use super::admit::{check_conferrals, disabled_members, granted_members, withhold_dependants};
#[cfg(feature = "api")]
use super::http_admission::{
    OAUTH_MEMBER_ID, admit_site_fallback, refuse_bearer_routes_without_oauth,
    withhold_oauth_conditioned,
};
use super::providers::check_providers;
use super::reference::reservations;
#[cfg(feature = "api")]
use super::routes::{
    admit_gateway_route, admit_route_set, check_gateway_overlaps, check_route_conflicts,
};
use super::visibility::check_visibility_seams;
use super::{CompositionError, Standing};

pub(super) struct DeclaredMember {
    pub(super) metadata: systemprompt_extension::ExtensionMetadata,
    pub(super) id: ExtensionId,
    pub(super) standing: Standing,
    pub(super) type_id: TypeId,
    pub(super) sink: ContributionSink,
}

/// Every member's declarations, before the profile is applied.
pub struct Declared {
    pub(super) members: Vec<DeclaredMember>,
    pub(super) withheld: Vec<MemberWithheld>,
    pub(super) removed: Vec<ExtensionId>,
    #[cfg(feature = "cli")]
    pub(super) commands: Vec<AdmittedCommand>,
    #[cfg(feature = "config")]
    pub(super) secrets: systemprompt_config::SecretsSources,
}

impl std::fmt::Debug for Declared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Declared")
            .field(
                "members",
                &self.members.iter().map(|m| &m.id).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

impl Declared {
    #[cfg(feature = "config")]
    #[must_use]
    pub fn secrets_sources(&self) -> systemprompt_config::SecretsSources {
        self.secrets.clone()
    }

    #[must_use]
    pub fn commands(&self) -> DeclaredCommands {
        DeclaredCommands::__from_facade(DeclaredCommandParts {
            #[cfg(feature = "cli")]
            commands: self.commands.clone(),
            #[cfg(feature = "cli")]
            reservations: reservations(),
        })
    }

    pub fn admit(self, extensions: &ExtensionsConfig) -> Result<Admitted, CompositionError> {
        self.admit_with(extensions)
    }

    pub fn admit_unprofiled(self) -> Result<Admitted, CompositionError> {
        self.admit_with(&ExtensionsConfig::default())
    }

    fn admit_with(self, extensions: &ExtensionsConfig) -> Result<Admitted, CompositionError> {
        let (enabled, withheld, mut unadmitted) =
            partition_members(self.members, self.withheld, extensions)?;
        unadmitted.extend(self.removed);
        let mut members = Vec::with_capacity(enabled.len());
        #[cfg(feature = "api")]
        let mut routes = Vec::new();
        #[cfg(feature = "api")]
        let mut gateway_routes = Vec::new();
        #[cfg(feature = "api")]
        let mut site_fallback = None;
        #[cfg(feature = "api")]
        let oauth_composed = enabled
            .iter()
            .any(|member| member.id.as_str() == OAUTH_MEMBER_ID);
        for mut member in enabled {
            #[cfg(feature = "api")]
            {
                let (sets, gateways) = member.sink.take_routes();
                for set in sets {
                    routes.push(admit_route_set(&member, set)?);
                }
                for decl in gateways {
                    gateway_routes.push(admit_gateway_route(&member, decl)?);
                }
                for fallback in member.sink.take_site_fallbacks() {
                    site_fallback = Some(admit_site_fallback(site_fallback, &member, fallback)?);
                }
            }
            members.push(AdmittedMember {
                secret_grants: extensions.secret_grants(&member.id).to_vec(),
                owner: member.id,
                metadata: member.metadata,
                standing: member.standing.tag(),
                sink: member.sink,
            });
        }
        #[cfg(feature = "api")]
        if !oauth_composed {
            withhold_oauth_conditioned(&mut routes);
        }
        #[cfg(feature = "api")]
        check_admitted_routes(&routes, &gateway_routes, oauth_composed)?;
        Ok(Admitted::__from_facade(AdmittedParts {
            members,
            unadmitted,
            withheld,
            reservations: reservations(),
            #[cfg(feature = "api")]
            routes,
            #[cfg(feature = "api")]
            gateway_routes,
            #[cfg(feature = "api")]
            site_fallback,
        }))
    }
}

type Partitioned = (Vec<DeclaredMember>, Vec<MemberWithheld>, Vec<ExtensionId>);

fn partition_members(
    members: Vec<DeclaredMember>,
    mut withheld: Vec<MemberWithheld>,
    extensions: &ExtensionsConfig,
) -> Result<Partitioned, CompositionError> {
    let disabled = disabled_members(&members, &extensions.disabled)?;
    granted_members(&members, extensions)?;
    let (mut enabled, dropped): (Vec<DeclaredMember>, Vec<DeclaredMember>) = members
        .into_iter()
        .partition(|member| !disabled.contains(&member.id));
    let absent = dropped
        .iter()
        .map(|member| (member.type_id, member.id.clone()))
        .collect();
    let mut unadmitted: Vec<ExtensionId> = dropped.iter().map(|member| member.id.clone()).collect();
    let (cascaded, held_back) =
        withhold_dependants(&mut enabled, absent, AbsentDependency::Disabled)?;
    let carried: Vec<_> = held_back
        .iter()
        .zip(&cascaded)
        .map(|(member, record)| (member, &record.dependency))
        .collect();
    check_providers(&enabled, &dropped, &carried)?;
    check_conferrals(&enabled)?;
    check_visibility_seams(&enabled)?;
    drop(carried);
    drop(dropped);
    drop(held_back);
    withheld.extend(cascaded);
    unadmitted.extend(withheld.iter().map(|record| record.owner.clone()));
    Ok((enabled, withheld, unadmitted))
}

#[cfg(feature = "api")]
fn check_admitted_routes(
    routes: &[AdmittedRouteSet],
    gateway_routes: &[AdmittedGatewayRoute],
    oauth_composed: bool,
) -> Result<(), CompositionError> {
    check_route_conflicts(routes)?;
    check_gateway_overlaps(gateway_routes)?;
    if !oauth_composed {
        refuse_bearer_routes_without_oauth(routes, gateway_routes)?;
    }
    Ok(())
}
