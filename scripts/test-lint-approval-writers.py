#!/usr/bin/env python3
"""lint-approval-writers keeps the decision write to the approval decider.

Each test writes one fixture source file into the repository (untracked files
are in a gate's scope), runs the gate scoped to it with `--paths`, and removes
it again. A call of `record_decision_in` outside the two sanctioned files
fails (the planted violation); so does SQL that sets a decision or sealed
column of `approval_requests` outside the decider's write and the expiry in
governance's repository: a new writer in that repository, a runtime
`format!` query in the database crate's allowlisted admin path, and a copy of
the decider's own write anywhere else. The same text under crates/tests/, a
spend that sets only `consumed_at`, and a file that names neither pass, and
the core tree passes.
"""
import os
from pathlib import Path
import subprocess
import unittest
import uuid

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "lint-approval-writers.sh"
CALL = "async fn f() { ApprovalRepository::record_decision_in(&mut tx, id, &v).await; }\n"
GOVERNANCE_WRITER = '''async fn approve(pool: &PgPool, id: &str) {
    sqlx::query!(
        r#"
        UPDATE approval_requests
        SET status = 'approved', decision_marker = 'approval_decider',
            decision_seal = $2
        WHERE call_id = $1
        "#,
        id,
        "seal",
    );
}
'''
ADMIN_RUNTIME = '''fn forge(table: &str) -> String {
    let sql = format!("UPDATE approval_requests SET mcp_tool = $2 WHERE call_id = $1");
    sqlx::query(&sql);
    sql
}
'''
COPIED_RECORD = '''fn record() {
    sqlx::query!(
        "UPDATE approval_requests
         SET status = $2, approver_id = $3, approver_username = $4,
             decision_note = $5, decided_at = $6, allow_admits_until = $7,
             decision_seal = $8, decision_marker = 'approval_decider'
         WHERE call_id = $1 AND status = 'pending'",
    );
}
'''
SPEND_ONLY = '''fn spend() {
    sqlx::query!("UPDATE approval_requests SET consumed_at = NOW() WHERE call_id = $1");
}
'''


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

    def test_planted_decision_sql_fails(self):
        cases = (
            ("crates/infra/governance/src/policy/approval/repository", GOVERNANCE_WRITER),
            ("crates/infra/database/src/admin", ADMIN_RUNTIME),
            ("crates/app/agent-runs/src/approvals", COPIED_RECORD),
        )
        for directory, body in cases:
            with self.subTest(directory=directory):
                rel = self.fixture(directory, body)
                result = self.run_gate(rel)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn(rel, result.stderr)
                self.assertIn("UPDATE approval_requests SET", result.stderr)

    def test_a_spend_passes(self):
        rel = self.fixture("crates/infra/governance/src/policy/approval/repository", SPEND_ONLY)
        result = self.run_gate(rel)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_decision_sql_under_tests_is_exempt(self):
        rel = self.fixture("crates/tests/unit", COPIED_RECORD)
        result = self.run_gate(rel)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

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
