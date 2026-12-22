#!/usr/bin/env python3
"""MIND Core's boot volume as vendor_boot_a for the POCO C40 (100005-MOB-0029).

The phone's bootloader loads vendor_boot's ramdisk into RAM and names it in /chosen (linux,initrd-start/end) of the
tree it gives our U-Boot in boot_a. This script puts MIND's boot volume there, so that a new MIND is one
`fastboot flash vendor_boot_a`, with no card moved by hand and no eMMC driver in U-Boot:

- the volume is the build's files on a FAT16 image inside an ISO 9660 image with one El Torito entry, as
  scripts/make_iso.py makes it, with little room to spare. MIND's loader sees an El Torito boot and reads the whole volume
  into memory (352-KRN-0268): the system runs live from it and writes nothing of its own (352-KRN-0269);
- its first 512 bytes are a text header in place of the ISO's MBR: "MIND-RAMVOL 1", its size and the SHA-256 of the
  rest, which U-Boot checks before it maps the image with blkmap and starts /EFI/BOOT/BOOTAA64.EFI from it.
  --mode mbr keeps the MBR (the header then sits in its boot code area): U-Boot sees a disk, not a disc, and the
  system is not a live one;
- with --minutes N (the default 10) an autorun.msh restarts MIND after N minutes. U-Boot has already written the
  reboot reason "bootloader" to the PMIC, so the phone comes back in fastboot by itself;
- the vendor_boot image keeps the stock header and the stock DTB, which the bootloader needs, from the stock
  vendor_boot.img of MIUI V13.0.17.0.RGFRUXM on the maintainer's machine (never in this repository);
- the phone's desktop (100005-MOB-0043): data/wm.conf says `desktop = on` with the aquarium as the background, so the
  shell starts wm once autorun.msh has ended (never while a restart autorun runs: --minutes 0 for wm). A source that
  has its own data/wm.conf keeps it; --no-wm leaves the file out;
- --firmware adds the touch panel's firmware (data/firmware/novatek/, proprietary: Xiaomi's and Novatek's) from the
  maintainer's store, checked against scripts/firmware/nt36525b.py's pins. The image then holds it: it is for his
  phone alone and is never published (AGENTS.md section 3). Without it nvt_ts says the file is missing and touch stays off.

Usage: ramvol.py SOURCE --out vendor_boot-mind.img [--minutes N] [--autorun FILE] [--mode iso|mbr] [--stock FILE]
                 [--effector-config FILE] [--sd] [--usbhost | --usbtest] [--gadget N] [--no-wm] [--firmware [DIR]]
The header's words tell U-Boot what to do before MIND: sd=1 power and read the microSD, usbhost=1 USB host mode (2 with
--usbtest: the host's variants tried one after another in one adapter swap, 100005-MOB-0044),
gadget=N its own fastboot for N seconds (tools/jr510_uboot/README.md). Beside the image, <out>.vol is the volume alone.
SOURCE is a repository tree with a built aarch64_root/, a directory holding the volume's files (EFI/BOOT/BOOTAA64.EFI
among them), or a MIND aarch64 disk image (.img), whose first partition is read.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
STOCK = Path.home() / ".local/share/mind-bench/poco/frost_ru_global_images_V13.0.17.0.RGFRUXM_20240311.0000.00_11.0_global/images/vendor_boot.img"
# The stock vendor_boot.img of MIUI V13.0.17.0.RGFRUXM (its fastboot package, MD5-checked from Xiaomi's CDN).
STOCK_SHA256 = "4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8"
PARTITION = 0x6000000  # vendor_boot_a, 96 MiB (fastboot getvar all)
# The bootloader puts the ramdisk and the tree below 0xC6400000 and above the kernel at 0xC0008000: about 97 MiB in all.
RAMDISK_ROOM = 0x6400000 - 0x8000 - 0x200000 - 0x2000 - (1 << 20)
HEADER_MAGIC = b"MIND-RAMVOL 1\n"
HEADER = 512
MBR_CODE = 440  # the MBR's boot code area, where the header goes in --mode mbr


def run(cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, **kw)


def tree_modules(tree):
    """scripts.make_usb_image and scripts.make_iso of the tree the build is from, so its file list is the build's."""
    sys.path.insert(0, str(tree))
    from scripts import make_iso, make_usb_image  # noqa: E402
    return make_usb_image, make_iso


def files_under(top):
    return {p.relative_to(top).as_posix(): p.read_bytes() for p in sorted(top.rglob("*")) if p.is_file()}


LIVE_SERVICES = {"init.elf", "effector.elf", "effector_gw.elf", "netpolicy.elf", "netstack.elf",
                 "tls.elf", "parse.elf", "updater.elf"}


CHECK_SOURCE = b"source data/catalog\nchannel stable\nautomatic none\n"


def add_catalog(payloads, source):
    """Copy only discovery metadata. MIND verifies signatures and expiry before reporting an offer."""
    if "update.txt" in payloads or "data/effector/effector.conf" not in payloads:
        raise ValueError("catalog requires the Live endpoint and no prior source")
    items = {}
    for name in ("keys/current", "channels/stable", "timestamps/stable"):
        with (source / name).open("rb") as f:
            data = f.read(65537)
        if not 0 < len(data) <= 65536:
            raise ValueError("bad catalog entry size")
        items["data/catalog/" + name] = data
    payloads.update(items)
    payloads["update.txt"] = CHECK_SOURCE


def live_effector(payloads, path, work):
    """Add only the endpoint, its single flow, the mode and the checked POCO policy."""
    missing = LIVE_SERVICES.difference(payloads)
    if missing:
        raise ValueError("missing Live services: " + ", ".join(sorted(missing)))
    reserved = {"data", "system", "netpolicy.txt", "autorun.msh"}
    if any(name.replace("\\", "/").split("/")[0].casefold().rstrip(" .") in reserved for name in payloads):
        raise ValueError("unexpected state or policy in the build")
    check = work / "poco-endpoint"
    subprocess.run(["rustc", "--edition=2021", HERE / "live_endpoint.rs", "-o", check], check=True)
    with path.open("rb") as source:
        result = subprocess.run([check], input=source.read(2049), capture_output=True)
    if result.returncode:
        raise ValueError("Live needs a pinned unicast HTTPS endpoint with explicit token none")
    grant, config, policy = result.stdout.split(b"\0")
    payloads.update({"data/mode.conf": b"maintenance\n", "netpolicy.txt": grant,
                     "data/effector/effector.conf": config, "data/effector/policy": policy})


def payloads_from(source, work):
    """The volume's files by path, and the tree whose scripts make the ISO."""
    source = source.resolve()
    if source.is_dir() and (source / "aarch64_root").is_dir():
        make_usb_image, _ = tree_modules(source)
        return make_usb_image.read_payloads(source / "aarch64_root", "aarch64"), source
    if source.is_dir() and (source / "EFI/BOOT/BOOTAA64.EFI").is_file():
        return files_under(source), ROOT
    if source.is_file():
        mbr = source.read_bytes()[:512] if source.stat().st_size >= 512 else b""
        if mbr[510:512] != b"\x55\xaa":
            raise ValueError(f"{source}: no MBR")
        start = struct.unpack_from("<I", mbr, 446 + 8)[0]
        out = work / "esp"
        out.mkdir()
        env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
        run(["mcopy", "-s", "-n", "-i", f"{source}@@{start * 512}", "::/*", str(out)], env=env)
        if not (out / "EFI/BOOT/BOOTAA64.EFI").is_file():
            raise ValueError(f"{source}: its first partition has no EFI/BOOT/BOOTAA64.EFI")
        return files_under(out), ROOT
    raise ValueError(f"{source}: not a tree with aarch64_root/, a volume's directory or a disk image")


# The phone's desktop: wm at each start, the aquarium behind it (wm/src/background.rs's keys, docs/wm-aquarium-background.md).
WM_CONF = b"""# The POCO C40's desktop (tools/jr510_uboot/ramvol.py, 100005-MOB-0043): wm at each start, the aquarium behind it.
desktop = on
background = aquarium
aquarium-motion = aquarium
"""
# The maintainer's store of proprietary files (ignored by git), where scripts/firmware/nt36525b.py puts the panel's.
FIRMWARE_STORE = ROOT / "proprietary/firmware"


def touch_firmware(store):
    """The touch panel's firmware files by their path in the volume, each checked against nt36525b.py's pins."""
    sys.path.insert(0, str(ROOT))
    sys.dont_write_bytecode = True  # no __pycache__ left in the tree
    from scripts.firmware import nt36525b  # noqa: E402
    files = {}
    for name, _, size, digest in nt36525b.ASSETS:
        path = store / "novatek" / name
        data = path.read_bytes() if path.is_file() else b""
        if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"{path}: missing or not the pinned file (scripts/proprietary.sh fetch puts it there)")
        files[f"data/firmware/novatek/{name}"] = data
    return files


# The shell's commands that need a declared word in a script (shell/src/msh.rs, `needs`): the ones a run's end uses.
LIFECYCLE = ("reboot", "poweroff", "shutdown")


def check_autorun(text):
    """A custom autorun whose restart the shell would refuse: `reboot` needs `requires: lifecycle` (docs/msh.md).
    Without it the run never ends and the phone never comes back by itself (100005-MOB-0031)."""
    lines = [l.strip() for l in text.decode("utf-8", "replace").splitlines()]
    body = [l for l in lines if l and not l.startswith("#")]
    words = body[0].split(":", 1)[1].split() if body and body[0].startswith("requires:") else None
    ends = [l for l in body if l.split()[0] in LIFECYCLE]
    if ends and words is not None and "lifecycle" not in words:
        raise ValueError(f"the autorun's `{ends[0]}` needs `requires: lifecycle` (its line: `requires: {' '.join(words)}`):"
                         " the shell would refuse it and MIND would never restart")
    if not ends:
        print("ramvol: the autorun has no reboot, poweroff or shutdown: MIND stays, and coming back needs hands", file=sys.stderr)


def autorun(minutes, *, bench_utc=False):
    """The start script: MIND restarts after `minutes`, into fastboot as U-Boot armed it."""
    clock = ""
    if bench_utc:
        stamp = datetime.now(timezone.utc)
        if not 2000 <= stamp.year <= 2099:
            raise ValueError("host UTC outside the MIND calendar")
        clock = f"date set {stamp:%Y-%m-%d %H:%M:%S}\n"
    if not minutes:
        return f"#!msh\n{clock}".encode()
    return (f"#!msh\nrequires: lifecycle log\n{clock}"
            f"# 100005-MOB-0029: the POCO C40's test cycle. U-Boot wrote the reboot reason \"bootloader\" before it started\n"
            f"# MIND, so this restart (or any other) lands in fastboot, where the next volume is written.\n"
            f"log(\"autorun: the POCO C40 test cycle restarts MIND in {minutes} min, into fastboot\")\n"
            f"print(\"AUTORUN: RESTART INTO FASTBOOT IN {minutes} MIN\")\n"
            + "".join("sleep(60000)\n" for _ in range(minutes))
            + "reboot -f\n").encode()


def volume_image(payloads, tree, out, when, mode, words=""):
    """The ISO with its header; returns (size, sha256 of the bytes after the header)."""
    _, make_iso = tree_modules(tree)
    make_iso.MIN_MB, make_iso.SLACK_MB = 8, 2
    with tempfile.TemporaryDirectory(prefix=".mind-ramvol-", dir=out.parent) as work:
        volume = Path(work) / "boot.img"
        make_iso.boot_volume(payloads, volume, when)
        make_iso.write_iso(volume, out, when, "aarch64")
    with out.open("r+b") as iso:
        first = bytearray(iso.read(HEADER))
        size = out.stat().st_size
        digest = hashlib.sha256()
        for chunk in iter(lambda: iso.read(1 << 20), b""):
            digest.update(chunk)
        text = HEADER_MAGIC + f"size={size}\nsha256={digest.hexdigest()}\nmode={mode}\n{words}".encode()
        if mode == "iso":
            first = bytearray(HEADER)  # no MBR: U-Boot then reads the El Torito entry, which the loader takes as a live boot
            first[:len(text)] = text
        else:
            if len(text) > MBR_CODE or any(first[:MBR_CODE]):
                raise ValueError("the MBR's boot code area is not free for the header")
            first[:len(text)] = text
        iso.seek(0)
        iso.write(first)
    return size, digest.hexdigest()


def vendor_boot(stock, ramdisk):
    """The stock vendor_boot v3 with `ramdisk` as its vendor ramdisk; the stock header fields and DTB kept."""
    data = stock.read_bytes()
    if hashlib.sha256(data).hexdigest() != STOCK_SHA256:
        raise ValueError(f"{stock} is not the stock vendor_boot.img of V13.0.17.0.RGFRUXM (SHA-256 {STOCK_SHA256[:16]}…)")
    magic, version, page, _, _, old_size = struct.unpack_from("<8sIIIII", data, 0)
    header_size, dtb_size = struct.unpack_from("<II", data, 2096)
    if magic != b"VNDRBOOT" or version != 3 or header_size != 2112:
        raise ValueError(f"{stock}: not a vendor_boot header v3")
    pad = lambda n: -(-n // page) * page  # noqa: E731
    dtb_at = pad(header_size) + pad(old_size)
    dtb = data[dtb_at:dtb_at + dtb_size]
    if dtb[:4] != b"\xd0\x0d\xfe\xed":
        raise ValueError(f"{stock}: no DTB at {dtb_at:#x}")
    header = bytearray(data[:header_size])
    struct.pack_into("<I", header, 24, len(ramdisk))
    image = bytes(header).ljust(pad(header_size), b"\0") + ramdisk.ljust(pad(len(ramdisk)), b"\0") + dtb.ljust(pad(dtb_size), b"\0")
    if len(image) > PARTITION:
        raise ValueError(f"vendor_boot of {len(image)} bytes does not fit vendor_boot_a ({PARTITION})")
    return image


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("source", type=Path)
    ap.add_argument("--out", type=Path, required=True, help="the vendor_boot image to write to vendor_boot_a")
    ap.add_argument("--minutes", type=int, default=10, help="restart MIND into fastboot after N minutes (0: never, 60 at most)")
    ap.add_argument("--autorun", type=Path, help="this autorun.msh instead (it then decides whether MIND restarts)")
    ap.add_argument("--check-catalog", type=Path, help="check-only metadata for a staged Live owner channel")
    ap.add_argument("--bench-utc", action="store_true", help="initialize the staged POCO volatile clock from trusted host UTC")
    ap.add_argument("--effector-config", type=Path, help="pinned token-none endpoint for a Live POCO test")
    ap.add_argument("--mode", choices=("iso", "mbr"), default="iso")
    ap.add_argument("--stock", type=Path, default=STOCK, help="the stock vendor_boot.img")
    ap.add_argument("--sd", action="store_true", help="U-Boot powers and reads the microSD before it starts MIND")
    ap.add_argument("--usbhost", action="store_true", help="U-Boot starts USB host mode (an OTG adapter) before MIND")
    ap.add_argument("--usbtest", action="store_true", help="U-Boot tries the USB host's variants (usbhost=2) before MIND")
    ap.add_argument("--gadget", type=int, default=0, help="U-Boot runs its own fastboot (product jr510) for N s before MIND")
    ap.add_argument("--no-wm", action="store_true", help="no data/wm.conf: the shell stays the screen, no wm at start")
    ap.add_argument("--firmware", type=Path, nargs="?", const=FIRMWARE_STORE,
                    help="add the touch panel's proprietary firmware from DIR (default: the repository's proprietary/firmware)")
    args = ap.parse_args()
    try:
        if args.check_catalog and not args.bench_utc:
            raise ValueError("--check-catalog requires --bench-utc")
        if args.bench_utc and not args.effector_config:
            raise ValueError("--bench-utc requires --effector-config")
        if not 0 <= args.minutes <= 60:
            raise ValueError("--minutes is 0 to 60")
        if args.effector_config and (args.mode != "iso" or args.source.resolve() != ROOT
                                     or not (ROOT / "aarch64_root").is_dir() or args.autorun):
            raise ValueError("--effector-config requires this tree's aarch64_root, ISO and no custom autorun")
        out = args.out.resolve()
        out.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".mind-ramvol-", dir=out.parent) as work:
            payloads, tree = payloads_from(args.source, Path(work))
            if args.effector_config:
                live_effector(payloads, args.effector_config, Path(work))
                if args.check_catalog:
                    add_catalog(payloads, args.check_catalog)
            payloads.pop("autorun.msh", None)
            wm = "off" if args.no_wm else ("the source's" if "data/wm.conf" in payloads else "aquarium")
            if args.no_wm:
                payloads.pop("data/wm.conf", None)
            elif "data/wm.conf" not in payloads:
                payloads["data/wm.conf"] = WM_CONF
            firmware = touch_firmware(args.firmware.resolve()) if args.firmware else {}
            payloads.update(firmware)
            if args.autorun:
                payloads["autorun.msh"] = args.autorun.read_bytes()
                check_autorun(payloads["autorun.msh"])
            elif args.minutes or args.bench_utc:
                payloads["autorun.msh"] = autorun(args.minutes, bench_utc=args.bench_utc)
            when = int(os.environ.get("SOURCE_DATE_EPOCH", "0")) or 1765497600  # 2025-12-12: a fixed date, the same bytes
            iso = Path(work) / "ramvol.iso"
            usbhost = 2 if args.usbtest else int(args.usbhost)
            words = f"sd={int(args.sd)}\nusbhost={usbhost}\ngadget={args.gadget}\n"
            size, digest = volume_image(payloads, tree, iso, when, args.mode, words)
            if size > RAMDISK_ROOM:
                raise ValueError(f"the volume of {size} bytes exceeds the bootloader's ramdisk room ({RAMDISK_ROOM})")
            image = vendor_boot(args.stock, iso.read_bytes())
            # The volume alone, for U-Boot's own fastboot: `fastboot stage` it, then `oem run:setenv mind_next …`.
            os.replace(iso, out.with_suffix(".vol"))
        out.write_bytes(image)
        info = {"vendor_boot": str(out), "vendor_boot_sha256": hashlib.sha256(image).hexdigest(), "volume_bytes": size,
                "volume_sha256": digest, "mode": args.mode, "files": len(payloads),
                "volume": str(out.with_suffix(".vol")), "sd": args.sd, "usbhost": usbhost, "gadget_s": args.gadget,
                "autorun": "custom" if args.autorun else (f"restart after {args.minutes} min" if args.minutes else "none"),
                "wm": wm, "proprietary": sorted(firmware)}
        out.with_suffix(".json").write_text(json.dumps(info, indent=1) + "\n")
    except (OSError, ValueError, subprocess.CalledProcessError) as e:
        sys.exit(f"ramvol: {e}")
    print(json.dumps(info, indent=1))


if __name__ == "__main__":
    main()
