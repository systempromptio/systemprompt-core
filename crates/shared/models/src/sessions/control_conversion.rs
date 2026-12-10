//! A client's control command as the instance stores it for the device or
//! role that runs the session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::control::{ClientControl, DeviceControl};

impl From<ClientControl> for DeviceControl {
    fn from(control: ClientControl) -> Self {
        match control {
            ClientControl::Steer {
                message_id,
                text,
                context,
                activate,
                agent,
                resume_agent,
            } => Self::Steer {
                message_id,
                text,
                context,
                activate,
                agent,
                resume_agent,
            },
            ClientControl::Cancel => Self::Cancel,
            ClientControl::Answer {
                question_id,
                answers,
            } => Self::Answer {
                question_id,
                answers,
            },
            ClientControl::Permit {
                permission_id,
                reply,
            } => Self::Permit {
                permission_id,
                reply,
            },
            ClientControl::Desk {
                request_id,
                decision,
                text,
            } => Self::Desk {
                request_id,
                decision,
                text,
            },
        }
    }
}
