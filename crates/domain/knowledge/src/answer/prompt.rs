//! The prompt of a grounded answer, and how its reply is read.
//!
//! The model is told to answer only from the numbered sources, to cite each
//! claim with the number of its source in square brackets, and to reply with
//! [`NOT_FOUND`] alone when the sources do not answer the question. The reply
//! is read back into the cited source numbers, each once, in the order first
//! cited; a number outside the sources is ignored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const NOT_FOUND: &str = "NOT_FOUND";
pub const ANSWER_MAX_TOKENS: u32 = 1024;

const SYSTEM: &str = "You answer questions from an organisation's knowledge base. Use only the numbered sources you are given. Cite every statement with the number of its source in square brackets, like [1] or [2][3]. Never use outside knowledge. If the sources do not answer the question, reply with NOT_FOUND and nothing else.";

/// The two messages of an answer request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerPrompt {
    pub system: String,
    pub user: String,
}

pub fn prompt(question: &str, sources: &str) -> AnswerPrompt {
    AnswerPrompt {
        system: SYSTEM.to_owned(),
        user: format!("Sources:\n\n{sources}\n\nQuestion: {}", question.trim()),
    }
}

pub fn is_not_found(reply: &str) -> bool {
    let trimmed = reply.trim().trim_end_matches('.');
    trimmed.eq_ignore_ascii_case(NOT_FOUND)
}

pub fn cited(reply: &str, sources: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut rest = reply;
    while let Some(open) = rest.find('[') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find(']') else {
            break;
        };
        if let Ok(number) = rest[..close].trim().parse::<usize>()
            && (1..=sources).contains(&number)
            && !out.contains(&number)
        {
            out.push(number);
        }
        rest = &rest[close..];
    }
    out
}
