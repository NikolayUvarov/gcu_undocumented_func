#!/usr/bin/env python3
"""Stage this handset's private modem volumes and the pinned WLAN pair without a disk image."""
import hashlib
import os
from pathlib import Path
import stat
import subprocess
import sys

SNAPSHOT = 6 << 20
TOTAL = 10 << 20
FILES = (
    ("wlanmdsp.mbn", 4041588, "6f2dd651bcc54d91a52bf3bd3efee6609b2658c4593bb8fa0c27c99832cfa6f0"),
    ("bdwlan.bin", 26328, "f163dec7ee8e027c6c711663cfb1c8a400103049c7fac6086296349e6ab6f9c1"),
)


def packet(root):
    with (root / "modem-pair.bin").open("rb") as source:
        st = os.fstat(source.fileno())
        if (not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid()
                or st.st_mode & 0o077 or st.st_size != SNAPSHOT):
            raise ValueError("expected this handset's 6 MiB RAM-only input, mode 0600")
        data = bytearray(source.read(SNAPSHOT))
        if len(data) != SNAPSHOT:
            raise ValueError("incomplete private input")
    for name, size, digest in FILES:
        with (root / name).open("rb") as source:
            blob = source.read(size + 1)
        if len(blob) != size or hashlib.sha256(blob).hexdigest() != digest:
            raise ValueError("refusing unverified " + name)
        data.extend(blob)
    data.extend(bytes(TOTAL - len(data)))
    return data


def send(root, fastboot):
    data = packet(root)
    fd = os.memfd_create("poco-wcn", os.MFD_CLOEXEC)
    try:
        if os.write(fd, data) != TOTAL:
            raise OSError("incomplete WCN staging")
        os.lseek(fd, 0, os.SEEK_SET)
        subprocess.run(["sudo", "-n", fastboot, "stage", f"/proc/{os.getpid()}/fd/{fd}"], check=True)
    finally:
        os.ftruncate(fd, 0)
        os.close(fd)
        data[:] = bytes(TOTAL)
    subprocess.run(["sudo", "-n", fastboot, "oem", "board:wcn-input"], check=True)


if __name__ == "__main__":
    send(Path(sys.argv[1]), sys.argv[2])
