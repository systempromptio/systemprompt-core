#!/usr/bin/env python3
"""template-joint fails on each failing step and passes when every step passes.

Each test builds a fixture template repository whose scripts/core-patch.sh,
flavour-build.sh and flavour-smoke.sh are stubs, puts a cargo shim first on
PATH, and runs the driver against it with --repo and --ref-file. A stub fails
when the environment variable named after it is set.
"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "template-joint.sh"

STUB = "#!/usr/bin/env bash\necho \"{name} $*\" >> \"$JOINT_LOG\"\n{body}exit 0\n"
STUBS = {
    "scripts/core-patch.sh": ("core-patch", "[ -z \"${FAIL_PATCH:-}\" ] || { echo 'core checkout has no crate systemprompt-x' >&2; exit 1; }\n"),
    "scripts/flavour-build.sh": ("flavour-build", "[ -z \"${FAIL_IMAGE:-}\" ] || exit 1\n"),
    "scripts/flavour-smoke.sh": ("flavour-smoke", "[ -z \"${FAIL_SMOKE:-}\" ] || exit 3\n"),
}
APART = ("extensions/ui/rust-toolchain.toml", "extensions/mobile/core/rust-toolchain.toml")
CARGO = "#!/usr/bin/env bash\necho \"cargo $*\" >> \"$JOINT_LOG\"\n[ -z \"${FAIL_CARGO:-}\" ] || exit 101\nexit 0\n"
IDENTITY = {"GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}


def git(cwd, *args):
    subprocess.run(["git", "-C", str(cwd), *args], check=True, capture_output=True, env=os.environ | IDENTITY)


class TemplateJoint(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name)
        self.repo = self.work / "template-origin"
        for rel, (name, body) in STUBS.items():
            path = self.repo / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(STUB.replace("{name}", name).replace("{body}", body))
        for rel in APART:
            path = self.repo / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("[toolchain]\nchannel = \"stable\"\n")
        git(self.repo, "init", "--quiet", "-b", "future")
        git(self.repo, "add", ".")
        git(self.repo, "commit", "--quiet", "-m", "fixture")
        self.bin = self.work / "bin"
        self.bin.mkdir()
        (self.bin / "cargo").write_text(CARGO)
        (self.bin / "cargo").chmod(0o755)
        self.log = self.work / "joint.log"

    def run_driver(self, ref="future", **failures):
        ref_file = self.work / "template-ref.txt"
        ref_file.write_text(f"# fixture\n{ref}\n")
        env = os.environ | {"PATH": f"{self.bin}:{os.environ['PATH']}", "JOINT_LOG": str(self.log), "LC_ALL": "C"}
        env |= {k: "1" for k in failures}
        return subprocess.run(
            ["bash", str(SCRIPT), "--work", str(self.work / "run"), "--ref-file", str(ref_file),
             "--repo", str(self.repo)],
            cwd=ROOT, capture_output=True, text=True, env=env,
        )

    def steps(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def test_all_green_passes_and_runs_every_step_in_order(self):
        result = self.run_driver()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        steps = self.steps()
        self.assertEqual([s.split()[0] for s in steps],
                         ["core-patch", "cargo", "cargo", "cargo", "flavour-build", "flavour-smoke"])
        self.assertEqual(steps[0], f"core-patch on {ROOT.resolve()}")
        self.assertIn("--features flavour-full", steps[1])
        self.assertEqual(steps[5], "flavour-smoke full --no-build")

    def test_core_patch_reporting_a_missing_crate_fails(self):
        result = self.run_driver(FAIL_PATCH=1)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("core checkout has no crate systemprompt-x", result.stderr)
        self.assertIn("step 'patch' failed", result.stderr)
        self.assertEqual(len(self.steps()), 1)

    def test_a_failing_smoke_fails(self):
        result = self.run_driver(FAIL_SMOKE=1)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("step 'smoke' failed", result.stderr)

    def test_a_failing_build_stops_before_the_boot(self):
        result = self.run_driver(FAIL_CARGO=1)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("step 'build' failed", result.stderr)
        self.assertNotIn("flavour-smoke", "\n".join(self.steps()))

    def test_a_ref_that_does_not_resolve_fails(self):
        result = self.run_driver(ref="no-such-branch")
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn("does not resolve", result.stderr)
        self.assertEqual(self.steps(), [])

    def test_the_committed_ref_file_names_one_ref(self):
        lines = [l.strip() for l in (ROOT / "scripts" / "template-ref.txt").read_text().splitlines()
                 if l.strip() and not l.lstrip().startswith("#")]
        self.assertEqual(lines, ["future"])


if __name__ == "__main__":
    unittest.main()
