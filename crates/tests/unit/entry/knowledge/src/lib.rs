//! Tests of the knowledge entry surface: the route handlers called directly,
//! the client against the routes over a local socket, the fake client, and
//! the tool definitions, the failure mapping, and the store backend over a
//! real database when one is configured.

#[cfg(test)]
mod backend;
#[cfg(test)]
mod client_fake;
#[cfg(test)]
mod client_wire;
#[cfg(test)]
mod failure_mapping;
#[cfg(test)]
mod index_config;
#[cfg(test)]
mod links;
#[cfg(test)]
mod routes;
#[cfg(test)]
mod store_backend;
#[cfg(test)]
mod store_fixture;
#[cfg(test)]
mod store_synopses;
#[cfg(test)]
mod store_vectors;
#[cfg(test)]
mod tools;
