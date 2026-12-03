//! Answers grounded in the knowledge base, with citations.
//!
//! [`service::Answerer`] searches inside the reader's access, numbers the hits
//! as sources ([`context`]), asks the model through the
//! [`service::AnswerWriter`] port with the [`prompt`] that demands citations,
//! and refuses with [`service::KnowledgeAnswer::NotFound`] when nothing was
//! found or the model says the sources do not answer. [`rerank`] and
//! [`confidence`] are the cross-encoder port and its verdict, and [`synopsis`]
//! the embedding context and its prompt.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod confidence;
pub mod context;
pub mod prompt;
pub mod rerank;
pub mod service;
pub mod synopsis;
