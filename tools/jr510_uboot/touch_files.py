#!/usr/bin/env python3
"""Check only the official Novatek pair and send the one-time MOB-0066 packet."""
import argparse
import hashlib
import os
from pathlib import Path
import stat
import subprocess
import sys

FILES = (
    ("novatek_ts_fw_lv.bin", "7eee0b71d8733fc84d1ae7a4385b401711e09337410c688af21b07de1375b08e"),
    ("novatek_ts_fw.bin", "6bca0caa5a345f783672a05367549a4d4c5df1ec1eadd7fbfb12202d64f47159"),
)
SIZE = 118784


def packet(directory):
    data = bytearray()
    for name, digest in FILES:
        fd = os.open(directory / name, os.O_NOFOLLOW | os.O_NONBLOCK | os.O_RDONLY)
        with os.fdopen(fd, "rb") as src:
            st = os.fstat(fd)
            if not stat.S_ISREG(st.st_mode) or st.st_size != SIZE:
                raise ValueError("expected two original Novatek files")
            blob = src.read(SIZE + 1)
            if len(blob) != SIZE or hashlib.sha256(blob).hexdigest() != digest:
                raise ValueError("unexpected Novatek digest")
            data.extend(blob)
    return data


def send(directory, fastboot):
    data = packet(directory)
    fd = os.memfd_create("poco-touch", os.MFD_CLOEXEC)

    def run(*args):
        subprocess.run(["sudo", "-n", fastboot, *args], timeout=60, check=True)

    try:
        if os.write(fd, data) != 2 * SIZE:
            raise OSError("short panel packet")
        os.lseek(fd, 0, os.SEEK_SET)
        run("stage", f"/proc/{os.getpid()}/fd/{fd}")
    finally:
        os.ftruncate(fd, 0)
        os.close(fd)
        data[:] = bytes(len(data))
    run("oem", "board:touch-files")
    run("continue")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--send", metavar="FASTBOOT")
    args = parser.parse_args()
    try:
        if args.send:
            send(args.directory, args.send)
        else:
            packet(args.directory)
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("Novatek file validation or transfer failed")
