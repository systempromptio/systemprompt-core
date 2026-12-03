//! The limits an upload is held to, and the typed refusal of each.
//!
//! An upload is refused when it is empty, larger than the instance allows, or
//! when its name is empty, too long or carries a path. The defaults are
//! dynbrain's: 25 MiB a file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const DEFAULT_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_NAME_CHARS: usize = 255;

/// The limits of one instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetLimits {
    pub max_bytes: u64,
}

impl Default for AssetLimits {
    fn default() -> Self {
        Self {
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }
}

/// Why an upload was refused before it was stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AssetRefusal {
    #[error("the file is empty")]
    Empty,
    #[error("the file is {size} bytes; the limit is {limit}")]
    TooLarge { size: u64, limit: u64 },
    #[error("the file name is empty")]
    NoName,
    #[error("the file name is longer than {MAX_NAME_CHARS} characters")]
    NameTooLong,
    #[error("the file name may not hold a path")]
    NameHasPath,
}

impl AssetLimits {
    pub fn check(&self, name: &str, size: u64) -> Result<(), AssetRefusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AssetRefusal::NoName);
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(AssetRefusal::NameTooLong);
        }
        if name.contains(['/', '\\', '\0']) || name == "." || name == ".." {
            return Err(AssetRefusal::NameHasPath);
        }
        if size == 0 {
            return Err(AssetRefusal::Empty);
        }
        if size > self.max_bytes {
            return Err(AssetRefusal::TooLarge {
                size,
                limit: self.max_bytes,
            });
        }
        Ok(())
    }
}
