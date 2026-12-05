#!/usr/bin/env bash
# A held call's decision has one writer: the approval decider.
#
# `ApprovalRepository::record_decision_in` is the only write that moves an
# `approval_requests` row out of `pending` with an approver, and the allow it
# records carries the decider's keyed seal. Two checks hold that line:
#
#   1. Production code may name `record_decision_in` only where it is defined
#      (governance's approval repository) and where the decider calls it.
#   2. No production SQL may `UPDATE approval_requests` with a SET clause that
#      writes a decision column (status, approver_id, approver_username,
#      decision_note, decided_at, allow_admits_until, decision_seal,
#      decision_marker) or a sealed column (requested_by, context_id,
#      mcp_server, mcp_tool, args_digest), wherever it sits (a runtime query
#      in an allowlisted admin path included), except the decider's own write
#      in governance's repository and the expiry of a pending call, which sets
#      only `status = 'expired', decided_at = NOW()`. Linking a pending call
#      to its session (`SET context_id = $2` there) is the one sealed-column
#      write, and it is held to `status = 'pending'`.
#
# Comment lines are not calls, and `crates/tests/` is out of scope.
#
#   scripts/lint-approval-writers.sh [--paths P...]
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/lib/gate-scope.sh"
gate_scope_parse "$@"
set -- "${GATE_ARGS[@]}"
cd "$GATE_ROOT"

repository=crates/infra/governance/src/policy/approval/repository
sanctioned=(
    "$repository/decide.rs"
    crates/app/agent-runs/src/approvals/service/decider.rs
)
record_set="status = \$2, approver_id = \$3, approver_username = \$4, decision_note = \$5, decided_at = \$6, allow_admits_until = \$7, decision_seal = \$8, decision_marker = 'approval_decider'"
expire_set="status = 'expired', decided_at = NOW()"
link_set="context_id = \$2"

mapfile -t FILES < <(gate_files 'crates/**/*.rs' 'bin/**/*.rs' | grep -v '^crates/tests/' || true)
gate_pass_if_empty lint-approval-writers "${#FILES[@]}"

callers="$(grep -HnE '\brecord_decision_in\b' "${FILES[@]}" \
    | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' \
    | grep -vF -f <(printf '%s:\n' "${sanctioned[@]}") || true)"

writes="$(awk -v repo="$repository/" -v record_set="$record_set" \
    -v expire_set="$expire_set" -v link_set="$link_set" '
    function flush(   set, sanctioned) {
        if (!open) return
        open = 0
        set = stmt
        if (!sub(/.*[^A-Za-z_]SET[[:space:]]+/, "", set)) return
        sub(/[[:space:]]+(WHERE|RETURNING|FROM)([^A-Za-z_].*)?$/, "", set)
        gsub(/[[:space:]]+/, " ", set)
        sub(/ $/, "", set)
        if (set !~ /(^|[ ,])(status|approver_id|approver_username|decision_note|decided_at|allow_admits_until|decision_seal|decision_marker|requested_by|context_id|mcp_server|mcp_tool|args_digest) ?=/) return
        sanctioned = index(file, repo) == 1 && (set == record_set || set == expire_set || set == link_set)
        if (!sanctioned) printf "%s:%d: UPDATE approval_requests SET %s\n", file, line, set
    }
    FNR == 1 { flush(); file = FILENAME }
    /^[[:space:]]*\/\// { next }
    {
        text = $0
        gsub(/["\\]/, " ", text)
        if (match(text, /UPDATE[[:space:]]+approval_requests([^A-Za-z_]|$)/)) {
            flush()
            open = 1; line = FNR; stmt = substr(text, RSTART); lines = 0
        } else if (open) {
            stmt = stmt " " text
        }
        if (open && (stmt ~ /[^A-Za-z_](WHERE|RETURNING)([^A-Za-z_]|$)/ || ++lines > 12)) flush()
    }
    END { flush() }
' "${FILES[@]}")"

if [[ -n "$callers" || -n "$writes" ]]; then
  [[ -z "$callers" ]] || printf '%s\n' "$callers" | sed 's/^/lint-approval-writers: /' >&2
  [[ -z "$writes" ]] || printf '%s\n' "$writes" | sed 's/^/lint-approval-writers: /' >&2
  echo "lint-approval-writers: FAILED (only the approval decider records a decision)" >&2
  exit 1
fi
echo "lint-approval-writers: OK (decisions are recorded by the approval decider alone)"
