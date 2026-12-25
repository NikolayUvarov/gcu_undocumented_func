"""Read-only timing of the return to Android after one Mi Max 3 RAM trial."""
import argparse
from datetime import datetime, timedelta, timezone
import hashlib
import json
import math
import os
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
    data = query()
    m1, t1 = monotonic(), wall()
    return decode_sample(data, t0, t1, m1 - m0)


def decode_sample(data, t0, t1, duration):
    rows = data.splitlines()
    if len(rows) != 8 or rows[:3] != [DEVICE, BUILD, "1"]:
        raise ValueError("expected the enrolled MIUI build with completed Android boot")
    if rows[3] != rows[7] or not re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", rows[3]):
        raise ValueError("missing or changing Android boot ID")
    if not re.fullmatch(r"\d+\.\d+ +\d+\.\d+", rows[4]):
        raise ValueError("unexpected uptime")
    elapsed = t1 - t0
    if not 0 <= elapsed < 1 or not 0 <= duration < 1 or abs(elapsed - duration) > 0.05:
        raise ValueError("slow ADB reading or clock jump")
    uptime = float(rows[4].split()[0])
    if not math.isfinite(uptime) or uptime <= 0:
        raise ValueError("invalid uptime")
    if not all(re.fullmatch(r"[a-zA-Z0-9.,:_ -]{0,96}", s) for s in rows[5:7]):
        raise ValueError("unexpected Android boot reason")
    # Keep the boot ID and handset serial out of the report.
    return hashlib.sha256(rows[3].encode()).digest(), (t0 + t1) / 2 - uptime, elapsed, tuple(rows[5:7])


def measure(query, sent, previous, sample=read_sample):
    return summarize([sample(query) for _ in range(7)], sent, previous)


def summarize(readings, sent, previous):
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


def raw_seconds():
    if not hasattr(time, "CLOCK_MONOTONIC_RAW"):
        raise ValueError("CLOCK_MONOTONIC_RAW is required")
    return time.clock_gettime_ns(time.CLOCK_MONOTONIC_RAW) / 1e9


def host_epoch():
    return hashlib.sha256(Path("/proc/sys/kernel/random/boot_id").read_bytes()).hexdigest()


def marker(log, previous, seen, utc):
    # Resolve midnight from the UTC observation, never from a later Android query.
    if not 0 <= previous <= seen or not 0 <= utc < 253402214400:
        raise ValueError("invalid observation epoch")
    day = datetime.fromtimestamp(utc, timezone.utc).date()
    candidates = [sent_time(log, (day + timedelta(days=d)).isoformat()) for d in (-1, 0, 1)]
    sent = min(candidates, key=lambda x: abs(utc - x))
    if not 0 <= seen - previous < 0.1 or not -0.01 < utc - sent < 0.1:
        raise ValueError("late observation or stepped clock at GUEST SENT")
    prefix = re.search(r"^.* GUEST SENT\r?$", log, re.M)
    digest = hashlib.sha256(log[:prefix.end()].replace("\r\n", "\n").rstrip("\r").encode()).hexdigest()
    return dict(version=2, host=host_epoch(), prefix=digest, previous=previous, raw=seen, utc=utc, sent=sent)


def watch(log, stamp, raw=raw_seconds, wall=time.time, sleep=time.sleep):
    if log.exists() or stamp.exists() or log == stamp:
        raise ValueError("start with separate unused log and marker paths")
    previous = raw()
    deadline = previous + 240
    print("Waiting for GUEST SENT", flush=True)
    while (start := raw()) < deadline:
        try:
            data = log.read_bytes()
        except FileNotFoundError:
            data = b""
        if re.search(rb"(?m)^.* GUEST SENT\r?\n", data):
            ref = marker(data.decode(), previous, raw(), wall())
            with open(stamp, "x", opener=lambda path, flags: os.open(path, flags, 0o600)) as out:
                json.dump(ref, out)
            return
        previous = start
        sleep(0.005)
    raise ValueError("no GUEST SENT within 240 s")


def observe(query, log, ref, previous, raw=raw_seconds, wall=time.time):
    if not isinstance(ref, dict) or ref.get("version") != 2 or ref.get("host") != host_epoch():
        raise ValueError("need a v2 marker from this host boot")
    if not all(type(ref.get(k)) in (float, int) and 0 <= ref[k] < 1e12 for k in ("previous", "raw", "utc", "sent")):
        raise ValueError("invalid observer timestamps")
    if marker(log, ref["previous"], ref["raw"], ref["utc"]) != ref:
        raise ValueError("marker does not match this trial")
    primary, cross, drift = [], [], []
    last = ref["raw"]
    for _ in range(7):
        r0, w0 = raw(), wall()
        if r0 < last:
            raise ValueError("observation predates the marker or previous sample")
        data = query()
        w1, r1 = wall(), raw()
        last = r1
        # One ADB transaction supplies both midpoints and the same uptime.
        primary.append(decode_sample(data, r0, r1, r1 - r0))
        cross.append(decode_sample(data, w0, w1, r1 - r0))
        drift.append((w1 - ref["utc"]) - (r1 - ref["raw"]))

    return dict(primary="CLOCK_MONOTONIC_RAW", raw=summarize(primary, ref["raw"], previous),
                utc=summarize(cross, ref["sent"], previous), drift_s=[round(min(drift), 3), round(max(drift), 3)],
                marker_ms=round((ref["raw"] - ref["previous"]) * 1000, 3))


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--serial")
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--marker", type=Path)
    parser.add_argument("--watch", action="store_true")
    parser.add_argument("--date", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.date is not None:
        parser.error("UTC-only v1 observation retired. Start --watch with a fresh --log and --marker before the trial.")
    if bool(args.log) != bool(args.marker):
        parser.error("supply --log and --marker together")
    if args.watch:
        if not args.log or args.serial or args.baseline:
            parser.error("--watch takes a fresh --log and --marker only")
        watch(args.log, args.marker)
        return
    if not args.baseline or not args.serial:
        parser.error("need --baseline and --serial for Android")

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
    report = observe(query, args.log.read_text(), json.loads(args.marker.read_text()), previous)
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, OverflowError, subprocess.SubprocessError) as error:
        print(str(error) if isinstance(error, ValueError) else "Local file or ADB read failed.", file=sys.stderr)
        sys.exit(1)
