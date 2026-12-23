#!/usr/bin/env python3
"""Consume one foreground request for this host session before running the local Mi Max 3 probe."""
import argparse
import re
import secrets
import subprocess
import sys
import time

MODES = ("preview", "pads", "milestone", "timer")
PACKAGE = "os.mindcore.nitrogen.once"
URI = "content://" + PACKAGE


class NotForeground(RuntimeError):
    """The known MIUI phone is locked, dark or showing something else."""


def foreground(policy, displays):
    # MIUI can report the launcher as resumed while the lock screen owns input.
    for field, expected in (("showing", "false"), ("mIsShowing", "false"), ("screenState", "SCREEN_STATE_ON")):
        if re.findall(r"^[ \t]*" + field + r"=([^\s]+)[ \t]*$", policy, re.M) != [expected]:
            return False
    focus = re.findall(r"^[ \t]*mCurrentFocus=(.*)$", displays, re.M)
    target = re.escape(PACKAGE)
    return len(focus) == 1 and re.fullmatch(
        r"Window\{[0-9a-fA-F]+ u0 " + target + r"/(?:" + target + r")?\.Launcher\}", focus[0]) is not None


def request(shell, mode="preview", wait=55, clock=time.monotonic, sleep=time.sleep, armed=None):
    if mode not in MODES or not 0 < wait <= 55:
        raise ValueError("invalid mode or lifetime")
    if mode in ("pads", "milestone", "timer"):
        for name, expected in (("ro.product.device", "nitrogen"),
                               ("ro.build.version.incremental", "V12.0.1.0.QEDMIXM"),
                               ("sys.boot_completed", "1"), ("ro.boot.flash.locked", "0")):
            if shell("getprop", name) != expected:
                raise RuntimeError("Unexpected Android configuration")
        policy = shell("dumpsys", "window", "policy")
        displays = shell("dumpsys", "window", "displays")
        if not foreground(policy, displays):
            raise NotForeground("Unlock the screen and open MIND Core. No request was armed.")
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
        if armed is not None:
            armed()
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

    try:
        def armed():
            print("Open MIND Core on the handset and confirm the displayed operation.", flush=True)

        if request(shell, args.mode, armed=armed):
            print("Confirmed " + args.mode)
            return 0
    except NotForeground as exc:
        print(exc, file=sys.stderr)
        return 1
    except (RuntimeError, OSError, subprocess.SubprocessError):
        print("Device, session or Android transport check failed.", file=sys.stderr)
    print("No approval. Stop.", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
