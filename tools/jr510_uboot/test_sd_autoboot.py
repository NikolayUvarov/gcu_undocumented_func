"""POCO independent SD enrollment, private state and recovery checks."""
import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import sd_session as sd

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


class Auto(unittest.TestCase):
    def test_model(self):
        with tempfile.TemporaryDirectory() as d:
            model = Path(d) / "model"
            subprocess.run(["cc", "-Wall", "-Werror", "-Wno-unused-function", HERE / "sd_autoboot_check.c",
                            "-o", model, "-lcrypto"], check=True)
            result = subprocess.run([model], check=True, capture_output=True)
            self.assertIn(b"seed renewed", result.stdout)
            self.assertIn(b"renewal failed", result.stdout)

    def test_private_state(self):
        source = f'''
extern crate alloc;
#[path = "{ROOT}/vfs_server/src/fat.rs"] mod fat;
#[path = "{ROOT}/vfs_server/src/zone.rs"] mod zone;
use zone::Zone;
fn main() {{
    for user in [false, true] {{
        for badge in 0..=u16::MAX {{
            let system = Zone::root("", user).below("SYSTEM", badge, Some("B"));
            for name in ["BOOTRNG", "bootrng"] {{
                assert_eq!(system.below(name, badge, Some("B")), Zone::Hidden);
                assert_eq!(system.scope(true).below(name, badge, None), Zone::Hidden);
            }}
        }}
    }}
}}
'''
        badges = [line for line in (ROOT / "libmind/src/fs.rs").read_text().splitlines()
                  if line.startswith("pub const BADGE_")]
        with tempfile.TemporaryDirectory() as d:
            check = Path(d) / "check"
            subprocess.run(["rustc", "--edition=2021", "-Adead_code", "-o", check, "-"],
                           input=("\n".join(badges) + source).encode(), check=True)
            subprocess.run([check], check=True)

    def test_enroll(self):
        card = sd.Card("test")
        with tempfile.TemporaryDirectory() as d, patch.object(card, "run"), patch.object(card, "timer") as timer, \
                patch.object(sd, "deliver") as deliver:
            loader = Path(d) / "root.efi"
            loader.write_bytes(b"MZfake")
            timer.return_value = None
            with self.assertRaisesRegex(ValueError, "pinned"):
                card.enroll(loader)
            timer.return_value = b"timer"
            with self.assertRaisesRegex(ValueError, "autorun"):
                card.enroll(loader)
            deliver.assert_not_called()
            timer.return_value = None
            with patch.object(sd, "AUTO_ROOT", hashlib.sha256(loader.read_bytes()).digest()):
                card.enroll(loader)
                card.enroll(loader)
                packets = [call.args[0] for call in deliver.call_args_list]
                self.assertEqual(len(packets), 2)
                self.assertNotEqual(packets[0][40:72], packets[1][40:72])
                for packet in packets:
                    self.assertEqual(len(packet), 76)
                    self.assertEqual(packet[:40], b"MIND-A01" + sd.AUTO_ROOT)
                self.assertEqual(deliver.call_args.args[1:], ("test", "sd-enroll"))

    def test_no_export(self):
        card = sd.Card("test")
        with tempfile.TemporaryDirectory() as d, patch.object(card, "read") as read:
            path = Path(d) / "image"
            for operation in [card.snapshot, card.compare]:
                with patch.object(card, "run", side_effect=[None, ValueError("private")]):
                    with self.assertRaisesRegex(ValueError, "private"):
                        operation(path)
                self.assertFalse(path.exists())
                read.assert_not_called()

    def test_bad_profile(self):
        with tempfile.TemporaryDirectory() as d:
            fake = Path(d) / "root.efi"
            fake.write_bytes(b"MZfake")
            result = subprocess.run(["bash", HERE / "build.sh", "--sd-autoboot", fake, "--out", d],
                                    capture_output=True, timeout=3)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"pinned", result.stderr)
