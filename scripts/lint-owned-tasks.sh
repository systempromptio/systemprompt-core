#!/usr/bin/env bash
# Every task and thread has an owner that joins, drains or aborts it
# (CLAUDE.md § Rust Standards: owned background tasks).
#
# Over the production crates, the facade and the bridge:
#
#   detached-spawn    `tokio::spawn(`, `tokio::task::spawn(`, `task::spawn(`,
#                     `spawn_local(`, `std::thread::spawn(` or
#                     `thread::spawn(` outside an owner module, a spawn on a
#                     runtime handle spelled `Handle::spawn(` or
#                     `Handle::current().spawn(` (also `try_current`), a
#                     spawn (or `spawn_blocking`) on any binding, field or
#                     accessor whose declared type is a tokio `Handle` or
#                     `Runtime`, whatever its name, and any `drop(… .spawn(…))` that
#                     discards the handle it returns.
#                     Spawn through
#                     `systemprompt_traits::BackgroundTasks` (one-shot or
#                     cancellable work drained at shutdown) or
#                     `systemprompt_traits::OwnedTask` (a single task whose
#                     owner joins or aborts it); the bridge spawns through
#                     its own owners in bin/bridge/src/tasks.rs. Scoped
#                     threads (`std::thread::scope`) are owned by
#                     construction and are not matched.
#
# Reported, not gated (grep cannot see through helper fns):
#
#   blocking-in-async a `std::process::Command` `.output()`/`.status()`/
#                     `.wait()` line inside an `async fn` body that is not
#                     itself awaited (tokio's Command) and not inside a
#                     `spawn_blocking` closure. Printed per crate with
#                     --report.
#
#   scripts/lint-owned-tasks.sh            # gate over the core roots
#   scripts/lint-owned-tasks.sh --count    # detached-spawn hit count only
#   scripts/lint-owned-tasks.sh --report   # per-crate counts of both rules
#   scripts/lint-owned-tasks.sh --paths P...  # only files under P
#   scripts/lint-owned-tasks.sh [--allowlist FILE] ROOT...
#                                          # scan other source roots; FILE lists
#                                          # the owner modules, one path per line
#
# Without roots the script runs from the repository root; with roots, paths
# (and allowlist entries) resolve against the caller's working directory. A
# directory literally named `tests` or `target` is never scanned.
set -uo pipefail
command -v rg >/dev/null || { echo "lint-owned-tasks: ripgrep required" >&2; exit 2; }
. "$(dirname "${BASH_SOURCE[0]}")/lib/gate-scope.sh"
gate_scope_parse "$@"
set -- "${GATE_ARGS[@]}"

MODE=gate
ALLOWLIST=""
ROOTS=()
while [ "$#" -gt 0 ]; do
    case "$1" in
        --count) MODE=count; shift ;;
        --report) MODE=report; shift ;;
        --allowlist) ALLOWLIST="$2"; shift 2 ;;
        --allowlist=*) ALLOWLIST="${1#--allowlist=}"; shift ;;
        -*) echo "usage: $0 [--count|--report] [--allowlist FILE] [ROOT...]" >&2; exit 2 ;;
        *) ROOTS+=("$1"); shift ;;
    esac
done
gate_require_one_scope "${#ROOTS[@]}"
if [ "${#ROOTS[@]}" -eq 0 ]; then
    cd "$GATE_ROOT"
    mapfile -t ROOTS < <(gate_roots crates systemprompt/src bin/bridge/src)
    gate_pass_if_empty lint-owned-tasks "${#ROOTS[@]}"
fi
GLOBS=(-g '*.rs' -g '!**/tests/**' -g '!**/target/**' -g '!**/build.rs')

# The owner modules: the only places a raw spawn may appear.
OWNERS=()
if [ -n "$ALLOWLIST" ]; then
    gate_load_allowlist OWNERS entries lint-owned-tasks "$ALLOWLIST"
else
    OWNERS=(
        crates/shared/traits/src/background_tasks.rs
        bin/bridge/src/tasks.rs
    )
fi

owner_filter() {
    local pattern
    [ "${#OWNERS[@]}" -gt 0 ] || { cat; return; }
    pattern=$(printf '%s\n' "${OWNERS[@]}" | sed 's/[.]/\\./g' | paste -sd'|' -)
    grep -Ev "^(${pattern}):"
}

spawn_hits=$(rg -n --no-heading --color=never "${GLOBS[@]}" \
    -e '(^|[^A-Za-z0-9_:])(tokio::spawn|tokio::task::spawn|task::spawn|std::thread::spawn|thread::spawn)[[:space:]]*\(' \
    -e '(^|[^A-Za-z0-9_])spawn_local[[:space:]]*\(' \
    -e '(^|[^A-Za-z0-9_])Handle::spawn[[:space:]]*\(' \
    -e '(^|[^A-Za-z0-9_])Handle::(current|try_current)\(\)[^;]*\.spawn[[:space:]]*\(' \
    -e '(^|[^A-Za-z0-9_])drop\([^;]*\.spawn[[:space:]]*\(' \
    "${ROOTS[@]}" \
    | grep -Ev '^[^:]+:[0-9]+:[[:space:]]*//' \
    | owner_filter)

# Receivers that are tokio runtime handles, by their declared type: a binding,
# field or parameter typed `Handle`/`Runtime`, a `let` bound to
# `Handle::current()`/`try_current()`/`Runtime::new`/`Builder::new_*`, or a
# fn returning one, in a file that names `tokio::runtime`. A spawn on any of
# them, whatever the name, is detached.
TYPE='(tokio::runtime::)?(Handle|Runtime)'
mapfile -t TOKIO_FILES < <(rg -l --no-messages "${GLOBS[@]}" -e 'tokio::runtime' "${ROOTS[@]}")
handle_names=""
if [ "${#TOKIO_FILES[@]}" -gt 0 ]; then
    handle_names=$( {
        rg -o --no-filename -N --no-messages "${GLOBS[@]}" -r '$1' \
            -e "([a-z_][A-Za-z0-9_]*)[[:space:]]*:[[:space:]]*&?('[a-z_]+[[:space:]]+)?$TYPE\b" "${TOKIO_FILES[@]}"
        rg -o --no-filename -N --no-messages "${GLOBS[@]}" -r '$2' \
            -e "let[[:space:]]+(mut[[:space:]]+)?([a-z_][A-Za-z0-9_]*)[^=;]*=[[:space:]]*(tokio::runtime::)?(Handle::(current|try_current)|Runtime::new|Builder::new_)" "${TOKIO_FILES[@]}"
        rg -o --no-filename -N --no-messages "${GLOBS[@]}" -r '$1' \
            -e "fn[[:space:]]+([a-z_][A-Za-z0-9_]*)[^{;]*->[^{;]*$TYPE\b" "${TOKIO_FILES[@]}"
    } | sort -u | paste -sd'|' -)
fi
if [ -n "$handle_names" ]; then
    handle_hits=$(rg -n --no-heading --color=never "${GLOBS[@]}" \
        -e "(^|[^A-Za-z0-9_])($handle_names)(\(\)\??)?\.spawn(_blocking)?[[:space:]]*\(" \
        "${ROOTS[@]}" \
        | grep -Ev '^[^:]+:[0-9]+:[[:space:]]*//' \
        | owner_filter)
    spawn_hits=$(printf '%s\n%s\n' "$spawn_hits" "$handle_hits" | grep . | sort -u)
fi

scanned=$(rg -l --no-messages "${GLOBS[@]}" -e 'fn ' "${ROOTS[@]}" | wc -l | tr -d ' ')
gate_pass_if_empty lint-owned-tasks "$scanned"
[ "$scanned" -gt 0 ] || { echo "lint-owned-tasks: no Rust sources found — scope broken?" >&2; exit 1; }

crate_of() {
    awk -F: '{
        split($1, p, "/")
        if (p[1] == "crates") print p[1] "/" p[2] "/" p[3]
        else if (p[1] == "bin") print p[1] "/" p[2]
        else print p[1]
    }'
}

blocking_hits() {
    rg -l --no-messages "${GLOBS[@]}" -e 'std::process::Command|use std::process::\{?[^;]*Command' "${ROOTS[@]}" \
    | while IFS= read -r file; do
        awk -v f="$file" '
            function count(s, c,   n, i) { n = 0; for (i = 1; i <= length(s); i++) if (substr(s, i, 1) == c) n++; return n }
            /^[[:space:]]*\/\// { next }
            {
                line = $0
                if (!in_async && line ~ /(^|[^A-Za-z0-9_])async[[:space:]]+(unsafe[[:space:]]+)?fn[[:space:]]/ && line !~ /;[[:space:]]*$/) {
                    in_async = 1; depth = 0; opened = 0
                }
                if (in_async) {
                    if (!in_blocking && line ~ /spawn_blocking[[:space:]]*\(/) { in_blocking = 1; bdepth = depth }
                    if (!in_blocking && line ~ /\.(output|status|wait)\(\)/ && line !~ /\.await/) print f ":" NR ": " line
                    depth += count(line, "{") - count(line, "}")
                    if (count(line, "{") > 0) opened = 1
                    if (in_blocking && depth <= bdepth && line ~ /\)/) in_blocking = 0
                    if (opened && depth <= 0) { in_async = 0; in_blocking = 0 }
                }
            }
        ' "$file"
    done
}

if [ "$MODE" = count ]; then
    printf '%s' "$spawn_hits" | grep -c . ; exit 0
fi

if [ "$MODE" = report ]; then
    echo "detached-spawn per crate:"
    printf '%s\n' "$spawn_hits" | grep . | crate_of | sort | uniq -c | sort -rn
    echo "blocking-in-async per crate (reported, not gated):"
    blocking_hits | crate_of | sort | uniq -c | sort -rn
    exit 0
fi

if [ -n "$spawn_hits" ]; then
    echo "lint-owned-tasks: spawn through BackgroundTasks / OwnedTask (bridge: bin/bridge/src/tasks.rs), never detached:" >&2
    printf '%s\n' "$spawn_hits" | sed 's/^/  detached-spawn: /' >&2
    echo "per crate:" >&2
    printf '%s\n' "$spawn_hits" | crate_of | sort | uniq -c | sort -rn >&2
    exit 1
fi
echo "lint-owned-tasks: OK ($scanned files, owners: ${#OWNERS[@]})"
