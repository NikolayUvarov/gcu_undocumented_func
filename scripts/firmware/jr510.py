#!/usr/bin/env python3
"""POCO C40 WCN3990 (100005-MOB-0045), personal store only.

Source: Xiaomi frost MIUI V13.0.17.0.RGFRUXM fastboot release, images/NON-HLOS.bin.
Run fetch with that local file, then scripts/proprietary.sh copy after writing the disk.
"""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tempfile

STORE = Path(__file__).resolve().parents[2] / "proprietary/firmware/qcom/jr510"
SOURCE = (82707968, "dfe3a882a665bd6772d52f36d49ddb3a19255a99964a8418d01ae2e71707e743")
FILES = {
    "wlanmdsp.mbn": (4041588, "6f2dd651bcc54d91a52bf3bd3efee6609b2658c4593bb8fa0c27c99832cfa6f0"),
    "bdwlan.bin": (26328, "f163dec7ee8e027c6c711663cfb1c8a400103049c7fac6086296349e6ab6f9c1"),
}


def verify(path, expected):
    size, digest = expected
    if path.stat().st_size != size or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(f"{path.name}: size or SHA-256 differs from frost V13.0.17.0.RGFRUXM")


def fetch(source):
    verify(source, SOURCE)
    STORE.mkdir(parents=True, exist_ok=True, mode=0o700)
    with tempfile.TemporaryDirectory(dir=STORE) as tmp:
        for name, expected in FILES.items():
            out = Path(tmp) / name
            with out.open("xb") as dest:
                subprocess.run(["mtype", "-i", str(source), "::/image/" + name], stdout=dest, check=True)
            out.chmod(0o600)
            verify(out, expected)
        for name in FILES:
            (Path(tmp) / name).replace(STORE / name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(required=True, dest="action")
    sub.add_parser("fetch").add_argument("non_hlos", type=Path)
    sub.add_parser("check")
    args = parser.parse_args()
    try:
        if args.action == "fetch":
            fetch(args.non_hlos)
        for name, expected in FILES.items():
            verify(STORE / name, expected)
            print(f"JR510: {name} size and SHA-256 match")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"JR510: {error}\n")


if __name__ == "__main__":
    main()
