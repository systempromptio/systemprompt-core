#!/usr/bin/env python3
"""check-core-duplicates refuses a template type that duplicates core's and passes the rest.

Each test writes a core tree and a template tree into a temporary directory
and runs the gate with both roots.
"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "check-core-duplicates.sh"
EVENT = "pub struct Event { pub id: String, pub at: i64, pub kind: Kind }\n"


class CoreDuplicates(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name)
        self.core = self.work / "core"
        self.template = self.work / "template"
        self.plant(self.core, "crates/shared/models/src/event.rs", EVENT)
        self.plant(self.template, "extensions/a/src/lib.rs", "pub struct Neutral;\n")

    def plant(self, base, rel, text):
        path = base / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def run_gate(self, *extra):
        return subprocess.run(
            ["bash", str(SCRIPT), *extra, str(self.template), str(self.core)],
            cwd=ROOT, capture_output=True, text=True, env=os.environ | {"LC_ALL": "C"},
        )

    def assert_passes(self, *extra):
        result = self.run_gate(*extra)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_fails(self, needle):
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(needle, result.stdout)

    def test_clean_template_passes(self):
        self.assert_passes()

    def test_a_copy_of_core_shape_fails(self):
        self.plant(self.template, "extensions/a/src/copy.rs",
                   "pub struct Event {\n    pub kind: Kind,\n    #[serde(default)]\n    pub id: String,\n    pub at: i64,\n}\n")
        self.assert_fails("extensions/a/src/copy.rs:1: shape Event has the same 3 fields as core Event")

    def test_the_same_shape_under_another_name_fails(self):
        self.plant(self.template, "src/row.rs", "pub struct EventRow { pub id: String, pub at: i64, pub kind: Kind }\n")
        self.assert_fails("src/row.rs:1: shape EventRow")

    def test_a_different_shape_passes(self):
        self.plant(self.template, "extensions/a/src/copy.rs", "pub struct Event { pub id: Uuid, pub seen: bool }\n")
        self.assert_passes()

    def test_an_annotated_copy_passes(self):
        self.plant(self.template, "extensions/a/src/copy.rs", "// lint-ok: core-duplicate the wire spelling\n" + EVENT)
        self.assert_passes()

    def test_an_annotation_without_a_reason_fails(self):
        self.plant(self.template, "extensions/a/src/copy.rs", "// lint-ok: core-duplicate\n" + EVENT)
        self.assert_fails("extensions/a/src/copy.rs:2:")

    def test_same_name_and_module_tail_with_another_shape_fails(self):
        self.plant(self.template, "extensions/b/src/event/mod.rs", "pub enum Event { A }\n")
        self.assert_fails("extensions/b/src/event/mod.rs:1: name Event is core's type")

    def test_same_name_in_another_module_with_another_shape_passes(self):
        self.plant(self.template, "extensions/b/src/calendar.rs", "pub enum Event { Meeting }\n")
        self.assert_passes()

    def test_template_tests_and_core_test_workspace_are_not_read(self):
        self.plant(self.template, "extensions/a/tests/copy.rs", EVENT)
        self.plant(self.core, "crates/tests/unit/src/row.rs", "pub struct Row { pub a: A, pub b: B, pub c: C }\n")
        self.plant(self.template, "src/row.rs", "pub struct Row { pub a: A, pub b: B, pub c: C }\n")
        self.assert_passes()

    def test_an_allowlisted_file_passes(self):
        self.plant(self.template, "extensions/a/src/copy.rs", EVENT)
        listed = self.work / "allow.txt"
        listed.write_text("# fixture\nextensions/a/src/copy.rs  # owned by the template until the pin\n")
        self.assert_passes("--allowlist", str(listed))

    def test_a_core_root_without_crates_is_refused(self):
        result = subprocess.run(["bash", str(SCRIPT), str(self.template), str(self.work)],
                                cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
