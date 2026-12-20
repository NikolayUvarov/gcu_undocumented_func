"""POCO private build boundaries (100005-KRN-0427), using temporary files and public test keys only."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "scripts"), str(ROOT / "tools/jr510_uboot")]
import bench
import make_usb_image as usb
import release
import sd_releases as sd
import sign_manifest as sm

FLAGS = ("WCN_STATION", "SCAN_BENCH", "USB_NET", "UZ_TRIAL", "RATE_PROBE", "B54_UNIT", "JOIN_COUNTRY",
         "PLL_OBSERVER", "DSI_VOTE", "PANEL_GRID", "FUTURE")


class PocoRelease(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        env = patch.dict(os.environ, {"PATH": os.environ["PATH"], "HOME": str(self.dir)}, clear=True)
        env.start()
        self.addCleanup(env.stop)

    def test_any_presence_including_empty(self):
        for flag in FLAGS:
            with self.subTest(flag=flag), patch.dict(os.environ, {"MIND_POCO_" + flag: ""}):
                with self.assertRaisesRegex(ValueError, "MIND_POCO_"):
                    sm.sign_volume(self.dir)
                with self.assertRaisesRegex(ValueError, "MIND_POCO_"):
                    usb.read_payloads(self.dir)
                with self.assertRaisesRegex(ValueError, "MIND_POCO_"):
                    sd.build(self.dir / "sd", None, self.dir, self.dir)
                with self.assertRaisesRegex(release.ReleaseError, "MIND_POCO_"):
                    release.stage(1, self.dir / "stage", {"aarch64": self.dir})
                with self.assertRaisesRegex(release.ReleaseError, "MIND_POCO_"):
                    release.publish(self.dir, self.dir / "server")
                with self.assertRaisesRegex(release.ReleaseError, "MIND_POCO_"):
                    release.bundle(self.dir, self.dir / "update.zip")
                with self.assertRaisesRegex(release.ReleaseError, "MIND_POCO_"):
                    release.write_sums(self.dir)
                with self.assertRaisesRegex(release.ReleaseError, "MIND_POCO_"):
                    release.artifacts(1, self.dir / "out", ["aarch64"])
        self.assertEqual(list(self.dir.iterdir()), [])

    def test_cli_refusal_precedes_output_or_build(self):
        # Never run the tree's build scripts in place, even if a guard regresses.
        scripts = self.dir / "scripts"
        scripts.mkdir()
        for name in ("02_build.sh", "scripts/build_aarch64.sh"):
            shutil.copyfile(ROOT / name, self.dir / name)
        for cmd in (["bash", "02_build.sh"], ["bash", "scripts/build_aarch64.sh"],
                    [sys.executable, ROOT / "scripts/make_usb_image.py", "--no-build"],
                    [sys.executable, ROOT / "scripts/make_iso.py", "--arch", "aarch64"],
                    [sys.executable, ROOT / "scripts/sign_manifest.py", self.dir]):
            proc = subprocess.run(cmd, cwd=self.dir, env={**os.environ, "MIND_POCO_B54_UNIT": "never-echo"},
                                  capture_output=True, text=True, timeout=15)
            self.assertNotEqual(proc.returncode, 0)
            self.assertIn("MIND_POCO_", proc.stderr)
            self.assertNotIn("never-echo", proc.stderr + proc.stdout)
        self.assertFalse((self.dir / "aarch64_root").exists())
        self.assertFalse((self.dir / "MANIFEST").exists())

    def test_host_settings_only_for_cable_input(self):
        with patch.dict(os.environ, {"MIND_POCO_BUSID": "bus", "MIND_POCO_LOCK": "lock"}):
            with patch.object(usb, "_read_payloads", return_value={}) as read:
                self.assertEqual(usb.read_payloads(self.dir, "aarch64"), {})
                read.assert_called_once_with(self.dir, "aarch64")
            with self.assertRaisesRegex(ValueError, "MIND_POCO_"):
                usb.require_release(self.dir)
            with self.assertRaisesRegex(ValueError, "MIND_POCO_"):
                sm.sign_volume(self.dir)

    def test_sd_requires_private_inputs_and_test_keys(self):
        out = self.dir / "sd"
        with self.assertRaisesRegex(ValueError, "private"):
            sd.build(out, None, self.dir, self.dir)
        for key in bench.KEYS:
            with self.subTest(key=key), patch.dict(os.environ, {key: "must-not-read"}):
                with self.assertRaisesRegex(ValueError, "test keys"):
                    sd.build(out, None, self.dir, self.dir)
                with self.assertRaisesRegex(ValueError, "test keys"):
                    bench.build("prepare")
        self.assertFalse(out.exists())

    def private(self, name):
        root = self.dir / name
        with patch.object(bench, "OUT", root), patch.dict(os.environ, {"MIND_POCO_USB_NET": "1"}):
            bench.build("prepare")
            elf = b"\x7fELF\x02\x01" + bytes(12) + b"\xb7\0" + bytes(44)
            for file in usb.files("aarch64", root):
                if file in usb.SIGNED:
                    continue
                path = root / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(elf if file.endswith(".elf") else b"MZ")
            (root / "init.elf").write_bytes(elf + b"usb-net")
            with patch.object(sm, "build_inputs", return_value=("c" * 40, "test", "d" * 64)):
                bench.build("seal")
        return root

    def test_damaged_marker_cannot_enable_either_signing_path(self):
        source = self.dir / "volume"
        bench.create(source)
        marker = source / bench.MARKER
        marker.write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "private"):
            bench.require_private(source)
        with self.assertRaisesRegex(ValueError, "private"):
            sm.sign_volume(source)
        with self.assertRaisesRegex(release.ReleaseError, "private"):
            release.stage(1, source, {})
        marker.unlink()
        marker.symlink_to("missing")
        with self.assertRaisesRegex(ValueError, "private"):
            bench.require_private(source)
        with self.assertRaisesRegex(ValueError, "private"):
            sm.sign_volume(source)
        self.assertFalse((source / "MANIFEST").exists())

    def test_private_after_unsetting_options(self):
        base = self.private("base")
        other = self.private("other")
        out = self.dir / "sd"
        with self.assertRaisesRegex(ValueError, "private"):
            sm.sign_volume(base)
        with self.assertRaisesRegex(ValueError, "private"):
            usb.read_payloads(base, "aarch64")
        with self.assertRaisesRegex(release.ReleaseError, "private"):
            release.stage(1, out, {"aarch64": base})
        extra = other / "extra.elf"
        extra.write_bytes(b"unsigned application")
        with self.assertRaisesRegex(ValueError, "unsigned"):
            sd.build(out, None, base, other)
        extra.unlink()
        (other / "init.elf").write_bytes(b"usb-net")
        with self.assertRaisesRegex(ValueError, "not as the manifest"):
            sd.build(out, None, base, other)
        self.assertFalse(out.exists())
        with patch.object(sd.ramvol, "live_effector", side_effect=self.fake_endpoint), \
                patch.object(usb, "find_qemu_img"), patch.object(usb, "pack") as pack:
            with patch("builtins.print"):
                sd.build(out, None, base, base)
            self.assertNotIn(bench.MARKER, pack.call_args.args[0])
        self.assertIsNone(release.check(out / "releases"))
        with zipfile.ZipFile(out / "release2.zip") as package:
            self.assertNotIn(bench.MARKER, package.namelist())
            self.assertIn("releases/2/aarch64/MANIFEST", package.namelist())
        with self.assertRaisesRegex(release.ReleaseError, "private"):
            release.publish(out / "stage2", self.dir / "public")
        with self.assertRaisesRegex(release.ReleaseError, "private"):
            release.bundle(out / "releases", self.dir / "public.zip")

    @staticmethod
    def fake_endpoint(profile, endpoint, out):
        profile["data/effector/effector.conf"] = b"hostname mind-poco-c40-live\n"


if __name__ == "__main__":
    unittest.main()
