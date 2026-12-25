"""Offline, aggregate-only inspection of one approved nitrogen LAST KMSG archive (100005-PRT-0025)."""
import argparse
import itertools
import json
import re
import zipfile
import zlib

MAX_CONSOLE = 8 * 1024 * 1024
MAX_REPORT = 128 * 1024 * 1024
MEMBER = re.compile(r"(?:(?:FS/)?sys/fs/pstore/console-ramoops(?:-\d+)?|"
                    r"(?:(?:FS/)?proc/)?last[ _-]?kmsg|console-ramoops(?:-\d+)?)(?:\.txt)?", re.I)
HEADER = re.compile(rb"^\s*[-=]{3,}\s*(?:LAST[ _-]*KMSG|LAST[ _-]*KERNEL[ _-]*(?:LOG|MESSAGES?))\b", re.I)
BOUNDARY = re.compile(rb"^\s*[-=]{3,}")
ATTACH = re.compile(rb"\bramoops(?:\.\d+)?:\s+attached\s+0x([a-f0-9]{1,16})@0x([a-f0-9]{1,16}),"
                    rb"\s*ecc:\s*(\d{1,6})/(\d{1,6})\b", re.I)


class Refused(ValueError):
    pass


def summarize(lines):
    size = count = attached = matches = restarts = 0
    stock = denied = False
    bootloader = None
    for line in lines:
        size += len(line)
        if size > MAX_CONSOLE:
            raise Refused("console too large")
        count += 1
        stock |= b"4.4.192-perf-g6859189" in line
        denied |= b"Permission denied" in line or b"Operation not permitted" in line
        if b"Restarting system" in line:
            restarts += 1
            bootloader = count if b"bootloader" in line else None
        for match in ATTACH.finditer(line):
            attached += 1
            if (int(match[1], 16), int(match[2], 16), int(match[3]), int(match[4])) == (0x400000, 0xb0000000, 0, 0):
                matches += 1
    return dict(bytes=size, lines=count, stock_build_seen=stock, denied=denied, attachments=attached,
                expected_layout=attached == matches == 1 and not denied, restarts=restarts,
                lines_after_bootloader_restart=None if bootloader is None else count - bootloader)


def inspect(archive):
    with zipfile.ZipFile(archive) as z:
        members = [e for e in z.infolist() if MEMBER.fullmatch(e.filename)]
        if members:
            if len(members) != 1 or members[0].file_size > MAX_CONSOLE:
                raise Refused("ambiguous or oversized console")
            with z.open(members[0]) as stream:
                return dict(source="standalone", **summarize(stream))
        main = [e for e in z.infolist() if re.fullmatch(r"bugreport-[^/\\]+\.txt", e.filename)]
        if len(main) != 1 or main[0].file_size > MAX_REPORT:
            raise Refused("missing, ambiguous or oversized report")
        with z.open(main[0]) as stream:
            for line in stream:
                if HEADER.match(line):
                    return dict(source="inline", **summarize(itertools.takewhile(lambda row: not BOUNDARY.match(row), stream)))
    raise Refused("no LAST KMSG section")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", help="local report ZIP, never uploaded or extracted")
    args = parser.parse_args()
    try:
        result = inspect(args.archive)
    except Refused as error:
        parser.error(str(error))
    except (OSError, ValueError, RuntimeError, EOFError, zlib.error, zipfile.BadZipFile):
        parser.error("archive unreadable")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
