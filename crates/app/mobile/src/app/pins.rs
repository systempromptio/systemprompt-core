//! The pinned manifest keys of a phone: public, so each is a plain owner-only
//! file in the app container, one per instance, not a keystore item.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_device::client::ManifestKey;
use systemprompt_device::secure::{ensure_private_dir, read_optional, write_private};
use systemprompt_harness::client::sign_in::{KeyPins, PinError};

const EXTENSION: &str = "pin";

#[derive(Debug)]
pub(crate) struct FilePins {
    directory: PathBuf,
}

impl FilePins {
    pub(crate) const fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn file(&self, instance: &str) -> PathBuf {
        let mut name = String::with_capacity(instance.len() * 2 + 4);
        for byte in instance.as_bytes() {
            name.push_str(&format!("{byte:02x}"));
        }
        self.directory
            .join(Path::new(&name).with_extension(EXTENSION))
    }
}

impl KeyPins for FilePins {
    fn pinned(&self, instance: &str) -> Result<Option<ManifestKey>, PinError> {
        let Some(kept) = read_optional(&self.file(instance)).map_err(|error| {
            tracing::warn!(%error, "a pinned manifest key could not be read");
            PinError::Unreadable
        })?
        else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&kept).map_err(|_not_text| PinError::Unreadable)?;
        ManifestKey::from_base64(text.trim())
            .map(Some)
            .map_err(|_not_a_key| PinError::Unreadable)
    }

    fn pin(&self, instance: &str, key: &ManifestKey) -> Result<(), PinError> {
        ensure_private_dir(&self.directory)
            .and_then(|()| write_private(&self.file(instance), key.to_base64().as_bytes()))
            .map_err(|error| {
                tracing::warn!(%error, "a manifest key could not be pinned");
                PinError::Write
            })
    }
}
