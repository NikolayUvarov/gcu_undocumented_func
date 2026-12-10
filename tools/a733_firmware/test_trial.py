"""Refusal tests for trial inputs; no disk, firmware or hardware access."""
import struct
import unittest
import zlib
from prepare_trial import checked_config, checked_image, compact_dtb, wrap_script


def image(payload, kind=2, address=0x41000000):
    header = bytearray(struct.pack('>7I4B32s', 0x27051956, 0, 0, len(payload), address, address, zlib.crc32(payload), 5, 2, kind, 0, b'test'))
    struct.pack_into('>I', header, 4, zlib.crc32(header))
    return bytes(header) + payload


class TrialInputs(unittest.TestCase):
    def test_vendor_command_subset_without_iminfo(self):
        config = '\n'.join('CONFIG_' + name + '=y' for name in
                           ('HUSH_PARSER', 'CMD_BOOTM', 'CMD_FDT', 'CMD_MEMORY', 'CMD_ITEST',
                            'CMD_SOURCE', 'CMD_MISC', 'CMD_EXT4', 'CMD_EXT4_WRITE', 'CMD_FS_GENERIC'))
        checked_config(config + '\n# CONFIG_CMD_IMI is not set\n')
        for name in ('HUSH_PARSER', 'CMD_BOOTM', 'CMD_EXT4_WRITE', 'CMD_FS_GENERIC', 'CMD_MISC'):
            with self.subTest(name=name), self.assertRaises(ValueError):
                checked_config(config.replace('CONFIG_' + name + '=y', '# CONFIG_' + name + ' is not set'))

    def test_correct_firmware_and_script(self):
        checked_image(image(bytes(4 * 1024 * 1024)), 2)
        checked_image(image(b'script bytes', kind=6), 6)

    def test_script_payload_has_one_sized_component(self):
        text = 'echo trial\n'
        packed = wrap_script(text)
        checked_image(packed, 6)
        self.assertEqual(struct.unpack_from('>II', packed, 64), (len(text), 0))
        self.assertEqual(packed[72:], text.encode('ascii'))

    def test_corruption_and_truncation_are_refused(self):
        original = image(bytes(4 * 1024 * 1024))
        for at in (0, 4, 12, 16, 24, 30, 63, 64, len(original) - 1):
            changed = bytearray(original); changed[at] ^= 1
            with self.subTest(at=at), self.assertRaises(ValueError): checked_image(changed, 2)
        for bad in (b'', original[:63], original[:-1], original + b'\0'):
            with self.assertRaises(ValueError): checked_image(bad, 2)

    def test_valid_container_for_wrong_destination_is_refused(self):
        with self.assertRaises(ValueError): checked_image(image(bytes(4 * 1024 * 1024), address=0x48000000), 2)
        with self.assertRaises(ValueError): checked_image(image(b'short firmware'), 2)
        with self.assertRaises(ValueError): checked_image(image(bytes(4 * 1024 * 1024), kind=6), 2)

    def test_dtb_tail_removed_without_changing_blocks(self):
        data = bytearray(512)
        struct.pack_into('>10I', data, 0, 0xd00dfeed, 512, 56, 72, 40, 17, 16, 0, 4, 16)
        data[56:76] = bytes(range(20))
        packed = compact_dtb(data)
        self.assertEqual(len(packed), 76)
        self.assertEqual(packed[:4] + packed[8:], bytes(data[:4] + data[8:76]))
        data[100] = 1
        self.assertEqual(compact_dtb(data), packed)
        data[100] = 0
        struct.pack_into('>I', data, 12, 60)
        with self.assertRaises(ValueError): compact_dtb(data)


if __name__ == '__main__': unittest.main()
