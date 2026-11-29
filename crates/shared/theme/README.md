# systemprompt-theme

[![Crates.io](https://img.shields.io/crates/v/systemprompt-theme.svg?style=flat-square)](https://crates.io/crates/systemprompt-theme)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-theme?style=flat-square)](https://docs.rs/systemprompt-theme)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Holds a brand's theme as data, read from JSON and authored in OKLCH, and the pure functions over it. No window toolkit, no I/O and no other workspace crate, so a generator or a client links it alone.

**Layer**: Shared. Depends only on `serde`, `serde_json`, `schemars`, `sha2` and `thiserror`. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.

## What it guarantees

A theme that resolves has every role set in both schemes, no reference cycle and every colour inside the sRGB gamut. `validate` names each contrast pair that falls short: 4.5:1 for text, 3:1 for large text, icons, borders and focus.

## Layout

| Module | Contents |
|--------|----------|
| `decl` | `ThemeDecl`: ramps, light and dark role schemes, type, space, radius, elevation, motion, glyphs, metrics |
| `roles` | The closed role sets and `Role` |
| `names` | `ThemeId`, `RampName`, `CssVar` |
| `color` | `Oklch`, `Rgba`, `contrast_ratio`, `AA_TEXT`, `AA_LARGE` |
| `resolve` | `resolve` to `ResolvedTheme` |
| `validate` | `contrast_pairs`, `measure`, `validate` |
| `spring` | `spring_css_linear`, a CSS `linear()` easing sampled from a spring |
| `digest` | `canonical_json`, `digest` (SHA-256), `theme_schema` |
| `error` | `ResolveError` and where it points |

## Usage

```toml
[dependencies]
systemprompt-theme = "0.87"
```

```rust,ignore
use systemprompt_theme::{ThemeDecl, resolve, validate};

let decl: ThemeDecl = serde_json::from_str(&source)?;
let theme = resolve(&decl)?;
for violation in validate(&theme) {
    eprintln!("{violation}");
}
```
