#!/usr/bin/env python3
"""lint-taxonomy refuses each planted violation of its seven rules and passes a clean fixture.

Each test writes a cargo metadata document, a unit table and a source tree for
a fixture workspace and runs the gate over them with `--metadata`, `--units`
and `--root`.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "lint-taxonomy.py"

CRATES = {
    "systemprompt-identifiers": ("shared", "kernel"),
    "systemprompt-models": ("shared", "kernel"),
    "systemprompt-client": ("shared", "kernel"),
    "systemprompt-extension": ("shared", "kernel"),
    "systemprompt-manifest": ("shared", "kernel"),
    "systemprompt-relay-wire": ("shared", "capability:relay"),
    "systemprompt-generator": ("app", "tooling"),
    "systemprompt-database": ("infra", "kernel"),
    "systemprompt-users": ("domain", "kernel"),
    "systemprompt-api": ("entry", "kernel"),
    "systemprompt-relay": ("domain", "capability:relay"),
    "systemprompt-theme": ("shared", "device:theme"),
    "systemprompt-screens": ("shared", "device:screens"),
    "systemprompt-remote-wire": ("shared", "kernel"),
    "systemprompt-remote": ("infra", "device:remote"),
    "systemprompt-device": ("infra", "device:device"),
    "systemprompt-engine": ("domain", "device:engine"),
    "systemprompt-drive": ("domain", "device:drive"),
    "systemprompt-harness": ("app", "device:harness"),
    "systemprompt-routines": ("app", "device:routines"),
    "systemprompt-mobile": ("app", "device:mobile"),
}

CLEAN = {
    "systemprompt-device": ["systemprompt-models", "systemprompt-identifiers"],
    "systemprompt-engine": ["systemprompt-device", "systemprompt-models"],
    "systemprompt-routines": ["systemprompt-device", "systemprompt-engine"],
    "systemprompt-screens": ["systemprompt-models"],
    "systemprompt-harness": ["systemprompt-device", "systemprompt-screens", "systemprompt-remote"],
    "systemprompt-mobile": ["systemprompt-device", "systemprompt-harness", "systemprompt-client"],
    "systemprompt-remote": ["systemprompt-remote-wire"],
    "systemprompt-relay": ["systemprompt-relay-wire", "systemprompt-remote-wire", "systemprompt-database"],
    "systemprompt-api": ["systemprompt-users"],
}


def dep(name, optional=False, features=(), kind=None):
    return {
        "name": name, "rename": None, "optional": optional, "features": list(features),
        "kind": kind, "uses_default_features": True,
    }


def graph(edges=None, features=None, extra=None):
    """The fixture workspace: `CLEAN` plus `edges`, with optional feature tables and packages."""
    merged = {name: list(deps) for name, deps in CLEAN.items()}
    for name, deps in (edges or {}).items():
        merged.setdefault(name, []).extend(deps)
    crates = CRATES | (extra or {})
    packages = [
        {
            "name": name,
            "manifest_path": f"/fixture/crates/{layer}/{name}/Cargo.toml",
            "dependencies": [d if isinstance(d, dict) else dep(d) for d in merged.get(name, ())],
            "features": (features or {}).get(name, {}),
        }
        for name, (layer, _) in crates.items()
    ]
    packages.append({
        "name": "systemprompt", "manifest_path": "/fixture/systemprompt/Cargo.toml",
        "dependencies": [dep("systemprompt-api"), dep("systemprompt-harness", optional=True)],
        "features": {"device-harness": ["dep:systemprompt-harness"]},
    })
    return packages


def units(without=()):
    rows = [f"{name} {unit}" for name, (_, unit) in CRATES.items() if name not in without]
    return "\n".join(rows + ["systemprompt kernel"]) + "\n"


class Taxonomy(unittest.TestCase):
    def run_gate(self, packages, table=None, sources=None):
        work = Path(tempfile.mkdtemp())
        self.addCleanup(lambda: subprocess.run(["rm", "-rf", str(work)], check=False))
        (work / "metadata.json").write_text(json.dumps({"packages": packages}))
        (work / "units.txt").write_text(table if table is not None else units())
        (work / "tree" / "crates").mkdir(parents=True)
        for rel, text in (sources or {}).items():
            path = work / "tree" / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return subprocess.run(
            [
                "python3", str(SCRIPT), "--metadata", str(work / "metadata.json"),
                "--units", str(work / "units.txt"), "--root", str(work / "tree"),
            ],
            cwd=ROOT, capture_output=True, text=True, env=os.environ | {"LC_ALL": "C"},
        )

    def assert_passes(self, packages, **kwargs):
        result = self.run_gate(packages, **kwargs)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_fails(self, packages, needle, **kwargs):
        result = self.run_gate(packages, **kwargs)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(needle, result.stdout)

    def test_clean_fixture_passes(self):
        self.assert_passes(graph(), sources={"crates/shared/models/src/lib.rs": "pub struct Neutral;\n"})

    def test_rule_1_kernel_naming_a_device_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-api": ["systemprompt-harness"]}),
            "systemprompt-api -> systemprompt-harness: a kernel crate names no device crate",
        )

    def test_rule_1_exempts_the_facade(self):
        result = self.run_gate(graph())
        self.assertNotIn("systemprompt -> systemprompt-harness", result.stdout)

    def test_rule_1_capability_naming_a_device_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-relay": ["systemprompt-harness"]}),
            "systemprompt-relay -> systemprompt-harness: a capability:relay crate names no device crate",
        )

    def test_rule_1_capability_naming_the_remote_protocol_fails(self):
        self.assert_fails(
            graph({"systemprompt-relay": ["systemprompt-remote"]}),
            "systemprompt-relay -> systemprompt-remote: a capability:relay crate names no device crate",
        )

    def test_rule_1_tooling_naming_a_device_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-generator": ["systemprompt-screens"]}),
            "systemprompt-generator -> systemprompt-screens: a tooling crate names no device crate",
        )

    def test_rule_2_device_crate_naming_a_server_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-engine": ["systemprompt-database"]}),
            "systemprompt-engine -> systemprompt-database: a device crate names no infra kernel crate outside the device crates",
        )

    def test_rule_2_device_crate_naming_a_server_only_shared_crate_fails(self):
        for server in ("systemprompt-extension", "systemprompt-manifest"):
            self.assert_fails(
                graph({"systemprompt-device": [server]}),
                f"systemprompt-device -> {server}: a device crate names no shared kernel crate",
            )

    def test_rule_2_device_crate_naming_a_non_kernel_shared_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-screens": ["systemprompt-relay-wire"]}),
            "systemprompt-screens -> systemprompt-relay-wire: a device crate names no shared capability:relay crate",
        )

    def test_rule_3_domain_crate_naming_a_view_crate_fails(self):
        self.assert_fails(
            graph({"systemprompt-engine": ["systemprompt-screens"]}),
            "systemprompt-engine -> systemprompt-screens: a domain crate names no view crate",
        )
        self.assert_fails(
            graph({"systemprompt-relay": ["systemprompt-theme"]}),
            "systemprompt-relay -> systemprompt-theme: a domain crate names no view crate",
        )

    def test_rule_4_phone_closure_outside_its_units_fails(self):
        self.assert_fails(
            graph({"systemprompt-harness": ["systemprompt-engine"]}),
            "systemprompt-harness -> systemprompt-engine: the phone closure names no crate outside its device units",
        )
        self.assert_fails(
            graph({"systemprompt-mobile": ["systemprompt-theme"]}),
            "systemprompt-mobile -> systemprompt-theme: the phone closure",
        )

    def test_rule_4_phone_closure_takes_the_remote_protocol(self):
        self.assert_passes(graph({"systemprompt-mobile": ["systemprompt-remote", "systemprompt-remote-wire"]}))

    def test_rule_4_phone_closure_refuses_the_server_crate_a_remote_unit_names(self):
        planted = graph(
            {
                "systemprompt-remote-runtime": ["systemprompt-database"],
                "systemprompt-mobile": [dep("systemprompt-remote-runtime", optional=True)],
            },
            features={"systemprompt-mobile": {"remote": ["dep:systemprompt-remote-runtime"]}},
            extra={"systemprompt-remote-runtime": ("domain", "device:remote")},
        )
        self.assert_fails(
            planted,
            "systemprompt-remote-runtime -> systemprompt-database: the phone closure names no crate outside",
            table=units() + "systemprompt-remote-runtime device:remote\n",
        )

    def test_rule_4_counts_optional_edges_only_when_a_feature_enables_them(self):
        quiet = graph({"systemprompt-harness": [dep("systemprompt-engine", optional=True)]})
        self.assert_passes(quiet)
        enabled = graph(
            {
                "systemprompt-harness": [dep("systemprompt-engine", optional=True)],
                "systemprompt-mobile": [dep("systemprompt-harness", features=["runner"])],
            },
            features={"systemprompt-harness": {"runner": ["dep:systemprompt-engine"]}},
        )
        self.assert_fails(enabled, "systemprompt-harness -> systemprompt-engine")

    def test_rule_5_package_without_a_unit_row_fails(self):
        self.assert_fails(
            graph(),
            "systemprompt-routines: a workspace package has a unit row",
            table=units(without=("systemprompt-routines",)),
        )

    def test_rule_5_row_listed_twice_fails(self):
        self.assert_fails(graph(), "listed twice", table=units() + "systemprompt-device device:device\n")

    def test_rule_6_brand_in_core_source_fails(self):
        self.assert_fails(
            graph(),
            "crates/app/routines/src/store.rs:2: core names no product brand",
            sources={"crates/app/routines/src/store.rs": "const A: u8 = 1;\nconst PATH: &str = \"/api/DynWork/v1\";\n"},
        )
        self.assert_fails(
            graph(),
            "crates/infra/remote/src/lib.rs:1: core names no product brand",
            sources={"crates/infra/remote/src/lib.rs": "//! the dynapps farm\n"},
        )

    def test_rule_6_scans_schema_manifests_facade_and_bin(self):
        cases = {
            "crates/app/routines/schema/routines.sql": "COMMENT ON TABLE t IS 'DYNWORK runs';\n",
            "crates/app/routines/Cargo.toml": "description = \"Dynapps routines\"\n",
            "crates/app/routines/build.rs": "fn main() { let _ = \"dynwork\"; }\n",
            "systemprompt/src/lib.rs": "pub const P: &str = \"dynwork\";\n",
            "bin/bridge/src/main.rs": "const P: &str = \"dynapps\";\n",
        }
        for rel, text in cases.items():
            self.assert_fails(graph(), f"{rel}:1: core names no product brand", sources={rel: text})

    def test_rule_6_catches_split_and_escaped_literals(self):
        cases = {
            "concat.rs": "const P: &str = concat!(\"dyn\", \"work\");\n",
            "escape.rs": "const P: &[u8] = b\"dynw\\x6frk\";\n",
            "unicode.rs": "const P: &str = \"dyn\\u{61}pps\";\n",
            "joined.rs": "let p = format!(\"{}{}\", \"Dyn\", \"Apps\");\n",
        }
        for name, text in cases.items():
            rel = f"crates/app/routines/src/{name}"
            self.assert_fails(graph(), f"{rel}:1: core names no product brand", sources={rel: text})

    def test_rule_6_passes_dyn_trait_objects(self):
        self.assert_passes(graph(), sources={
            "crates/app/routines/src/lib.rs": "pub type W = Box<dyn Work>;\npub type A = Arc<dyn Apps>;\n",
        })

    def test_rule_6_ignores_the_test_workspace_and_files_outside_source(self):
        self.assert_passes(graph(), sources={
            "crates/tests/unit/app/routines/src/fixture.rs": "const P: &str = \"dynwork\";\n",
            "crates/infra/remote/README.md": "dynwork\n",
            "crates/app/routines/target/debug/out.rs": "dynwork\n",
        })

    def test_rule_7_host_literal_in_a_kernel_source_fails(self):
        self.assert_fails(
            graph(),
            "crates/shared/systemprompt-models/src/feedback.rs:2: a kernel crate names no host id",
            sources={"crates/shared/systemprompt-models/src/feedback.rs": "const A: u8 = 1;\nconst H: &str = \"harness\";\n"},
        )

    def test_rule_7_host_literal_in_a_capability_source_fails(self):
        self.assert_fails(
            graph(),
            "crates/domain/systemprompt-relay/src/plan.rs:1: a capability:relay crate names no host id",
            sources={"crates/domain/systemprompt-relay/src/plan.rs": "let host = HostId::new(\"Harness\");\n"},
        )

    def test_rule_7_closed_host_variant_fails(self):
        self.assert_fails(
            graph(),
            "crates/domain/systemprompt-relay/src/plan.rs:1: a capability:relay crate names no host id",
            sources={"crates/domain/systemprompt-relay/src/plan.rs": "EvaluatorClient :: Harness => None,\n"},
        )

    def test_rule_7_catches_split_and_escaped_literals(self):
        cases = {
            "concat.rs": "const H: &str = concat!(\"har\", \"ness\");\n",
            "escape.rs": "const H: &[u8] = b\"h\\x61rness\";\n",
            "unicode.rs": "const H: &str = \"harn\\u{65}ss\";\n",
        }
        for name, text in cases.items():
            rel = f"crates/shared/systemprompt-models/src/{name}"
            self.assert_fails(graph(), f"{rel}:1: a kernel crate names no host id", sources={rel: text})

    def test_rule_7_judges_a_capability_crate_under_bin(self):
        self.assert_fails(
            graph(),
            "bin/bridge/src/sessions.rs:1: a capability:bridge crate names no host id",
            table=units() + "systemprompt-bridge capability:bridge\n",
            sources={
                "bin/bridge/Cargo.toml": "[package]\nname = \"systemprompt-bridge\"\n",
                "bin/bridge/src/sessions.rs": "EvaluatorClient::Harness => return None,\n",
            },
        )

    def test_rule_7_passes_longer_words_and_comments(self):
        self.assert_passes(graph(), sources={
            "crates/shared/systemprompt-models/src/lib.rs": (
                "//! the evaluator harnesses the pipeline scores, and the `harness` host\n"
                ".field(\"harness_source\", &self.harness.is_some())\n"
                "const P: &str = \"/v1/harness/latest\";\n"
                "EvaluatorClient::Host(id) => id,\n"
            ),
        })

    def test_rule_7_exempts_the_facade_device_crates_and_the_test_workspace(self):
        self.assert_passes(graph(), sources={
            "systemprompt/src/remote/role.rs": "host: HostId::new(\"harness\"),\n",
            "crates/app/systemprompt-harness/src/deliver.rs": "host: EvaluatorClient::Harness,\n",
            "crates/tests/unit/shared/models/src/wire.rs": "let id = HostId::new(\"harness\");\n",
        })

    def test_rule_7_reads_only_rust_sources(self):
        self.assert_passes(graph(), sources={
            "crates/shared/systemprompt-models/schema/hosts.sql": "CHECK (host IN (\"harness\"))\n",
            "crates/shared/systemprompt-models/Cargo.toml": "[package]\nname = \"systemprompt-models\"\nkeywords = [\"harness\"]\n",
        })

    def test_repository_passes(self):
        result = subprocess.run(["python3", str(SCRIPT)], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
