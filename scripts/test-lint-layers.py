#!/usr/bin/env python3
"""lint-layers judges a crate graph by the layer rules in its header.

Each test writes a cargo metadata document for a fixture graph and runs the
gate over it with `--metadata`. The last test runs the gate over the
repository, which must pass.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "lint-layers.sh"


def dep(name, optional=False, features=(), kind=None):
    return {"name": name, "optional": optional, "features": list(features), "kind": kind}


def package(name, layer, deps=()):
    return {"name": name, "manifest_path": f"/fixture/crates/{layer}/{name}/Cargo.toml", "dependencies": list(deps)}


DEVICE_LAYERS = {
    "systemprompt-device": "infra",
    "systemprompt-engine": "domain",
    "systemprompt-drive": "domain",
    "systemprompt-harness": "app",
    "systemprompt-mobile": "app",
}


def device_packages(edges=None):
    """The device crates at their layers; `edges` adds dependencies."""
    edges = edges or {}
    return [package(name, layer, [dep(d) for d in edges.get(name, ())]) for name, layer in DEVICE_LAYERS.items()]


class LintLayers(unittest.TestCase):
    def run_graph(self, packages):
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as out:
            json.dump({"packages": packages}, out)
        self.addCleanup(os.unlink, out.name)
        return subprocess.run(
            ["bash", str(SCRIPT), "--metadata", out.name],
            cwd=ROOT, capture_output=True, text=True, env=os.environ | {"LC_ALL": "C"},
        )

    def assert_passes(self, packages):
        result = self.run_graph(packages)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_fails(self, packages, needle):
        result = self.run_graph(packages)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(needle, result.stdout)

    def test_optional_axum_and_clap_in_extension_pass(self):
        self.assert_passes([
            package("systemprompt-extension", "shared", [dep("axum", optional=True), dep("clap", optional=True)]),
        ])

    def test_non_optional_axum_in_extension_fails(self):
        self.assert_fails(
            [package("systemprompt-extension", "shared", [dep("axum"), dep("clap", optional=True)])],
            "systemprompt-extension -> axum (non-optional)",
        )

    def test_non_optional_clap_in_extension_fails(self):
        self.assert_fails(
            [package("systemprompt-extension", "shared", [dep("axum", optional=True), dep("clap")])],
            "systemprompt-extension -> clap (non-optional)",
        )

    def test_axum_in_another_shared_crate_fails(self):
        self.assert_fails(
            [package("systemprompt-traits", "shared", [dep("axum", optional=True)])],
            "systemprompt-traits -> axum (optional)",
        )

    def test_upward_edge_fails(self):
        self.assert_fails(
            [package("systemprompt-traits", "shared", [dep("systemprompt-users")]), package("systemprompt-users", "domain")],
            "systemprompt-traits (shared) -> systemprompt-users (domain)",
        )

    def test_dev_dependency_is_ignored(self):
        self.assert_passes([
            package("systemprompt-traits", "shared", [dep("systemprompt-users", kind="dev")]),
            package("systemprompt-users", "domain"),
        ])

    def test_device_crates_at_their_layers_pass(self):
        self.assert_passes(device_packages({
            "systemprompt-update": ["systemprompt-device"],
            "systemprompt-engine": ["systemprompt-device"],
            "systemprompt-harness": [
                "systemprompt-device", "systemprompt-update", "systemprompt-engine", "systemprompt-drive",
            ],
        }))

    def test_device_domain_crates_are_peers(self):
        domain = [name for name, placed in DEVICE_LAYERS.items() if placed == "domain"]
        for name in domain:
            for other in domain:
                if other == name:
                    continue
                with self.subTest(name=name, other=other):
                    self.assert_fails(
                        device_packages({name: [other]}),
                        f"{name} (domain) -> {other} (domain): domain crates must not depend on each other",
                    )

    def test_device_domain_and_server_domain_are_peers(self):
        self.assert_fails(
            device_packages({"systemprompt-engine": ["systemprompt-users"]}) + [package("systemprompt-users", "domain")],
            "systemprompt-engine (domain) -> systemprompt-users (domain): domain crates must not depend on each other",
        )
        self.assert_fails(
            device_packages() + [package("systemprompt-agent", "domain", [dep("systemprompt-drive")])],
            "systemprompt-agent (domain) -> systemprompt-drive (domain): domain crates must not depend on each other",
        )

    def test_device_crate_naming_a_layer_above_fails(self):
        self.assert_fails(
            device_packages({"systemprompt-device": ["systemprompt-engine"]}),
            "systemprompt-device (infra) -> systemprompt-engine (domain)",
        )
        self.assert_fails(
            device_packages({"systemprompt-drive": ["systemprompt-harness"]}),
            "systemprompt-drive (domain) -> systemprompt-harness (app)",
        )

    def test_remote_wire_naming_a_workspace_crate_fails(self):
        self.assert_fails(
            [
                package("systemprompt-remote-wire", "shared", [dep("systemprompt-identifiers")]),
                package("systemprompt-identifiers", "shared"),
            ],
            "systemprompt-remote-wire -> systemprompt-identifiers: may depend only on []",
        )

    def test_declared_app_peer_edges_pass(self):
        self.assert_passes([
            package("systemprompt-issues", "app", [dep("systemprompt-documents"), dep("systemprompt-mcp-host")]),
            package("systemprompt-documents", "app", [dep("systemprompt-mcp-host"), dep("systemprompt-oauth-issuance")]),
            package("systemprompt-mcp-host", "app", [dep("systemprompt-runtime")]),
            package("systemprompt-oauth-issuance", "app"),
            package("systemprompt-runtime", "app"),
        ])

    def test_undeclared_app_peer_edge_fails(self):
        self.assert_fails(
            [package("systemprompt-gateway", "app", [dep("systemprompt-runtime")]), package("systemprompt-runtime", "app")],
            "systemprompt-gateway -> systemprompt-runtime: app->app edge outside the declared DAG",
        )

    def test_reversed_declared_app_edge_fails(self):
        self.assert_fails(
            [package("systemprompt-runtime", "app", [dep("systemprompt-scheduler")]), package("systemprompt-scheduler", "app")],
            "systemprompt-runtime -> systemprompt-scheduler: app->app edge outside the declared DAG",
        )

    def test_entry_peer_edge_fails(self):
        self.assert_fails(
            [package("systemprompt-cli", "entry", [dep("systemprompt-api")]), package("systemprompt-api", "entry")],
            "systemprompt-cli -> systemprompt-api: an entry crate depends on no other entry crate",
        )

    def test_entry_peer_dev_dependency_is_ignored(self):
        self.assert_passes([
            package("systemprompt-cli", "entry", [dep("systemprompt-api", kind="dev")]),
            package("systemprompt-api", "entry"),
        ])

    def test_entry_on_app_passes(self):
        self.assert_passes([
            package("systemprompt-cli", "entry", [dep("systemprompt-runtime"), dep("systemprompt-scheduler")]),
            package("systemprompt-scheduler", "app", [dep("systemprompt-runtime")]),
            package("systemprompt-runtime", "app"),
        ])

    def test_repository_passes(self):
        result = subprocess.run(["bash", str(SCRIPT)], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
