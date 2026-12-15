"""Run the unprivileged POCO Ethernet relay for one locked card session."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import time


def match(root, serial):
    if not re.fullmatch(r"[0-9a-zA-Z]{1,64}", serial):
        raise ValueError("invalid handset identity")
    found = []
    for tty in root.glob("ttyACM[0-9]*"):
        if not re.fullmatch(r"ttyACM[0-9]+", tty.name):
            continue
        usb = tty / "device" / ".."
        try:
            fields = tuple((usb / field).read_text().strip() for field in ("idVendor", "idProduct", "product", "serial"))
        except (OSError, UnicodeError):
            continue
        if fields == ("31ef", "4ee0", "MIND Core link", serial):
            found.append(tty.name)
    if len(found) > 1:
        raise ValueError("ambiguous handset identity")
    return found[0] if found else None


def supervise(serial, program, lifetime, *, probe=match, run=subprocess.run, sleep=time.sleep, clock=time.monotonic):
    start = clock()
    attempts = 0
    last = start
    while clock() - start < lifetime:
        port = probe(Path("/sys/class/tty"), serial)
        if port is None:
            if clock() - last >= (15 if attempts else 120):
                return 0 if attempts else 1
            sleep(1)
            continue
        if attempts >= 5:
            return 1
        attempts += 1
        print(f"starting USB relay {attempts} on {port}", file=sys.stderr, flush=True)
        try:
            result = run([program, "/dev/" + port], timeout=max(1, lifetime - (clock() - start)))
        except subprocess.TimeoutExpired:
            return 1
        last = clock()
        print(f"USB relay exited {result.returncode}", file=sys.stderr, flush=True)
        sleep(min(8, 2 ** (attempts - 1)))
    return 1


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("program", type=Path)
    ap.add_argument("seconds", type=int)
    args = ap.parse_args()
    if os.geteuid() == 0 or not 1 <= args.seconds <= 3600 or not args.program.is_file():
        ap.error("need an unprivileged user, relay executable and bounded session")
    sys.exit(supervise(sys.stdin.readline(66).strip(), args.program.resolve(), args.seconds))
