# systemprompt-screens

[![Crates.io](https://img.shields.io/crates/v/systemprompt-screens.svg?style=flat-square)](https://crates.io/crates/systemprompt-screens)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-screens?style=flat-square)](https://docs.rs/systemprompt-screens)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Holds the screen models: the plain structs a view reads before it draws, and the states each screen can be drawn in. A model carries ids, enums, counts and instance data, never a sentence and never a toolkit handle. No async runtime, no HTTP client, no SQLite and no engine, so the same views build for the desktop and for Android and iOS.

**Layer**: Shared. Depends only on `chrono`, `serde`, `thiserror`, `systemprompt-identifiers` and `systemprompt-models`. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.

## Where the models come from

`systemprompt-harness` builds these models from the engine store, the device's accounts and sync status and the brain client, behind its `client` feature (and `composition` for the engine store's), and re-exports this crate at `systemprompt_harness::client::screen`. A phone builds them from what the instance records.

The plain types the engine and the client machines publish also live here, so a view names them without linking either: `systemprompt-engine` re-exports `store`, `config`, `run` and `tools` at `systemprompt_engine::{store, config, run, tools}`, and `systemprompt-harness` re-exports `optimistic`, `phase` (as `client::core::Phase`, whose fault defaults to the client `Fault`), `composer` and the sign-in path and update offer at their old paths. `SignInState::view()` reduces the sign-in machine's state to `sign_in::SignInView`.

## Layout

| Module | Contents |
|--------|----------|
| `states` | `ScreenState` and `ScreenStates`: the states a screen is drawn in |
| `size_class` | `SizeClass` and its breakpoints |
| `window_restore` | The saved window geometry |
| `frame` | The root view and title bar models |
| `session_header` | `HeaderState`, `SessionHeader`, `RunPhase`, `ChangeSummary` |
| `sidebar` | `SidebarModel`, its rows and empty states, day buckets |
| `transcript` | A tool call's row and todo lines, and the functions that read them from a `ToolState` (`summarize`, `metadata`, `metadata_text`, `output`, `exit_code`, `child_session`, `todos`, `todo_progress`) |
| `diff` | A patch parsed into files, hunks and lines |
| `brain` | The brain screens: listing, detail, proposals, actions, failures |
| `governance` | An instance's sync line, the fix for a failed sync, instance names |
| `store` | The session model: messages, parts, tool states, sessions, todos, token usage, `JsonMap` and the engine ids |
| `config` | Permission `Action` and `Rule`, and the wildcard a rule matches by |
| `run` | Questions, `Delivery`, `AttachmentInput`, `CommandInfo`, `ModelSpec` and `Protocol`, and the `denied` marker keys |
| `tools` | `PermissionRequest`: what a tool asks the permission layer |
| `composer` | `Submission`: a prompt as the composer submits it |
| `optimistic` | `ActionKind`, its `Policy`, and the offline queue as `QueueView` |
| `phase` | `Phase`: the domain phase a client machine reports |
| `sign_in` | `SignInView`: the sign-in step, phase and instance as a view draws them |

## Usage

```toml
[dependencies]
systemprompt-screens = "0.88"
```

```rust,ignore
use systemprompt_screens::states::{ScreenState, ScreenStates};
use systemprompt_screens::sidebar::SidebarModel;

fn draw(model: &SidebarModel) {
    match model.screen_state() {
        ScreenState::Loading => {},
        _ => {},
    }
}
```
