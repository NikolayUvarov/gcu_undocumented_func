#!/usr/bin/env python3
"""Print MIND_WM_CATALOGUE for the root ELF files in one fixed AArch64 slot."""
import argparse
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import sign_manifest


def catalogue(volume):
    abi = (ROOT / "common/abi.rs").read_text()
    services = json.loads(re.search(r"const BOOT_SERVICES:.*?=\s*(\[.*?\]);", abi, re.S)[1])
    limit = int(re.search(r"const NAME_MAX: usize = (\d+);", abi)[1])
    process = (ROOT / "libmind/src/process.rs").read_text()
    manager, console = (int(re.search(rf"pub const REQUEST_{name}: u32 = (\d+);", process)[1])
                        for name in ("WINDOW_MANAGER", "CONSOLE"))
    found = {}
    for path in sorted(volume.iterdir()):
        if path.suffix.lower() != ".elf" or not path.is_file():
            continue
        name = path.stem.lower()
        if name in services or name == "kernel":
            continue
        if not re.fullmatch(r"[a-z0-9_-]+", name) or len(name) > limit or name in found:
            raise ValueError(f"ambiguous program name: {name}")
        data = path.read_bytes()
        if data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\x00":
            raise ValueError(f"expected an AArch64 ELF: {name}")
        flags, _ = sign_manifest.requests(data)
        found[name] = "m" if flags & manager else "c" if flags & console else "w"
    if found.get("console") != "w" or found.get("wm") != "m":
        raise ValueError("expected the windowed console and window manager")
    return ",".join(f"{name}={found[name]}" for name in sorted(found))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("volume", type=Path)
    print(catalogue(parser.parse_args().volume))
