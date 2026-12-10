#!/usr/bin/env bash
# Build and boot the consumer (systempromptio/systemprompt-web, the tree the
# template grew into) against this core tree. Fetches the ref
# named in scripts/template-ref.txt into a fresh clone (never a local
# worktree, which can stand behind its own remote), switches its core
# dependency onto this checkout with the template's scripts/core-patch.sh,
# then runs, in order, failing on the first that fails:
#
#   patch    scripts/core-patch.sh on <core>   (fails when core lacks a crate
#            a template lockfile names)
#   duplicates scripts/check-core-duplicates.sh over the template and this core
#   build    cargo build --no-default-features --features flavour-full
#   ui       cargo check -p systemprompt-ui-desktop (extensions/ui)
#   mobile   cargo check (extensions/mobile/core)
#   image    scripts/flavour-build.sh full
#   smoke    scripts/flavour-smoke.sh full --no-build
#
# The cargo steps take no --locked: the path patch replaces each core crate's
# git source, which rewrites the (git-hidden) lockfiles.
#
#   scripts/template-joint.sh [--work DIR] [--ref-file FILE] [--repo URL]
#     --work DIR       clone into DIR/template (default: a temporary directory)
#     --ref-file FILE  read the ref from FILE (default scripts/template-ref.txt)
#     --repo URL       the consumer repository (default systemprompt-web on GitHub;
#                      private, so CI authenticates the fetch with a token)
set -euo pipefail
core="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
ref_file="$core/scripts/template-ref.txt"
repo="https://github.com/systempromptio/systemprompt-web.git"
work=""
while [ "$#" -gt 0 ]; do
    case "$1" in
        --work) work="${2:?--work needs a directory}"; shift 2 ;;
        --ref-file) ref_file="${2:?--ref-file needs a file}"; shift 2 ;;
        --repo) repo="${2:?--repo needs a URL}"; shift 2 ;;
        *) echo "usage: scripts/template-joint.sh [--work DIR] [--ref-file FILE] [--repo URL]" >&2; exit 2 ;;
    esac
done

ref="$(grep -vE '^[[:space:]]*(#|$)' "$ref_file" | head -n 1 | tr -d '[:space:]')" || true
[ -n "$ref" ] || { echo "template-joint: $ref_file names no ref" >&2; exit 2; }
if [ -z "$work" ]; then
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
fi
template="$work/template"
rm -rf "$template"

sha="unresolved"
step() {
    local name="$1"
    shift
    echo "═══ template-joint: $name ═══"
    if ! "$@"; then
        echo "template-joint: FAIL — step '$name' failed (template $ref at $sha, core $core)" >&2
        exit 1
    fi
}

git init --quiet "$template"
git -C "$template" remote add origin "$repo"
if ! git -C "$template" fetch --quiet --depth 1 origin "$ref" \
    || ! sha="$(git -C "$template" rev-parse --verify --quiet 'FETCH_HEAD^{commit}')"; then
    echo "template-joint: FAIL — template ref '$ref' does not resolve in $repo" >&2
    exit 1
fi
git -C "$template" checkout --quiet --detach "$sha"
echo "template-joint: template $ref at $sha, core $core"

cd "$template"
step patch bash scripts/core-patch.sh on "$core"
step duplicates bash "$core/scripts/check-core-duplicates.sh" "$template" "$core"
step build cargo build --no-default-features --features flavour-full
# Each apart workspace is checked from inside it, so rustup reads its own
# rust-toolchain.toml rather than the template root's.
step ui bash -c 'cd extensions/ui && cargo check -p systemprompt-ui-desktop'
step mobile bash -c 'cd extensions/mobile/core && cargo check'
step image bash scripts/flavour-build.sh full
step smoke bash scripts/flavour-smoke.sh full --no-build
echo "template-joint: OK — template $ref at $sha builds and boots against core $core"
