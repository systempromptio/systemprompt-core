//! The wire crates: the provider wire codecs (`wire`, with `core`) and the
//! remote-control relay wire (`remote_wire`, with `remote-wire`), each read
//! by both ends of its protocol.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "core")]
#[cfg_attr(docsrs, doc(cfg(feature = "core")))]
pub mod wire {
    pub use systemprompt_wire::*;
}

#[cfg(feature = "remote-wire")]
#[cfg_attr(docsrs, doc(cfg(feature = "remote-wire")))]
pub mod remote_wire {
    pub use systemprompt_remote_wire::*;
}
