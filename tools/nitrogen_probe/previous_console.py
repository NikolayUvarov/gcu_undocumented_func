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
RESERVE = re.compile(rb"\bramoops:\s+msm_reserve_ramoops_memory\b", re.I)
RESERVED = re.compile(rb"\s+addr=0*b0000000,size=0*400000\s*", re.I)
SPLIT = re.compile(rb"\s+record_size=0+,ftrace_size=0+\s*", re.I)
BANNER = re.compile(rb"\bLinux version\s+(\S+)")
STAMP = re.compile(rb"^\s*(?:<[0-7]>)?\s*\[\s*(\d{1,12})(?:\.(\d{1,9}))?\]")
BOOTLOADER = re.compile(rb"\bRestarting system with command 'bootloader'\s*$")


class Refused(ValueError):
    pass


def summarize(lines):
    size = count = attached = attachment_line = restarts = 0
    reservations = address = split = 0
    banners = stock_line = regressions = 0
    denied = False
    previous = None
    bootloader = None
    for line in lines:
        size += len(line)
        if size > MAX_CONSOLE:
            raise Refused("console too large")
        count += 1
        stamp = STAMP.match(line)
        if stamp:
            current = int(stamp[1]), (stamp[2] or b"").ljust(9, b"0")
            if previous is not None and current < previous:
                regressions += 1
            previous = current
        for version in BANNER.finditer(line):
            banners += 1
            if version[1] == b"4.4.192-perf-g6859189":
                stock_line = count
        denied |= b"Permission denied" in line or b"Operation not permitted" in line
        if b"Restarting system" in line:
            restarts += 1
            bootloader = count if BOOTLOADER.search(line) else None
        for marker in RESERVE.finditer(line):
            reservations += 1
            if RESERVED.fullmatch(line, marker.end()):
                address = count
            if SPLIT.fullmatch(line, marker.end()):
                split = count
        for match in ATTACH.finditer(line):
            attached += 1
            if (int(match[1], 16), int(match[2], 16), int(match[3]), int(match[4])) == (0x400000, 0xb0000000, 0, 0):
                attachment_line = count
    expected = attached == 1 and attachment_line > 0 and not denied
    # A restart inside the evidence or a second kernel can splice unrelated records.
    end = restarts == 0 or (restarts == 1 and bootloader is not None and bootloader > attachment_line)
    continuous = banners <= 1 and regressions == 0 and end
    agrees = expected and continuous and reservations == 2 and 0 < address < split < attachment_line
    sequence = agrees and 0 < stock_line < address and bootloader is not None
    return dict(bytes=size, lines=count, stock_build_seen=bool(stock_line), denied=denied, attachments=attached,
                expected_layout=expected, reservation_lines=reservations,
                reservation_agrees=agrees, stock_sequence=sequence, kernel_banners=banners,
                uptime_regressions=regressions, restarts=restarts,
                lines_after_bootloader_restart=count - bootloader if continuous and bootloader else None)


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
