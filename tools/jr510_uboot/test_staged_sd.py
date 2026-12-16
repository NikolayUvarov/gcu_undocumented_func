#!/usr/bin/env python3
"""Exercise the real POCO staging wrapper with a local stand-in for each fastboot product."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import unittest


class Stage(unittest.TestCase):
    def exercise(self, sd, failure="", live=()):
        with tempfile.TemporaryDirectory() as root:
            d = Path(root)
            shutil.copyfile(Path(__file__).with_name("run-on-phone.sh"), d / "run-on-phone.sh")
            (d / "ramvol.py").write_text("""from pathlib import Path
import sys
out = Path(sys.argv[sys.argv.index("--out")+1])
out.with_suffix(".args").write_text(" ".join(sys.argv[1:]))
out.with_suffix(".vol").write_bytes(b"test")
out.with_suffix(".json").write_text("{}")
""")
            (d / "sudo").write_text("""#!/bin/bash
set -eu
[[ $1 == -n && $2 == stub ]]
shift 2
echo "$*" >> "$HOME/events"
[[ $* != "$FAIL" ]] || exit 1
case "$*" in
devices)
    if [[ -e "$HOME/swap" ]]; then mv "$HOME/swap" "$HOME/jr510"; else echo device; fi ;;
'getvar product') if [[ -e "$HOME/jr510" ]]; then echo 'product: jr510'; else echo 'product: frost'; fi ;;
'getvar current-slot') echo 'current-slot: a' ;;
'getvar unlocked') echo 'unlocked: yes' ;;
reboot) touch "$HOME/swap" ;;
esac
""")
            (d / "sudo").chmod(0o700)
            env = dict(HOME=root, PATH=root + os.pathsep + os.defpath, FASTBOOT="stub", FAIL=failure)
            args = ["bash", str(d / "run-on-phone.sh"), root, "--stage", "--no-wait"]
            result = subprocess.run(args + list(live) + (["--sd"] if sd else []), env=env, capture_output=True, timeout=12)
            self.assertEqual(bool(result.returncode), bool(failure), result)
            volume_args = next(d.rglob("vendor_boot-mind.args")).read_text().split()
            for flag in ("--firmware", "--no-wm"):
                self.assertEqual(volume_args.count(flag), int(flag in live))
            events = (d / "events").read_text().splitlines()
            self.assertFalse(any(line.startswith(("flash ", "erase ", "set_active")) for line in events))
            return events

    def test_staged_sd(self):
        events = self.exercise(True)
        start = events.index("oem run:mind_sd")
        self.assertGreater(start, events.index("reboot"))
        self.assertEqual(events[start+1], "oem run:mmc dev 0")
        self.assertTrue(events[start+2].startswith("stage "))
        self.assertEqual(events[-1], "continue")

    def test_plain_stage(self):
        events = self.exercise(False)
        self.assertFalse(any("mind_sd" in e or "run:mmc " in e for e in events))
        self.assertEqual(events[-1], "continue")

    def test_live_flags_do_not_select_the_card_installer(self):
        events = self.exercise(False, live=("--firmware", "--no-wm"))
        self.assertFalse(any("touch-files" in event or "radio-files" in event for event in events))
        self.assertEqual(events[-1], "continue")

    def test_card_install_refuses_live_flags_before_usb(self):
        script = Path(__file__).with_name("run-on-phone.sh")
        with tempfile.TemporaryDirectory() as root:
            env = dict(HOME=root, PATH=os.defpath, FASTBOOT="stub")
            for mode in ("--card-touch", "--card-radio-files"):
                for flag in ("--firmware", "--no-wm"):
                    for flags in ([mode, root, flag], [flag, mode, root]):
                        with self.subTest(flags=flags):
                            run = subprocess.run(["bash", str(script), root, *flags], env=env,
                                                 capture_output=True, text=True, timeout=5)
                            self.assertNotEqual(run.returncode, 0)
                            self.assertIn("card mode is exclusive", run.stderr)
                            self.assertFalse((Path(root) / ".local").exists())

    def test_failed_sd(self):
        for command in ("oem run:mind_sd", "oem run:mmc dev 0"):
            events = self.exercise(True, command)
            self.assertEqual(events[-2:], [command, "oem run:mind_fastboot"])
            self.assertFalse(any(e == "continue" or e.startswith("stage ") for e in events))


if __name__ == "__main__":
    unittest.main()
