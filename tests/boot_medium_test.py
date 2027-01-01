"""scripts/boot_medium.py: the boot disk's own marker (800-LNK-0023), its file and what a write leaves on a disk; no disk is touched."""
import base64
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import boot_medium as bm  # noqa: E402
import make_usb_image  # noqa: E402

ID = "0123456789abcdef0123456789abcdef"
OWN = f"version 1\nid {ID}\nlabel Transcend\n".encode()


class File(unittest.TestCase):
    def test_a_marker_is_read_with_and_without_a_label(self):
        self.assertEqual(bm.parse(OWN), (ID, "Transcend"))
        self.assertEqual(bm.parse(OWN.replace(b"\n", b"\r\n")), (ID, "Transcend"))
        self.assertEqual(bm.parse(bm.make(ID)), (ID, None))
        self.assertEqual(bm.parse(bm.make(ID, "a stick of two words")), (ID, "a stick of two words"))

    def test_anything_else_is_a_medium_without_a_marker(self):
        for bad in (b"", b"\xff" * 20, OWN.replace(b"version 1", b"version 2"), OWN.replace(b"version 1\n", b""), OWN + b"id " + ID.encode() + b"\n",
                    OWN + b"serial 1\n", OWN.replace(ID.encode(), b"0" * 32), OWN.replace(b"abcdef", b"ABCDEF"), OWN.replace(ID.encode(), ID[1:].encode()),
                    OWN.replace(b"Transcend", b"a\x07b"), OWN.replace(b"Transcend", "\u0085x".encode()), OWN.replace(b"Transcend", b"x" * 81),
                    OWN.replace(b" Transcend", b""), OWN + b"\n" * bm.MOST):
            self.assertIsNone(bm.parse(bad), bad)

    def test_a_label_of_eighty_bytes_and_no_more(self):
        self.assertIsNone(bm.label_fault("я" * 40))
        self.assertIn("more than 80 bytes", bm.label_fault("я" * 40 + "x"))
        self.assertLessEqual(len(bm.make(ID, "я" * 40)), bm.MOST)


class Write(unittest.TestCase):
    def test_the_disk_keeps_its_own(self):
        data, said = bm.following(OWN, "Another Name")
        self.assertEqual(data, OWN)
        self.assertIn("(kept), label Transcend", said)

    def test_a_disk_without_one_gets_a_new_id_and_its_name(self):
        seen = set()
        for old in (b"", b"version 9\n"):
            for _ in range(50):
                medium, label = bm.parse(bm.following(old, "JetFlash  Transcend\x0016GB ")[0])
                self.assertEqual(label, "JetFlash Transcend 16GB")
                seen.add(medium)
        self.assertEqual(len(seen), 100)
        self.assertNotIn(ID, seen)

    def test_a_copied_disk_is_given_a_new_id_when_asked(self):
        medium, label = bm.parse(bm.following(OWN, "", fresh=True)[0])
        self.assertNotEqual(medium, ID)
        self.assertEqual(label, "Transcend")

    def test_a_label_given_wins_and_the_id_stays(self):
        self.assertEqual(bm.parse(bm.following(OWN, "x", "The blue one")[0]), (ID, "The blue one"))

    def test_a_long_name_is_cut_at_a_character(self):
        label = bm.parse(bm.following(b"", "я" * 60)[0])[1]
        self.assertEqual(label, "я" * 40)
        self.assertIsNone(bm.parse(bm.following(b"", " \x01 ")[0])[1])

    def test_the_command(self):
        def run(*args):
            return subprocess.run([sys.executable, str(ROOT / "scripts/boot_medium.py"), *args], capture_output=True, text=True, timeout=60)
        done = run("next", base64.b64encode(OWN).decode(), "-", "--label=-c 1")
        self.assertEqual(bm.parse(base64.b64decode(done.stdout.split("\n")[0])), (ID, "-c 1"), done.stderr)
        self.assertEqual(run("next", "-", "-").returncode, 0)
        self.assertEqual(run("label", "--", "Transcend").returncode, 0)
        self.assertIn("control character", run("label", "--", "a\tb").stderr)

    def test_the_writer_reads_and_writes_this_file(self):
        script = (ROOT / "scripts/build_and_write.sh").read_text()
        folder, name = bm.FILE.replace("/", "\\").rsplit("\\", 1)
        self.assertIn(f":\\{folder}\\{name}", script)
        self.assertIn(f":\\{folder}'; $f = \"$d\\{name}\"", script)

    def test_no_image_holds_a_marker(self):
        for arch in ("x86_64", "aarch64"):
            self.assertFalse([name for name in make_usb_image.files(arch) if str(name).startswith("data/bootdisk")])


if __name__ == "__main__":
    unittest.main()
