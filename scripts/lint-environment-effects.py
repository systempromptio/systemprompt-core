#!/usr/bin/env python3
"""Every effect a tool has goes through the execution environment.

The engine's tools, workspace, language-server and MCP code reach the world
only through `ExecutionEnvironment` (crates/domain/engine/src/environment):
starting a process, reading or writing a file, resolving a path, opening a
connection. A finding is a direct effect in one of those modules:

  1. a file-system call: `fs::<name>(..)` from `std::fs` or `tokio::fs`,
     `File::open`, `File::create` or `OpenOptions::new`;
  2. a path query that reads the disk: `.canonicalize()`, `.try_exists()`,
     `.read_dir()`, `.read_link()`, `.symlink_metadata()`, or
     `canonicalize(..)` from `dunce`. `.is_dir()` and `.is_file()` are not
     judged: a token scan cannot tell a `Path` from a `Metadata`;
  3. a process start: `Command::new`;
  4. a socket: `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream` or
     `UnixListener` followed by `::connect` or `::bind`;
  5. an HTTP client: `reqwest::Client::builder` or `::new`, since every
     request it makes is a connection.

Comments and string literals are not code. `workspace/isolation` is
another lane's and is not judged.

The exemption list (scripts/environment-effects-exemptions.txt) names whole
files, one per line, each with the reason after a `#`. An exempt file with
no finding left is a stale entry and fails, so the list only shrinks.

Usage: lint-environment-effects.py [--report] [ROOT]
  --report   print the findings and exit 0 (stale exemptions still fail)
  ROOT       repository root to scan (default: this repository)
"""
from pathlib import Path
import sys

sys.dont_write_bytecode = True
SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS / "lib"))
from rust_tokens import located  # noqa: E402

NAME = "lint-environment-effects"
ENGINE = "crates/domain/engine/src"
JUDGED = ("tools", "workspace", "lsp", "mcp")
NOT_JUDGED = ("workspace/isolation",)
EXEMPTIONS = "scripts/environment-effects-exemptions.txt"

PATH_QUERIES = {"canonicalize", "try_exists", "read_dir", "read_link", "symlink_metadata"}
SOCKETS = {"TcpStream", "TcpListener", "UdpSocket", "UnixStream", "UnixListener"}


def ident(token, value=None):
    return token[0] == "id" and (value is None or token[1] == value)


def punct(token, value):
    return token[0] == "p" and token[1] == value


def findings(text):
    """`(line, what)` for every direct effect in one file."""
    tokens = located(text)
    found = []

    def at(i):
        return tokens[i] if 0 <= i < len(tokens) else ("", "", 0)

    def path_sep(i):
        return punct(at(i), ":") and punct(at(i + 1), ":")

    for i, token in enumerate(tokens):
        kind, value, line = token
        if kind != "id":
            continue
        after = at(i + 1)
        if value == "fs" and path_sep(i + 1) and ident(at(i + 3)) and punct(at(i + 4), "("):
            if not (path_sep(i - 2) and ident(at(i - 3), "unix")):
                found.append((line, f"fs::{at(i + 3)[1]}"))
        elif value == "File" and path_sep(i + 1) and at(i + 3)[1] in ("open", "create"):
            found.append((line, f"File::{at(i + 3)[1]}"))
        elif value == "OpenOptions" and path_sep(i + 1) and ident(at(i + 3), "new"):
            found.append((line, "OpenOptions::new"))
        elif value == "Command" and path_sep(i + 1) and ident(at(i + 3), "new"):
            found.append((line, "Command::new"))
        elif value in SOCKETS and path_sep(i + 1) and at(i + 3)[1] in ("connect", "bind"):
            found.append((line, f"{value}::{at(i + 3)[1]}"))
        elif (
            value == "Client"
            and path_sep(i - 2)
            and ident(at(i - 3), "reqwest")
            and path_sep(i + 1)
            and at(i + 3)[1] in ("builder", "new")
        ):
            found.append((line, f"reqwest::Client::{at(i + 3)[1]}"))
        elif value in PATH_QUERIES and punct(after, "("):
            previous = at(i - 1)
            if punct(previous, ".") or (value == "canonicalize" and path_sep(i - 2)):
                found.append((line, value))
    return found


def judged_files(root):
    base = root / ENGINE
    for sub in JUDGED:
        for path in sorted((base / sub).rglob("*.rs")):
            rel = path.relative_to(base).as_posix()
            if any(rel == skip or rel.startswith(skip + "/") for skip in NOT_JUDGED):
                continue
            yield path


def exemptions(root):
    listed = {}
    path = root / EXEMPTIONS
    if not path.exists():
        return listed
    for number, raw in enumerate(path.read_text().splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        name, _, reason = line.partition("#")
        listed[name.strip()] = (number, reason.strip())
    return listed


def main(argv):
    report = "--report" in argv
    rest = [a for a in argv if a != "--report"]
    root = Path(rest[0]).resolve() if rest else SCRIPTS.parent
    exempt = exemptions(root)
    failures = []
    seen = set()
    for path in judged_files(root):
        rel = path.relative_to(root).as_posix()
        found = findings(path.read_text())
        if not found:
            continue
        if rel in exempt:
            seen.add(rel)
            continue
        for line, what in found:
            failures.append(f"{rel}:{line}: {what} reaches the world outside the execution environment")
    for rel, (number, reason) in sorted(exempt.items()):
        if not reason:
            failures.append(f"{EXEMPTIONS}:{number}: {rel} is exempt without a reason")
        if rel not in seen:
            failures.append(f"{EXEMPTIONS}:{number}: {rel} has no direct effect left; remove the entry")
    stale = [f for f in failures if f.startswith(EXEMPTIONS)]
    for failure in failures:
        print(f"{NAME}: {failure}")
    if failures and not (report and not stale):
        return 1
    if not failures:
        print(f"{NAME}: OK (no direct effect outside the execution environment, {len(exempt)} exempt files)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
