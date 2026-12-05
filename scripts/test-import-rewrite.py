#!/usr/bin/env python3
"""import-rewrite rewrites a fixture template tree, settles, and refuses what it cannot do.

Each test writes a table, a core tree and a template tree into a temporary
directory and runs the script over them.
"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "import-rewrite.py"

TABLE = "\n".join([
    "# fixture table",
    "files\textensions/**/*.rs,extensions/**/Cargo.toml,tests/**/*.rs\t-",
    "require\tcrates/shared/models/src/session\t^pub mod store;",
    "crate\tsystemprompt-harness[members]\tsystemprompt-device-members",
    "path\tsystemprompt_harness::members::brain\tsystemprompt_device_members::brain",
    "path\tsystemprompt_screens::composer\tsystemprompt_ui_screens::composer",
    "path\tsystemprompt_screens::frame\tsystemprompt_ui_screens::frame",
    "path\tsystemprompt_screens::store\tsystemprompt_models::session::store",
    "crate\tsystemprompt_theme\tsystemprompt_theme_decl",
    "crate\tsystemprompt-theme\tsystemprompt-theme-decl",
    "scope\textensions/ui/crates/device-members/**\t-",
    "path\tcrate::members::\tcrate::",
    "path\tcrate::client\tsystemprompt::harness_client",
    "path\tsystemprompt_models::\tsystemprompt::models::",
    "feature\tfacade:device-members\tdevice,device-harness",
    "",
])

TREE = {
    "extensions/ui/crates/views/src/lib.rs": (
        "use systemprompt_harness::members::brain::Brain;\n"
        "use systemprompt_screens::{composer, frame::Frame};\n"
        "use systemprompt_theme::Palette;\n"
        "use systemprompt_theme_decl::Kept;\n"
        "use crate::members::kept;\n"
        "use systemprompt_models::Kept;\n"
    ),
    "extensions/ui/crates/views/Cargo.toml": (
        "[dependencies]\n"
        'systemprompt-harness = { workspace = true, features = ["members"] }\n'
        "systemprompt-theme = { workspace = true }\n"
        "systemprompt-theme-decl = { path = \"x\" }\n"
    ),
    "extensions/ui/crates/device-members/src/lib.rs": (
        "use crate::members::brain::Brain;\n"
        "use crate::client::screen;\n"
        "use crate::client_extra::Kept;\n"
        "use systemprompt_screens::store::Store;\n"
    ),
    "extensions/ui/crates/device-members/Cargo.toml": (
        "[dependencies]\n"
        'systemprompt = { workspace = true, features = ["device-members", "device"] }\n'
        "\n[features]\n"
        'full = ["systemprompt/device-members"]\n'
    ),
    "tests/unit/src/mixed.rs": "use systemprompt_screens::{composer, store};\n",
    "docs/readme.rs": "use systemprompt_theme::Palette;\n",
}

EXPECTED = {
    "extensions/ui/crates/views/src/lib.rs": (
        "use systemprompt_device_members::brain::Brain;\n"
        "use systemprompt_ui_screens::{composer, frame::Frame};\n"
        "use systemprompt_theme_decl::Palette;\n"
        "use systemprompt_theme_decl::Kept;\n"
        "use crate::members::kept;\n"
        "use systemprompt_models::Kept;\n"
    ),
    "extensions/ui/crates/views/Cargo.toml": (
        "[dependencies]\n"
        "systemprompt-device-members = { workspace = true }\n"
        "systemprompt-theme-decl = { workspace = true }\n"
        "systemprompt-theme-decl = { path = \"x\" }\n"
    ),
    "extensions/ui/crates/device-members/src/lib.rs": (
        "use crate::brain::Brain;\n"
        "use systemprompt::harness_client::screen;\n"
        "use crate::client_extra::Kept;\n"
        "use systemprompt::models::session::store::Store;\n"
    ),
    "extensions/ui/crates/device-members/Cargo.toml": (
        "[dependencies]\n"
        'systemprompt = { workspace = true, features = ["device", "device-harness"] }\n'
        "\n[features]\n"
        'full = ["systemprompt/device", "systemprompt/device-harness"]\n'
    ),
}


class ImportRewrite(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name)
        self.target = self.work / "template"
        self.core = self.work / "core"
        self.write(self.core, {"crates/shared/models/src/session/mod.rs": "pub mod store;\n"})

    def write(self, base, files):
        for rel, text in files.items():
            path = base / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)

    def run_script(self, table=TABLE, *extra):
        listed = self.work / "table.tsv"
        listed.write_text(table)
        return subprocess.run(
            ["python3", str(SCRIPT), "--target", str(self.target), "--core", str(self.core),
             "--table", str(listed), *extra],
            cwd=ROOT, capture_output=True, text=True, env=os.environ | {"LC_ALL": "C"},
        )

    def tree(self):
        return {p.relative_to(self.target).as_posix(): p.read_text() for p in self.target.rglob("*") if p.is_file()}

    def clean_tree(self):
        files = dict(TREE)
        del files["tests/unit/src/mixed.rs"]
        self.write(self.target, files)
        return files

    def test_rewrites_the_fixture_tree(self):
        before = self.clean_tree()
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        after = self.tree()
        for rel, text in EXPECTED.items():
            self.assertEqual(after[rel], text, rel)
        self.assertEqual(after["docs/readme.rs"], before["docs/readme.rs"])

    def test_a_second_run_changes_nothing(self):
        self.clean_tree()
        self.assertEqual(self.run_script().returncode, 0)
        first = self.tree()
        again = self.run_script()
        self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
        self.assertIn("rewrote 0 file(s)", again.stdout)
        self.assertEqual(self.tree(), first)

    def test_check_writes_nothing(self):
        before = self.clean_tree()
        result = self.run_script(TABLE, "--check")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("would change 4 file(s)", result.stdout)
        self.assertEqual(self.tree(), before)

    def test_an_unresolved_row_refuses_and_writes_nothing(self):
        before = self.clean_tree()
        table = TABLE + "path\tsystemprompt_remote_wire::\tUNRESOLVED read the facade\n"
        result = self.run_script(table)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("systemprompt_remote_wire::", result.stdout)
        self.assertIn("1 unresolved row(s)", result.stdout)
        self.assertEqual(self.tree(), before)

    def test_a_missing_core_item_refuses(self):
        before = self.clean_tree()
        (self.core / "crates/shared/models/src/session/mod.rs").write_text("pub mod run;\n")
        result = self.run_script()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("^pub mod store;", result.stdout)
        self.assertEqual(self.tree(), before)

    def test_a_mixed_grouped_import_refuses_with_its_line(self):
        self.write(self.target, TREE)
        before = self.tree()
        result = self.run_script()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("tests/unit/src/mixed.rs:1: grouped import systemprompt_screens::{...}", result.stdout)
        self.assertEqual(self.tree(), before)

    def test_moved_and_staying_items_in_one_group_refuse(self):
        self.write(self.target, {"tests/a.rs": "use systemprompt_screens::{composer, kept};\n"})
        result = self.run_script()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("tests/a.rs:1:", result.stdout)

    def test_a_table_section_dependency_refuses(self):
        self.write(self.target, {"extensions/a/Cargo.toml": "[dependencies.systemprompt-harness]\nworkspace = true\n"})
        result = self.run_script()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("extensions/a/Cargo.toml:1:", result.stdout)

    def test_rows_that_never_settle_refuse(self):
        self.write(self.target, {"tests/a.rs": "use a_mod::x;\n"})
        table = "files\ttests/**/*.rs\t-\npath\ta_mod\tb_mod\npath\tb_mod\ta_mod\n"
        result = self.run_script(table)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("do not settle", result.stdout)

    def test_the_committed_table_parses_and_refuses_only_on_unresolved_rows(self):
        self.write(self.target, {"tests/a.rs": "fn main() {}\n"})
        result = subprocess.run(
            ["python3", str(SCRIPT), "--target", str(self.target), "--core", str(ROOT), "--check"],
            cwd=ROOT, capture_output=True, text=True,
        )
        if result.returncode != 0:
            self.assertIn("unresolved row(s)", result.stdout)
            for line in result.stdout.splitlines()[:-1]:
                self.assertIn("UNRESOLVED", line)


if __name__ == "__main__":
    unittest.main()
