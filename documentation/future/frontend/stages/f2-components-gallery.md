# F2. Components and gallery

**Goal.** Our components on rune-kit, each with a gallery story per state, scheme and brand, proven headlessly.

**Entry.** F1b closed.

**Specification.** `../architecture/02-rune-integration.md` section 4; `../architecture/03-motion.md`; `../testing/02-headless.md`.

## Wave A — models and components, two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F2-A1 Screen models in core** | core | `crates/app/harness/src/client/**` | Every model a screen reads becomes a plain struct beside the client state machines. No toolkit type |
| **F2-A2 Component port** | template | `extensions/ui/crates/ui-components/src/{badge,button,dialog,empty_state,feedback,icon_button,indicators,layout,list_row,menu,select,text_field,toggle}/**` | Port the 13 components in `extensions/harness/shared/src/components` onto rune-kit; sizes, radii and motion from tokens only |

**Wave gate (L1).** Offline check of core and `extensions/ui`.

## Wave B — rich views, gallery, gates, three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F2-B1 Markdown, diff, code** | template | `extensions/ui/crates/ui-components/src/{markdown,diff,code}/**` | On rune-kit, using its diff view in place of `extensions/harness/shared/src/diff/` |
| **F2-B2 Gallery** | template | `extensions/ui/crates/ui-gallery/**`; `ui.just` recipes `ui-snap` and `ui-tour` (through the integrator) | One story per component per state; variants by scheme and brand; tree assertions per story |
| **F2-B3 Static gates** | template | `scripts/check-raw-metrics.sh`, `scripts/check-motion-tokens.sh` and their exemption lists | G4, G5 (static), each with a self-test |

**Wave gate (L1).** G4, G5; G7 over the stories the wave added.

## Stage gate (L2)

- G4, G5, G7 for the gallery.
- Headless states: every gallery story, light and dark, `systemprompt` and `graphite`, regular size class.

## Exit criteria

1. Stage gate green at one commit.
2. Every model a screen reads is a plain struct in core `crates/app/harness`. No screen is ported while its model lives in a view file.
3. A person has signed the gallery's screenshots; dated line here.

## Debt removed

Raw pixel sizes in the component files (`list_row`, `empty_state`, `select`, `dialog`, `badge`, `feedback`, `menu`, `indicators`, `layout`); `shared/src/motion.rs` millisecond constants; the hand-built diff model.

## Decisions reserved to people

- Visual quality of the gallery.
