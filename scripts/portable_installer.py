#!/usr/bin/env python3
"""352-UPD-0048: stage a PC installer beside an existing A/B system. No device access."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

import make_iso
import make_usb_image as usb
import sign_manifest

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-uefi"


def cargo(crate, *args, **env):
    subprocess.run(["cargo", "build", "--locked", "--release", *args], cwd=ROOT / crate,
                   env={**os.environ, **env}, check=True)


def index_of(path, payloads):
    lba, size = make_iso.check_iso(path)
    data = path.read_bytes()
    start = lba * make_iso.BLOCK
    if start != 1 << 20 or size > 512 << 20 or len(data) % 4096:
        raise ValueError("unsupported ISO geometry")
    index = [f"MIND-USB-ISO-1 {len(data)} {hashlib.sha256(data).hexdigest()}"]
    # Embed only ranges of known bytes. Refuse fragmented boot images and never parse a FAT in firmware.
    for name in sorted(payloads):
        if name not in {*usb.BOOT_FILES, "kernel.elf", *usb.SIGNED} and not name.startswith("KEYS."):
            continue
        image = payloads[name]
        offset = data.find(image, start)
        if offset < 0 or not image:
            raise ValueError(f"{name} is missing or fragmented in the live image")
        index.append(f"{name} {offset - start} {len(image)}")
    return "\n".join(index) + "\n"


def stage(out):
    if out.exists():
        raise ValueError(f"choose a new output directory: {out}")
    source = ROOT / "usb_root"
    seed = sign_manifest.signing_seed()
    if why := sign_manifest.verify_volume(source, sign_manifest.public_key(seed)):
        raise ValueError(why)
    if sign_manifest.manifest_version((source / "MANIFEST").read_bytes()) or os.getenv("MIND_SECURE_BOOT_KEYS"):
        raise ValueError("only unversioned development builds without Secure Boot are supported")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as d:
        work = Path(d).resolve()
        folder = work / "stage"
        install = folder / "INSTALL"
        install.mkdir(parents=True)
        iso = install / "MIND-X64.ISO"
        when = make_iso.build_date()
        template = work / "clean"
        files = usb.read_payloads(source)
        for name, data in files.items():
            p = template / name
            p.parent.mkdir(exist_ok=True, parents=True)
            p.write_bytes(data)
        cargo("vfs_server", "--features", "usb-installer")
        vfs = template / "vfs_server.elf"
        shutil.copyfile(ROOT / "vfs_server/target/x86_64-unknown-none/release/vfs_server", vfs)
        subprocess.run(["bash", "-ec", 'source scripts/build_jobs.sh; strip_symbols "$PWD" "$1"', "strip", vfs], cwd=ROOT, check=True)
        sign_manifest.sign_volume(template, seed)
        if why := sign_manifest.verify_volume(template, sign_manifest.public_key(seed)):
            raise ValueError(why)
        payloads = usb.read_payloads(template)
        slots = usb.slots(payloads, "x86_64")
        if any(name.split("/")[0].lower() in ("data", "system") for name in slots):
            raise ValueError("private data in installer")
        fat = work / "boot.img"
        make_iso.boot_volume(slots, fat, when)
        make_iso.write_iso(fat, iso, when, "x86_64")
        index = work / "index.txt"
        index.write_text(index_of(iso, payloads), encoding="ascii")
        cargo("bootloader", "--target", TARGET, "--features", "usb-installer", MIND_INSTALL_INDEX=str(index))
        efi = folder / "EFI/BOOT/BOOTX64.EFI"
        efi.parent.mkdir(parents=True)
        shutil.copyfile(ROOT / "bootloader/target" / TARGET / "release/bootloader.efi", efi)
        for path in (iso, efi):
            print(hashlib.sha256(path.read_bytes()).hexdigest(), path.relative_to(folder))
        folder.rename(out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    stage(parser.parse_args().output.resolve())
