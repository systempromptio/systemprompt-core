#!/usr/bin/env python3
"""lint-product-names refuses each planted product name and passes a clean tree.

Each test writes a source tree into a temporary directory and runs the gate
over it with `--root`, against the committed scripts/product-names.txt.
"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "lint-product-names.py"


class ProductNames(unittest.TestCase):
    def run_gate(self, sources, names=None):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        tree = Path(tmp.name) / "tree"
        (tree / "crates").mkdir(parents=True)
        for rel, text in sources.items():
            path = tree / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        args = ["python3", str(SCRIPT), "--root", str(tree)]
        if names is not None:
            listed = Path(tmp.name) / "names.txt"
            listed.write_text(names)
            args += ["--names", str(listed)]
        return subprocess.run(args, cwd=ROOT, capture_output=True, text=True, env=os.environ | {"LC_ALL": "C"})

    def assert_passes(self, sources, **kwargs):
        result = self.run_gate(sources, **kwargs)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_fails(self, sources, needle):
        result = self.run_gate(sources)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(needle, result.stdout)

    def test_clean_tree_passes(self):
        self.assert_passes({"crates/app/harness/src/lib.rs": "pub struct GovernanceExtension;\n"})

    def test_moved_type_name_in_a_primitive_crate_fails(self):
        self.assert_fails(
            {"crates/app/harness/src/x.rs": "pub fn f() {}\nstruct FarmConfig;\n"},
            "crates/app/harness/src/x.rs:2: core names no product name",
        )

    def test_every_listed_type_name_fails(self):
        for name in ("FarmClient", "GovernedFarm", "CloudChats", "RemoteDeskExtension",
                     "DriveExtension", "WorkExtension",
                     "WorkContext", "ExtensionDestination", "RoutinesConfig"):
            with self.subTest(name=name):
                self.assert_fails({"crates/app/routines/src/lib.rs": f"use a::{name};\n"},
                                  "crates/app/routines/src/lib.rs:1:")

    def test_the_test_workspace_passes(self):
        self.assert_passes({"crates/tests/unit/app/harness/src/x.rs": "struct FarmConfig;\n"})

    def test_split_literal_fails(self):
        self.assert_fails(
            {"crates/app/routines/src/p.rs": 'const P: &str = concat!("dyn","work");\n'},
            "crates/app/routines/src/p.rs:1:",
        )

    def test_escaped_literal_and_brand_in_manifest_fail(self):
        self.assert_fails({"crates/app/routines/src/e.rs": 'const P: &[u8] = b"dyn\\x61pps";\n'},
                          "crates/app/routines/src/e.rs:1:")
        self.assert_fails({"bin/bridge/Cargo.toml": 'description = "DynWork bridge"\n'}, "bin/bridge/Cargo.toml:1:")
        self.assert_fails({"systemprompt/src/lib.rs": "pub const P: &str = \"dynwork_plan\";\n"},
                          "systemprompt/src/lib.rs:1:")

    def test_drive_write_and_harness_pass(self):
        self.assert_passes({"crates/domain/drive/src/write.rs": "pub struct DriveWrite;\nuse systemprompt_harness::x;\n"})

    def test_server_members_core_keeps_pass(self):
        self.assert_passes({"crates/domain/brain/src/extension.rs":
                            "pub struct BrainExtension;\npub struct NotificationsExtension;\npub struct SlackExtension;\n"})

    def test_a_name_inside_a_longer_identifier_passes(self):
        self.assert_passes({"crates/infra/net/src/lib.rs": "pub struct NetworkContext;\npub type B = Box<dyn Work>;\n"})

    def test_a_brand_inside_an_identifier_fails(self):
        self.assert_fails({"crates/app/screens/src/t.rs": "pub struct SpDynworkTheme;\n"}, "crates/app/screens/src/t.rs:1:")
        self.assert_fails({"crates/app/screens/src/u.rs": "fn isdynapps() {}\nmod dynwork_theme;\n"},
                          "crates/app/screens/src/u.rs:1:")

    def test_files_outside_source_pass(self):
        self.assert_passes({
            "crates/app/harness/README.md": "FarmConfig\n",
            "crates/app/harness/target/debug/out.rs": "FarmConfig\n",
        })

    def test_a_list_that_matches_itself_is_refused(self):
        result = self.run_gate({}, names="dynwork\n")
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertIn("matches its own line", result.stdout)

    def test_the_committed_list_loads(self):
        result = self.run_gate({})
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("18 product names", result.stdout)


if __name__ == "__main__":
    unittest.main()
