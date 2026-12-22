"""The handset test must use a matching local Android package."""
import struct
import subprocess
import unittest

import build
from test_ram_handset import unpack_trial


class Package(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.image = build.timer(3)
        cls.board = subprocess.check_output(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                                             build.HERE / "nitrogen-board.dts"])
        cls.package = build.wrap(cls.image, board=True)

    def test_extract(self):
        self.assertEqual(unpack_trial(self.package, self.image, self.board), (self.image, self.board))

    def test_reject_other_image_or_tree(self):
        with self.assertRaises(ValueError):
            unpack_trial(self.package, build.timer(9), self.board)
        with self.assertRaises(ValueError):
            unpack_trial(self.package, self.image, self.board[:-1])
        with self.assertRaises(ValueError):
            unpack_trial(build.wrap(self.image), self.image, self.board)

    def test_reject_truncation_or_extra_bytes(self):
        for payload in (b"", self.package[:-1], self.package + bytes(build.PAGE)):
            with self.assertRaises(ValueError):
                unpack_trial(payload, self.image, self.board)

    def test_reject_changed_section_or_padding(self):
        size = struct.unpack_from("<I", self.package, 8)[0]
        for pos in (0, 8, 576, build.PAGE, build.PAGE + size - 1, len(self.package) - build.PAGE, -1):
            payload = bytearray(self.package)
            payload[pos] ^= 1
            with self.subTest(pos=pos), self.assertRaises(ValueError):
                unpack_trial(bytes(payload), self.image, self.board)


if __name__ == "__main__":
    unittest.main()
