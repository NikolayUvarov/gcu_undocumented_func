#!/usr/bin/env python3
"""The boot medium's own marker, data/bootdisk/medium.conf on the volume MIND CORE, outside both slots (800-LNK-0023): a random ID of the
disk, not of the machine that starts from it, and a label. The Effector agent reports both; neither conveys any authority.

  version 1
  id 0123456789abcdef0123456789abcdef
  label Transcend

boot_medium.py label TEXT                                 fails with the reason unless TEXT may be a label
boot_medium.py next OLD NAME [--label TEXT] [--new-id]    the marker to put on a disk that held the file OLD (base64, `-` for none) and that
                                                          Windows calls NAME (base64 or `-`): the file in base64, then a line to print"""
import argparse
import base64
import os
import re
import sys
import unicodedata

FILE = "data/bootdisk/medium.conf"
MOST, LABEL = 512, 80


def label_fault(text):
    """Why TEXT is no label; None when it is one."""
    if not text or text != text.strip():
        return "it is empty, or begins or ends with a space"
    if any(unicodedata.category(c) in ("Cc", "Cs", "Zl", "Zp") for c in text):
        return "it holds a control character"
    if len(text.encode()) > LABEL:
        return f"it takes more than {LABEL} bytes of UTF-8"
    return None


def parse(data):
    """(ID, label or None) of the file DATA; None for anything else: a medium without a marker."""
    if len(data) > MOST:
        return None
    try:
        text = data.decode()
    except UnicodeDecodeError:
        return None
    found = {}
    for line in text.replace("\r\n", "\n").split("\n"):
        if not line:
            continue
        key, _, value = line.partition(" ")
        if key not in ("version", "id", "label") or key in found:
            return None
        found[key] = value
    if found.get("version") != "1" or not re.fullmatch(r"[0-9a-f]{32}", found.get("id", "")) or not int(found["id"], 16):
        return None
    if "label" in found and label_fault(found["label"]):
        return None
    return found["id"], found.get("label")


def make(medium, label=None):
    return (f"version 1\nid {medium}\n" + (f"label {label}\n" if label else "")).encode()


def new_id():
    while not int(medium := os.urandom(16).hex(), 16):
        pass
    return medium


def named(name):
    """A disk's own name as a label: its control characters out, its spaces single, cut at a character; None when nothing is left."""
    name = " ".join("".join(" " if unicodedata.category(c)[0] in "CZ" else c for c in name).split())
    return name.encode()[:LABEL].decode(errors="ignore").strip() or None


def following(old, name, label=None, fresh=False):
    """The marker a write puts on a disk: the disk's own ID unless it has none or a new one is asked for; the label given, else the
    disk's own, else its name. Returns the file and what to say."""
    had = parse(old) if old else None
    medium = had[0] if had and not fresh else new_id()
    label = label or (had and had[1]) or named(name)
    why = "kept" if had and not fresh else "new, as asked" if had else "new: the disk had no marker" if not old else "new: the disk's marker could not be read"
    return make(medium, label), f"medium: ID {medium} ({why}), label {label or 'none'}"


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("label").add_argument("text")
    step = commands.add_parser("next")
    step.add_argument("old"); step.add_argument("name"); step.add_argument("--label"); step.add_argument("--new-id", action="store_true")
    args = parser.parse_args()
    label = args.text if args.command == "label" else args.label
    if label is not None and (why := label_fault(label)):
        sys.exit(f"a medium's label is 1 to {LABEL} bytes with no control characters: {why}")
    if args.command == "label":
        return
    old, name = (b"" if text == "-" else base64.b64decode(text, validate=True) for text in (args.old, args.name))
    data, said = following(old, name.decode(errors="ignore"), args.label, args.new_id)
    print(base64.b64encode(data).decode()); print(said)


if __name__ == "__main__":
    main()
