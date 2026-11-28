//! The client state machines of `systemprompt-harness` against the
//! in-process scripted instance. Each test drives one scenario of the phone
//! scenario set through a machine's actions and asserts the states it
//! reported and the requests the instance received.

#[cfg(test)]
mod approvals_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod sign_in_tests;
