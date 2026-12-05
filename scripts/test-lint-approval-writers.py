#!/usr/bin/env python3
"""lint-approval-writers keeps the decision write to the approval decider.

Each test writes one fixture source file into the repository (untracked files
are in a gate's scope), runs the gate scoped to it with `--paths`, and removes
it again. A call of `record_decision_in` outside the two sanctioned files
fails (the planted violation); the same text under crates/tests/ and a file
that does not name it pass, and the core tree passes.
"""
import os
from pathlib import Path
import subprocess
import unittest
import uuid

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "lint-approval-writers.sh"
CALL = "async fn f() { ApprovalRepository::record_decision_in(&mut tx, id, &v).await; }\n"


class ApprovalWriters(unittest.TestCase):
    def setUp(self):
        self.created = []

    def tearDown(self):
        for path in self.created:
            path.unlink(missing_ok=True)

    def fixture(self, directory, body):
        path = ROOT / directory / f"lint_approval_writers_{uuid.uuid4().hex}.rs"
        path.write_text(body, encoding="utf-8")
        self.created.append(path)
        return path.relative_to(ROOT).as_posix()

    def run_gate(self, rel):
        return subprocess.run(
            ["bash", str(SCRIPT), "--paths", rel],
            cwd=ROOT,
            capture_output=True,
            text=True,
            env=os.environ | {"LC_ALL": "C"},
        )

    def test_planted_writer_fails(self):
        for directory in ("crates/app/agent-runs/src/approvals", "crates/entry/api/src"):
            with self.subTest(directory=directory):
                rel = self.fixture(directory, CALL)
                result = self.run_gate(rel)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn(rel, result.stderr)

    def test_tests_tree_is_exempt(self):
        rel = self.fixture("crates/tests/unit", CALL)
        result = self.run_gate(rel)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_other_code_passes(self):
        rel = self.fixture("crates/entry/api/src", "fn f() -> bool { true }\n")
        result = self.run_gate(rel)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_core_tree_passes(self):
        result = subprocess.run(["bash", str(SCRIPT)], cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
