#!/usr/bin/env python3
"""Fetch/check the Orange Pi 4 Pro's AIC8800D80 Wi-Fi firmware (aic8800, 205-DRV-0141) into the ignored personal store.

The files are AICSemi's, shipped by Orange Pi in its Ubuntu image's /lib/firmware/aic8800d80/ with no licence that
allows redistribution, so they never enter the repository or an image (AGENTS.md, section 3). The named source is Orange
Pi's own image, Orangepi4pro_1.0.6_ubuntu_jammy_server_linux5.15.147.img (the SHA-256 in its .img.sha is pinned below),
read without mounting through debugfs at its one ext4 partition; or, with --from, a copy of that directory taken from
the board's running Ubuntu. Each file is checked by its size and SHA-256. scripts/proprietary.sh copies them to a disk's
data/firmware/aic8800d80/.
"""

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

STORE = Path(__file__).resolve().parents[2] / "proprietary/firmware/aic8800d80"
IMAGE_NAME = "Orangepi4pro_1.0.6_ubuntu_jammy_server_linux5.15.147.img"
IMAGE_SHA256 = "a6560092e32d7ea4e8ad479b59f000ccdeb58d0667d5fdcb754910b392889c10"
# The image's one partition starts at sector 65536 (its MBR, read 2026-12-16).
ROOTFS_OFFSET = 65536 * 512
DIRECTORY = "/lib/firmware/aic8800d80"
# (name, size, SHA-256): the files aic8800 reads, as both the image and the board's Ubuntu hold them on 2026-12-16.
ASSETS = (
    ("fw_adid_8800d80_u02.bin", 1708, "a526cbd02fcdc495f049f3ad6b5933cb08cd984b16790c716a060d582fee1a56"),
    ("fw_patch_8800d80_u02.bin", 24744, "4ad4eede4d347c45ed61b23508e7843dc884f0e411bf957f95410001d0cfc4d0"),
    ("fw_patch_table_8800d80_u02.bin", 23288, "5ff184105fdc4c4679e026418f4da293efec8df02a3a3ca22cee723c17df4a60"),
    ("fmacfw_8800d80_u02.bin", 341212, "55b5a20865aca7cd2edaae1733a36da45d2b0b29060bc243d8e9ec212e139f6c"),
    ("fmacfw_8800d80_h_u02.bin", 341260, "ae8d548df96c132c445f888b91eab5ef03c19991b8bdef4fc12ebfcbf9f953e7"),
    ("aic_userconfig_8800d80.txt", 2683, "995dbb9e4f2e7b19db838291f52be39af9ab673ad51b270c988216ccff1a720e"),
)


def good(path, size, digest):
    return path.is_file() and path.stat().st_size == size and hashlib.sha256(path.read_bytes()).hexdigest() == digest


def from_image(image, work):
    """The directory dumped from the image's ext4 partition by debugfs, which never mounts or writes it."""
    if shutil.which("debugfs") is None:
        sys.exit("aic8800d80: debugfs is not installed (sudo apt-get install e2fsprogs)")
    run = subprocess.run(["debugfs", "-R", f"rdump {DIRECTORY} {work}", f"{image}?offset={ROOTFS_OFFSET}"],
                         capture_output=True, text=True)
    out = Path(work) / "aic8800d80"
    # rdump cannot give the files root's owner as a user: that is reported, the bytes are written all the same.
    if not out.is_dir():
        sys.exit(f"aic8800d80: {DIRECTORY} not read from {image}: {run.stderr.strip()}")
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("fetch", "check"))
    parser.add_argument("--image", type=Path, default=os.environ.get("AIC8800_IMAGE"),
                        help=f"Orange Pi's {IMAGE_NAME} (default: $AIC8800_IMAGE)")
    parser.add_argument("--from", dest="source", type=Path, help=f"a copy of the board's {DIRECTORY}")
    parser.add_argument("--image-hash", action="store_true", help="also check the whole image's SHA-256 (slow)")
    args = parser.parse_args()
    if args.action == "check" or all(good(STORE / n, s, d) for n, s, d in ASSETS):
        bad = [n for n, s, d in ASSETS if not good(STORE / n, s, d)]
        if bad:
            sys.exit(f"aic8800d80: missing or different in {STORE}: {', '.join(bad)}")
        print(f"aic8800d80: {len(ASSETS)} files in {STORE}, checked")
        return
    if args.source is None and (args.image is None or not Path(args.image).is_file()):
        # No public download is pinned: without the image or a copy the store stays empty and the driver says so.
        print(f"aic8800d80: skipped, no source: pass --image {IMAGE_NAME} or --from a copy of the board's {DIRECTORY}")
        return
    with tempfile.TemporaryDirectory() as work:
        if args.source is not None:
            source = args.source
        else:
            if args.image_hash:
                h = hashlib.sha256()
                with open(args.image, "rb") as f:
                    for block in iter(lambda: f.read(1 << 20), b""):
                        h.update(block)
                if h.hexdigest() != IMAGE_SHA256:
                    sys.exit(f"aic8800d80: {args.image} is not {IMAGE_NAME} as Orange Pi published it")
            source = from_image(args.image, work)
        STORE.mkdir(parents=True, exist_ok=True)
        for name, size, digest in ASSETS:
            if not good(source / name, size, digest):
                sys.exit(f"aic8800d80: {name} in {source} is missing or not the pinned file")
            shutil.copyfile(source / name, STORE / name)
    print(f"aic8800d80: {len(ASSETS)} files in {STORE}, checked")


if __name__ == "__main__":
    main()
