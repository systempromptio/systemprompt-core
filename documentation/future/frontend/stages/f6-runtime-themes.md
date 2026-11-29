# F6. Runtime themes and forks

**Goal.** A user theme file and an instance-pinned theme apply without a rebuild or restart, and a fork rebrands by changing `themes/` only.

**Entry.** F5 wave A closed; harness S5 manifest sync and S5-C2b (`BrandDecl` replacing the enum) merged.

Programme wave 16, in parallel with F5. A live switch springs colours (`../architecture/03-motion.md` section 6).

**Specification.** `../architecture/01-theme-source.md` section 3; `../../harness/architecture/03-composition-contract.md` section 8.

## Wave A: three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F6-A1 Runtime theme loading** | template | `extensions/ui/crates/ui-theme/src/runtime/**` | Load a user theme file and an instance-pinned theme through core `resolve` and `validate`; precedence as section 8; live switch without restart; a theme that fails `validate` is refused with its violations |
| **F6-A2 Fork fixture** | template | `extensions/ui/tests/fork-fixture/**` | A fork that changes only `themes/`; G1 to G10 and U1 to U11 run over it on desktop and Android |
| **F6-A3 Fork guide** | template | `extensions/ui/README.md` | How a fork rebrands with data only |

**Wave gate (L1).** Offline check; G7 over the fork fixture's changed states.

## Stage gate (L2)

- The fork fixture passes G1 to G10 and U1 to U11, on desktop and Android.
- Headless states: every state the gallery and the tour list, for the fork fixture's brand, light and dark, regular and compact; and a live switch captured before and after with `--script`.

## Exit criteria

1. Stage gate green at one commit.
2. G9 shows one digest per brand across every artefact.

## Debt removed

Themes compiled in as the only way to rebrand.

## Decisions reserved to people

None beyond the operating model's.
