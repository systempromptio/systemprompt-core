#!/usr/bin/env bash
# Fails when a workspace of the justfile's `workspaces` variable does not
# resolve with `--locked`: its Cargo.lock no longer follows its manifests.
#
# A manifest edited without its lockfile builds for whoever resolves afresh and
# fails for every `--locked` build, which is what CI and the release run.
# `just regen` rewrites every lockfile.
set -euo pipefail

cd "$(dirname "$0")/.."

workspaces=$(sed -nE 's/^workspaces[[:space:]]*:=[[:space:]]*"([^"]*)".*/\1/p' justfile)
[ -n "$workspaces" ] || { echo "check-lockfiles-locked: no `workspaces` variable in the justfile" >&2; exit 2; }

fail=0
for ws in $workspaces; do
    if ! out=$(cargo metadata --locked --format-version 1 --manifest-path "$ws/Cargo.toml" 2>&1 >/dev/null); then
        printf '  %s/Cargo.lock does not resolve --locked\n%s\n' "$ws" "$(printf '%s\n' "$out" | tail -4 | sed 's/^/    /')" >&2
        fail=1
    fi
done

if [ "$fail" -ne 0 ]; then
    echo "check-lockfiles-locked: run `just regen` (or `cargo metadata` in the named workspace) and commit the lockfile" >&2
    exit 1
fi

echo "check-lockfiles-locked: every workspace resolves --locked"
