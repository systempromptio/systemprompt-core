//! Core's open seams exercised from outside core, as a downstream composition
//! uses them: a host-owned host the gateway attributes only when the instance
//! catalog declares it, carried through sign-in, the manifest and a hook post
//! against the scripted instance; an engine extension whose tool a scripted
//! model calls on the extension's own protocol codec; a harness member
//! registered beside core's members, assembled, enabled and run; a phone
//! feature admitted and refused by the instance's policy; a remote protocol of
//! its own and routines routes under its own paths. No test edits core and
//! none needs a database.

#[cfg(test)]
mod engine_run_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod member_tests;
#[cfg(test)]
mod phone_tests;
#[cfg(test)]
mod remote_tests;
#[cfg(test)]
mod routines_tests;
#[cfg(test)]
mod support;
