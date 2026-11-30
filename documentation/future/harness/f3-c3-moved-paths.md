# F3-C3: plain types moved down to `systemprompt-screens`

Hand-off from the harness session to the theming session. Core lane F3-C3 landed on `future` in `82addc82c9` (2026-11-30). Every item below is re-exported at its old path, so nothing breaks until `ui-views` is rewritten; the rewrite is what lets `ui-views` depend on `systemprompt-screens` alone and build for Android (blocker B1).

Not compiled yet: milestone 1 of `harness.md` is the first build of this.

## Old path to new path

| Old path | New path |
|---|---|
| `systemprompt_engine::store::{AssistantMessage, Attachment, DiffSummary, FinishReason, JsonMap, Message, MessageError, MessageErrorKind, MessagePage, MessageWithParts, NewSession, Part, PartBody, Project, RevertMarker, Role, Session, Todo, TodoPriority, TodoStatus, ToolState, Usage, UserMessage}` | `systemprompt_screens::store::{same names}` |
| `systemprompt_engine::store::{CallId, IdClock, IdError, MessageId, PartId, ProjectId, SessionId, now_ms}` | `systemprompt_screens::store::{same names}` (also `systemprompt_screens::SessionId`) |
| `systemprompt_engine::config::{Action, Rule}` | `systemprompt_screens::config::{Action, Rule}` |
| the engine's permission `wildcard` module | `systemprompt_screens::config::wildcard` |
| `systemprompt_engine::run::{Question, QuestionOption, QuestionAsk}` | `systemprompt_screens::run::{same names}` |
| `systemprompt_engine::run::{Delivery, AttachmentInput, CommandInfo}` | `systemprompt_screens::run::{same names}` |
| `systemprompt_engine::run::{ModelSpec, Protocol}`, and `ModelCost`, `Supports` from the engine's llm module | `systemprompt_screens::run::{ModelSpec, Protocol, ModelCost, Supports}` |
| `systemprompt_engine::run::denied` (`KEY`, `POLICY`, `RULE`, `REJECTED`, `ABORTED`, `REASON`, `FEEDBACK`) | `systemprompt_screens::run::denied` |
| `systemprompt_engine::tools::PermissionRequest` | `systemprompt_screens::tools::PermissionRequest` |
| `systemprompt_harness::client::optimistic::{ActionKind, Policy, ActionId, Target, QueuedItem, QueueView}` | `systemprompt_screens::optimistic::{same names}` |
| `systemprompt_harness::client::core::Phase` | `systemprompt_screens::phase::Phase` (no default fault: write `Phase<E>`) |
| `systemprompt_harness::client::screen::composer::Submission` | `systemprompt_screens::composer::Submission` |
| `systemprompt_harness::client::sign_in::{SignInPath, UpdateOffer}` | `systemprompt_screens::sign_in::{SignInPath, UpdateOffer}` |
| `systemprompt_harness::client::screen::{brain, frame, governance, session_header, sidebar, states, transcript, size_class}::X` | `systemprompt_screens::{same module}::X` (already screens types) |

## Not moved, and what a view reads instead

| Type | Why it stays | A view reads |
|---|---|---|
| `systemprompt_harness::client::sign_in::{SignInState, SignInStep, SignInFault}` | They carry `url::Url`, `semver::Version`, the passkey request, the vault error and the client's certificate refusal | `systemprompt_screens::sign_in::{SignInView, SignInStepKind, SignInFaultKind, InstanceLabel}`; the host calls `SignInState::view()` |
| `systemprompt_device::view::SyncErrorKind` | A device type with nine reporters in core | `systemprompt_screens::governance::SyncFailure`, which the harness already builds from it |
| `Ruleset`, `InvalidRule`, `inside()`, `run::denied::marker()` (engine); `Outbox`, `optimistic::Action`, composer `classify`, `slash_command`, `submit_route` (harness) | Behaviour tied to the engine or to `Fault` | Nothing: the host calls them |

`systemprompt-screens` gained one dependency, `serde_json` (the session model carries JSON maps).
