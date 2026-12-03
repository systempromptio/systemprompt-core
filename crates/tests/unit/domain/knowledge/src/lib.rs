//! Unit tests for the systemprompt-knowledge crate, through its public API.
//!
//! - access: the inheritance rule, the closure, the caller's level
//! - properties: the property schema of a space and the values of a variant
//! - basics: language codes, the content hash, input checks and the schema
//! - ingest, search, answer, assets: the index, retrieval, answers and files

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod answer_extras_tests;
#[cfg(test)]
mod answer_tests;
#[cfg(test)]
mod assets_tests;
#[cfg(test)]
mod basics_tests;
#[cfg(test)]
mod ingest_tests;
#[cfg(test)]
mod properties_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod synopsis_index_tests;
