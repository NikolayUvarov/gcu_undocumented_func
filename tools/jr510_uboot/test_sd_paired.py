"""MOB-0068 synthetic independent startup with paired WCN and an optional BOE panel."""
from pathlib import Path
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
BOARD = HERE / "files/board/jlq/jr510"
PROFILE = ["-DCONFIG_MIND_SD_AUTOBOOT", "-DCONFIG_MIND_SD_WCN", "-DCONFIG_MIND_SD_WCN_TOUCH"]


class Paired(unittest.TestCase):
    def test_otg(self):
        env = subprocess.check_output(["cpp", "-P", *PROFILE, "-DCONFIG_MIND_SD_WCN_DSI",
                                      "-DCONFIG_MIND_SD_WCN_ACCEL", BOARD / "mind.env"], text=True)
        startup = env.split("mind_boot=", 1)[1]
        self.assertNotIn("mind_link_usb", startup)
        self.assertNotIn("mind_usb vbus", startup)
        self.assertIn("mind_auto_sd", startup)
        self.assertIn("mind_fastboot", startup)
        with tempfile.TemporaryDirectory() as d:
            model = Path(d) / "otg"
            subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-fsanitize=address,undefined",
                            "-fno-sanitize-recover=all", HERE / "sd_otg_check.c", "-o", model], check=True)
            result = subprocess.check_output([model], timeout=6)
            self.assertIn(b"frost SD OTG power and role model passed", result)

    def test_charger(self):
        with tempfile.TemporaryDirectory() as d:
            model = Path(d) / "charger"
            subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-fsanitize=address,undefined",
                            "-fno-sanitize-recover=all", HERE / "charge_check.c", "-o", model], check=True)
            subprocess.run([model], check=True, timeout=6)

    def test_gates(self):
        with tempfile.TemporaryDirectory() as d:
            model = Path(d) / "model"
            subprocess.run(["cc", "-Wall", "-Werror", "-Wno-unused-function", "-fsanitize=address,undefined",
                            "-fno-sanitize-recover=all", *PROFILE, HERE / "sd_autoboot_check.c",
                            "-o", model, "-lcrypto"], check=True)
            run = subprocess.run([model], capture_output=True, check=True)
            self.assertIn(b"panel unavailable", run.stdout)
            self.assertIn(b"modem start failed", run.stdout)
            self.assertNotIn(b"id0", run.stdout + run.stderr)

    def test_recovery(self):
        env = subprocess.check_output(["cpp", "-P", *PROFILE, BOARD / "mind.env"], text=True)
        self.assertNotIn("fastboot usb", env)
        self.assertNotIn("mind_ramvol", env)
        startup = env.split("mind_boot=", 1)[1]
        mock = """
set -eu
mind_countdown() { [[ $1 == 3 && $mode == volume ]]; }
button() { [[ $1 == "Power Button" && $mode == power ]]; }
mind_fastboot() { echo "recovery"; exit 0; }
mind_sd() { echo "card"; [[ $mode != card ]]; }
mmc() { [[ $* == 'dev 0' && $mode != mmc ]]; }
mind_auto_sd() { echo "check"; [[ $mode != refused ]]; }
run() { [[ $1 == mind_link_usb && $mode != local ]]; }
setenv() { [[ $* == 'mind_sd_usb 1' ]]; echo "usb"; }
mind_log() { [[ $1 == keep ]]; }
bootefi() { [[ $1 == 0xc8000000 ]]; echo "efi"; if [[ $mode != returned ]]; then exit 0; fi; }
"""
        for mode, output in (("volume", "recovery"), ("power", "recovery"), ("card", "card recovery"),
                             ("mmc", "card recovery"), ("refused", "card check recovery"),
                             ("usb", "card check usb efi"), ("local", "card check efi"),
                             ("returned", "card check usb efi recovery")):
            with self.subTest(mode=mode):
                result = subprocess.check_output(["/bin/bash", "--noprofile", "--norc", "-c", mock + startup],
                                                 text=True, env={"PATH": "", "mode": mode}, timeout=2)
                self.assertEqual(result.splitlines()[1:], output.split())


if __name__ == "__main__":
    unittest.main()
