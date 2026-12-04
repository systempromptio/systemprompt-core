//! Rule patterns for a directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use crate::config::paths::display_slash;

pub fn inside(dir: &Path) -> String {
    let base = display_slash(dir);
    format!("{}/*", base.trim_end_matches('/'))
}
