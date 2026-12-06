#!/usr/bin/env python3
r"""Hold product names out of the primitive crates of core.

Each line of scripts/product-names.txt is an extended regular expression for
a product brand or a type name of the product code the template owns. The
gate fails on every core source line that names one, in any case: under a
`src` or `schema` directory, a `build.rs` or a `Cargo.toml` of `crates/`
(outside `crates/tests`), `systemprompt/` or `bin/`. On the raw line a
type name matches where no letter or digit precedes it, and a brand (an
entry marked with a leading `!`) matches anywhere, so `SpDynworkTheme`
fails; in the line's string
literals, with `\xNN` and `\u{...}` escapes decoded, joined and stripped of
every character but letters and digits, it matches anywhere, so
`concat!("dyn", "work")` fails. A product's names are supplied by the
composing host, never held in core. Not caught: a name split across lines,
built from character arithmetic, or read from a file.

Usage: lint-product-names.py [--root DIR] [--names FILE]
  --root DIR    scan DIR instead of the repository (every file under DIR
                counts as tracked when DIR is not a git checkout)
  --names FILE  read the patterns from FILE instead of scripts/product-names.txt
"""
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
from source_names import matches  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
NAMES = ROOT / "scripts" / "product-names.txt"


class NamesError(Exception):
    pass


def load_names(path):
    """`(pattern, anywhere)` per non-blank, non-comment line of `path`; a leading `!` marks a brand."""
    entries = []
    for number, raw in enumerate(Path(path).read_text().splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        anywhere = line.startswith("!")
        line = line.removeprefix("!")
        try:
            re.compile(line)
        except re.error as error:
            raise NamesError(f"{path}:{number}: {line!r} is not a regular expression: {error}") from error
        if re.search(line, raw, re.IGNORECASE):
            raise NamesError(f"{path}:{number}: {line!r} matches its own line; bracket a letter")
        entries.append((line, anywhere))
    if not entries:
        raise NamesError(f"{path}: lists no product name")
    return entries


def patterns(entries):
    """`(raw-line pattern, joined-literal pattern)` over every entry."""
    def union(selected):
        return "|".join(f"(?:{pattern})" for pattern in selected)

    bounded = union(pattern for pattern, anywhere in entries if not anywhere)
    brands = union(pattern for pattern, anywhere in entries if anywhere)
    raw = "|".join(part for part in (bounded and f"(?<![A-Za-z0-9])(?:{bounded})", brands and f"(?:{brands})") if part)
    return re.compile(raw, re.IGNORECASE), re.compile(union(pattern for pattern, _ in entries), re.IGNORECASE)


def judge(root, entries):
    raw, joined = patterns(entries)
    return [f"  {rel}:{number}: core names no product name" for rel, number in matches(root, raw, joined)]


def main(argv):
    root, names_path = ROOT, NAMES
    args = list(argv)
    while args:
        flag = args.pop(0)
        if flag in ("--root", "--names") and args:
            value = Path(args.pop(0))
            if flag == "--root":
                root = value
            else:
                names_path = value
        else:
            print(__doc__.split("Usage:")[1].strip(), file=sys.stderr)
            return 2
    try:
        entries = load_names(names_path)
    except (NamesError, OSError) as error:
        print(f"  {error}")
        print("lint-product-names: FAIL — the product-name list does not load")
        return 2
    found = judge(root, entries)
    if found:
        print("\n".join(found))
        print(f"lint-product-names: FAIL — {len(found)} product name(s) in core source")
        return 1
    print(f"lint-product-names: OK — no core source names any of {len(entries)} product names")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
