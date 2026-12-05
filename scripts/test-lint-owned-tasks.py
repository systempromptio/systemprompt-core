#!/usr/bin/env python3
"""lint-owned-tasks reports every detached spawn, including one on a tokio
runtime handle held in a binding, field or accessor under any name, and passes
owned spawns and the owner modules.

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

PRELUDE = """use tokio::runtime::{Handle, Runtime};

struct Holder {
    runtime: Handle,
}

fn runtime() -> Result<&'static Runtime, Error> {
    todo()
}
"""


def scan(body, owner=False):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "src"
        root.mkdir()
        source = root / "lib.rs"
        source.write_text(body)
        args = ["bash", str(GATE)]
        if owner:
            allowlist = Path(tmp) / "owners.txt"
            allowlist.write_text(f"{source}\n")
            args += ["--allowlist", str(allowlist)]
        return subprocess.run(
            [*args, str(root)],
            cwd=tmp,
            capture_output=True,
            text=True,
            env=os.environ | {"LC_ALL": "C"},
        )


def wrap(line):
    return (PRELUDE + "fn start(rt: &Handle, handle: Handle, tokio_handle: &Handle) {\n"
            "    let executor = Handle::current();\n    " + line + "\n}\n")


class HandleInVariable(unittest.TestCase):
    def assert_reported(self, line):
        result = scan(wrap(line))
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("detached-spawn", result.stderr)

    def test_a_handle_under_any_name_is_reported(self):
        self.assert_reported("let task = tokio_handle.spawn(work());")
        self.assert_reported("executor.spawn(work());")

    def test_parameter_names_are_reported(self):
        self.assert_reported("rt.spawn(work());")
        self.assert_reported("let joined = handle.spawn_blocking(work);")

    def test_field_and_accessor_spawns_are_reported(self):
        self.assert_reported("self.runtime.spawn(work());")
        self.assert_reported("let task = runtime()?.spawn(work());")

    def test_struct_field_holding_the_handle_is_reported(self):
        self.assert_reported("held.live = Some(Live { task: tokio_handle.spawn(work()) });")


class OwnedSpawns(unittest.TestCase):
    def assert_passes(self, line, owner=False):
        result = scan(wrap(line), owner=owner)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("lint-owned-tasks: OK", result.stdout)

    def test_owned_task_passes(self):
        self.assert_passes('let task = OwnedTask::spawn("relay", work());')

    def test_background_tasks_passes(self):
        self.assert_passes('tasks.spawn("audit", work());')

    def test_join_set_and_process_spawns_pass(self):
        self.assert_passes("connections.spawn(carry(inbound));")
        self.assert_passes("let child = command.spawn()?;")

    def test_commented_spawn_passes(self):
        self.assert_passes("// tokio_handle.spawn(work());")

    def test_a_handle_spawn_in_an_owner_module_passes(self):
        self.assert_passes("let supervisor = tokio_handle.spawn(work());", owner=True)


if __name__ == "__main__":
    unittest.main()
