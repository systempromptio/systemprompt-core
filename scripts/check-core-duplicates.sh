#!/usr/bin/env bash
# One type per concept across the template and the core it pins. Reads the
# public struct and enum definitions of the template's production sources
# (extensions/ and src/, outside tests/ and target/ directories) against those
# of the core checkout (crates/ outside crates/tests, and systemprompt/), and
# fails on:
#
#   shape  a template struct with the same set of named fields and types
#          (three fields or more) as a core struct, under any name: the value
#          core already owns, written again.
#   name   a template type with a core type's name whose shape equals it or
#          whose module path tail (file stem, or the directory of a mod.rs,
#          lib.rs or main.rs) is the same. A common name in an unrelated
#          module and shape (Page, Cell) passes.
#
# A deliberate collision carries "// lint-ok: core-duplicate <reason>" on the
# line above its definition. --allowlist FILE lists template-relative files
# the gate skips (one per line, # comments).
#
#   scripts/check-core-duplicates.sh [--allowlist FILE] TEMPLATE_ROOT CORE_ROOT
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/lib/gate-scope.sh"

allowlist=""
if [ "${1:-}" = --allowlist ]; then
    allowlist="${2:?--allowlist needs a file}"
    shift 2
fi
if [ "$#" -ne 2 ]; then
    echo "usage: scripts/check-core-duplicates.sh [--allowlist FILE] TEMPLATE_ROOT CORE_ROOT" >&2
    exit 2
fi
template="$(cd "$1" && pwd -P)"
core="$(cd "$2" && pwd -P)"
[ -d "$core/crates" ] || { echo "check-core-duplicates: $core holds no crates/ directory" >&2; exit 2; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
gate_tree_files "$template" | sed "s|^$template/||" \
    | grep -E '^(extensions|src)/.*\.rs$' | grep -Ev '(^|/)(tests|target)/' > "$tmp/template" || true
gate_tree_files "$core" | sed "s|^$core/||" \
    | grep -E '^(crates|systemprompt)/.*\.rs$' | grep -Ev '^crates/tests/|(^|/)target/' > "$tmp/core" || true
if [ -n "$allowlist" ]; then
    grep -vE '^[[:space:]]*(#|$)' "$allowlist" | sed 's/[[:space:]]*#.*//' > "$tmp/allow" || true
else
    : > "$tmp/allow"
fi

python3 -B - "$template" "$tmp/template" "$core" "$tmp/core" "$tmp/allow" > "$tmp/hits" <<'PY'
import os, re, sys

template_root, template_list, core_root, core_list, allow_list = sys.argv[1:6]
allowed = {l.strip() for l in open(allow_list) if l.strip()}
DEF = re.compile(r"^\s*pub(?:\([a-z]+(?:\s+[a-z:]+)?\))?\s+(struct|enum)\s+([A-Za-z0-9_]+)")
FIELD = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?([a-z_][a-z0-9_]*)\s*:\s*(.+)")
ANNOTATION = re.compile(r"lint-ok: core-duplicate\s+\S")


def module_tail(path):
    parts = path.split("/")
    stem = parts[-1][:-3]
    if stem in ("mod", "lib", "main") and len(parts) > 1:
        parent = parts[-2]
        return parts[-3] if parent == "src" and len(parts) > 2 else parent
    return stem


def shape_of(text, offset):
    body_at = text.find("{", offset)
    semi = text.find(";", offset)
    paren = text.find("(", offset)
    if body_at < 0 or (0 <= semi < body_at) or (0 <= paren < body_at):
        return ()
    depth, j = 0, body_at
    while j < len(text):
        depth += {"{": 1, "}": -1}.get(text[j], 0)
        if depth == 0:
            break
        j += 1
    body = re.sub(r"//[^\n]*|#\[[^\]]*\]", "", text[body_at + 1 : j])
    fields, depth, cur = [], 0, ""
    for ch in body:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == "," and depth == 0:
            fields.append(cur)
            cur = ""
        else:
            cur += ch
    fields.append(cur)
    shape = []
    for f in fields:
        fm = FIELD.match(" ".join(f.split()))
        if fm:
            shape.append((fm.group(1), fm.group(2).replace(" ", "")))
    return tuple(sorted(shape))


def definitions(root, listing, is_template):
    out = []
    for path in (l.strip() for l in open(listing) if l.strip()):
        if is_template and path in allowed:
            continue
        try:
            text = open(os.path.join(root, path), encoding="utf-8", errors="replace").read()
        except OSError:
            continue
        lines = text.split("\n")
        offset = 0
        for i, line in enumerate(lines):
            m = DEF.match(line)
            if m and not (is_template and i and ANNOTATION.search(lines[i - 1])):
                kind, name = m.groups()
                shape = shape_of(text, offset) if kind == "struct" else ()
                out.append((path, i + 1, name, shape, module_tail(path)))
            offset += len(line) + 1
    return out


by_name, by_shape = {}, {}
for path, line, name, shape, tail in definitions(core_root, core_list, False):
    by_name.setdefault(name, []).append((path, line, shape, tail))
    if len(shape) >= 3:
        by_shape.setdefault(shape, []).append((path, line, name))

for path, line, name, shape, tail in definitions(template_root, template_list, True):
    copies = by_shape.get(shape, ()) if len(shape) >= 3 else ()
    for cpath, cline, cname in copies:
        print(f"{path}:{line}: shape {name} has the same {len(shape)} fields as core {cname} at {cpath}:{cline}")
    if copies:
        continue
    for cpath, cline, cshape, ctail in by_name.get(name, ()):
        if (shape and shape == cshape) or tail == ctail:
            why = "the same shape" if shape and shape == cshape else f"the same module tail '{tail}'"
            print(f"{path}:{line}: name {name} is core's type at {cpath}:{cline}, with {why}")
PY

if [ -s "$tmp/hits" ]; then
    sed 's/^/  /' "$tmp/hits"
    echo "check-core-duplicates: FAIL — $(wc -l < "$tmp/hits") template type(s) duplicate core's; use core's type, or annotate // lint-ok: core-duplicate <reason>"
    exit 1
fi
echo "check-core-duplicates: OK — $(wc -l < "$tmp/template") template file(s) define no type core owns"
