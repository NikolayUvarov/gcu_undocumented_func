"""Run the unprivileged POCO Ethernet relay for one locked card session."""
import argparse
import json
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


def reattach(busid, serial, run=subprocess.run):
    if not re.fullmatch(r"[0-9]+-[0-9]+(?:\.[0-9]+)*", busid) or not re.fullmatch(r"[0-9a-zA-Z]{1,64}", serial):
        raise ValueError("invalid bus or handset identity")
    try:
        state = run(["usbipd.exe", "state"], capture_output=True, timeout=6, check=True)
        devices = [d for d in json.loads(state.stdout)["Devices"] if d.get("BusId") == busid]
        if len(devices) != 1:
            return False
        device = devices[0]
        expected = "USB\\VID_31EF&PID_4EE0\\" + serial.upper()
        if (device.get("InstanceId", "").upper() != expected or not device.get("PersistedGuid")
                or device["ClientIPAddress"] or device["StubInstanceId"]):
            return False
        run(["usbipd.exe", "attach", "--wsl", "--busid", busid], capture_output=True, timeout=12, check=True)
        return True
    except (KeyError, TypeError, ValueError, subprocess.SubprocessError):
        return False


def supervise(serial, program, lifetime, *, busid=None, probe=match, run=subprocess.run, sleep=time.sleep, clock=time.monotonic):
    start = clock()
    attempts = 0
    unstable = 0
    last = start
    while lifetime is None or clock() - start < lifetime:
        port = probe(Path("/sys/class/tty"), serial)
        if port is None:
            if clock() - last >= (145 if busid else 120):
                return 0 if attempts else 1
            if busid:
                reattach(busid, serial)
            sleep(1)
            continue
        if unstable >= 5:
            return 1
        attempts += 1
        print(f"starting USB relay {attempts} on {port}", file=sys.stderr, flush=True)
        opened = clock()
        try:
            timeout = None if lifetime is None else max(1, lifetime - (clock() - start))
            result = run([program, "/dev/" + port], timeout=timeout)
        except subprocess.TimeoutExpired:
            return 1
        last = clock()
        print(f"USB relay exited {result.returncode}", file=sys.stderr, flush=True)
        # Clean long-lived attachments end at normal reboots. A clean immediate hangup still counts.
        unstable = 0 if result.returncode == 0 and last - opened >= 60 else unstable + 1
        sleep(min(8, 2 ** max(0, unstable - 1)))
    return 1


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("program", type=Path)
    ap.add_argument("seconds", type=int, help="relay time limit, 0 for the attached session")
    ap.add_argument("--wsl-busid", help="reattach this previously shared port through usbipd.exe")
    args = ap.parse_args()
    if os.geteuid() == 0 or not 0 <= args.seconds <= 3600 or not args.program.is_file():
        ap.error("need an unprivileged user, relay executable and a limit of 0 to 3600 seconds")
    sys.exit(supervise(sys.stdin.readline(66).strip(), args.program.resolve(), args.seconds or None, busid=args.wsl_busid))
