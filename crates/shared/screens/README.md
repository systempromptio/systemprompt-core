# systemprompt-screens

[![Crates.io](https://img.shields.io/crates/v/systemprompt-screens.svg?style=flat-square)](https://crates.io/crates/systemprompt-screens)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-screens?style=flat-square)](https://docs.rs/systemprompt-screens)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Holds the screen models: the plain structs a view reads before it draws, and the states each screen can be drawn in. A model carries ids, enums, counts and instance data, never a sentence and never a toolkit handle. No async runtime, no HTTP client, no SQLite and no engine, so the same views build for the desktop and for Android and iOS.

**Layer**: Shared. Depends only on `chrono`, `serde`, `thiserror`, `systemprompt-identifiers` and `systemprompt-models`. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.

## Where the models come from

`systemprompt-harness` builds these models from the engine store, the device's accounts and sync status and the brain client, behind its `client-screens` feature, and re-exports this crate at `systemprompt_harness::client::screen`. A phone builds them from what the instance records.

## Layout

| Module | Contents |
|--------|----------|
| `states` | `ScreenState` and `ScreenStates`: the states a screen is drawn in |
| `size_class` | `SizeClass` and its breakpoints |
| `window_restore` | The saved window geometry |
| `frame` | The root view and title bar models |
| `session_header` | `HeaderState`, `SessionHeader`, `RunPhase`, `ChangeSummary` |
| `sidebar` | `SidebarModel`, its rows and empty states, day buckets |
| `transcript` | A tool call's row and todo lines |
| `diff` | A patch parsed into files, hunks and lines |
| `brain` | The brain screens: listing, detail, proposals, actions, failures |
| `governance` | An instance's sync line, the fix for a failed sync, instance names |

## Usage

```toml
[dependencies]
systemprompt-screens = "0.87"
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
