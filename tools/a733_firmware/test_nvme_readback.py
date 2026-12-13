"""Synthetic first-MiB fixtures for the A733 read comparison."""
from hashlib import sha256
from pathlib import Path
import struct
import subprocess
import sys
import unittest

from nvme_readback import compare, reference


def image():
    data = bytearray(1048576)
    data[450] = 0xee
    data[510:520] = b'\x55\xaaEFI PART'
    struct.pack_into('<QQ', data, 536, 1, 250069679)
    struct.pack_into('<QII', data, 584, 2, 128, 128)
    for i, start in enumerate((2048, 1050624, 125558784)):
        data[1024 + i * 128] = 1
        struct.pack_into('<Q', data, 1056 + i * 128, start)
    return data


def capture(digest):
    return f"""[INIT] nvme: READ-ONLY, NO CLIENT FOR VFS_SERVER OR BLOCKSTORE
[INIT] STARTED nvme PID=8
[NVME] READ-ONLY BY init's WORD: read-only (205-DRV-0137): ONLY IDENTIFY, THE I/O QUEUES' BRING-UP AND READS REACH ITS CONTROLLER; NO WRITE OR FLUSH
[NVME] CONTROLLER: VENDOR 10EC, MODEL TEST, FIRMWARE M1
[NVME] NAMESPACE 1: 250069680 SECTORS, WRITE CACHE, READ-ONLY
[NVME] SECTORS 0 TO 2047 READ: SHA-256 {digest}; SECTOR 0 ENDS 55AA, SECTOR 1 A GPT HEADER
"""


class Readback(unittest.TestCase):
    def setUp(self):
        self.data = image()
        self.ref = reference(self.data)
        self.log = capture(sha256(self.data).hexdigest())

    def test_whole_range_and_optional_cache(self):
        compare(self.ref, self.log)
        for state in ('', ', WRITE CACHE OFF'):
            compare(self.ref + '\n', self.log.replace(', WRITE CACHE', state).replace('\n', '\r\n'))
        optional = "[NVME] SET FEATURES (NUMBER OF QUEUES) FAILED: THE I/O QUEUES ARE CREATED WITHOUT IT, AS FOR THE FIRST INSTANCE\n"
        compare(self.ref, self.log.replace('[NVME] NAMESPACE', optional + '[NVME] NAMESPACE'))

    def test_one_sector_is_not_the_first_mib(self):
        self.data[-1] = 1
        with self.assertRaises(ValueError):
            compare(reference(self.data), self.log)
        with self.assertRaises(ValueError):
            compare(self.ref, capture(sha256(self.data[512:1024]).hexdigest()))
        with self.assertRaises(ValueError):
            compare(sha256(self.data[512:1024]).hexdigest(), self.log)

    def test_source_geometry_and_length(self):
        for offset in (450, 510, 512, 536, 544, 584, 592, 596, 1024, 1056):
            bad = self.data.copy()
            bad[offset] ^= 1
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                reference(bad)
        for bad in (self.data[512:1024], self.data[:-1], self.data + b'x'):
            with self.assertRaises(ValueError):
                reference(bad)

    def test_require_one_read_only_boot(self):
        for text in ('[INIT] nvme: ', 'READ-ONLY BY', '10EC', '250069680', ', READ-ONLY',
                     '0 TO 2047', 'ENDS 55AA', 'A GPT HEADER', '[NVME]'):
            with self.subTest(text=text), self.assertRaises(ValueError):
                compare(self.ref, self.log.replace(text, 'other'))
        for more in (self.log, '[INIT] nvme: nvme-write', '[INIT] nvme PARTITION 1: WINDOW',
                     '[VFS] MOUNTED FAT32 FROM NVME AT LBA 2048', 'MIND CORE KERNEL: A733 PCIE REFUSED AT 0',
                     '[NVME] NO USABLE NAMESPACE', 'MIND CORE BOOT: STARTED\n' * 2):
            with self.subTest(more=more), self.assertRaises(ValueError):
                compare(self.ref, self.log + more)

    def test_pipe_is_bounded_and_outputs_only_the_reference(self):
        cmd = [sys.executable, str(Path(__file__).with_name('nvme_readback.py')), 'reference']
        self.assertEqual(subprocess.check_output(cmd, input=self.data), (self.ref + '\n').encode())
        self.assertNotEqual(subprocess.run(cmd, input=self.data + b'x', capture_output=True).returncode, 0)


if __name__ == '__main__':
    unittest.main()
