"""Core source files and the names a line spells, shared by the name gates.

`source_files(root)` lists the repository-relative paths the name gates read:
tracked files (every file when `root` is not a git checkout) under a `src` or
`schema` directory, plus each `build.rs` and `Cargo.toml`, in `crates/`
(outside `crates/tests`), `systemprompt/` or `bin/`. `names(line, pattern)`
holds when the raw line matches `pattern` or when the line's string literals,
with `\\xNN` and `\\u{...}` escapes decoded, joined and stripped of every
character but letters and digits, match it.
"""
from pathlib import Path
import re
import subprocess

LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
ESCAPE = re.compile(r"\\x([0-9a-fA-F]{2})|\\u\{([0-9a-fA-F]{1,6})\}")
NON_ALNUM = re.compile(r"[^a-z0-9]")
SCANNED_ROOTS = ("crates", "systemprompt", "bin")
SKIPPED_DIRS = {"target", ".git", "node_modules"}


def scanned(rel):
    """Whether the name gates read the repository-relative path `rel`."""
    parts = Path(rel).parts
    if not parts or parts[0] not in SCANNED_ROOTS or parts[:2] == ("crates", "tests"):
        return False
    if SKIPPED_DIRS & set(parts):
        return False
    return parts[-1] in ("Cargo.toml", "build.rs") or "src" in parts[:-1] or "schema" in parts[:-1]


def source_files(root):
    """Repository-relative paths the name gates read: tracked files, or every file outside a checkout."""
    listed = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z", "--", *SCANNED_ROOTS],
        capture_output=True, text=True, check=False,
    )
    inside = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=False,
    )
    if listed.returncode == 0 and Path(inside.stdout.strip() or "/nonexistent").resolve() == Path(root).resolve():
        names = [n for n in listed.stdout.split("\0") if n]
    else:
        names = [str(p.relative_to(root)) for p in Path(root).rglob("*") if p.is_file()]
    return sorted(n for n in names if scanned(n))


def decoded(literal):
    return ESCAPE.sub(lambda m: chr(int(m.group(1) or m.group(2), 16)), literal)


def names(line, pattern, joined_pattern=None):
    """Whether `line` matches `pattern` outright, or `joined_pattern` (default `pattern`) through its joined string literals."""
    if pattern.search(line):
        return True
    joined = NON_ALNUM.sub("", "".join(decoded(lit) for lit in LITERAL.findall(line)).lower())
    return (joined_pattern or pattern).search(joined) is not None


def matches(root, pattern, joined_pattern=None):
    """`(path, line number)` of every read line of `root` that `names` `pattern`."""
    found = []
    for rel in source_files(root):
        try:
            text = (Path(root) / rel).read_text()
        except (UnicodeDecodeError, OSError):
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if names(line, pattern, joined_pattern):
                found.append((rel, number))
    return found
