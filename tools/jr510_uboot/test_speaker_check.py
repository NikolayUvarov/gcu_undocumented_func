"""Host checks for the DSP map. These tests use no OEM bytes."""
import struct
import unittest

from speaker_check import inspect_map, inspect_segments


def image(second=0x34000040):
    data = bytearray(256)
    data[:7] = b"\x7fELF\x01\x01\x01"
    struct.pack_into("<HHIII", data, 16, 2, 94, 1, 0x34000000, 52)
    struct.pack_into("<HH", data, 42, 32, 2)
    for i, address in enumerate((0x34000000, second)):
        struct.pack_into("<8I", data, 52 + i * 32, 1, 128 + 32 * i, 0, address, 32, 64, 5, 1)
    return data


class SpeakerCheck(unittest.TestCase):
    def test_section_map(self):
        data = bytearray(256)
        struct.pack_into("<I", data, 32, 64)
        struct.pack_into("<HHH", data, 46, 40, 3, 0)
        struct.pack_into("<10I", data, 64, 0, 3, 0, 0, 200, 5, 0, 0, 0, 0)
        data[200:205] = b"\0A\0B\0"
        struct.pack_into("<10I", data, 104, 1, 1, 2, 12, 216, 4, 0, 0, 0, 0)
        struct.pack_into("<10I", data, 144, 3, 8, 2, 12, 256, 32, 0, 0, 0, 0)
        a = struct.pack("<64s5I", b"A", 4, 12, 0x95400000, 216, 0)
        def b(addr):
            return struct.pack("<64s5I", b"B", 32, 12, addr, 256, 5)
        valid = a + b(0x95400004)
        self.assertEqual(inspect_map(data, valid + bytes(84)), (2, 4, 32))
        for invalid in (a, a+a, a+b(0x95400002), a+b(0x1000), valid[:-1], valid+a):
            with self.assertRaises(ValueError):
                inspect_map(data, invalid)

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
