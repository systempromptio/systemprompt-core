//! The typed phone calls of `systemprompt-client` against the in-process
//! scripted instance: every call a phone makes after sign-in, the session
//! stream's resume after a drop, a decision another client made first, an
//! attachment refused before any request, and a refused credential.

#[cfg(test)]
mod brain_tests;
#[cfg(test)]
mod calls_tests;
#[cfg(test)]
mod decision_faults_tests;
#[cfg(test)]
mod documents_tests;
#[cfg(test)]
mod drive_manage_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod projection_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod tls_tests;
