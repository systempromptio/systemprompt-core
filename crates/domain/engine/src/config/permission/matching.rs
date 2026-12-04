//! Rule patterns for a directory. The wildcard match itself is
//! `systemprompt_models::session::rules::wildcard`, re-exported here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

pub use systemprompt_models::session::rules::wildcard;

use crate::config::paths::display_slash;

pub fn inside(dir: &Path) -> String {
    let base = display_slash(dir);
    format!("{}/*", base.trim_end_matches('/'))
}
