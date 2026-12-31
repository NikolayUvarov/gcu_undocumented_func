#!/usr/bin/env python3
"""The gate fails when any one of its compiles, builds or tests fails (175-KRN-0046, audit A06).

The host tests and the x86 test programs run as CI's steps and ci_local.sh's groups run them, with rustc, cargo and
python3 replaced by stand-ins that count their calls. Every call is made to fail in turn, a test binary too; each run
must end nonzero. Nothing is compiled. The runs go side by side, on half the processors (000-KRN-0450): each has a
place of its own, where its stand-ins count and write.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import queue
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
# A stand-in: counts its call; fails when the count is $STUB_FAIL; rustc's -o output becomes a test binary that does the same.
# Plain sh with as few processes as can be: a run makes some 900 calls, and there is a run for each of them (000-KRN-0487).
STUB = r'''#!/bin/sh
read -r n < "$STUB_DIR/count"; n=$((n + 1)); echo $n > "$STUB_DIR/count"
[ $n = "$STUB_FAIL" ] && { echo "stand-in call $n fails"; exit 42; }
while [ $# -gt 0 ]; do
    if [ "$1" = -o ]; then
        case $2 in "$MIND_TEST_OUT"/*) ;; *) echo "stand-in told to write $2, outside MIND_TEST_OUT"; exit 99 ;; esac
        [ -d "${2%/*}" ] || mkdir -p "${2%/*}"
        [ -e "$2" ] || ln -s "$STUB_DIR/step" "$2"
    fi
    shift
done
exit 0
'''
STEP = '''#!/bin/sh
read -r n < "$STUB_DIR/count"; n=$((n + 1)); echo $n > "$STUB_DIR/count"
[ $n = "$STUB_FAIL" ] && { echo "test binary call $n fails"; exit 1; }
exit 0
'''


def github_step(name):
    """The run: of CI's step `name`, as GitHub runs it (bash -e)."""
    workflow = (ROOT / ".github/workflows/ci.yml").read_text()
    match = re.search(rf"\n      - name: {re.escape(name)}\n(?:        if: .*\n)?        run: (.*)\n", workflow)
    assert match, f"CI has no step {name!r}"
    assert match[1] != "|", f"CI's step {name!r} should be one command"
    return match[1]


def local_group(name):
    """The command of ci_local.sh's group `name`, as run_part evaluates it."""
    script = (ROOT / "scripts/ci_local.sh").read_text()
    match = re.search(rf'"{re.escape(name)}\|([^"]*)"', script)
    assert match, f"ci_local.sh has no group {name!r}"
    return match[1]


def place(base):
    """A run's own place: its stand-ins, their count and what they write."""
    stubs = base / "bin"
    stubs.mkdir(parents=True)
    for name, text in (("rustc", STUB), ("cargo", STUB), ("python3", STUB), ("step", STEP)):
        (stubs / name).write_text(text)
        (stubs / name).chmod(0o755)
    return base


def run(command, base, fail):
    stubs = base / "bin"
    (stubs / "count").write_text("0")
    env = {**os.environ, "PATH": f"{stubs}:{os.environ['PATH']}", "STUB_DIR": str(stubs), "STUB_FAIL": str(fail), "MIND_TEST_OUT": str(base / "out"), "MIND_HOST_JOBS": "1", "MIND_HOST_RUNS": "1"}  # one compile at a time, so the stand-ins count in order
    result = subprocess.run(["bash", "-e", "-c", command], cwd=ROOT, env=env, capture_output=True, text=True)
    return result.returncode, int((stubs / "count").read_text())


def main():
    failures = []
    jobs = max(1, (os.cpu_count() or 1) // 2)
    with tempfile.TemporaryDirectory(prefix="mind-gate-test-") as temporary, ThreadPoolExecutor(jobs) as pool:
        places = queue.Queue()
        for job in range(jobs):
            places.put(place(Path(temporary) / str(job)))

        def once(command, fail):
            base = places.get()
            try:
                return run(command, base, fail)
            finally:
                places.put(base)

        # The gate's two host groups run host_tests.sh's two parts (000-KRN-0405): each passes, and together they make
        # CI's calls, none lost or twice; failing each call in turn is CI's step's check, which runs both parts.
        parts = [once(local_group(name), 0) for name in ("host tests", "host tests, crates")]
        whole = once(github_step("Host tests"), 0)
        if any(status != 0 for status, _ in parts + [whole]) or min(calls for _, calls in parts) < 10 or sum(calls for _, calls in parts) != whole[1]:
            failures.append(f"ci_local's host groups: {parts} against CI's {whole}")
        print(f"{'FAIL' if failures else 'PASS'}: ci_local's two host groups make CI's {whole[1]} calls between them")
        entries = [("CI: Host tests", github_step("Host tests")),
                   ("CI: Test programs", github_step("Test programs")),
                   ("ci_local: build (x86 test programs)", local_group("build (x86 test programs)"))]
        for label, command in entries:
            status, calls = once(command, 0)
            if status != 0 or calls < 10:
                failures.append(f"{label}: {status} with no call failing, {calls} calls")
                continue
            runs = pool.map(lambda fail: once(command, fail), range(1, calls + 1))
            for fail, (status, _) in enumerate(runs, 1):
                if status == 0:
                    failures.append(f"{label}: call {fail} of {calls} failed, the run passed")
            print(f"{'FAIL' if any(f.startswith(label) for f in failures) else 'PASS'}: {label}, each of {calls} calls failing in turn")
    if failures:
        sys.exit("FAIL:\n  " + "\n  ".join(failures))


if __name__ == "__main__":
    main()
