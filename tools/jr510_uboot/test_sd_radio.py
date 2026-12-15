"""MOB-0064 synthetic identity, GPT, modem inputs and USB boundary."""
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import unittest
import zlib

import radio_pin as pin

HERE = Path(__file__).resolve().parent
BOARD = HERE / "files/board/jlq/jr510"
ROOT = HERE.parents[1]
CHECKSUMS = b"".join(hashlib.sha256(name).hexdigest().encode() + b"  " + name + b"\n" for name in pin.PARTS)


def disk(case=None):
    gpt = bytearray(17 * 512)
    table = memoryview(gpt)[1024:]
    for i, (name, lba) in enumerate((("modemst1", 2048), ("modemst2", 8192))):
        if i == 1:
            if case == "duplicate":
                name = "modemst1"
            if case == "overlap":
                lba -= 1
            if case == "missing":
                name = "other"
            if case == "overflow":
                lba = 1 << 34
        struct.pack_into("<16s16sQQQ72s", table, i * 128, b"type", bytes([i + 1]), lba,
                         lba + 6143 + (case == "length"), 0, name.encode("utf-16le"))
    struct.pack_into("<8sIIIIQQQQ16sQIII", gpt, 512, b"EFI PART", 65536, 92, 0, 0, 1,
                     32767, 34, 32733, b"volume", 2, 60, 128, zlib.crc32(table))
    struct.pack_into("<I", gpt, 528, zlib.crc32(gpt[512:604]))
    if case == "header":
        gpt[572] ^= 1
    if case == "table":
        gpt[1024] ^= 1
    return bytes(gpt)


class Radio(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name)

    def build(self, name):
        out = self.temp / "model"
        subprocess.run(["cc", "-Wall", "-Werror", "-Wno-unused-function", "-O1",
                        "-fsanitize=address,undefined", "-fno-sanitize-recover=all",
                        "-I", self.temp, "-I", BOARD, HERE / name, "-o", out,
                        "-lcrypto", "-lz"], check=True)
        return out

    def test_storage(self):
        src = (BOARD / "mind_rpmb.c").read_text()
        src = re.sub(r"^#include <.*>$", "", src, flags=re.M)
        self.assertEqual(src.count("(u8 *)0xb8000000UL"), 1)
        (self.temp / "mock_rpmb.c").write_text(src.replace("(u8 *)0xb8000000UL", "memory"))
        model = self.build("sd_pair_check.c")
        for mode in range(8):
            cases = ["header", "table", "duplicate", "overlap", "missing", "overflow", "length"] if mode == 1 else [None]
            for case in cases:
                with self.subTest(mode=mode, case=case):
                    gpt = disk(case)
                    data = (gpt, b"\x01" * 3145728, b"\x02" * 3145728)
                    sums = b"".join(hashlib.sha256(d).hexdigest().encode() + b"  " + name + b"\n"
                                    for d, name in zip(data, pin.PARTS))
                    payload = pin.binding(sums, b"sample") + gpt
                    result = subprocess.run([model, str(mode)], input=payload, capture_output=True)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertNotIn(b"sample", result.stderr + result.stdout)

    def test_firmware(self):
        src = (BOARD / "sd_radio.h").read_text()
        for old, new in (("0xb0000000UL", "((ulong)staging)"), ("0xb8000000UL", "((ulong)private)"),
                         ("static const volatile struct", "static volatile struct")):
            self.assertEqual(src.count(old), 1)
            src = src.replace(old, new)
        (self.temp / "mock_radio.h").write_text(src)
        subprocess.run([self.build("sd_radio_check.c")], check=True)
        digests = "".join(re.findall(r"0x([\da-f]{2}),", src))
        self.assertEqual(len(digests), 192)
        self.assertIn(digests[:64], (HERE / "run-on-phone.sh").read_text())
        for offset in (64, 128):
            self.assertIn(digests[offset:offset + 64], (ROOT / "scripts/firmware/jr510.py").read_text())

    def test_private_binding(self):
        sums = self.temp / "sums"
        target = self.temp / "pin"
        pin.write(sums, CHECKSUMS)
        command = ["python3", "-IB", HERE / "radio_pin.py", "pin", sums, target]
        self.assertEqual(subprocess.check_output(command, input=b"sample\n"), b"")
        result = pin.read(target, 64)
        self.assertEqual(result, pin.binding(CHECKSUMS, b"sample"))
        self.assertNotEqual(result, pin.binding(CHECKSUMS, b"other"))
        self.assertNotIn(b"sample", result)
        self.assertEqual(pin.bind(pin.MARK + bytes(64), result), pin.MARK + result)
        for template in (bytes(100), pin.MARK + result, 2 * (pin.MARK + bytes(64))):
            with self.assertRaises(ValueError):
                pin.bind(template, result)
        for bad in (b"", 2 * CHECKSUMS, CHECKSUMS.replace(b"modemst2.bin", b"missing")):
            with self.assertRaises(ValueError):
                pin.binding(bad, b"sample")
        with self.assertRaises(FileExistsError):
            pin.write(target, result)
        target.chmod(0o640)
        with self.assertRaises(ValueError):
            pin.read(target, 64)
        target.chmod(0o600)
        link = self.temp / "alias"
        link.symlink_to(target)
        with self.assertRaises(OSError):
            pin.read(link, 64)
        link.unlink()
        os.link(target, link)
        with self.assertRaises(ValueError):
            pin.read(target, 64)

    def test_opt_in(self):
        for options in (["--sd-wcn", "/dev/null"], ["--radio-pin", "unused"],
                        ["--sd-autoboot", "/dev/null", "--sd-wcn", "/dev/null"]):
            result = subprocess.run(["bash", HERE / "build.sh", *options], capture_output=True)
            self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
