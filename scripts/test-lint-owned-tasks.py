#!/usr/bin/env python3
"""lint-owned-tasks reports every detached spawn, including one whose handle
lives in a variable, and passes owned spawns.

Each test writes one Rust file into a temporary root, runs the gate against
that root and reads its exit code and report.
"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
GATE = ROOT / "scripts" / "lint-owned-tasks.sh"


def scan(body):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "src"
        root.mkdir()
        (root / "lib.rs").write_text(body)
        return subprocess.run(
            ["bash", str(GATE), str(root)],
            cwd=tmp,
            capture_output=True,
            text=True,
            env=os.environ | {"LC_ALL": "C"},
        )


def wrap(line):
    return "fn start(runtime: &Handle) {\n    " + line + "\n}\n"


class HandleInVariable(unittest.TestCase):
    def assert_reported(self, line):
        result = scan(wrap(line))
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("detached-spawn", result.stderr)

    def test_runtime_variable_spawn_is_reported(self):
        self.assert_reported("let task = runtime.spawn(work());")

    def test_short_and_handle_names_are_reported(self):
        self.assert_reported("rt.spawn(work());")
        self.assert_reported("let joined = handle.spawn_blocking(work);")

    def test_field_and_accessor_spawns_are_reported(self):
        self.assert_reported("self.runtime.spawn(work());")
        self.assert_reported("let task = runtime()?.spawn(work());")

    def test_struct_field_holding_the_handle_is_reported(self):
        self.assert_reported("held.live = Some(Live { task: runtime.spawn(work()) });")


class OwnedSpawns(unittest.TestCase):
    def assert_passes(self, line):
        result = scan(wrap(line))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("lint-owned-tasks: OK", result.stdout)

    def test_owned_task_passes(self):
        self.assert_passes('let task = OwnedTask::spawn("relay", work());')

    def test_background_tasks_passes(self):
        self.assert_passes('tasks.spawn("audit", work());')

    def test_process_command_spawn_passes(self):
        self.assert_passes("let child = command.spawn()?;")

    def test_commented_spawn_passes(self):
        self.assert_passes("// runtime.spawn(work());")


if __name__ == "__main__":
    unittest.main()
