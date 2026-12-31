#!/usr/bin/env python3
"""Tests of the signing tool for application packages (scripts/app_package.py, 750-UPD-0019, 264-UPD-0058): it builds
apppkg/tests/fixture's MANIFEST (format 3) and MANIFEST.SIG again byte for byte (the device's check, `apppkg`, verifies
that fixture in its own tests); its checker refuses formats 1 and 2 with their names, a helper naming a file not in the package,
a changed file, a changed manifest, another key, a signature without the package prefix, another architecture and a
release too old. The tool signs no package whose programs the device would not run (205-UPD-0068)."""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
import app_package as ap  # noqa: E402
import sign_manifest as sm  # noqa: E402

FIXTURE = ROOT / "apppkg/tests/fixture"
PUBLIC = sm.public_key(ap.TEST_SEED)


class AppPackage(unittest.TestCase):
    def copy(self, where):
        target = Path(where) / "pkg"
        shutil.copytree(FIXTURE, target)
        return target

    def test_the_fixture_is_built_again_byte_for_byte(self):
        with tempfile.TemporaryDirectory() as where:
            pkg = self.copy(where)
            (pkg / "MANIFEST").unlink()
            (pkg / "MANIFEST.SIG").unlink()
            ap.build(pkg, "hello", 3, "x86_64", 7, ap.TEST_SEED)
            self.assertEqual((pkg / "MANIFEST").read_bytes(), (FIXTURE / "MANIFEST").read_bytes())
            self.assertEqual((pkg / "MANIFEST.SIG").read_bytes(), (FIXTURE / "MANIFEST.SIG").read_bytes())
            self.assertIsNone(ap.check(pkg, PUBLIC, "x86_64", 7))

    def test_an_earlier_format_is_refused_with_its_name_and_helpers_are_checked(self):
        with tempfile.TemporaryDirectory() as where:
            pkg = self.copy(where)
            (pkg / "bin/worker.elf").write_bytes(b"helper")
            text = ap.build(pkg, "hello", 3, "x86_64", 7, ap.TEST_SEED, helpers=["bin/worker.elf", "bin/hello"])
            self.assertIn(b"\nhelper bin/hello\nhelper bin/worker.elf\n", text)
            self.assertIsNone(ap.check(pkg, PUBLIC, "x86_64", 7))

            # Build refuses a helper that is not a file of the package.
            with self.assertRaises(ValueError):
                ap.build(pkg, "hello", 3, "x86_64", 7, ap.TEST_SEED, helpers=["bin/missing.elf"])

            # Checker refuses a signed manifest whose helper names a file not in the package's file lines.
            forged = text + b"helper bin/zzz.elf\n"
            (pkg / "MANIFEST").write_bytes(forged)
            (pkg / "MANIFEST.SIG").write_bytes(sm.sign(ap.TEST_SEED, ap.PREFIX + forged))
            self.assertEqual(ap.check(pkg, PUBLIC), "MISSING HELPER: bin/zzz.elf")

            # An earlier format is refused with its name.
            for old in (b"1", b"2"):
                before = text.replace(b"MIND-APP-MANIFEST 3\n", b"MIND-APP-MANIFEST " + old + b"\n", 1)
                (pkg / "MANIFEST").write_bytes(before)
                (pkg / "MANIFEST.SIG").write_bytes(sm.sign(ap.TEST_SEED, b"MIND application package " + old + b"\0" + before))
                self.assertEqual(ap.check(pkg, PUBLIC), f"UNSUPPORTED VERSION: MIND-APP-MANIFEST {old.decode()} (MIND-APP-MANIFEST 3 is required, MC-12.4)")

    def test_the_checker_refuses_what_the_device_refuses(self):
        with tempfile.TemporaryDirectory() as where:
            pkg = self.copy(where)
            self.assertEqual(ap.check(pkg, PUBLIC, "aarch64", 7), "ANOTHER ARCHITECTURE")
            self.assertEqual(ap.check(pkg, PUBLIC, "x86_64", 6), "NEEDS A NEWER RELEASE")
            self.assertEqual(ap.check(pkg, sm.public_key(b"\7" * 32)), "UNTRUSTED: another key")
            (pkg / "data/greeting.txt").write_bytes(b"changed\n")
            self.assertEqual(ap.check(pkg, PUBLIC), "CHANGED: data/greeting.txt")
            shutil.copy(FIXTURE / "data/greeting.txt", pkg / "data/greeting.txt")
            text = (pkg / "MANIFEST").read_bytes()
            (pkg / "MANIFEST").write_bytes(text.replace(b"version 3", b"version 4"))
            self.assertEqual(ap.check(pkg, PUBLIC), "SIGNATURE")
            (pkg / "MANIFEST").write_bytes(text)
            (pkg / "MANIFEST.SIG").write_bytes(sm.sign(ap.TEST_SEED, text))
            self.assertEqual(ap.check(pkg, PUBLIC), "SIGNATURE")

    def test_build_refuses_what_the_format_does_not_hold(self):
        with tempfile.TemporaryDirectory() as where:
            pkg = self.copy(where)
            for name, version, arch, system in (("Hello", 3, "x86_64", 0), ("hello", 0, "x86_64", 0), ("hello", 3, "x86", 0)):
                with self.assertRaises(ValueError):
                    ap.build(pkg, name, version, arch, system, ap.TEST_SEED)
            (pkg / "Upper.txt").write_bytes(b"x")
            with self.assertRaises(ValueError):
                ap.build(pkg, "hello", 3, "x86_64", 0, ap.TEST_SEED)

    @staticmethod
    def elf(machine=62, interpreter=None, note=b"MINDREQ2", bits=2):
        """An ELF header with what the tool looks at: the machine, a PT_INTERP and MIND's request note."""
        body = (interpreter or b"") + b"." * 8 + note + bytes(12)
        header = b"\x7fELF" + bytes((bits, 1, 1)) + bytes(9) + (3).to_bytes(2, "little") + machine.to_bytes(2, "little") + (1).to_bytes(4, "little")
        header += bytes(8) + (64).to_bytes(8, "little") + bytes(8) + bytes(4) + (64).to_bytes(2, "little") + (56).to_bytes(2, "little") + (1).to_bytes(2, "little") + bytes(6)
        segment = (3 if interpreter else 1).to_bytes(4, "little") + bytes(4) + (120).to_bytes(8, "little") + bytes(16) + len(interpreter or b"").to_bytes(8, "little") + bytes(16)
        return header + segment + body

    def test_a_package_whose_programs_the_device_would_not_run_is_not_signed(self):
        linux = self.elf(183, b"/lib/ld-linux-aarch64.so.1\0", b"")
        cases = [({"m": self.elf(183)}, [], "aarch64", None),
                 ({"m": self.elf(62)}, [], "aarch64", "m: built for x86_64, the package is for aarch64"),
                 ({"m": linux}, [], "aarch64", "m: a program for another system, which asks for /lib/ld-linux-aarch64.so.1"),
                 ({"m": self.elf(183, note=b"")}, [], "aarch64", "m: not a MIND program: neither"),
                 ({"m": self.elf(183, note=b"ABI MISMATCH: PROGRAM")}, [], "aarch64", None),  # it asks for nothing, as `ping`
                 ({"m": self.elf(183, note=b"MINDREQ1")}, [], "aarch64", "m: built before MINDREQ2, build it again"),
                 ({"m": self.elf(183, bits=1)}, [], "aarch64", "m: not a 64-bit little-endian program"),
                 ({"m": self.elf(40)}, [], "aarch64", "m: built for machine 40"),
                 ({"notes.txt": b"text"}, [], "aarch64", "no program in the package"),
                 ({"m": self.elf(183), "guest": linux}, [], "aarch64", "guest: a program for another system"),
                 ({"m": self.elf(183), "guest": linux}, ["--data", "guest"], "aarch64", None),
                 ({"m": self.elf(183)}, ["--data", "guest"], "aarch64", "--data guest: no such file"),
                 ({"m": self.elf(183), "w": b"text"}, ["--helper", "w"], "aarch64", "w: a helper that is no program")]
        for files, more, arch, reason in cases:
            with self.subTest(reason=reason), tempfile.TemporaryDirectory() as where:
                for name, data in files.items():
                    (Path(where) / name).write_bytes(data)
                run = subprocess.run([sys.executable, str(ROOT / "scripts/app_package.py"), "build", where, "hello", "3", arch, "0", *more],
                                     capture_output=True, text=True, env={k: v for k, v in os.environ.items() if k != "MIND_APP_KEY"})
                if reason is None:
                    self.assertEqual(run.returncode, 0, run.stderr)
                    self.assertIn("PROGRAMS m,", run.stdout)
                    self.assertIsNone(ap.check(where, PUBLIC, arch, 0))
                else:
                    self.assertEqual(run.returncode, 1, run.stdout)
                    self.assertIn(f"NOT SIGNED: {reason}", run.stderr)
                    self.assertFalse((Path(where) / "MANIFEST").exists() or (Path(where) / "MANIFEST.SIG").exists())


    def test_a_programs_two_request_words_and_its_memory_are_on_its_line(self):
        words = [bytes((n, 0, 0, 0)) for n in (0x21, 160, 4)]  # the note's order: the first word, the MiB, the second word
        note = b"\5\0\0\0\x14\0\0\0\1\0\0\0MIND\0\0\0\0" + ap.REQUEST_MAGIC + b"".join(words)
        header = bytearray(self.elf(183, note=b"")[:120])
        header[64], header[96:104] = 4, len(note).to_bytes(8, "little")  # its one segment is the note
        with tempfile.TemporaryDirectory() as where:
            (Path(where) / "m").write_bytes(bytes(header) + note)
            line = ap.build(where, "hello", 3, "aarch64", 0, ap.TEST_SEED).decode().splitlines()[6]
            self.assertEqual(line.split(" ")[4:], ["00000021", "00000004", "160"])
            self.assertIsNone(ap.check(where, PUBLIC, "aarch64", 0))

    def test_the_archive_for_deploy_holds_whole_packages_of_one_version_under_one_key(self):
        with tempfile.TemporaryDirectory() as where:
            where = Path(where)
            for arch in ("x86_64", "aarch64"):
                shutil.copytree(FIXTURE, where / arch)
                ap.build(where / arch, "hello", 3, arch, 7, ap.TEST_SEED)
            self.assertEqual(ap.archive(where / "a.zip", [where / "aarch64", where / "x86_64"], PUBLIC), ("hello", "3", ["aarch64", "x86_64"]))
            ap.archive(where / "b.zip", [where / "x86_64", where / "aarch64"], PUBLIC)
            self.assertEqual((where / "a.zip").read_bytes(), (where / "b.zip").read_bytes())
            with zipfile.ZipFile(where / "a.zip") as z:
                self.assertEqual(json.loads(z.read("manifest.json"))["entrypoints"]["install"],
                                 [{"when": {"os": "mindcore", "arch": "arm64"}, "package": "mindcore/aarch64"}, {"when": {"os": "mindcore", "arch": "x64"}, "package": "mindcore/x86_64"}])
                z.extractall(where / "out")
            for arch in ("x86_64", "aarch64"):
                self.assertIsNone(ap.check(where / "out/mindcore" / arch, PUBLIC, arch, 7))
            for wrong, directories, public in (("a second package for aarch64", ["aarch64", "aarch64"], PUBLIC), ("UNTRUSTED: another key", ["x86_64"], bytes(32))):
                with self.assertRaisesRegex(ValueError, wrong):
                    ap.archive(where / "c.zip", [where / d for d in directories], public)
            ap.build(where / "x86_64", "hello", 4, "x86_64", 7, ap.TEST_SEED)
            with self.assertRaisesRegex(ValueError, "one application in one version"):
                ap.archive(where / "c.zip", [where / "aarch64", where / "x86_64"], PUBLIC)
            next((where / "aarch64").rglob("hello")).write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "CHANGED"):
                ap.archive(where / "c.zip", [where / "aarch64"], PUBLIC)


    def test_the_page_for_outside_developers_has_the_same_commands_in_both_languages(self):
        # The package suite runs the English page's; the Russian page says they are the same (205-UPD-0068).
        blocks = [re.findall(r"^```(?:sh|text)\n.*?^```$", (ROOT / "docs/api" / name).read_text(), re.M | re.S) for name in ("outside-package.md", "outside-package_RU.md")]
        shell = [[b for b in page if b.startswith("```sh")] for page in blocks]
        self.assertEqual(shell[0], shell[1])
        self.assertGreaterEqual(len(shell[0]), 6)
        self.assertEqual(len(blocks[0]), len(blocks[1]))


if __name__ == "__main__":
    unittest.main()
