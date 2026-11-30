# Changelog

## Unreleased

### Added

- `store`, `config`, `run` and `tools`: the engine's plain types (the session model, permission rules, questions, delivery, attachments, slash commands, models on offer, the `denied` keys and `PermissionRequest`) moved here from `systemprompt-engine`, which re-exports them at their old paths.
- `optimistic`, `phase` and `composer`: `ActionKind`, `Policy`, `ActionId`, `Target`, `QueuedItem`, `QueueView`, `Phase` and `Submission` moved here from `systemprompt-harness`, which re-exports them at their old paths. `Phase::map_fault` turns a phase's fault into another type.
- `sign_in`: `SignInView`, `SignInStepKind`, `SignInFaultKind` and `InstanceLabel`, the sign-in state a view draws, with `SignInPath` and `UpdateOffer` moved from `systemprompt-harness`.
- Depends on `serde_json`, for the JSON maps the session model carries.
