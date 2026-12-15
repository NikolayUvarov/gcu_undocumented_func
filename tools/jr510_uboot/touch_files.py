#!/usr/bin/env python3
"""Send a checked MOB-0066 panel pair or the separate MOB-0067 release packet to one enrolled handset."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import stat
import subprocess
import sys

FILES = (
    ("novatek_ts_fw_lv.bin", "7eee0b71d8733fc84d1ae7a4385b401711e09337410c688af21b07de1375b08e"),
    ("novatek_ts_fw.bin", "6bca0caa5a345f783672a05367549a4d4c5df1ec1eadd7fbfb12202d64f47159"),
)
SIZE = 118784
RADIO = (
    ("modem.pil", 46440448, "f8c793bd685c25b318010365d75e4ccfb998d205d8e384db7a27b4d94a14a8f1"),
    ("wlanmdsp.mbn", 4041588, "6f2dd651bcc54d91a52bf3bd3efee6609b2658c4593bb8fa0c27c99832cfa6f0"),
    ("bdwlan.bin", 26328, "f163dec7ee8e027c6c711663cfb1c8a400103049c7fac6086296349e6ab6f9c1"),
)
RADIO_SIZE = 0x302E000


def packet(directory, radio=False):
    data = bytearray()
    files = RADIO if radio else [(name, SIZE, digest) for name, digest in FILES]
    for name, size, digest in files:
        fd = os.open(directory / name, os.O_NOFOLLOW | os.O_NONBLOCK | os.O_RDONLY)
        with os.fdopen(fd, "rb") as src:
            st = os.fstat(fd)
            if not stat.S_ISREG(st.st_mode) or st.st_size != size:
                raise ValueError("expected regular firmware file of the pinned size")
            blob = src.read(size + 1)
            if len(blob) != size or hashlib.sha256(blob).hexdigest() != digest:
                raise ValueError("unexpected firmware digest")
            data.extend(blob)
            if radio:
                data.extend(bytes(-size % 8192))
    return data


def send(directory, fastboot, serial, radio=False):
    if not re.fullmatch("[A-Za-z0-9]{1,31}", serial):
        raise ValueError("one stock USB serial is required on stdin")

    def run(*args, check=True):
        base = ["sudo", "-n", fastboot]
        devices = subprocess.run([*base, "devices"], timeout=10, capture_output=True, text=True, check=True)
        if not re.fullmatch(serial + r"[ \t]+(?:fastboot|Android Fastboot)[ \t]*\n?", devices.stdout):
            raise ValueError("expected only the stock handset")
        return subprocess.run([*base, "-s", serial, *args], timeout=120 if radio else 60, capture_output=True, text=True, check=check)

    def var(name, required=True):
        result = run("getvar", name, check=required)
        lines = (result.stdout + "\n" + result.stderr).splitlines()
        values = [s[len(name)+1:].strip() for s in lines if s.startswith(name + ":")]
        if not required and not values:
            return ""
        if len(values) != 1:
            raise ValueError("unexpected fastboot response")
        return values[0]

    limit = r"0[xX]0?302[eE]000" if radio else r"0[xX]0{0,3}3[aA]000"
    if (var("product") != "jr510" or var("serialno", False) not in ("", serial)
            or not re.fullmatch(limit, var("max-download-size"))):
        raise ValueError("unexpected firmware window")

    data = packet(directory, radio)
    fd = os.memfd_create("poco-firmware", os.MFD_CLOEXEC)

    try:
        if os.write(fd, data) != (RADIO_SIZE if radio else 2 * SIZE):
            raise OSError("short firmware packet")
        os.lseek(fd, 0, os.SEEK_SET)
        run("stage", f"/proc/{os.getpid()}/fd/{fd}")
    finally:
        os.ftruncate(fd, 0)
        os.close(fd)
        data[:] = bytes(len(data))
    run("oem", "board:radio-files" if radio else "board:touch-files")
    run("continue")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--radio", action="store_true")
    parser.add_argument("--send", metavar="FASTBOOT")
    args = parser.parse_args()
    try:
        if args.send:
            send(args.directory, args.send, sys.stdin.read(33).strip(), args.radio)
        else:
            packet(args.directory, args.radio)
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("firmware validation or transfer failed")
