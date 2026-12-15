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
AUTO_ROOT = bytes.fromhex("1b6b801ad3287f7e6c30a715c63994aca954dafa8b0cbb3a984495e5be74cad6")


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

    def timer(self):
        """Locate only the short root entry in the exact JR510 test image."""
        boot = self.read(START, 1)
        if (boot[13], struct.unpack_from("<HBH", boot, 14), struct.unpack_from("<H", boot, 22)[0]) != (16, (1, 2, 512), 252):
            raise ValueError("unexpected FAT geometry")
        directory = self.read(START + 505, 32)
        for at in range(0, len(directory), 32):
            entry = directory[at:at + 32]
            if entry[0] == 0:
                break
            if entry[:11] != b"AUTORUN MSH":
                continue
            cluster, size = struct.unpack_from("<HI", entry, 26)
            if entry[11] & 0x1f or not 2 <= cluster < 64476 or not 0 < size <= 8192:
                raise ValueError("unexpected autorun entry")
            return self.read(START + 537 + (cluster - 2) * 16, 16)[:size]
        return None

    def remove_timer(self):
        from ramvol import autorun
        if self.timer() != autorun(20):
            raise ValueError("expected the exact test timer only")
        self.run("fatrm mmc 0:1 /autorun.msh")
        self.run("mmc rescan")
        if self.timer() is not None:
            raise ValueError("timer remains on disk")
        print("removed the exact 20 minute bench timer", flush=True)

    def unseeded(self):
        """Never export or replace a personalized FAT with these host tools."""
        self.run("test -e mmc 0:1 /EFI/BOOT/BOOTAA64.EFI")
        self.run("test ! -e mmc 0:1 /system/bootrng")
        self.run("test ! -e mmc 0:1 /MIND/RANDOM")

    def enroll(self, efi):
        self.unseeded()
        if self.timer() is not None:
            raise ValueError("remove the test autorun before enrollment")
        packet = card_packet(efi)
        if packet[8:40] != AUTO_ROOT:
            raise ValueError("expected the pinned root loader")
        deliver(b"MIND-A01" + packet[8:], self.fastboot, "sd-enroll")
        print("enrollment stored and checked by JR510, reboot to try the independent path", flush=True)

    def snapshot(self, path):
        """Save only the FAT partition in a sparse image with the original prefix."""
        self.unseeded()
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

    def write(self, lba, data):
        count, rem = divmod(len(data), SECTOR)
        if rem or not 0 < count <= STEP or lba < START or lba + count > START + LENGTH:
            raise ValueError("write outside the removable boot partition")
        with tempfile.NamedTemporaryFile() as f:
            f.write(data)
            f.flush()
            self.fb("stage", f.name)
        self.run(f"mmc write {BUF} {lba:x} {count:x}")
        if self.read(lba, count) != data:
            raise ValueError(f"readback differs at sector {lba}")

    def provision(self, before, after, sha):
        """Compare with a saved FAT, then replace only differing blocks, directory last."""
        with after.open("rb") as candidate, before.open("rb") as original:
            if os.fstat(candidate.fileno()).st_size != END * SECTOR:
                raise ValueError("wrong candidate size")
            if hashlib.file_digest(candidate, "sha256").hexdigest() != sha:
                raise ValueError("candidate digest mismatch")
            candidate.seek(0)
            prefix = candidate.read(64 * SECTOR)
            verify_prefix(prefix)
            if original.read(len(prefix)) != prefix or self.read(0, 64) != prefix:
                raise ValueError("card identity or geometry changed")
            self.compare(before)
            for lba in reversed(range(START, START + LENGTH, STEP)):
                count = min(STEP, START + LENGTH - lba)
                candidate.seek(lba * SECTOR)
                original.seek(lba * SECTOR)
                new = candidate.read(count * SECTOR)
                old = original.read(count * SECTOR)
                if new == old:
                    continue
                if len(new) != count * SECTOR or self.read(lba, count) != old:
                    raise ValueError("target changed during provisioning")
                self.run("mind_usb keep 600")
                self.write(lba, new)
                print("verified block at", lba, flush=True)
        self.run("mmc rescan")
        self.compare(after)

    def compare(self, image):
        """Compare all bytes in partition one. Never read the log or the store."""
        self.unseeded()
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
    group.add_argument("--enroll", type=Path, help="personalize the pinned loader's card once")
    group.add_argument("--boot", type=Path, help="expected root EFI loader on a prepared trial card")
    group.add_argument("--compare", type=Path, help="reference image with the original MIND partition")
    group.add_argument("--snapshot", type=Path, help="copy just the boot partition and prefix to a new local file")
    group.add_argument("--provision", nargs=3, metavar=("BEFORE", "AFTER", "SHA256"),
                       help="verify a saved boot partition, write only changed FAT blocks, rescan and compare")
    ap.add_argument("--stay", action="store_true", help="remove the exact 20 minute bench timer before boot")
    args = ap.parse_args()
    if args.stay and not args.boot:
        ap.error("--stay requires --boot")
    card = Card(args.fastboot)
    card.inspect()
    if args.provision:
        before, after, sha = args.provision
        card.provision(Path(before), Path(after), sha)
    if args.snapshot:
        card.snapshot(args.snapshot)
    if args.compare:
        card.compare(args.compare)
    if args.enroll:
        card.enroll(args.enroll)
    if args.boot:
        packet = card_packet(args.boot)
        if args.stay:
            card.remove_timer()
        deliver(packet, args.fastboot, "sd-trial")
        print("handed the loader digest, fresh entropy and UTC to JR510")
