"""Synthetic paired FAT16 images. No user files or real firmware."""
import hashlib
import struct
import unittest
from unittest.mock import patch

import check_radio_card as card
from sd_session import LENGTH, PARTS


class TestRadioCard(unittest.TestCase):
    def setUp(self):
        self.disk = bytearray(900 * 512)
        d = self.disk
        d[510:512] = d[32766:32768] = b"\x55\xaa"
        for i, part in enumerate(PARTS):
            struct.pack_into("<B3xII", d, 450 + 16 * i, *part)
        b = 63 * 512
        d[b+43:b+62] = b"MIND CORE  FAT16   "
        struct.pack_into("<HBHBHH", d, b+11, 512, 16, 1, 2, 512, 0)
        struct.pack_into("<H", d, b+22, 252)
        struct.pack_into("<I", d, b+32, LENGTH)

        def add(lba, name, cl, size=0, index=0):
            struct.pack_into("<11sB14xHI", d, lba * 512 + index * 32,
                             name, 32 if size else 16, cl, size)

        for lba, name, cl in [(568, b"DATA", 2), (600, b"FIRMWARE", 3),
                              (616, b"QCOM", 4), (632, b"JR510", 5)]:
            add(lba, name.ljust(11), cl)
        self.files = {"bdwlan.bin": b"B" * 8255, "wlanmdsp.mbn": b"W" * 510}
        add(648, b"BDWLAN  BIN", 6, 8255)
        add(648, b"WLANMDSPMBN", 7, 510, 1)
        for i in range(2, 9):
            self.fat(i, 8 if i == 6 else 0xffff)
        for lba, data in [(664, b"B" * 8192), (680, b"W" * 510), (696, b"B" * 63)]:
            d[lba*512:lba*512+len(data)] = data
        refs = tuple((n, len(v), hashlib.sha256(v).hexdigest()) for n, v in self.files.items())
        mock = patch.object(card, "RADIO", refs)
        mock.start()
        self.addCleanup(mock.stop)

    def fat(self, cl, value):
        for start in (64, 316):
            struct.pack_into("<H", self.disk, start * 512 + 2 * cl, value)

    def check(self):
        return card.differences(lambda pos, n: bytes(self.disk[pos:pos+n]), self.files.get)

    def test_fragmented_and_tail_slack(self):
        self.disk[696*512+63] = 1
        self.assertEqual(self.check(), [])

    def test_logical_and_absolute_offsets(self):
        self.disk[696*512+62] ^= 1
        self.disk[680*512] ^= 1
        self.assertEqual(self.check(), [("bdwlan.bin", 16, 696), ("wlanmdsp.mbn", 0, 680)])

    def test_refuse_ambiguous_or_truncated_chain(self):
        for value in (0, 1, 2, 6, 7, 0xfff7, 0xffff):
            self.fat(6, value)
            with self.assertRaises(ValueError):
                self.check()

    def test_refuse_one_changed_table(self):
        self.disk[316*512 + 12] ^= 1
        with self.assertRaisesRegex(ValueError, "copies differ"):
            self.check()

    def test_refuse_wrong_reference_or_boot_geometry(self):
        self.files["bdwlan.bin"] = b"X" * 8255
        with self.assertRaisesRegex(ValueError, "reference"):
            self.check()
        self.disk[63*512+13] = 8
        with self.assertRaisesRegex(ValueError, "geometry"):
            self.check()


if __name__ == "__main__":
    unittest.main()
