//! Optimistic actions: one mutating action's lifecycle from the tap to the
//! server's answer, and the outbox that queues actions taken offline.
//!
//! Every action kind has one [`Policy`]. An `Optimistic` action shows its
//! local effect at once and undoes it visibly when the server refuses; a
//! `ConfirmFirst` action (a decision with no undo) answers at once as in
//! flight and is shown resolved only on the server's confirmation, a refusal
//! returning it to pending with the reason. An [`Action`]'s phase is built
//! only by its own transitions, so a confirm-first action with its effect
//! shown before confirmation cannot be made. Nothing here performs I/O: each
//! event returns the effects a binding performs, as data.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod action;
pub mod kind;
pub mod outbox;

pub use action::{Action, ActionEffect, ActionEvent, ActionPhase, LocalEffect, RollbackReason};
pub use kind::{ActionKind, Policy};
pub use outbox::{
    ActionId, Outbox, OutboxEffect, OutboxEvent, OutboxRefusal, QueueView, QueuedItem, Target,
};
