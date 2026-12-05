# systemprompt-screens

[![Crates.io](https://img.shields.io/crates/v/systemprompt-screens.svg?style=flat-square)](https://crates.io/crates/systemprompt-screens)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-screens?style=flat-square)](https://docs.rs/systemprompt-screens)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Holds the screen models: the plain structs a view reads before it draws, and the states each screen can be drawn in. A model carries ids, enums, counts and instance data, never a sentence and never a toolkit handle. No async runtime, no HTTP client, no SQLite and no engine, so the same views build for the desktop and for Android and iOS.

**Layer**: Shared. Depends only on `chrono`, `thiserror`, `systemprompt-identifiers` and `systemprompt-models`. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.

## Where the models come from

`systemprompt-harness` builds the brain and governance models from the device's accounts and sync status and the brain client, behind its `client` feature, at `systemprompt_harness::client::screen`. A phone builds them from what the instance records. The session read models the screens show are `systemprompt_models::session`.

## Layout

| Module | Contents |
|--------|----------|
| `states` | `ScreenState` and `ScreenStates`: the states a screen is drawn in |
| `brain` | The brain screens: listing, detail, proposals, actions, failures |
| `governance` | An instance's sync line, the fix for a failed sync, instance names |
| `schedules` | The schedules page: each schedule, the change in flight and the page's phase |
| `sign_in` | `SignInView`: the sign-in step, phase and instance as a view draws them |

The screen states of the transcript's history window and tool rows (`systemprompt_models::session::transcript`) are implemented here too.

## Usage

```toml
[dependencies]
systemprompt-screens = "0.88"
```

```rust,ignore
use systemprompt_screens::states::{ScreenState, ScreenStates};
use systemprompt_screens::governance::SyncLine;

fn draw(model: &SyncLine) {
    match model.screen_state() {
        ScreenState::Loading => {},
        _ => {},
    }
}
```
