#!/usr/bin/env python3
"""Owner-only JR510 radio binding from a trusted local checksum list. No modem files are opened."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import re
import stat
import sys

MARK = b"MIND-WCN-PIN-v1!"
PARTS = (b"gpt.bin", b"modemst1.bin", b"modemst2.bin")


def private(path):
    here = Path(__file__).resolve().parents[2]
    if path.resolve().is_relative_to(here):
        raise ValueError("private paths must stay outside the checkout")
    st = path.lstat()
    if not stat.S_ISDIR(st.st_mode) or st.st_uid != os.getuid() or stat.S_IMODE(st.st_mode) != 0o700:
        raise ValueError("use an owner-only directory (0700)")


def read(path, limit):
    private(path.parent)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as src:
        st = os.fstat(fd)
        if (not stat.S_ISREG(st.st_mode) or st.st_uid != os.getuid() or st.st_nlink != 1 or
                stat.S_IMODE(st.st_mode) != 0o600 or not 0 < st.st_size <= limit):
            raise ValueError("use an owner-only regular file (0600)")
        data = src.read(limit + 1)
        if len(data) != st.st_size:
            raise ValueError("input changed")
        return data


def write(path, data):
    private(path.parent)
    with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "wb") as dst:
        dst.write(data)


def binding(checksums, serial):
    if not re.fullmatch(rb"[A-Za-z0-9]{1,31}", serial):
        raise ValueError("invalid serial on stdin")
    parts = {}
    for line in checksums.splitlines():
        item = re.fullmatch(rb"([a-fA-F0-9]{64}) [ *](?:\./)?([^/]+)", line)
        if not item or item[2] not in PARTS:
            continue
        if item[2] in parts:
            raise ValueError("duplicate expected checksum")
        parts[item[2]] = bytes.fromhex(item[1].decode("ascii"))
    if len(parts) != 3 or bytes(32) in parts.values():
        raise ValueError("incomplete checksum set")
    a, b, c = (parts[x] for x in PARTS)
    layout = sha256(b"MIND-G01" + serial.ljust(32, b"\0") + a).digest()
    pair = sha256(b"MIND-P01" + layout + b + c).digest()
    return layout + pair


def bind(template, pin):
    if len(pin) != 64 or bytes(32) in (pin[:32], pin[32:]):
        raise ValueError("invalid binding")
    empty = MARK + bytes(64)
    if template.count(MARK) != 1 or empty not in template:
        raise ValueError("not an unbound WCN template")
    return template.replace(empty, MARK + pin)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("pin", "bind"))
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--pin", type=Path)
    args = parser.parse_args()
    if args.operation == "pin":
        if args.pin or sys.stdin.isatty():
            parser.error("supply the verified serial on private stdin")
        serial = sys.stdin.buffer.read(33).removesuffix(b"\n")
        write(args.destination, binding(read(args.source, 16384), serial))
    else:
        if not args.pin:
            parser.error("local pin required")
        private(args.source.parent)
        write(args.destination, bind(args.source.read_bytes(), read(args.pin, 64)))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError):
        sys.exit("refused radio binding, check private inputs and output permissions")
