//! Tests of the knowledge entry surface: the route handlers called directly,
//! the client against the routes over a local socket, the fake client, and
//! the tool definitions.

#[cfg(test)]
mod backend;
#[cfg(test)]
mod client_fake;
#[cfg(test)]
mod client_wire;
#[cfg(test)]
mod routes;
#[cfg(test)]
mod tools;
