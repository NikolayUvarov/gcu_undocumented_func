"""Refusal tests for trial inputs; no disk, firmware or hardware access."""
import struct
import subprocess
import unittest
import zlib
from prepare_trial import checked_config, checked_image, compact_dtb, script, wrap_script


def image(payload, kind=2, address=0x41000000):
    header = bytearray(struct.pack('>7I4B32s', 0x27051956, 0, 0, len(payload), address, address, zlib.crc32(payload), 5, 2, kind, 0, b'test'))
    struct.pack_into('>I', header, 4, zlib.crc32(header))
    return bytes(header) + payload


# Run the generated control flow with a RAM byte and a persistent byte in place of board I/O.
COMMANDS = """
set -eu
devtype=mmc devnum=0 mind_mode=firmware mind_request=firmware
disk=$1 fault=$2 reads=0 ram=0xff
setenv() { printf -v "$1" '%s' "$2"; }
itest.b() { [[ $1 == '*0x45000000' && $2 == '==' && $ram == "$3" ]]; }
mw.b() { [[ $1 == 0x45000000 && $3 == 1 ]]; ram=$2; }
mw.l() { echo watchdog-register; }
ext4write() {
    [[ $4 == /boot/mind-a733/state && $5 == 0x200 ]] || exit 2
    [[ $fault != write ]] || return 1
    disk=$ram
    echo "write $disk"
}
load() {
    case $4 in
        /boot/mind-a733/state)
            reads=$((reads+1))
            [[ $fault != "missing$reads" ]] || return 1
            ram=$disk filesize=200
            if [[ $fault == "short$reads" ]]; then filesize=1; fi
            if [[ $reads == 2 && $fault == stale ]]; then ram=0x45; fi ;;
        /boot/mind-a733/uefi.uimg)
            echo firmware
            filesize=400040
            if [[ $fault == size ]]; then filesize=40003f; fi
            [[ $fault != firmware ]] ;;
        /boot/mind-a733/board.dtb) [[ $fault != tree ]] ;;
        /boot/mind-a733/ubuntu.scr) [[ $3 == 0x43100000 ]] ;;
        *) exit 2 ;;
    esac
}
fdt() { [[ $fault != fdt ]]; }
source() { [[ $1 == 0x43100000 ]]; echo ubuntu; }
sleep() { echo watchdog; exit 0; }
bootm() {
    [[ $disk == 0 && $verify == yes && $* == '0x42000000 - 0x44000000' ]]
    echo bootm
    if [[ $fault != returned ]]; then exit 0; fi
}
trap 'echo "state $disk"' EXIT
"""


class TrialBoot(unittest.TestCase):
    def run_wrapper(self, state, fault=''):
        payload = wrap_script(script())[72:].decode('ascii')
        result = subprocess.run(['bash', '--noprofile', '--norc', '-c', COMMANDS + payload, 'trial', state, fault],
                                text=True, capture_output=True, check=True)
        self.assertEqual(result.stderr, '')
        return result.stdout.splitlines()

    def test_default_no_trial_or_writes(self):
        for state in ('0', '0x46', '0xff'):
            self.assertEqual(self.run_wrapper(state), ['ubuntu', 'state ' + state])
        for fault in ('missing1', 'short1'):
            self.assertEqual(self.run_wrapper('0x45', fault), ['ubuntu', 'state 0x45'])

    def test_only_one_boot(self):
        for state, action in (('0x45', 'bootm'), ('0x57', 'watchdog')):
            lines = self.run_wrapper(state)
            self.assertEqual(lines[0], 'write 0')
            self.assertEqual(lines[-2:], [action, 'state 0'])
            self.assertEqual(self.run_wrapper(lines[-1].split()[1]), ['ubuntu', 'state 0'])

    def test_failure_to_consume(self):
        for fault in ('write', 'missing2', 'short2', 'stale'):
            with self.subTest(fault=fault):
                lines = self.run_wrapper('0x45', fault)
                self.assertEqual(lines, ['ubuntu', 'state 0x45'] if fault == 'write'
                                 else ['write 0', 'ubuntu', 'state 0'])

    def test_bad_inputs_consume_the_request_before_fallback(self):
        for fault in ('firmware', 'size', 'tree', 'fdt'):
            with self.subTest(fault=fault):
                lines = self.run_wrapper('0x45', fault)
                self.assertLess(lines.index('write 0'), lines.index('firmware'))
                self.assertNotIn('watchdog-register', lines)
                self.assertNotIn('bootm', lines)
                self.assertEqual(lines[-2:], ['ubuntu', 'state 0'])
                self.assertEqual(self.run_wrapper(lines[-1].split()[1]), ['ubuntu', 'state 0'])

    def test_returned_firmware_marks_failure_and_starts_ubuntu(self):
        lines = self.run_wrapper('0x45', 'returned')
        self.assertLess(lines.index('bootm'), lines.index('write 0x46'))
        self.assertEqual(lines[-2:], ['ubuntu', 'state 0x46'])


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
