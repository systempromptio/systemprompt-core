#!/usr/bin/env python3
r"""Hold the crate taxonomy of scripts/units.txt over the workspace graph.

Every workspace package has one unit row: `kernel`, `capability:<name>`,
`tooling`, or `device:<name>` for a crate composed into the binary on a
user's machine or phone and never into an instance. The gate refuses:

  1. A crate of any non-device unit (`kernel`, `capability:<name>`,
     `tooling`) that depends on a device crate. The `systemprompt` facade
     is exempt: its features select the device slices.
  2. A device crate that depends on a crate that is neither a device crate nor
     a `kernel` shared-layer crate outside the server-only shared crates
     (`systemprompt-extension`, `systemprompt-manifest`), so no device crate
     reaches a server crate, a capability or tooling crate, or the facade.
  3. A domain-layer crate that depends on `device:screens` or
     `device:theme`: view crates sit above the domain.
  4. A crate in the production closure of the `device:mobile` crate (every
     feature of that crate enabled, optional dependencies counted only when an
     enabled feature turns them on) outside `device:device`,
     `device:harness`, `device:screens`, the shared-layer `device:remote`
     crates and the non-device shared crates.
  5. A workspace package with no unit row (a row listed twice fails to parse).
  6. The product brands `dynwork` and `dynapps`, in any case, in a tracked
     source file of core: under a `src` or `schema` directory, a `build.rs`
     or a `Cargo.toml` of `crates/` (outside `crates/tests`),
     `systemprompt/` or `bin/`. A product's branded values are supplied by
     the composing host, never held in core. A line matches when its raw text
     names a brand, or when the string literals on it, with `\xNN` and
     `\u{...}` escapes decoded, joined and stripped of every character but
     letters and digits, name one: `concat!("dyn", "work")` and
     `b"dynw\x6frk"` fail. Not caught: a brand split across lines, built
     from character arithmetic, read from a file, or spelled with escapes in
     an unquoted context.
  7. The host id `harness` in a `src` file of a `kernel` or `capability:<name>`
     crate (the `systemprompt` facade, which composes the reference headless
     role, and the device crates are exempt): a string literal whose text,
     with escapes decoded and stripped of every character but letters and
     digits, is `harness` (each literal alone, or the literals of the line
     joined), or the path `EvaluatorClient::Harness`. A host is named by the
     composition that serves it, never by the kernel or a capability.

Only normal and build dependencies count. The graph is
`cargo metadata --offline --no-deps` of the root workspace.

Usage: lint-taxonomy.py [--metadata FILE] [--units FILE] [--root DIR]
  --metadata FILE   read the cargo metadata JSON from FILE (fixture graphs)
  --units FILE      read the unit table from FILE instead of scripts/units.txt
  --root DIR        scan DIR for rules 6 and 7 instead of the repository (every file
                    under DIR counts as tracked when DIR is not a git checkout)
"""
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "lib"))
from cargo_graph import PRODUCTION_KINDS, load_metadata, packages_by_name, production_edges  # noqa: E402
from source_names import LITERAL, NON_ALNUM, decoded, matches, source_files  # noqa: E402
from units import UNITS, UnitsError, load_units  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
SHARED = "shared"
DOMAIN = "domain"
FACADE = "facade"
DEVICE_PREFIX = "device:"
VIEW_UNITS = ("device:screens", "device:theme")
PHONE_UNIT = "device:mobile"
PHONE_UNITS = (PHONE_UNIT, "device:device", "device:harness", "device:screens")
SHARED_PHONE_UNITS = ("device:remote",)
SERVER_SHARED = ("systemprompt-extension", "systemprompt-manifest")
BRANDS = re.compile(r"dynwork|dynapps", re.IGNORECASE)
HOST_WORD = "harness"
HOST_VARIANT = re.compile(r"\bEvaluatorClient\s*::\s*Harness\b")
FACADE_PACKAGE = "systemprompt"
PACKAGE_NAME = re.compile(r'^name\s*=\s*"([^"]+)"', re.MULTILINE)


def device_crates(units):
    """Sorted names of the packages whose unit is `device:<name>`."""
    return sorted(name for name, unit in units.items() if unit.startswith(DEVICE_PREFIX))


DEVICE = tuple(device_crates(load_units()))


def layer_of(pkg):
    parts = pkg["manifest_path"].split("/crates/")
    return parts[1].split("/")[0] if len(parts) > 1 else FACADE


def edge_rules(pkgs, units):
    """Rules 1 to 3 and 5: refused direct edges and missing unit rows."""
    deps = production_edges(pkgs)
    layer = {name: layer_of(pkg) for name, pkg in pkgs.items()}
    device = set(device_crates(units))
    found = [f"  {name}: a workspace package has a unit row in scripts/units.txt" for name in sorted(pkgs) if name not in units]
    for name in sorted(pkgs):
        for dep in sorted(deps.get(name, ())):
            if name not in device and layer[name] != FACADE and dep in device:
                found.append(f"  {name} -> {dep}: a {units.get(name, 'unlisted')} crate names no device crate")
            if name in device and dep not in device and not device_may_name(dep, layer[dep], units):
                found.append(f"  {name} -> {dep}: a device crate names no {layer[dep]} {units.get(dep, 'unlisted')} crate outside the device crates")
            if layer[name] == DOMAIN and units.get(dep) in VIEW_UNITS:
                found.append(f"  {name} -> {dep}: a domain crate names no view crate")
    return found


def device_may_name(dep, layer, units):
    """Rule 2: a device crate names only kernel shared crates that are not server-only."""
    return layer == SHARED and units.get(dep) == "kernel" and dep not in SERVER_SHARED


def expand(pkg, requested):
    """`(optional dependencies, {dependency: features})` that `requested` enables in `pkg`."""
    table = pkg.get("features", {})
    features, optional, forwarded = set(), set(), {}
    pending = list(requested)
    while pending:
        item = pending.pop()
        if item.startswith("dep:"):
            optional.add(item[4:])
        elif "/" in item:
            dep, feature = item.split("/", 1)
            if not dep.endswith("?"):
                optional.add(dep)
            forwarded.setdefault(dep.rstrip("?"), set()).add(feature)
        elif item in table:
            if item not in features:
                features.add(item)
                pending.extend(table[item])
        elif item != "default":
            optional.add(item)
    return optional, forwarded


def phone_rule(pkgs, units):
    """Rule 4: the refused edges of the phone crate's feature-resolved closure."""
    phones = [name for name, unit in units.items() if unit == PHONE_UNIT and name in pkgs]
    layer = {name: layer_of(pkg) for name, pkg in pkgs.items()}

    def allowed(name):
        unit = units.get(name, "")
        if unit in PHONE_UNITS:
            return True
        return layer[name] == SHARED and (unit in SHARED_PHONE_UNITS or not unit.startswith(DEVICE_PREFIX))

    refused = set()
    for phone in phones:
        requested = {phone: set(pkgs[phone].get("features", {})) | {"default"}}
        frontier = [phone]
        while frontier:
            name = frontier.pop()
            optional, forwarded = expand(pkgs[name], requested[name])
            for dep in pkgs[name]["dependencies"]:
                target = dep["name"]
                if target not in pkgs or target == name or dep["kind"] not in PRODUCTION_KINDS:
                    continue
                key = dep.get("rename") or target
                if dep.get("optional") and key not in optional:
                    continue
                if not allowed(target):
                    refused.add((name, target))
                    continue
                wanted = set(dep.get("features", ())) | forwarded.get(key, set())
                if dep.get("uses_default_features", True):
                    wanted.add("default")
                if target not in requested or not wanted <= requested[target]:
                    requested[target] = requested.get(target, set()) | wanted
                    frontier.append(target)
    return [
        f"  {name} -> {dep}: the phone closure names no crate outside its device units and the shared layer"
        for name, dep in sorted(refused)
    ]


def brand_rule(root):
    """Rule 6: every `path:line` of core source naming a product brand."""
    return [f"  {rel}:{number}: core names no product brand" for rel, number in matches(root, BRANDS)]


def package_dir(manifest_path):
    """The repository-relative directory of a package from its manifest path."""
    path = manifest_path.replace("\\", "/")
    for marker in ("/crates/", "/bin/"):
        if marker in path:
            return marker.strip("/") + "/" + path.rsplit(marker, 1)[1].rsplit("/", 1)[0]
    return FACADE_PACKAGE


def package_dirs(pkgs, root):
    """`{directory: package}` for the workspace packages and each crate under `bin/`."""
    dirs = {package_dir(pkg["manifest_path"]): name for name, pkg in pkgs.items()}
    for manifest in sorted(Path(root).glob("bin/*/Cargo.toml")):
        found = PACKAGE_NAME.search(manifest.read_text())
        if found:
            dirs.setdefault(str(manifest.parent.relative_to(root)), found.group(1))
    return dirs


def owner_of(rel, dirs):
    """The package whose directory holds `rel`, the longest match winning."""
    owner = None
    for directory, name in dirs.items():
        if (rel == directory or rel.startswith(directory + "/")) and (
            owner is None or len(directory) > len(owner[0])
        ):
            owner = (directory, name)
    return owner[1] if owner else None


def names_host(line):
    """Whether `line` holds the host-id literal or the closed host variant."""
    if HOST_VARIANT.search(line):
        return True
    literals = [NON_ALNUM.sub("", decoded(lit).lower()) for lit in LITERAL.findall(line)]
    return HOST_WORD in literals or (len(literals) > 1 and "".join(literals) == HOST_WORD)


def host_rule(pkgs, units, root):
    """Rule 7: every `path:line` of a kernel or capability source naming the host id."""
    dirs = package_dirs(pkgs, root)
    found = []
    for rel in source_files(root):
        if "src" not in Path(rel).parts[:-1] or not rel.endswith(".rs"):
            continue
        owner = owner_of(rel, dirs)
        unit = units.get(owner, "")
        if owner == FACADE_PACKAGE or not (unit == "kernel" or unit.startswith("capability:")):
            continue
        try:
            text = (Path(root) / rel).read_text()
        except (UnicodeDecodeError, OSError):
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if names_host(line):
                found.append(f"  {rel}:{number}: a {unit} crate names no host id")
    return found


def judge(metadata, units, root):
    pkgs = packages_by_name(metadata)
    return edge_rules(pkgs, units) + phone_rule(pkgs, units) + brand_rule(root) + host_rule(pkgs, units, root)


def main(argv):
    metadata_path, units_path, root = None, UNITS, ROOT
    args = list(argv)
    while args:
        flag = args.pop(0)
        if flag in ("--metadata", "--units", "--root") and args:
            value = Path(args.pop(0))
            if flag == "--metadata":
                metadata_path = value
            elif flag == "--units":
                units_path = value
            else:
                root = value
        else:
            print(__doc__.split("Usage:")[1].strip(), file=sys.stderr)
            return 2
    try:
        units = load_units(units_path)
    except UnitsError as error:
        print(f"  {error}")
        print("lint-taxonomy: FAIL — scripts/units.txt does not parse")
        return 1
    metadata = json.loads(metadata_path.read_text()) if metadata_path else load_metadata(ROOT / "Cargo.toml")
    found = judge(metadata, units, root)
    if found:
        print("\n".join(found))
        print(f"lint-taxonomy: FAIL — {len(found)} taxonomy violation(s)")
        return 1
    print(f"lint-taxonomy: OK — {len(device_crates(units))} device crates, every package has one unit, no core source names a product brand and no kernel or capability source names a host id")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
