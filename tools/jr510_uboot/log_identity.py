"""Classify retained JR510 log bytes before attributing them to a test volume."""
import json
from pathlib import Path
import re
import sys

BLOCK = re.compile(rb"=== MIND-LOG (u-boot|kernel): ([0-9]{1,20}) bytes written, ([0-9]{1,20}) kept, "
                   rb"(closed|not closed \(a crash, a hang or a cut\)) ===\n")
STAMP = re.compile(rb"kept at [0-9]+ ms before MIND: volume sha256 ([0-9a-f]{64}), "
                   rb"reason at start -?[0-9]+, auto [^\r\n,]+")


def block(data, name, maximum):
    match = BLOCK.match(data)
    if not match or match[1] != name:
        raise ValueError("header")
    written, kept = int(match[2]), int(match[3])
    if not 0 < kept <= min(written, maximum):
        raise ValueError("count")
    if name == b"u-boot" and (kept != written or match[4] != b"closed"):
        raise ValueError("loader")
    end = match.end() + kept
    if end > len(data):
        raise ValueError("short")
    body = data[match.end():end]
    if not body.endswith(b"\n"):
        if data[end:end+1] != b"\n":
            raise ValueError("separator")
        end += 1
    return body, data[end:]


def classify(data, expected, previous=None):
    if not data:
        return "missing"
    try:
        body, rest = block(data, b"u-boot", 256 * 1024 - 64)
        version, _, lines = body.partition(b"\n")
        stamp = STAMP.fullmatch(lines.partition(b"\n")[0])
        if not version.startswith(b"U-Boot ") or not stamp:
            return "malformed"
        if rest:
            _, tail = block(rest, b"kernel", 4 * 1024 * 1024 - 256 * 1024 - 64)
            if tail:
                return "malformed"
    except ValueError:
        return "malformed"
    if not isinstance(expected, str) or not re.fullmatch("[0-9a-f]{64}", expected):
        return "unknown-volume"
    if stamp[1].decode("ascii") != expected:
        return "mismatch"
    return "unchanged" if data == previous else "volume-match"


def main(run):
    info = json.loads((run / "run.json").read_text())
    previous = run / "previous-log.txt"
    old = previous.read_bytes() if previous.exists() else None
    print(classify((run / "unverified-log.txt").read_bytes(), info.get("volume_sha256"), old))


if __name__ == "__main__":
    main(Path(sys.argv[1]))
