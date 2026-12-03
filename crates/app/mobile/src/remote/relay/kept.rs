//! What the phone keeps of its paired desktop between connections.
//!
//! A [`KeptDesktop`] is the instance, the desktop's static key the phone pins,
//! the phone's own static key pair, the relay credential that opens its
//! socket and the relay device that credential names. [`DesktopVault`] keeps
//! one; [`MemoryDesktopVault`] keeps it in this process only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::{Mutex, PoisonError};

use systemprompt_identifiers::DeviceId;
use systemprompt_remote::keys::{KeyPair, PublicKey};

use crate::remote::link::LinkFault;

/// One paired desktop and the phone's keys and credential for it.
#[derive(Clone, PartialEq, Eq)]
pub struct KeptDesktop {
    pub instance: String,
    pub desktop_key: PublicKey,
    pub phone_key: KeyPair,
    pub credential: String,
    pub device: Option<DeviceId>,
}

impl fmt::Debug for KeptDesktop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptDesktop")
            .field("instance", &self.instance)
            .field("desktop", &self.desktop_key.fingerprint())
            .finish_non_exhaustive()
    }
}

/// Where the phone keeps its paired desktop.
pub trait DesktopVault: Send + Sync + fmt::Debug {
    fn keep(&self, desktop: &KeptDesktop) -> Result<(), LinkFault>;

    fn open(&self) -> Result<Option<KeptDesktop>, LinkFault>;

    fn forget(&self) -> Result<(), LinkFault>;
}

/// A vault in this process's memory: the pairing ends with the process.
#[derive(Default)]
pub struct MemoryDesktopVault {
    kept: Mutex<Option<KeptDesktop>>,
}

impl fmt::Debug for MemoryDesktopVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoryDesktopVault").finish_non_exhaustive()
    }
}

impl DesktopVault for MemoryDesktopVault {
    fn keep(&self, desktop: &KeptDesktop) -> Result<(), LinkFault> {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(desktop.clone());
        Ok(())
    }

    fn open(&self) -> Result<Option<KeptDesktop>, LinkFault> {
        Ok(self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn forget(&self) -> Result<(), LinkFault> {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}
