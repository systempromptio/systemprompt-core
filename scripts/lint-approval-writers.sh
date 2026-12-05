#!/usr/bin/env bash
# A held call's decision has one writer: the approval decider.
#
# `ApprovalRepository::record_decision_in` is the only write that moves an
# `approval_requests` row out of `pending` with an approver, and the allow it
# records carries the decider's keyed seal. Production code may name it only
# where it is defined (governance's approval repository) and where the decider
# calls it; any other caller fails. Comment lines are not calls, and
# `crates/tests/` is out of scope.
#
#   scripts/lint-approval-writers.sh [--paths P...]
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/lib/gate-scope.sh"
gate_scope_parse "$@"
set -- "${GATE_ARGS[@]}"
cd "$GATE_ROOT"

sanctioned=(
    crates/infra/governance/src/policy/approval/repository/decide.rs
    crates/app/agent-runs/src/approvals/service/decider.rs
)

mapfile -t FILES < <(gate_files 'crates/**/*.rs' 'bin/**/*.rs' | grep -v '^crates/tests/' || true)
gate_pass_if_empty lint-approval-writers "${#FILES[@]}"

hits="$(grep -HnE '\brecord_decision_in\b' "${FILES[@]}" \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' \
    | grep -vF -f <(printf '%s:\n' "${sanctioned[@]}") || true)"
if [[ -n "$hits" ]]; then
  printf '%s\n' "$hits" | sed 's/^/lint-approval-writers: /' >&2
  echo "lint-approval-writers: FAILED (only the approval decider records a decision)" >&2
  exit 1
fi
echo "lint-approval-writers: OK (decisions are recorded by the approval decider alone)"
