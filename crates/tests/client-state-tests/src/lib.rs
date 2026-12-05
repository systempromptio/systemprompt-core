//! The client state machines of `systemprompt-harness` against the
//! in-process scripted instance. Each test drives one scenario of the phone
//! scenario set through a machine's actions and asserts the states it
//! reported and the requests the instance received.

#[cfg(test)]
mod admission_tests;
#[cfg(test)]
mod approvals_queue_tests;
#[cfg(test)]
mod approvals_tests;
#[cfg(test)]
mod chat_actions_tests;
#[cfg(test)]
mod chat_retry_tests;
#[cfg(test)]
mod chat_tests;
#[cfg(test)]
mod documents_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod harness_first_run_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod home_tests;
#[cfg(test)]
mod inbox_tests;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod person_session_tests;
#[cfg(test)]
mod runs_surface_tests;
#[cfg(test)]
mod runs_tests;
#[cfg(test)]
mod sign_in_tests;
