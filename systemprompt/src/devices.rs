//! The device crates, composed into a binary on a user's machine or phone and
//! never into an instance: one `device-*` feature each, so a desktop or phone
//! shell names one dependency.
//!
//! None of them is part of `full` or `runtime`. The remote-control protocol is
//! `remote_protocol`, over the relay wire at the facade root's `remote_wire`,
//! beside the `remote` runtime of the `remote-runtime` feature.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "device")]
#[cfg_attr(docsrs, doc(cfg(feature = "device")))]
pub use systemprompt_device as device;

#[cfg(feature = "device-engine")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-engine")))]
pub use systemprompt_engine as engine;

#[cfg(feature = "device-drive")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-drive")))]
pub use systemprompt_drive as drive;

#[cfg(feature = "device-harness")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-harness")))]
pub use systemprompt_harness as harness;

#[cfg(feature = "device-routines")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-routines")))]
pub use systemprompt_routines as routines;

#[cfg(feature = "device-remote")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-remote")))]
pub use systemprompt_remote as remote_protocol;

#[cfg(feature = "device-screens")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-screens")))]
pub use systemprompt_screens as screens;

#[cfg(feature = "device-mobile")]
#[cfg_attr(docsrs, doc(cfg(feature = "device-mobile")))]
pub use systemprompt_mobile as mobile;

#[cfg(feature = "harness-client")]
#[cfg_attr(docsrs, doc(cfg(feature = "harness-client")))]
pub mod harness_client {
    pub use systemprompt_harness::client::*;
}
