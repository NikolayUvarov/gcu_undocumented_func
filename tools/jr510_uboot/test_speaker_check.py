"""Host checks for the DSP map. These tests use no OEM bytes."""
import struct
import unittest

from speaker_check import inspect_segments


def image(second=0x34000040):
    data = bytearray(256)
    data[:7] = b"\x7fELF\x01\x01\x01"
    struct.pack_into("<HHIII", data, 16, 2, 94, 1, 0x34000000, 52)
    struct.pack_into("<HH", data, 42, 32, 2)
    for i, address in enumerate((0x34000000, second)):
        struct.pack_into("<8I", data, 52 + i * 32, 1, 128 + 32 * i, 0, address, 32, 64, 5, 1)
    return data


class SpeakerCheck(unittest.TestCase):
    def test_adjacent_extents(self):
        self.assertEqual(inspect_segments(image()), (2, []))

    def test_overlap_including_zero_fill(self):
        self.assertEqual(inspect_segments(image(0x34000030)), (2, [(0, 1, 0x34000030, 0x34000040)]))

    def test_wrong_window_or_truncated(self):
        for data in (image(0x3401FFF0), image(0x34060000), image()[:60], image()[:180], bytes(100)):
            with self.assertRaises(ValueError):
                inspect_segments(data)

    def test_entry_not_backed_by_executable_bytes(self):
        data = image()
        struct.pack_into("<I", data, 52 + 24, 4)
        with self.assertRaises(ValueError):
            inspect_segments(data)


if __name__ == "__main__":
    unittest.main()
