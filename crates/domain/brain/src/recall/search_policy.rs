//! [`SearchPolicy`]: the declared knobs the full-text planner
//! ([`super::search_plan`]) decides with, and the second-pass policy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::{QuorumUnit, SearchMatch};

/// How the planner decides what a fact must carry.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchPolicy {
    pub max_df: f64,
    pub quorum: f64,
    pub retry_quorum: f64,
    pub quorum_over: QuorumUnit,
    pub stop_words: Vec<String>,
    pub max_ndoc: u64,
    pub rare_alone_share: f64,
    pub matching: SearchMatch,
}

impl SearchPolicy {
    #[must_use]
    pub const fn new(max_df: f64, quorum: f64) -> Self {
        Self {
            max_df,
            quorum,
            retry_quorum: 0.0,
            quorum_over: QuorumUnit::Groups,
            stop_words: Vec::new(),
            max_ndoc: 0,
            rare_alone_share: 0.0,
            matching: SearchMatch::Rarest,
        }
    }

    #[must_use]
    pub const fn with_matching(mut self, matching: SearchMatch) -> Self {
        self.matching = matching;
        self
    }

    #[must_use]
    pub fn with_stop_words(mut self, words: Vec<String>) -> Self {
        self.stop_words = words;
        self
    }

    #[must_use]
    pub const fn with_max_ndoc(mut self, max_ndoc: u64) -> Self {
        self.max_ndoc = max_ndoc;
        self
    }

    #[must_use]
    pub const fn with_rare_alone_share(mut self, share: f64) -> Self {
        self.rare_alone_share = share;
        self
    }

    pub(super) fn rare_alone(&self, share: f64) -> bool {
        self.rare_alone_share > 0.0 && share <= self.rare_alone_share
    }

    pub(super) const fn within_bound(&self, bound: u64) -> bool {
        self.max_ndoc == 0 || bound <= self.max_ndoc
    }

    #[must_use]
    pub fn retry(&self) -> Option<Self> {
        if self.retry_quorum > 0.0 && self.retry_quorum < self.quorum {
            Some(Self {
                quorum: self.retry_quorum,
                retry_quorum: 0.0,
                ..self.clone()
            })
        } else {
            None
        }
    }

    pub(super) fn is_stop_word(&self, word: &str) -> bool {
        self.stop_words.iter().any(|w| w == word)
    }
}
