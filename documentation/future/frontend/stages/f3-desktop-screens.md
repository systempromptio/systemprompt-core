# F3. Desktop screens

**Goal.** Every desktop tour state is drawn by Rune and proven headlessly; then gpui is deleted.

**Entry.** F2 closed.

**Specification.** `../architecture/02-rune-integration.md`; `../testing/02-headless.md`; the tour list `extensions/harness/tests/tour/states.txt` (58 rows, 30 manual today).

Waves follow the screen groups of the tour. Tour row numbers are those of `states.txt`; rows the integrator finds in no group are assigned to the nearest wave in its brief. The terminal and preview (23, 24) and parallel sessions (22) land with harness S5 wave D, on these components.

## Wave A: Frame and sidebar, two lanes, parallel (programme wave 7)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-A1 Views** | template | `extensions/ui/crates/ui-views/src/frame/**` | The group's screens as view functions: titlebar, window frame and restore, sidebar sections, session header (tour rows 27 to 29, 39, 40) |
| **F3-A2 States** | template | `extensions/ui/hosts/desktop/tour/frame/**` | Seeds, scripts and tree assertions for each of the group's tour states; a state that was manual becomes reachable headlessly by script |

**Wave gate (L1).** G4, G5; G7 over the group's tour states in light and dark. A person signs the wave's screenshots.

## Wave B: Transcript and composer, two lanes, parallel (programme wave 8)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-B1 Views** | template | `extensions/ui/crates/ui-views/src/transcript/**` | The group's screens as view functions: session stream, tool rows, todo and subagent rows, compaction, composer and attachments, scrolling and reveal (5 to 7, 11, 17, 30, 33, 36, 41 to 43, 46) |
| **F3-B2 States** | template | `extensions/ui/hosts/desktop/tour/transcript/**` | Seeds, scripts and tree assertions for each of the group's tour states; a state that was manual becomes reachable headlessly by script |

**Wave gate (L1).** G4, G5; G7 over the group's tour states in light and dark. A person signs the wave's screenshots.

## Wave C: Docks and pickers, two lanes, parallel (programme wave 9)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-C1 Views** | template | `extensions/ui/crates/ui-views/src/docks/**` | The group's screens as view functions: permission ask, question dock, model and agent pickers, search popup, overlay lists, dialog layering, dock motion (8, 9, 12, 31, 32, 35, 38) |
| **F3-C2 States** | template | `extensions/ui/hosts/desktop/tour/docks/**` | Seeds, scripts and tree assertions for each of the group's tour states; a state that was manual becomes reachable headlessly by script |

**Wave gate (L1).** G4, G5; G7 over the group's tour states in light and dark. A person signs the wave's screenshots.

## Wave D: Settings, sign-in, governance, notifications, two lanes, parallel (programme wave 10)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-D1 Views** | template | `extensions/ui/crates/ui-views/src/settings/**` | The group's screens as view functions: sign-in gate and paste code, key trust, settings pages, governance, signed-out states, about, mode selector, notifications (1 to 3, 13 to 15, 19 to 21) |
| **F3-D2 States** | template | `extensions/ui/hosts/desktop/tour/settings/**` | Seeds, scripts and tree assertions for each of the group's tour states; a state that was manual becomes reachable headlessly by script |

**Wave gate (L1).** G4, G5; G7 over the group's tour states in light and dark. A person signs the wave's screenshots.

## Wave E: Drive and Brain, two lanes, parallel (programme wave 11)

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-E1 Views** | template | `extensions/ui/crates/ui-views/src/drive/**` | The group's screens as view functions: Drive documents and folder sync, memory, schedules (16, 25, 26) |
| **F3-E2 States** | template | `extensions/ui/hosts/desktop/tour/drive/**` | Seeds, scripts and tree assertions for each of the group's tour states; a state that was manual becomes reachable headlessly by script |

**Wave gate (L1).** G4, G5; G7 over the group's tour states in light and dark. A person signs the wave's screenshots.

## Wave Z: close, three lanes, serial after A to E (programme wave 12)

The deletion lane's timing is agreed with the harness session before the wave opens, so that no harness lane is still editing the GPUI crates.

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F3-Z1 Motion audit** | template | `extensions/ui/tools/motion-audit/**` | Overshoot and stall thresholds for every transition in `../architecture/03-motion.md`; G5's audit half |
| **F3-Z2 Reduced-motion matrix** | template | `extensions/ui/hosts/desktop/tour/reduced/**` | Every state with motion, rendered with reduced motion (mechanism from F0's spike) |
| **F3-Z3 Deletion** | template | `extensions/harness/{views,shell,shared,theme}/**`; `deny.toml`; `extensions/harness/Cargo.toml` | Delete the GPUI crates and every gpui dependency; drop the nine toolkit advisories from `deny.toml`; G6's gpui half |

**Wave gate (L1).** G6; G7 over every state.

## Stage gate (L2)

- G6.
- G7 over every desktop tour state, light and dark, both brands, regular size class, plus the reduced-motion matrix.
- The S2 suites, unchanged.

## Exit criteria

1. Stage gate green at one commit.
2. `rg gpui extensions/ Cargo.lock` returns nothing.
3. No tour state is manual except one that only a pointer or a menu held by a person reaches; each such state has its reason.
4. Each wave has a person's dated signature on its screenshots, and one for motion feel.

## Debt removed

105 view files importing the toolkit directly; the nine toolkit advisories in `deny.toml`; the tour's manual states; the design note saying views name toolkit types only through `shared`.

## Decisions reserved to people

- Visual quality per wave; motion feel.
