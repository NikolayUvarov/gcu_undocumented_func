"""Read-only timing of the return to Android after one Mi Max 3 RAM trial."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path
import re
import statistics
import subprocess
import sys
import time

DEVICE = "nitrogen"
BUILD = "V12.0.1.0.QEDMIXM"
QUERY = ("getprop ro.product.device; getprop ro.build.version.incremental; getprop sys.boot_completed; "
         "cat /proc/sys/kernel/random/boot_id; cat /proc/uptime; getprop ro.boot.bootreason; "
         "getprop sys.boot.reason; cat /proc/sys/kernel/random/boot_id")


def sent_time(log, day):
    # A host guest log uses UTC times of day. Take the date of SENT, even across midnight.
    stamps = re.findall(r"^(\d\d:\d\d:\d\d\.\d{3}) GUEST SENT\r?$", log, re.M)
    if len(stamps) != 1:
        raise ValueError("need exactly one GUEST SENT")
    return datetime.strptime(day + " " + stamps[0], "%Y-%m-%d %H:%M:%S.%f").replace(tzinfo=timezone.utc).timestamp()


def read_sample(query, wall=time.time, monotonic=time.monotonic):
    t0, m0 = wall(), monotonic()
    rows = query().splitlines()
    m1, t1 = monotonic(), wall()
    if len(rows) != 8 or rows[:3] != [DEVICE, BUILD, "1"]:
        raise ValueError("expected the enrolled MIUI build with completed Android boot")
    if rows[3] != rows[7] or not re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", rows[3]):
        raise ValueError("missing or changing Android boot ID")
    if not re.fullmatch(r"\d+\.\d+ +\d+\.\d+", rows[4]):
        raise ValueError("unexpected uptime")
    elapsed = t1 - t0
    if not 0 <= elapsed < 1 or not 0 <= m1 - m0 < 1 or abs(elapsed - (m1 - m0)) > 0.05:
        raise ValueError("slow ADB reading or clock jump")
    uptime = float(rows[4].split()[0])
    if not math.isfinite(uptime) or uptime <= 0:
        raise ValueError("invalid uptime")
    if not all(re.fullmatch(r"[a-zA-Z0-9.,:_ -]{0,96}", s) for s in rows[5:7]):
        raise ValueError("unexpected Android boot reason")
    # Keep the boot ID and handset serial out of the report.
    return hashlib.sha256(rows[3].encode()).digest(), (t0 + t1) / 2 - uptime, elapsed, tuple(rows[5:7])


def measure(query, sent, previous, sample=read_sample):
    readings = [sample(query) for _ in range(7)]
    boots = {b for b, _, _, _ in readings}
    if len(boots) != 1 or previous in boots:
        raise ValueError("Android did not return on one new boot")
    reasons = {pair for _, _, _, pair in readings}
    if len(reasons) != 1:
        raise ValueError("boot reasons changed between samples")
    firmware, android = reasons.pop()
    offsets = [stamp - sent for _, stamp, _, _ in readings]
    if not all(0 < x < 300 for x in offsets) or max(offsets) - min(offsets) > 0.5:
        raise ValueError("inconsistent samples or trial time outside the observation window")
    return dict(samples=len(offsets), median=round(statistics.median(offsets), 3),
                low=round(min(offsets), 3), high=round(max(offsets), 3),
                max_rtt=round(max(rtt for _, _, rtt, _ in readings), 3),
                firmware_reason=firmware or None, android_reason=android or None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--serial", required=True)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--date", help="UTC date of GUEST SENT (YYYY-MM-DD)")
    args = parser.parse_args()
    if bool(args.log) != bool(args.date):
        parser.error("supply both --log and --date for a return, neither for a baseline")

    def query():
        return subprocess.check_output([args.adb, "-s", args.serial, "shell", QUERY], text=True,
                                       stderr=subprocess.DEVNULL, timeout=5)

    if args.log is None:
        boot, _, _, _ = read_sample(query)
        with args.baseline.open("xb") as out:
            out.write(boot)
        print("Recorded current Android boot for comparison.")
        return
    previous = args.baseline.read_bytes()
    if len(previous) != 32:
        raise ValueError("invalid baseline")
    sent = sent_time(args.log.read_text(), args.date)
    print(json.dumps(measure(query, sent, previous), sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(str(error) if isinstance(error, ValueError) else "Local file or ADB read failed.", file=sys.stderr)
        sys.exit(1)
