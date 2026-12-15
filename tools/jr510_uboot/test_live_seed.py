"""USB seed packet tests. The host memory file is anonymous and goes away on errors too."""
import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import live_seed


class Seed(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "live.vol"
        payload = b"z" * 512
        self.digest = hashlib.sha256(payload).digest()
        header = f"MIND-RAMVOL 1\nsize=1024\nsha256={self.digest.hex()}\nmode=iso\n"
        self.path.write_bytes(header.encode().ljust(512, b"\0") + payload)

    def test_new_seed_per_stage(self):
        one, two = live_seed.packet(self.path), live_seed.packet(self.path)
        self.assertEqual(len(one), 72)
        self.assertEqual(one[:40], b"MIND-R01" + self.digest)
        self.assertTrue(one[40:] != two[40:])

    def test_bad_volume(self):
        good = self.path.read_bytes()
        for v in (good[:-1], good[:512], good.replace(b"iso", b"mbr"), good[:-1] + b"X"):
            self.path.write_bytes(v)
            with self.assertRaises(ValueError):
                live_seed.packet(self.path)

    def test_temporary_transfer(self):
        for success in (False, True):
            calls = []
            def transport(args, check):
                calls.append(args)
                if args[3] == "stage":
                    fd = Path(args[4])
                    self.assertEqual(fd.read_bytes()[:40], b"MIND-R01" + self.digest)
                    if not success:
                        raise OSError()
            with patch.object(subprocess, "run", transport):
                if success:
                    live_seed.send(self.path, "fastboot")
                    self.assertEqual(calls[1][3:], ["oem", "board:live-seed"])
                else:
                    with self.assertRaises(OSError):
                        live_seed.send(self.path, "fastboot")
                    self.assertEqual(len(calls), 1)
            self.assertFalse(Path(calls[0][4]).exists())
            self.assertEqual(list(self.path.parent.iterdir()), [self.path])


if __name__ == "__main__":
    unittest.main()
