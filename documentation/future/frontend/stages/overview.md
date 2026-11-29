# Stages: overview

Nine stages: F0, F1a, F1b, F2, F3, F5, F6, F7, F8. There is no F4. Each stage is a set of waves; each wave is a set of lanes on disjoint paths. Roles, lane briefs, hand-off notes, the three validation levels and the decisions reserved to people are those of the harness: [`../../harness/stages/operating-model.md`](../../harness/stages/operating-model.md).

## 1. The stages

| Stage | Outcome | Repositories |
|---|---|---|
| **F0 Foundations and pin** | This set written; `extensions/ui` workspace pinned; hello window on three desktops; headless variance measured; spikes on input methods, screen readers and the preview pane | core (documents), template |
| **F1a Theme source and generated web CSS** | `ThemeDecl`, `resolve`, `validate`, sampler, digest in core (harness S5-C2a); `theme.json` for both brands; `themegen`; every web token file generated | core, template |
| **F1b `ui-theme`** | `Kit` and extensions from `ResolvedTheme`; fonts embedded; the GPUI palette reads the same source | template |
| **F2 Components and gallery** | Components on rune-kit; one gallery story per component and state | template, core (models) |
| **F3 Desktop screens** | Every tour state drawn by Rune; gpui deleted | template |
| **F5 Android on Rune** | A Gradle host over `ui-views`; Compose removed feature by feature | template |
| **F6 Runtime themes and forks** | User and instance-pinned themes, live switch, fork guide | template, core |
| **F7 iOS (gated)** | The same `ui-views` behind a thin Swift host, once the gate opens | template |
| **F8 Close** | G1 to G10 permanent; pin-bump runbook; exemption lists empty or justified | template |

## 2. What depends on what

```
F0 ─┬───────────────► F1b ─► F2 ─► F3 ─► F8
F1a ┘                         │
(F1a starts beside F0)        ├─► F5 ─► F6
                              └─► F7 (gate)
harness S5-C2a ─► F1a wave A (they are the same work)
harness S5 manifest sync, S5-C2b ─► F6
```

| Stage | Needs | May run alongside |
|---|---|---|
| F0 | Nothing | F1a |
| F1a | Core S5-C2a merged, or reached through the inert patch table | F0 |
| F1b | F0, F1a | |
| F2 | F1b | |
| F3 | F2 | F5 |
| F5 | F2 and its entry spike | F3 |
| F6 | F5 wave A; harness S5 manifest sync and S5-C2b | F3 |
| F7 | F2 and its entry gate | anything |
| F8 | F3, F5, F6 | |

## 3. Parallelism at a glance

Before the cap of four open lanes.

| Stage | Wave | Lanes | Notes |
|---|---|---|---|
| F0 | A | 2 | Documents (core); workspace and pin (template) |
| F0 | B | 4 | Three-desktop hello window; headless container and variance; input-method spike; screen-reader and preview spike |
| F1a | A | 1 | Core theme data and functions |
| F1a | B | 3 | Theme files; `themegen`; web token regeneration and gates |
| F1b | A | 2 | `ui-theme`; GPUI bridge to `ResolvedTheme` |
| F2 | A | 2 | Models into core; component port |
| F2 | B | 3 | Markdown, diff, code; gallery; static gates |
| F3 | A to E | 2 each | One wave per screen group |
| F3 | Z | 3 | Motion audit; reduced-motion matrix; deletion |
| F5 | A | 2 | Entry spike, then Gradle host |
| F5 | B, C | 2 to 3 | Sign-in; remaining features |
| F6 | A | 3 | Runtime theme loading; fork fixture; fork guide |
| F8 | A | 2 | Gate permanence; runbook and exemptions |

## 4. Rules

The harness's rules apply unchanged. Two additions:

- **Headless first.** A screen is developed against `just ui-snap` or `just ui-snap-state` (`../testing/02-headless.md` section 5) and its states land with their tree assertions in the same change.
- **One person per wave for looks.** A wave that changes a screen closes with a person's dated signature on its screenshots.
