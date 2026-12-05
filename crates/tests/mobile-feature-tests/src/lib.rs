//! The feature surfaces of `systemprompt-mobile` on the host. Each test
//! signs a phone in against the in-process scripted instance, hands the
//! session to an `App`, and drives one slice's exported object through its
//! actions, its snapshot and its change callback. `scenario` runs the phone
//! scenario set kept as data under `scenarios/`.

#[cfg(test)]
mod admission_tests;
#[cfg(test)]
mod approvals_faults_tests;
#[cfg(test)]
mod approvals_tests;
#[cfg(test)]
mod brain_tests;
#[cfg(test)]
mod chat_send_fault_tests;
#[cfg(test)]
mod chat_tests;
#[cfg(test)]
mod documents_manage_tests;
#[cfg(test)]
mod documents_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod governance_tests;
#[cfg(test)]
mod inbox_tests;
#[cfg(test)]
mod preferences_tests;
#[cfg(test)]
mod revocation_tests;
#[cfg(test)]
mod runs_tests;
#[cfg(test)]
mod scenario;
#[cfg(test)]
mod scenario_tests;
