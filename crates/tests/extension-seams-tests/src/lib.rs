//! Core's open seams exercised from outside core, as a downstream composition
//! uses them: a host added to the host catalog, an engine extension with its
//! prompt section and protocol codec, a harness member contributing a
//! destination, a settings section and a run executor, a phone feature id, a
//! remote protocol of its own and routines routes under its own paths. No test
//! edits core and none needs a database.

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod member_tests;
#[cfg(test)]
mod remote_tests;
#[cfg(test)]
mod routines_tests;
#[cfg(test)]
mod support;
