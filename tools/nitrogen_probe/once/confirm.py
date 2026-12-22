#!/usr/bin/env python3
"""Consume one foreground request for this host session before running the local Mi Max 3 probe."""
import argparse
import re
import secrets
import subprocess
import sys
import time

MODES = ("preview", "pads", "milestone")
PACKAGE = "os.mindcore.nitrogen.once"
URI = "content://" + PACKAGE


def request(shell, mode="preview", wait=55, clock=time.monotonic, sleep=time.sleep):
    if mode not in MODES or not 0 < wait <= 55:
        raise ValueError("invalid mode or lifetime")
    if mode in ("pads", "milestone"):
        for name, expected in (("ro.product.device", "nitrogen"),
                               ("ro.build.version.incremental", "V12.0.1.0.QEDMIXM"),
                               ("sys.boot_completed", "1"), ("ro.boot.flash.locked", "0")):
            if shell("getprop", name) != expected:
                raise RuntimeError("Unexpected Android configuration")
    nonce = secrets.token_hex(16)

    def call(method):
        raw = shell("content", "call", "--uri", URI, "--method", method, "--arg", nonce)
        result = re.fullmatch(r"Result: Bundle\[\{state=([a-z]+)\}\]", raw)
        if result is None:
            raise RuntimeError("Unexpected reply from Android")
        return result[1]

    deadline = clock() + wait
    if call(mode) != "armed":
        raise RuntimeError("Session refused or already active")
    try:
        while clock() < deadline:
            state = call("take")
            if state != "waiting":
                return state == mode and clock() < deadline
            sleep(0.5)
        return False
    finally:
        # A transport error at cleanup also prevents a launch.
        call("cancel")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--serial", required=True)
    parser.add_argument("--mode", required=True, choices=MODES)
    args = parser.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9_-]+", args.serial):
        parser.error("Expected a local serial")

    def shell(*command):
        result = subprocess.run([args.adb, "-s", args.serial, "shell", *command],
                                capture_output=True, text=True, check=True, timeout=5)
        return result.stdout.strip()

    print("Open MIND Core on the handset and confirm the displayed operation.", flush=True)
    try:
        if request(shell, args.mode):
            print("Confirmed " + args.mode)
            return 0
    except (RuntimeError, OSError, subprocess.SubprocessError):
        print("Device, session or Android transport check failed.", file=sys.stderr)
    print("No approval. Stop.", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
