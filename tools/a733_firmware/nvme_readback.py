#!/usr/bin/env python3
"""Compare a private A733 Linux reference with one native MIND run (205-MOB-0023)."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import re
import stat
import struct
import sys

SECTORS = 250069680
SIZE = 2048 * 512
PREFIX = f'A733 nvme0n1 512 {SECTORS} LBA0-2047 sha256 '
INIT = '[INIT] nvme: READ-ONLY, NO CLIENT FOR VFS_SERVER OR BLOCKSTORE'


def reference(data):
    """Accept exactly the metadata before partition 1 of this board's disk."""
    if len(data) != SIZE or data[450] != 0xee or data[510:520] != b'\x55\xaaEFI PART':
        raise ValueError('expected 2048 sectors with protective MBR and primary GPT')
    current, backup = struct.unpack_from('<QQ', data, 512 + 24)
    entries, count, stride = struct.unpack_from('<QII', data, 512 + 72)
    if (current, backup) != (1, SECTORS - 1) or entries != 2 or not 0 < count <= 128 or stride != 128:
        raise ValueError('unexpected GPT geometry')
    starts = [struct.unpack_from('<Q', data, pos + 32)[0]
              for pos in range(1024, 1024 + count * stride, stride) if any(data[pos:pos + 16])]
    if starts != [2048, 1050624, 125558784]:
        raise ValueError('unexpected partition starts')
    return PREFIX + sha256(data).hexdigest()


def compare(ref, log):
    digest = re.fullmatch(re.escape(PREFIX) + r'([0-9a-f]{64})\n?', ref)
    if not digest:
        raise ValueError('expected one A733 first-MiB reference')
    lines = log.splitlines()
    if sum(line.startswith('MIND CORE BOOT: STARTED') for line in lines) > 1:
        raise ValueError('multiple boots in the capture')
    if any('A733 PCIE REFUSED' in line or line.startswith('[INIT] nvme PARTITION ')
           or (line.startswith('[VFS] MOUNTED ') and ' FROM NVME ' in line) for line in lines):
        raise ValueError('PCIe refusal or unexpected NVMe client')
    policy = [line for line in lines if line.startswith('[INIT] nvme: ')]
    if policy != [INIT]:
        raise ValueError('missing or ambiguous read-only init policy')
    records = [line for line in lines if line.startswith('[NVME] ')]
    if records and lines.index(records[0]) < lines.index(INIT):
        raise ValueError('driver records precede init policy')
    patterns = [
        r"READ-ONLY BY init's WORD: read-only \(205-DRV-0137\): ONLY IDENTIFY, THE I/O QUEUES' BRING-UP AND READS REACH ITS CONTROLLER; NO WRITE OR FLUSH",
        r'CONTROLLER: VENDOR 10EC, MODEL (.+), FIRMWARE (.+)',
        rf'NAMESPACE 1: {SECTORS} SECTORS(?:, WRITE CACHE(?: OFF)?)?, READ-ONLY',
        r'SECTORS 0 TO 2047 READ: SHA-256 ([a-f0-9]{64}); SECTOR 0 ENDS 55AA, SECTOR 1 A GPT HEADER',
    ]
    optional = "[NVME] SET FEATURES (NUMBER OF QUEUES) FAILED: THE I/O QUEUES ARE CREATED WITHOUT IT, AS FOR THE FIRST INSTANCE"
    if records[2:3] == [optional]:
        del records[2]
    if len(records) != len(patterns):
        raise ValueError('expected one complete primary NVMe driver log')
    matches = [re.fullmatch(pattern, line[len('[NVME] '):]) for line, pattern in zip(records, patterns)]
    if not all(matches):
        raise ValueError('unexpected NVMe mode, controller, namespace or read result')
    if matches[-1][1] != digest[1]:
        raise ValueError('first MiB differs from Linux')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='mode', required=True)
    commands.add_parser('reference', help='read exactly 1 MiB from a bounded pipe on Linux')
    check = commands.add_parser('compare', help='compare two local files, no device access')
    check.add_argument('reference', type=Path)
    check.add_argument('log', type=Path)
    args = parser.parse_args()
    try:
        if args.mode == 'reference':
            if not stat.S_ISFIFO(os.fstat(sys.stdin.fileno()).st_mode):
                raise ValueError('expected a pipe from a bounded reader')
            print(reference(sys.stdin.buffer.read(SIZE + 1)))
        else:
            if not args.reference.is_file() or not args.log.is_file():
                raise ValueError('expected regular files')
            compare(args.reference.read_text(encoding='ascii'), args.log.read_text(encoding='utf-8', errors='replace'))
            print('Matched A733 read-only driver log and Linux SHA-256 for sectors 0 through 2047')
    except (ValueError, OSError) as error:
        parser.error(str(error))


if __name__ == '__main__':
    main()
