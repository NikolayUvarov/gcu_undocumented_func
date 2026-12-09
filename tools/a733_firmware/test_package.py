"""Trampoline and uImage refusal checks for 205-PRT-0021; no hardware access."""
import struct
import unittest
import zlib

from build import SIZE, package

ENTRY = bytes.fromhex('0a4a80d24abd70d3ab0880d24b0100b99f3f03d5')
AT = 0x45678


class Packaging(unittest.TestCase):
    def setUp(self):
        self.fd = bytearray(SIZE)
        self.fd[4:8] = bytes.fromhex('00000014')
        self.fd[AT:AT + len(ENTRY)] = ENTRY

    def test_branch_and_container(self):
        original = bytes(self.fd)
        patched, image, entry = package(self.fd, 1796832000)
        self.assertEqual(self.fd, original)
        self.assertEqual(entry, AT)
        branch = int.from_bytes(patched[4:8], 'little')
        self.assertEqual(branch >> 26, 5)
        self.assertEqual(4 + ((branch & 0x3ffffff) << 2), AT)
        self.assertEqual(patched[:4] + patched[8:], original[:4] + original[8:])
        self.assertEqual(len(image), SIZE + 64)
        self.assertEqual(image[64:], patched)
        self.assertEqual(image[:4], bytes.fromhex('27051956'))
        self.assertEqual(image[28:32], bytes([5, 2, 2, 0]))
        self.assertEqual(struct.unpack_from('>III', image, 12), (SIZE, 0x41000000, 0x41000000))
        header = bytearray(image[:64])
        header[4:8] = bytes(4)
        self.assertEqual(zlib.crc32(header), int.from_bytes(image[4:8], 'big'))
        self.assertEqual(zlib.crc32(patched), int.from_bytes(image[24:28], 'big'))

    def test_later_uart_checkpoint_is_not_entry(self):
        checkpoint = bytearray(ENTRY)
        checkpoint[8:12] = bytes.fromhex('6b0a80d2')
        self.fd[0x55554:0x55554 + len(ENTRY)] = checkpoint
        self.assertEqual(package(self.fd, 0)[2], AT)

    def test_refuses_bad_entry(self):
        for offset in (None, AT + 1, 0x100):
            with self.subTest(offset=offset):
                fd = bytearray(self.fd)
                fd[AT:AT + len(ENTRY)] = bytes(len(ENTRY))
                if offset is not None:
                    fd[offset:offset + len(ENTRY)] = ENTRY
                with self.assertRaises(ValueError):
                    package(fd, 0)

    def test_refuses_ambiguous_entry(self):
        self.fd[0x55554:0x55554 + len(ENTRY)] = ENTRY
        with self.assertRaises(ValueError):
            package(self.fd, 0)

    def test_refuses_wrong_size(self):
        for fd in (self.fd[:-1], self.fd + b'\0', b''):
            with self.subTest(size=len(fd)), self.assertRaises(ValueError):
                package(fd, 0)

    def test_refuses_already_patched_input(self):
        patched, _, _ = package(self.fd, 0)
        with self.assertRaises(ValueError):
            package(patched, 0)


if __name__ == '__main__':
    unittest.main()
