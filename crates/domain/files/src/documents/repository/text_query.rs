//! The any-word form of a web-search query.
//!
//! Its positive words and quoted phrases are joined by `or`, and its
//! exclusions are kept apart so the search can
//! require none of the exclusions while any one positive term matches. At
//! most 32 positive terms and 32 exclusions are kept, in query order.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

const MAX_TERMS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AnyWordForm {
    pub any: String,
    pub none: String,
}

impl AnyWordForm {
    pub(super) fn of(query: &str) -> Self {
        let mut any = Vec::new();
        let mut none = Vec::new();
        let mut chars = query.chars().peekable();
        loop {
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
            if chars.peek().is_none() {
                break;
            }
            let negated = chars.next_if_eq(&'-').is_some();
            let term = if chars.next_if_eq(&'"').is_some() {
                let phrase: String = chars.by_ref().take_while(|c| *c != '"').collect();
                let phrase = phrase.trim().to_owned();
                (!phrase.is_empty()).then(|| format!("\"{phrase}\""))
            } else {
                let word: String = chars
                    .by_ref()
                    .take_while(|c| !c.is_whitespace())
                    .filter(|c| *c != '"')
                    .collect();
                (!word.is_empty()).then_some(word)
            };
            match term {
                Some(term) if negated && none.len() < MAX_TERMS => none.push(format!("-{term}")),
                Some(term)
                    if !negated && any.len() < MAX_TERMS && !term.eq_ignore_ascii_case("or") =>
                {
                    any.push(term);
                },
                _ => {},
            }
        }
        Self {
            any: any.join(" or "),
            none: none.join(" "),
        }
    }
}
