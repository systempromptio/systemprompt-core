//! The chat, inbox and documents facts.

use systemprompt_mobile::{PushState, ResolutionOutcome};

use super::drive::Drive;
use super::facts::{Fact, holds, in_order, same};

impl Drive {
    pub(super) fn check_talk(&self, fact: &Fact) -> Result<(), String> {
        match fact {
            Fact::Agents { names } => {
                let state = self.agents.as_ref().ok_or("no agent directory")?.state();
                same(
                    &state
                        .agents
                        .iter()
                        .map(|a| a.name.clone())
                        .collect::<Vec<_>>(),
                    names,
                )
            },
            Fact::Messages { texts } => {
                let state = self.conversation()?.state();
                holds(state.messages.iter().all(|m| m.complete), || {
                    "a message is incomplete".to_owned()
                })?;
                same(
                    &state
                        .messages
                        .iter()
                        .map(|m| m.text.clone())
                        .collect::<Vec<_>>(),
                    texts,
                )
            },
            Fact::ConversationEvents { count } => in_order(
                self.conversation()?.state().events.iter().map(|e| e.seq),
                *count,
            ),
            Fact::Composer {
                text,
                dictated,
                attachments,
            } => {
                let composer = self.conversation()?.state().composer;
                same(&composer.text, text)?;
                same(&composer.dictated, dictated)?;
                same(&composer.attachments.len(), attachments)
            },
            Fact::Attachments { progress } => {
                let held = self.conversation()?.state().composer.attachments;
                same(&held.len(), &progress.len())?;
                held.iter().zip(progress).try_for_each(|(got, want)| {
                    holds(want.holds(&got.progress), || {
                        format!("{:?} is {:?}", got.spec, got.progress)
                    })
                })
            },
            Fact::Sent { texts, attachments } => {
                let sent = self.conversation()?.state().sent;
                same(
                    &sent.iter().map(|s| s.text.clone()).collect::<Vec<_>>(),
                    texts,
                )?;
                same(
                    &sent.iter().map(|s| s.attachments.len()).collect::<Vec<_>>(),
                    attachments,
                )
            },
            Fact::SendFault { fault } => {
                let got = self.conversation()?.state().send_fault;
                let ok = match (fault, &got) {
                    (None, None) => true,
                    (Some(want), Some(got)) => want.holds(got),
                    _ => false,
                };
                holds(ok, || format!("the send fault is {got:?}"))
            },
            Fact::Uploads { count } => same(&self.instance.uploads().len(), count),
            Fact::Pushes { count } => same(&self.instance.pushes().len(), count),
            Fact::LastPush {
                category,
                collapse_key,
            } => {
                let push = self.instance.pushes().pop().ok_or("no push was recorded")?;
                let raised = self
                    .raised
                    .last()
                    .ok_or("nothing was raised")?
                    .clone()
                    .ok_or("the last raise recorded no push")?;
                same(&push, &raised)?;
                same(&push.category, category)?;
                same(&push.collapse_key.as_str(), &collapse_key.as_str())
            },
            Fact::LivePushTokens { count } => same(&self.instance.live_push_tokens(), count),
            Fact::PushRegistered => {
                let push = self.inbox.as_ref().ok_or("no inbox")?.state().push;
                holds(matches!(push, PushState::Registered { .. }), || {
                    format!("{push:?}")
                })
            },
            Fact::Inbox {
                notifications,
                unread,
            } => {
                let state = self.inbox.as_ref().ok_or("no inbox")?.state();
                same(&state.notifications.len(), notifications)?;
                same(&state.unread, unread)
            },
            Fact::Resolved {
                notification,
                destination,
            } => {
                let resolved = self
                    .inbox
                    .as_ref()
                    .ok_or("no inbox")?
                    .state()
                    .resolved
                    .ok_or("nothing resolved")?;
                same(&resolved.notification, notification)?;
                same(
                    &resolved.outcome,
                    &ResolutionOutcome::Leads {
                        destination: destination.destination(),
                    },
                )
            },
            Fact::Document {
                name,
                comments,
                body_nodes,
            } => {
                let state = self.document.as_ref().ok_or("no document")?.state();
                let detail = state.detail.ok_or("the document was not read")?;
                same(&detail.document.name, name)?;
                same(&state.comments.len(), comments)?;
                same(&state.body.map_or(0, |body| body.nodes.len()), body_nodes)
            },
            other => Err(format!("{other:?} has no check")),
        }
    }
}
