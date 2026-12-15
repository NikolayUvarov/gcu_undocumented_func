"""JR510 U-Boot card inspection and one authenticated-loader handoff on a locked bench."""
import argparse
import hashlib
import os
from pathlib import Path
import secrets
import struct
import subprocess
import tempfile
import time

from live_seed import deliver

SECTOR = 512
PARTS = [(0xef, 63, 1032129), (0x0e, 1032192, 131072), (0x7f, 1163264, 262144)]
END = sum(PARTS[-1][1:])
START, LENGTH = PARTS[0][1:]
STEP = 16384
BUF = "b0000000"


def verify_prefix(data):
    if len(data) != 64 * SECTOR or data[510:512] != b"\x55\xaa":
        raise ValueError("incomplete SD prefix")
    parts = [struct.unpack_from("<B3xII", data, 450 + i * 16) for i in range(3)]
    if parts != PARTS or any(data[494:510]):
        raise ValueError("unexpected partition layout")
    boot = data[63 * SECTOR:]
    if boot[43:62] != b"MIND CORE  FAT16   " or boot[510:] != b"\x55\xaa":
        raise ValueError("expected the dedicated MIND FAT16 card")
    return hashlib.sha256(data).hexdigest()


def card_packet(efi):
    if not 0 < efi.stat().st_size <= 1 << 20:
        raise ValueError("unexpected loader size")
    loader = efi.read_bytes()
    if not loader.startswith(b"MZ"):
        raise ValueError("not an EFI loader")
    stamp = int(time.time())
    if not 1767225600 <= stamp < 4102444800:
        raise ValueError("invalid bench UTC")
    return b"MIND-S01" + hashlib.sha256(loader).digest() + secrets.token_bytes(32) + struct.pack(">I", stamp)


class Card:
    def __init__(self, fastboot):
        self.fastboot = fastboot

    def fb(self, *args):
        return subprocess.run(["sudo", "-n", self.fastboot, *args], check=True,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=90).stdout

    def run(self, text):
        self.fb("oem", "run:" + text)

    def read(self, lba, count):
        if lba < 0 or count <= 0 or count > 32768 or lba + count > END:
            raise ValueError("read outside bench image")
        self.run(f"mmc read {BUF} {lba:x} {count:x}")
        self.run(f"setenv fastboot_upload_size {count * SECTOR:x}")
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "sectors"
            self.fb("get_staged", str(f))
            data = f.read_bytes()
        if len(data) != count * SECTOR:
            raise ValueError("short SD read")
        return data

    def snapshot(self, path):
        """Save only the FAT partition in a sparse image with the original prefix."""
        digest = hashlib.sha256()
        with path.open("xb") as out:
            os.fchmod(out.fileno(), 0o600)
            prefix = self.read(0, 64)
            verify_prefix(prefix)
            out.write(prefix[:START * SECTOR])
            for lba in range(START, START + LENGTH, STEP):
                count = min(STEP, START + LENGTH - lba)
                if (lba - START) % (8 * STEP) == 0:
                    self.run("mind_usb keep 600")
                    print("reading from sector", lba, flush=True)
                data = self.read(lba, count)
                out.write(data)
                digest.update(data)
            out.truncate(END * SECTOR)
            out.flush()
            os.fsync(out.fileno())
        print("saved FAT16 SHA-256", digest.hexdigest(), flush=True)

    def compare(self, image):
        """Compare all bytes in partition one. Never read the log or the store."""
        total = hashlib.sha256()
        with image.open("rb") as f:
            if os.fstat(f.fileno()).st_size != END * SECTOR:
                raise ValueError("wrong image size")
            verify_prefix(f.read(64 * SECTOR))
            f.seek(START * SECTOR)
            for lba in range(START, START + LENGTH, STEP):
                count = min(STEP, START + LENGTH - lba)
                expected = f.read(count * SECTOR)
                data = self.read(lba, count)
                if data != expected:
                    raise ValueError(f"boot partition differs in block starting at sector {lba}")
                total.update(data)
                if (lba - START) % (8 * STEP) == 0:
                    print("compared sectors", lba + count - START, flush=True)
                    self.run("mind_usb keep 600")
        print("verified FAT16 SHA-256", total.hexdigest(), flush=True)

    def inspect(self):
        if b"product: jr510" not in self.fb("getvar", "product").splitlines():
            raise ValueError("not in JR510 U-Boot")
        self.run("mind_usb keep 600")
        self.run("mind_sd")
        self.run("mmc dev 0")
        self.run("mmc info")
        prefix = self.read(0, 64)
        print("MIND card prefix SHA-256", verify_prefix(prefix), flush=True)
        return prefix


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("fastboot")
    group = ap.add_mutually_exclusive_group()
    group.add_argument("--boot", type=Path, help="expected root EFI loader on a prepared trial card")
    group.add_argument("--compare", type=Path, help="reference image with the original MIND partition")
    group.add_argument("--snapshot", type=Path, help="copy just the boot partition and prefix to a new local file")
    args = ap.parse_args()
    card = Card(args.fastboot)
    card.inspect()
    if args.snapshot:
        card.snapshot(args.snapshot)
    if args.compare:
        card.compare(args.compare)
    if args.boot:
        deliver(card_packet(args.boot), args.fastboot, "sd-trial")
        print("handed the loader digest, fresh entropy and UTC to JR510")
