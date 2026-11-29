//! The contract types more than one feature slice reports, declared once
//! for whichever of those slices are built.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod manifest {
    use systemprompt_models::bridge::manifest::PhoneFeature;

    #[uniffi::remote(Enum)]
    pub enum PhoneFeature {
        Chat,
        Runs,
        Approvals,
        Inbox,
        Documents,
        Preferences,
        Attachments,
        Dictation,
    }
}

#[cfg(any(feature = "runs", feature = "approvals"))]
mod sessions {
    use systemprompt_identifiers::DeviceId;
    use systemprompt_models::sessions::{ExecutionMode, SessionProvenance};

    #[uniffi::remote(Enum)]
    pub enum ExecutionMode {
        Unrestricted,
        Sandboxed,
        Remote,
    }

    #[uniffi::remote(Enum)]
    pub enum SessionProvenance {
        Instance,
        Device { device_id: DeviceId },
    }
}

#[cfg(any(feature = "inbox", feature = "documents"))]
mod notifications {
    use systemprompt_models::notifications::Attention;

    #[uniffi::remote(Enum)]
    pub enum Attention {
        Silent,
        Agent,
        Human,
    }
}
