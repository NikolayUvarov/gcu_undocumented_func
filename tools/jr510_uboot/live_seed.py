#!/usr/bin/env python3
"""One seed from the trusted Linux bench to the JR510 fastboot buffer, never to the image."""
import hashlib
import os
from pathlib import Path
import secrets
import subprocess
import sys


def packet(path):
    with path.open("rb") as f:
        header = f.read(512)
        size = os.fstat(f.fileno()).st_size
        if len(header) != 512 or size <= 512 or size > 96 << 20 or size % 512:
            raise ValueError("bad staged size")
        sha = hashlib.file_digest(f, "sha256")
        prefix = f"MIND-RAMVOL 1\nsize={size}\nsha256={sha.hexdigest()}\nmode=iso\n".encode()
        if not header.startswith(prefix):
            raise ValueError("need a matching Live ISO")
    return b"MIND-R01" + sha.digest() + secrets.token_bytes(32)


def send(path, fastboot):
    deliver(packet(path), fastboot, "live-seed")


def deliver(data, fastboot, operation):
    if operation not in ("live-seed", "sd-trial", "sd-enroll"):
        raise ValueError("unknown packet destination")
    fd = os.memfd_create("poco-live", os.MFD_CLOEXEC)
    try:
        if os.write(fd, data) != len(data):
            raise OSError("short seed write")
        os.lseek(fd, 0, os.SEEK_SET)
        subprocess.run(["sudo", "-n", fastboot, "stage", f"/proc/{os.getpid()}/fd/{fd}"], check=True)
    finally:
        os.ftruncate(fd, 0)
        os.close(fd)
    subprocess.run(["sudo", "-n", fastboot, "oem", "board:" + operation], check=True)


if __name__ == "__main__":
    send(Path(sys.argv[1]), sys.argv[2])
