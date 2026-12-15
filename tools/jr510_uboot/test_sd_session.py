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

    def test_write_fence(self):
        card = sd.Card("fastboot")
        with patch.object(card, "fb") as fb, patch.object(card, "read", return_value=bytes(512)):
            for sector, size in [(0, 512), (62, 512), (63, 0), (63, 511), (1032191, 1024), (1032192, 512)]:
                with self.assertRaises(ValueError):
                    card.write(sector, bytes(size))
            fb.assert_not_called()
            card.write(1032191, bytes(512))
            self.assertEqual(fb.call_args.args, ("oem", f"run:mmc write {sd.BUF} {1032191:x} 1"))
            with self.assertRaisesRegex(ValueError, "readback"):
                card.write(63, b"x" * 512)

    def test_compare_before_write(self):
        data = bytearray(67 * 512)
        data[510:512] = data[64 * 512 - 2:64 * 512] = b"\x55\xaa"
        for i, part in enumerate(sd.PARTS):
            struct.pack_into("<B3xII", data, 450 + 16 * i, *part)
        data[63 * 512 + 43:63 * 512 + 62] = b"MIND CORE  FAT16   "
        card = sd.Card("fastboot")
        writes = []

        def change(lba, buf):
            data[lba * 512:lba * 512 + len(buf)] = buf
            writes.append(lba)

        with tempfile.TemporaryDirectory() as d, patch.multiple(sd, END=67, STEP=2, LENGTH=4), \
                patch.object(card, "run"), patch.object(card, "write", change), \
                patch.object(card, "read", lambda start, n: bytes(data[start * 512:(start + n) * 512])):
            before, after = Path(d) / "before", Path(d) / "after"
            before.write_bytes(data)
            candidate = data.copy()
            candidate[64 * 512] = candidate[-1] = 1
            after.write_bytes(candidate)
            sha = hashlib.sha256(candidate).hexdigest()
            with self.assertRaisesRegex(ValueError, "digest"):
                card.provision(before, after, "bad")
            data[-1] = 2
            with self.assertRaisesRegex(ValueError, "differs"):
                card.provision(before, after, sha)
            self.assertEqual(writes, [])
            data[-1] = 0
            card.provision(before, after, sha)
            self.assertEqual(writes, [65, 63])
            self.assertEqual(candidate, data)

    def test_only_the_generated_timer(self):
        from ramvol import autorun
        card = sd.Card("fastboot")
        with patch.object(card, "timer", side_effect=[None, b"owner", autorun(20), None]), patch.object(card, "run") as run:
            for _ in range(2):
                with self.assertRaisesRegex(ValueError, "exact"):
                    card.remove_timer()
            run.assert_not_called()
            card.remove_timer()
            self.assertEqual([c.args[0] for c in run.call_args_list], ["fatrm mmc 0:1 /autorun.msh", "mmc rescan"])

    def test_no_mixed_modes(self):
        script = Path(__file__).with_name("run-on-phone.sh")
        for flag in ["--stage", "--log", "--swap", "--usbhost", "--host-seed", "--sd", "--card-inspect"]:
            p = subprocess.run(["bash", script, ".", "--card-inspect", flag], capture_output=True, timeout=3)
            self.assertNotEqual(p.returncode, 0)
            self.assertIn(b"card", p.stderr)
