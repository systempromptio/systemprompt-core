# F1b. `ui-theme`

**Goal.** One crate turns `ResolvedTheme` into Rune's `Theme` and `Kit`, and the GPUI shell reads the same source during the port.

**Entry.** F0 and F1a closed.

**Specification.** `../architecture/02-rune-integration.md` section 3.

## Wave A: two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F1b-A1 ui-theme** | template | `extensions/ui/crates/ui-theme/**` | `Theme::from_value` from a flat hex map; every `Kit` field set; `DiffColors`, `SyntaxColors`, `Motion`; embedded fonts; a `Kit` snapshot test per theme and scheme; G8; the `css_linear` comparison to 1e-3; G9 in `--version` |
| **F1b-A2 GPUI on one source** | template | `extensions/harness/theme/**` | `toolkit_colors.rs` reads `ResolvedTheme`; delete `palettes/*.rs` |

**Wave gate (L1).** Offline check of both workspaces; G1 widened to `.rs` under `extensions/ui` and `extensions/harness/theme`.

## Stage gate (L2)

- G8.
- A `Kit` snapshot test per theme and scheme.

## Exit criteria

1. Stage gate green at one commit.
2. The GPUI shell's tour (S2) is unchanged except for the intended colour change.

## Debt removed

`extensions/harness/theme/src/palettes/*.rs`; the two-themes-one-brand mismatch.

## Decisions reserved to people

None beyond the operating model's.

## Landed

On 2026-11-29: template `future` up to `453752b2` (`ui-theme`, G8, the kit snapshots, the GPUI shell on `systemprompt-theme` with its palettes deleted). Still owed: a green hosted run of the template, which failed at `453752b2` on Gates and Mobile.
