#!/usr/bin/env python3
r"""Rewrite a template checkout's imports from core's old paths to the new ones.

Reads the tab-separated table scripts/import-rewrite.tsv (its header documents
the row kinds) and rewrites the files of TARGET it selects: Rust paths and
underscored crate names in .rs files, hyphenated crate names, renamed
dependencies and feature lists in Cargo.toml. Rows apply longest `old` first,
each at identifier boundaries, and a file is rewritten until no row changes
it, so a second run changes nothing.

The script writes nothing and exits 1 when:
  - a row is unresolved (its new value is not a well-formed target for its
    kind, as `UNRESOLVED ...`); each such row is listed;
  - a `require` row finds no match in CORE;
  - the rows do not settle (a rewrite feeds another forever);
  - a grouped import mixes items that move to different places, or moved and
    staying items (`use a::{moved, staying}`); each is listed as file:line;
  - a Cargo.toml dependency to rename is not a one-line inline table.

Usage: import-rewrite.py --target DIR [--core DIR] [--table FILE] [--check]
  --target DIR  the template checkout to rewrite
  --core DIR    the core checkout the `require` rows read (needed when the
                table has any)
  --table FILE  the table instead of scripts/import-rewrite.tsv
  --check       validate the table and list the files that would change,
                writing nothing
"""
from functools import lru_cache
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "scripts" / "import-rewrite.tsv"
IDENT = r"[A-Za-z_][A-Za-z0-9_]*"
WELL_FORMED = {
    "crate": re.compile(r"[A-Za-z0-9_-]+"),
    "path": re.compile(rf"{IDENT}(?:::{IDENT})*(?:::)?"),
    "feature": re.compile(r"[A-Za-z0-9_-]+(?:,[A-Za-z0-9_-]+)*"),
}
OLD_FORM = {
    "crate": re.compile(r"[A-Za-z0-9_-]+(?:\[[A-Za-z0-9_-]+\])?"),
    "path": WELL_FORMED["path"],
    "feature": re.compile(r"[A-Za-z0-9_-]+[/:][A-Za-z0-9_-]+"),
}
GROUP = re.compile(rf"(?<![A-Za-z0-9_:])({IDENT}(?:::{IDENT})*)::\{{")
MAX_PASSES = 8


class RewriteError(Exception):
    pass


@lru_cache(maxsize=None)
def glob_regex(glob):
    """`glob` as a regex: `**/` is any number of directories, `*` and `?` stay within one."""
    out, i = "", 0
    while i < len(glob):
        if glob.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif glob.startswith("**", i):
            out, i = out + ".*", i + 2
        elif glob[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif glob[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(glob[i]), i + 1
    return re.compile(out + r"\Z")


def glob_match(rel, glob):
    return glob_regex(glob).match(rel) is not None


class Row:
    def __init__(self, number, kind, old, new, scope):
        self.number, self.kind, self.old, self.new, self.scope = number, kind, old, new, scope

    def applies_to(self, rel):
        return any(glob == "*" or glob_match(rel, glob) for glob in self.scope)

    def __repr__(self):
        return f"line {self.number}: {self.kind}\t{self.old}\t{self.new}"


def load_table(path):
    """`(file globs, require rows, rewrite rows, unresolved rows)` of the table at `path`."""
    files, requires, rows, unresolved, scope = [], [], [], [], ["*"]
    for number, raw in enumerate(Path(path).read_text().splitlines(), 1):
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        cells = raw.split("\t")
        if len(cells) != 3:
            raise RewriteError(f"{path}:{number}: a row has three tab-separated cells, not {len(cells)}")
        kind, old, new = (cell.strip() for cell in cells)
        if kind == "files":
            files.extend(g for g in old.split(",") if g)
        elif kind == "scope":
            scope = [g for g in old.split(",") if g] or ["*"]
        elif kind == "require":
            requires.append((number, old, re.compile(new)))
        elif kind in WELL_FORMED:
            if not OLD_FORM[kind].fullmatch(old):
                raise RewriteError(f"{path}:{number}: {old!r} is not a {kind} name")
            row = Row(number, kind, old, new, scope)
            if not WELL_FORMED[kind].fullmatch(new) or (kind == "path" and old.endswith("::") != new.endswith("::")):
                unresolved.append(row)
            else:
                rows.append(row)
        else:
            raise RewriteError(f"{path}:{number}: unknown row kind {kind!r}")
    if not files:
        raise RewriteError(f"{path}: no `files` row names the target files")
    return files, requires, rows, unresolved


def check_requires(core, requires):
    missing = []
    for number, rel, pattern in requires:
        base = Path(core) / rel
        found = base.is_dir() and any(
            pattern.search(line)
            for f in sorted(base.rglob("*")) if f.is_file()
            for line in f.read_text(errors="replace").splitlines()
        )
        if not found:
            missing.append(f"  table line {number}: no file under {rel} matches {pattern.pattern!r}")
    return missing


def target_files(target, globs):
    out = []
    for f in sorted(Path(target).rglob("*")):
        rel = f.relative_to(target).as_posix()
        if f.is_file() and not ({"target", ".git"} & set(Path(rel).parts)) and any(glob_match(rel, g) for g in globs):
            out.append(rel)
    return out


def path_regex(rows):
    """One alternation over path rows, longest first, at Rust path boundaries."""
    if not rows:
        return None
    alts = []
    for row in sorted(rows, key=lambda r: -len(r.old)):
        tail = "" if row.old.endswith("::") else r"(?![A-Za-z0-9_])"
        alts.append(re.escape(row.old) + tail)
    return re.compile(r"(?<![A-Za-z0-9_:])(?:" + "|".join(alts) + ")")


def token_regex(names, word):
    alts = "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))
    return re.compile(rf"(?<!{word})(?:{alts})(?!{word})")


def settle(text, step, what):
    for _ in range(MAX_PASSES):
        nxt = step(text)
        if nxt == text:
            return text
        text = nxt
    raise RewriteError(f"{what}: the rows do not settle after {MAX_PASSES} passes")


def rewrite_paths(text, rows):
    """`text` with every path row applied until none matches."""
    regex = path_regex(rows)
    if regex is None:
        return text
    by_old = {row.old: row.new for row in rows}

    def step(t):
        return regex.sub(lambda m: by_old[m.group(0)], t)

    return settle(text, step, "path rows")


def split_items(body):
    items, depth, cur = [], 0, ""
    for ch in body:
        depth += {"{": 1, "}": -1}.get(ch, 0)
        if ch == "," and depth == 0:
            items.append(cur)
            cur = ""
        else:
            cur += ch
    items.append(cur)
    return [" ".join(i.split()) for i in items if i.strip()]


def item_head(item):
    head = re.split(r"\s+as\s+|::\{", item)[0].strip()
    return head.rstrip(":")


def rewrite_groups(text, rows, rel, errors):
    """`text` with each grouped import's prefix rewritten when all its items move alike."""
    out, at = [], 0
    for m in GROUP.finditer(text):
        prefix, start = m.group(1), m.end()
        depth, j = 1, start
        while j < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[j], 0)
            j += 1
        heads = [item_head(i) for i in split_items(text[start:j - 1])]
        targets = set()
        for head in heads:
            if head in ("self", "*", ""):
                targets.add(rewrite_paths(prefix, rows))
                continue
            moved = rewrite_paths(f"{prefix}::{head}", rows)
            targets.add(moved[: -len(head) - 2] if moved.endswith(f"::{head}") else None)
        if len(targets) > 1 or None in targets:
            line = text.count("\n", 0, m.start()) + 1
            errors.append(f"  {rel}:{line}: grouped import {prefix}::{{...}} mixes items the table moves to different places")
            continue
        (new_prefix,) = targets if targets else (prefix,)
        if new_prefix != prefix:
            out.append(text[at:m.start(1)])
            out.append(new_prefix)
            at = m.end(1)
    out.append(text[at:])
    return "".join(out)


def rewrite_rust(text, rows, rel, errors):
    crates = {r.old: r.new for r in rows if r.kind == "crate" and "-" not in r.old and "[" not in r.old}
    paths = [r for r in rows if r.kind == "path"]
    text = rewrite_groups(text, paths, rel, errors)
    text = rewrite_paths(text, paths)
    if crates:
        regex = token_regex(crates, "[A-Za-z0-9_]")
        text = settle(text, lambda t: regex.sub(lambda m: crates[m.group(0)], t), f"{rel}: crate rows")
    return text


def crate_of(short):
    return "systemprompt" if short == "facade" else f"systemprompt-{short}"


def features_of(line):
    m = re.search(r"features\s*=\s*\[([^\]]*)\]", line)
    return (m, re.findall(r'"([^"]*)"', m.group(1))) if m else (None, [])


def with_features(line, m, feats):
    if not feats:
        return re.sub(r",?\s*features\s*=\s*\[[^\]]*\]", "", line, count=1)
    return line[: m.start()] + "features = [" + ", ".join(f'"{f}"' for f in feats) + "]" + line[m.end():]


def rewrite_manifest(text, rows, rel, errors):
    lines = text.split("\n")
    for row in rows:
        if row.kind == "crate" and "[" in row.old:
            name, feat = row.old[:-1].split("[")
            for i, line in enumerate(lines):
                if re.match(rf"\s*\[(?:[a-z-]*dependencies)\.{re.escape(name)}\]", line):
                    errors.append(f"  {rel}:{i + 1}: dependency {name} is a table section; rename it by hand")
                key = re.match(rf"(\s*){re.escape(name)}(\s*=\s*\{{)(.*)$", line)
                if not key:
                    continue
                if "}" not in key.group(3) or ("features" in line and "]" not in line):
                    errors.append(f"  {rel}:{i + 1}: dependency {name} is not a one-line inline table; rename it by hand")
                    continue
                m, feats = features_of(line)
                if feat in feats:
                    line = with_features(line, m, [f for f in feats if f != feat])
                    lines[i] = re.sub(rf"^(\s*){re.escape(name)}(?=\s*=)", lambda k: k.group(1) + row.new, line, count=1)
        elif row.kind == "feature":
            short, feat = re.split(r"[/:]", row.old, maxsplit=1)
            crate, news = crate_of(short), row.new.split(",")
            for i, line in enumerate(lines):
                if re.match(rf"\s*{re.escape(crate)}\s*=\s*\{{", line):
                    m, feats = features_of(line)
                    if feat in feats:
                        merged = []
                        for f in feats:
                            for g in (news if f == feat else [f]):
                                if g not in merged:
                                    merged.append(g)
                        lines[i] = with_features(line, m, merged)
                ref = re.compile(rf'"({re.escape(crate)}\??)/{re.escape(feat)}"')
                if ref.search(lines[i]):
                    lines[i] = ref.sub(lambda k: ", ".join(f'"{k.group(1)}/{n}"' for n in news), lines[i])
    text = "\n".join(lines)
    crates = {r.old: r.new for r in rows if r.kind == "crate" and "[" not in r.old and "_" not in r.old}
    if crates:
        regex = token_regex(crates, "[A-Za-z0-9_-]")
        text = settle(text, lambda t: regex.sub(lambda m: crates[m.group(0)], t), f"{rel}: crate rows")
    return text


def plan(target, files, rows):
    """`({rel: new text}, errors)` for every selected file the rows change."""
    changes, errors = {}, []
    for rel in target_files(target, files):
        applicable = [r for r in rows if r.applies_to(rel)]
        if not applicable:
            continue
        path = Path(target) / rel
        text = path.read_text()
        if rel.endswith(".rs"):
            new = rewrite_rust(text, applicable, rel, errors)
        elif Path(rel).name == "Cargo.toml":
            new = rewrite_manifest(text, applicable, rel, errors)
        else:
            continue
        if new != text:
            changes[rel] = new
    return changes, errors


def main(argv):
    target = core = None
    table, check = TABLE, False
    args = list(argv)
    while args:
        flag = args.pop(0)
        if flag in ("--target", "--core", "--table") and args:
            value = Path(args.pop(0))
            if flag == "--target":
                target = value
            elif flag == "--core":
                core = value
            else:
                table = value
        elif flag == "--check":
            check = True
        else:
            print(__doc__.split("Usage:")[1].strip(), file=sys.stderr)
            return 2
    if target is None or not target.is_dir():
        print("import-rewrite: --target names no directory", file=sys.stderr)
        return 2
    try:
        files, requires, rows, unresolved = load_table(table)
    except RewriteError as error:
        print(f"  {error}")
        print("import-rewrite: FAIL — the table does not parse")
        return 1
    if unresolved:
        print("\n".join(f"  table {row!r}" for row in unresolved))
        print(f"import-rewrite: FAIL — {len(unresolved)} unresolved row(s); nothing written")
        return 1
    if requires and core is None:
        print("import-rewrite: the table has require rows; pass --core", file=sys.stderr)
        return 2
    missing = check_requires(core, requires) if requires else []
    if missing:
        print("\n".join(missing))
        print(f"import-rewrite: FAIL — {len(missing)} required core item(s) missing; nothing written")
        return 1
    try:
        changes, errors = plan(target, files, rows)
    except RewriteError as error:
        print(f"  {error}")
        print("import-rewrite: FAIL — nothing written")
        return 1
    if errors:
        print("\n".join(errors))
        print(f"import-rewrite: FAIL — {len(errors)} site(s) need a hand rewrite; nothing written")
        return 1
    for rel, text in sorted(changes.items()):
        print(f"  {rel}")
        if not check:
            (target / rel).write_text(text)
    verb = "would change" if check else "rewrote"
    print(f"import-rewrite: OK — {verb} {len(changes)} file(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
