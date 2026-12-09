//! Unit tests for the 0.73 catalog in `systemprompt-manifest`: the four
//! registries, their serde shapes, `ResolvedCatalog` validation and
//! resolution, the embedded default catalog, the legacy-shape refusal, the
//! bridge profile and the Vertex rate card.

#[cfg(test)]
mod bridge_clients_config;
#[cfg(test)]
mod bridge_gateway_config;
#[cfg(test)]
mod bridge_profile;
#[cfg(test)]
mod catalog_validation;
#[cfg(test)]
mod child_env_vars;
#[cfg(test)]
mod credentials;
#[cfg(test)]
mod credentials_billing;
#[cfg(test)]
mod default_catalog;
#[cfg(test)]
mod deployments_serde;
#[cfg(test)]
mod disabled_provenance;
#[cfg(test)]
mod extension_settings;
#[cfg(test)]
mod external_agent_reserved;
#[cfg(test)]
mod gateway_state;
#[cfg(test)]
mod harness_gateway_config;
#[cfg(test)]
mod legacy_refusal;
#[cfg(test)]
mod marketplace_rings;
#[cfg(test)]
mod profile_interpolation;
#[cfg(test)]
mod provider_settings;
#[cfg(test)]
mod rate_limits_memory_capacity;
#[cfg(test)]
mod resolved_catalog;
#[cfg(test)]
mod resolved_routes;
#[cfg(test)]
mod route_predicates;
#[cfg(test)]
mod secret_grants;
#[cfg(test)]
mod services_interpolation;
#[cfg(test)]
mod strict_config;
#[cfg(test)]
mod vertex_rate_card;
#[cfg(test)]
mod yaml_interpolation;
