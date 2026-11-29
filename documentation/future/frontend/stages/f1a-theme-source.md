# F1a. Theme source and generated web CSS

**Goal.** One OKLCH declaration per brand, resolved and validated in core, generates every web token file. No Rune code.

**Entry.** Starts beside F0. Wave B needs core S5-C2a merged, or reached through the inert patch table, and the accent and font ruling (given on 2026-11-29: F-D8, F-D9).

**Specification.** `../architecture/01-theme-source.md`; `../../harness/architecture/03-composition-contract.md` section 8.

## Wave A: core, one lane (harness S5-C2a)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F1a-A1 ThemeDecl data and validation** | core | `crates/app/harness/src/theme/**` (inside `systemprompt-harness`'s `device` data); its tests in the test workspace | `ThemeDecl` with `schemars` schema; `resolve` (port of `systemprompt_palette.py`); `validate` with the contrast pair table, moving `contrast_ratio`, `AA_TEXT`, `AA_LARGE`; `spring_css_linear`; `digest`; G3's unit test |

On 2026-11-29 the module moved out of `systemprompt-harness` into its own crate, `systemprompt-theme` at `crates/shared/theme` (second tranche, wave 1, lane C1), with its tests at `crates/tests/unit/shared/theme`.

**Wave gate (L1).** Offline check of core; the closure gate shows no toolkit, GPU or font crate in `systemprompt-harness`.

## Wave B: template, three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F1a-B1 Theme files** | template | `extensions/ui/themes/**` | `theme.json` for `systemprompt` and `graphite`, fonts and icons; the generated schema |
| **F1a-B2 themegen** | template | `extensions/ui/tools/themegen/**`; `extensions/ui/generated/**` | Generator and `--check` (G2); Android host colours and the iOS asset catalogue into `generated/` |
| **F1a-B3 Web tokens and gates** | template | `storage/files/css/admin/01-tokens-*.css`; `storage/files/css/core/{tokens,variables,page-tokens}.css`; `services/web/config/theme.yaml`; `tests/unit/web/src/frontend_standards.rs`; `scripts/check-colour-literals.sh`; `extensions/mobile/ios/Design/BrandPalette.swift`, `ios/Tests/BrandPaletteTests.swift` (deleted) | Regenerate every token file with header and digest; dark admin scheme; drop colour and font keys from `theme.yaml`; the generated-header rule; G1 for `.css` and `.swift`; G9 for web; delete the iOS placeholder palette |

**Wave gate (L1).** G1, G2, G9 (web); offline check.

## Stage gate (L2)

- G2, G3, G9 for web.
- `tests/unit/web/src/frontend_standards.rs` passes with the generated-header rule.
- Render-diff shows only the intended colour change.

## Exit criteria

1. Stage gate green at one commit.
2. Changing the accent in `themes/systemprompt/theme.json` and regenerating changes the admin CSS; lowering one text lightness under 4.5 contrast fails G3 naming the pair.
3. A person has looked at the admin console and the public site in both schemes; dated line here.

## Debt removed

`systemprompt_palette.py`; hand-typed HSL in `core/variables.css` and `core/tokens.css`; colour and font keys in `theme.yaml`; the admin CSS being light only; the iOS placeholder palette.

## Decisions reserved to people

- The canonical accent and the font pair: decided on 2026-11-29 (F-D8, F-D9).
- White text on the orange accent: decided on 2026-11-29 (F-D12, was F-O5).

## Landed

On 2026-11-29: core `future` `85ce9a01f1` (`systemprompt-theme`); template `future` up to `453752b2` (theme files, `themegen`, generated web tokens, G1, G2, G4, G5, G6, G9). Still owed: a green hosted run of the template (the run of `453752b2` failed on Gates and Mobile; see the README status) and the iOS build of the generated colours on a Mac.
