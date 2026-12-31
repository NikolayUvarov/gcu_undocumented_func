#!/usr/bin/env python3
"""Host test of qemu_smoke.py's start of an aarch64 machine whose firmware stops before it loads anything (000-KRN-0479): the
machine is started again, up to FIRMWARE_STARTS times, its state kept and the stop said; a firmware that got on, a QEMU that ended, another
architecture and a machine with a socket of the test's are started once. QEMU is a script that says what each start says."""
import argparse, contextlib, importlib.util, io, pathlib, sys, tempfile, time, unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tests"))
spec = importlib.util.spec_from_file_location("qemu_smoke", ROOT / "tests/qemu_smoke.py")
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)

BOOTS = "\\033[2J\\nBdsDxe: loading Boot0001\\nBdsDxe: starting Boot0001\\nMIND> \\n"
STOPS = "\\033[2J"
QEMU = '''#!/bin/sh
echo x >> "{0}/starts"
n=$(wc -l < "{0}/starts")
for variables; do case "$variables" in *vars.fd) cp "${{variables##*file=}}" "{0}/vars-$n"; echo written > "${{variables##*file=}}";; esac; done
printf "$(sed -n "${{n}}p" "{0}/says")"
[ -f "{0}/ends-$n" ] && exit 1
exec sleep 60
'''


class Firmware(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.at = pathlib.Path(self.temp.name)
        self.before, tempfile.tempdir = tempfile.tempdir, self.temp.name
        (self.at / "qemu").write_text(QEMU.format(self.at))
        (self.at / "qemu").chmod(0o755)
        (self.at / "AAVMF_VARS").write_text("as shipped")
        self.waits = smoke.FIRMWARE_WAIT, smoke.STUCK_AGAIN, smoke.VM.hmp
        smoke.FIRMWARE_WAIT, smoke.STUCK_AGAIN, smoke.VM.hmp = 1, 0, lambda vm, command: f"asked for {command}"

    def tearDown(self):
        smoke.FIRMWARE_WAIT, smoke.STUCK_AGAIN, smoke.VM.hmp = self.waits
        tempfile.tempdir = self.before
        self.temp.cleanup()

    def boot(self, *says, arch="aarch64", **more):
        """A machine whose QEMU says one of `says` a start: the machine and what the harness printed."""
        (self.at / "says").write_text("".join(line + "\n" for line in says))
        args = argparse.Namespace(qemu=str(self.at / "qemu"), arch=arch, cpus=4, firmware="none", aavmf_code="none", aavmf_vars=str(self.at / "AAVMF_VARS"))
        with contextlib.redirect_stdout(io.StringIO()) as said:
            vm = smoke.VM(args, "disk", prompt=False, **more)
        self.addCleanup(vm.close)
        return vm, said.getvalue()

    def started(self, times):
        """QEMU was started `times` times, and not again in the 0.2 s after."""
        count = lambda: len((self.at / "starts").read_text().split()) if (self.at / "starts").exists() else 0
        deadline = time.monotonic() + 10
        while count() < times and time.monotonic() < deadline:
            time.sleep(.02)
        time.sleep(.2)
        self.assertEqual(count(), times)

    def test_a_firmware_that_stops_is_started_again(self):
        vm, said = self.boot(STOPS, BOOTS)
        vm.expect("MIND> ", timeout=5)
        self.started(2)
        self.assertIn("NOTE: the firmware stopped before it loaded anything", said)
        record = next(self.at.glob("mind-core-stuck-*-1.log")).read_text()
        self.assertIn("asked for info registers -a", record)
        # Each start has the variables as shipped, not as the start before left them.
        self.assertEqual([(self.at / f"vars-{n}").read_text() for n in (1, 2)], ["as shipped"] * 2)

    def test_twice_in_a_row(self):
        vm, said = self.boot(STOPS, STOPS, BOOTS, BOOTS)
        vm.expect("MIND> ", timeout=5)
        self.started(3)
        self.assertEqual([said.count(f"started again, start {n} ") for n in (2, 3, 4)], [1, 1, 0])

    def test_not_for_ever(self):
        vm, _ = self.boot(*[STOPS] * smoke.FIRMWARE_STARTS, BOOTS)
        with self.assertRaisesRegex(AssertionError, "Timeout waiting for 'MIND> '"):
            vm.expect("MIND> ", timeout=1)
        self.started(smoke.FIRMWARE_STARTS)

    def test_a_firmware_that_got_on_is_left_alone_and_its_text_kept(self):
        vm, said = self.boot("BdsDxe: loading Boot0001\\n", BOOTS)
        self.assertEqual(said, "")
        vm.expect("BdsDxe: loading Boot0001", timeout=5)
        self.started(1)

    def test_a_qemu_that_ended_is_reported_as_ever(self):
        (self.at / "ends-1").touch()
        vm, said = self.boot("qemu: no such drive\\n", BOOTS)
        with self.assertRaisesRegex(AssertionError, "QEMU exited 1: qemu: no such drive"):
            vm.expect("MIND> ", timeout=5)
        self.assertEqual(said, "")
        self.started(1)

    def test_who_is_started_once(self):
        for more in ({"arch": "x86_64"}, {"extra": ["-chardev", "socket,id=chrtpm,path=/none"]}, {"serial": "pty"}):
            (self.at / "starts").unlink(missing_ok=True)
            _, said = self.boot(STOPS, BOOTS, **more)
            self.assertEqual(said, "", more)
            self.started(1)


if __name__ == "__main__":
    unittest.main()
