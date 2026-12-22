"""Supervise one enrolled MIND ACM port owned by Windows from WSL."""
import argparse
import base64
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import threading
import time


class WrongPort(Exception):
    pass


def probe(bus, serial, query=subprocess.check_output):
    """True or False for a valid inventory, None if unavailable. Refuse conflicting owners."""
    if not re.fullmatch(r"[0-9]+-[0-9]+(?:\.[0-9]+)*", bus) or not re.fullmatch(r"[A-Za-z0-9]{1,64}", serial):
        raise WrongPort
    try:
        raw = query(["usbipd.exe", "state"], timeout=10, stderr=subprocess.DEVNULL)
        devices = json.loads(raw)["Devices"]
        if not isinstance(devices, list):
            return None
        found = [d for d in devices if d["BusId"] == bus]
    except (OSError, subprocess.SubprocessError, ValueError, TypeError, KeyError):
        return None
    if not found:
        return False
    expected = "USB\\VID_31EF&PID_4EE0\\" + serial.upper()
    if (len(found) != 1 or str(found[0].get("InstanceId")).upper() != expected
            or found[0].get("ClientIPAddress", True) is not None
            or found[0].get("StubInstanceId", True) is not None):
        raise WrongPort
    return True


def monitor(check, alive, sleep=time.sleep):
    failures = 0
    while alive():
        sleep(1)
        status = check()
        if status is False:
            return
        if status is None:
            failures += 1
            print(f"USB inventory unavailable ({failures}/3)", file=sys.stderr, flush=True)
            if failures == 3:
                return
        else:
            failures = 0


def pump(source, target, sock):
    try:
        while data := os.read(source, 65536):
            view = memoryview(data)
            while view:
                sent = os.write(target, view)
                if sent == 0:
                    return
                view = view[sent:]
    except OSError:
        pass
    finally:
        try:
            sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass


def stop(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()


def bridge(check, program, serial):
    script = Path(__file__).with_name("windows_acm.ps1").read_text(encoding="utf-8")
    encoded = base64.b64encode(script.encode("utf-16le")).decode("ascii")
    cmd = ["powershell.exe", "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded]
    env = dict(os.environ, MIND_ACM_ID=serial, WSLENV="MIND_ACM_ID")
    pipe = subprocess.PIPE
    child, sock = socket.socketpair()
    with child, sock, subprocess.Popen(cmd, stdin=pipe, stdout=pipe, env=env) as port:
        try:
            with subprocess.Popen([program, "--local-stream"], stdin=child, stdout=subprocess.DEVNULL) as net:
                child.close()
                threads = []
                try:
                    for src, dst in ((port.stdout, sock), (sock, port.stdin)):
                        thread = threading.Thread(target=pump, args=(src.fileno(), dst.fileno(), sock))
                        thread.start()
                        threads.append(thread)
                    monitor(check, lambda: port.poll() is None and net.poll() is None)
                finally:
                    stop(net)
                    stop(port)
                    for thread in threads:
                        thread.join()
        finally:
            stop(port)


def supervise(check, connect, clock=time.monotonic, sleep=time.sleep):
    short = 0
    last = clock()
    while clock() - last < 120 and short < 5:
        if check() is not True:
            sleep(1)
            continue
        start = clock()
        connect()
        last = clock()
        short = 0 if last - start >= 60 else short + 1
        sleep(min(8, 2 ** max(short - 1, 0)))
    print("USB relay stopped after absence or repeated short sessions", file=sys.stderr)
    return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path)
    parser.add_argument("bus")
    args = parser.parse_args()
    if os.geteuid() == 0 or not args.program.is_file():
        parser.error("use a non-root account and the compiled USB relay")
    serial = sys.stdin.readline(66).strip()

    def check():
        return probe(args.bus, serial)

    try:
        return supervise(check, lambda: bridge(check, args.program.resolve(), serial))
    except WrongPort:
        print("USB identity, port or owner mismatch", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
