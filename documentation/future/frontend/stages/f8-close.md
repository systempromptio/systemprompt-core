# F8. Close

**Goal.** G1 to G10 and U1 to U11 are permanent with self-tests, and the pin can be bumped by runbook.

**Entry.** F3, F5 and F6 closed.

Programme wave 17.

**Specification.** `../testing/01-gates.md`.

## Wave A: two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F8-A1 Gate permanence** | template | The `gates=(` array and `gates.yml` (through the integrator); `scripts/check-*.sh` for G1 to G10 | G1 to G10 permanent; each with a self-test |
| **F8-A2 Runbook and exemptions** | template | `scripts/rune-bump.sh`; `scripts/*-exemptions.txt` for the front-end gates; `extensions/ui/README.md` (bump section) | Pin-bump runbook; every exemption list empty or dated line by line |

**Wave gate (L1).** `just lint-gates` lists G1 to G10 and U1 to U11 and they pass.

## Stage gate (L2)

- G1 to G10, U1 to U11, the full G7 matrix and the harness and mobile suites.

## Exit criteria

1. Stage gate green at one commit.
2. One pin bump done by the runbook alone.
3. The README status table final; core `internal/clean.md` updated.
4. Disk above 100 G free.

## Debt removed

Front-end debt is kept out by gate from here.

## Decisions reserved to people

None beyond the operating model's.
