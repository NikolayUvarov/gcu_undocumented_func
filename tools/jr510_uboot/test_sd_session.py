"""Offline checks for a dedicated MIND card and the JR510 handoff."""
import hashlib
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import sd_session as sd


class Handset(unittest.TestCase):
    def test_card_layout(self):
        data = bytearray(64 * 512)
        data[510:512] = data[-2:] = b"\x55\xaa"
        for i, part in enumerate(sd.PARTS):
            struct.pack_into("<B3xII", data, 450 + 16 * i, *part)
        data[63 * 512 + 43:63 * 512 + 62] = b"MIND CORE  FAT16   "
        self.assertEqual(sd.verify_prefix(data), hashlib.sha256(data).hexdigest())
        for position in [450, 454, 458, 494, 510, 63 * 512 + 43, -1]:
            data[position] ^= 1
            with self.assertRaises(ValueError):
                sd.verify_prefix(data)
            data[position] ^= 1
        with self.assertRaises(ValueError):
            sd.verify_prefix(data[:-1])

    def test_read_outside_the_image_never_starts(self):
        card = sd.Card("absent")
        for lba, n in [(0, 0), (-1, 1), (0, 32769), (sd.END, 1), (sd.END - 1, 2)]:
            with self.assertRaises(ValueError):
                card.read(lba, n)

    def test_efi_seed(self):
        with tempfile.TemporaryDirectory() as d, patch("sd_session.time.time", return_value=1797344000):
            loader = Path(d) / "loader"
            loader.write_bytes(b"MZdata")
            a, b = sd.card_packet(loader), sd.card_packet(loader)
            self.assertEqual(len(a), 76)
            self.assertEqual(a[:40], b"MIND-S01" + hashlib.sha256(b"MZdata").digest())
            self.assertNotEqual(a[40:72], b[40:72])
            self.assertEqual(a[72:], struct.pack(">I", 1797344000))
            loader.write_bytes(b"other")
            with self.assertRaises(ValueError):
                sd.card_packet(loader)

    def test_no_mixed_modes(self):
        script = Path(__file__).with_name("run-on-phone.sh")
        for flag in ["--stage", "--log", "--swap", "--usbhost", "--host-seed", "--sd", "--card-inspect"]:
            p = subprocess.run(["bash", script, ".", "--card-inspect", flag], capture_output=True, timeout=3)
            self.assertNotEqual(p.returncode, 0)
            self.assertIn(b"card", p.stderr)
