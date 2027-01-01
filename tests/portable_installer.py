#!/usr/bin/env python3
"""352-UPD-0048: run the USB installer in QEMU on scratch files only. Pass the staged pair, never a device."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import struct
import subprocess
import time
import tempfile

import qemu_smoke as smoke
import boot_slots as slots
import make_usb_image as usb

ISO = "INSTALL/MIND-X64.ISO"
EFI = "EFI/BOOT/BOOTX64.EFI"


def digest(disk):
    with disk.open("rb") as f:
        return hashlib.file_digest(f, "sha256").digest()


def choose(vm):
    vm.expect("BOOT: USB INSTALLER CHOICE", timeout=60)
    vm.hmp("sendkey i")
    vm.expect("BOOT: READING USB INSTALLER", timeout=20)


def prompt(vm):
    if vm.first_of(("\nMIND> ", smoke.BOOT_PASSPHRASE), timeout=150) == smoke.BOOT_PASSPHRASE:
        vm.send_bytes(b"\x1b")
        vm.expect("\nMIND> ", timeout=60)


PRIVATE = ("data/effector/agent_id", "data/probe.txt", "data/effector/effector.conf", "data/wifi.txt", "system/effector/agent_id")


def check_layout(target):
    # Inspect before the first start. Stopping a VM while its desktop runs can leave its log volume dirty.
    subprocess.run(["sfdisk", "--verify", str(target)], check=True)
    with target.open("rb") as f:
        mbr = f.read(512)
    assert [mbr[450 + i * 16] for i in range(4)] == [0xef, 0x0e, 0x7f, 0]
    for i in (0, 1):
        first, sectors = struct.unpack_from("<II", mbr, 454 + 16 * i)
        smoke.fsck_volume(target, first, sectors)
    _, record = slots.newest(slots.records(target))
    assert record["slot"] == "A" and record["confirmed"], record


def install(args, source, bus, target):
    with target.open("xb") as f:
        f.truncate(1024 << 20)
    devices = (("-device", "nvme,serial=MINDTEST,drive=blank") if bus == "NVME" else
               ("-device", "ahci,id=host", "-device", "ide-hd,drive=blank,bus=host.0"))
    extra = ("-nic", "none", "-drive", f"file={target},format=raw,if=none,id=blank", *devices)
    before = digest(source)
    vm = smoke.VM(args, str(source), usb=True, snapshot=False, prompt=False, extra=extra)
    try:
        choose(vm)
        prompt(vm)
        assert "BOOT: VOLUME EL TORITO" in vm.log and "BOOT: THE VOLUME READ INTO MEMORY" in vm.log
        listing = vm.command("install", raw=True, timeout=60)
        origin = re.search(r"(\d+)  USB .*REFUSED: THE MEDIUM THIS LIVE SYSTEM BOOTED FROM", listing)
        assert origin and listing.count("TO INSTALL: INSTALL ") == 1, listing
        assert "IS REFUSED: THE MEDIUM" in vm.command("install " + origin[1], raw=True, timeout=60)
        words = bus + " 1024 EMPTY"
        number, = re.findall(r"TO INSTALL: INSTALL (\d+), THEN TYPE " + words, listing)
        vm.send("install " + number + "\n")
        vm.expect("TYPE ITS WORDS: " + words + " (ESC: NO)", timeout=60)
        vm.send(words + "\n")
        done = vm.expect("TAKE THE LIVE MEDIUM OUT AND RESTART TO BOOT IT", timeout=900)
        assert f"INSTALL: DONE ON DISK {number}, MBR " in done
    finally:
        vm.close()
    assert digest(source) == before
    check_layout(target)
    installed = slots.Image(target)
    assert installed.read("MIND/A/MANIFEST")
    for name in (*PRIVATE, ISO):
        assert installed.read(name) is None, name
    args.disk = bus.lower()
    vm = smoke.VM(args, str(target), raw=True, snapshot=False, prompt=False, extra=("-nic", "none"))
    try:
        prompt(vm)
        assert "BOOT: VOLUME MBR PARTITION 1 AT LBA 2048" in vm.log and "BOOT: SLOT A LOADED" in vm.log
        assert "NOT A LIVE BOOT" in vm.command("install", raw=True, timeout=60)
        vm.send("wm\n")
        vm.expect("[WM] READY", timeout=120)
    finally:
        vm.close()
        del args.disk
    print(f"PASS {bus} source refusal, copy, independent boot and desktop", flush=True)


def cancel(args, source, target):
    # OVMF without pflash may store NvVars on a FAT ESP before it launches the loader. Compare from the first prompt.
    extra = ("-nic", "none", "-drive", f"file={target},format=raw,if=none,id=used", "-device", "nvme,serial=MINDTEST,drive=used")
    vm = smoke.VM(args, str(source), usb=True, snapshot=False, prompt=False, extra=extra)
    try:
        choose(vm)
        prompt(vm)
        before = digest(source), digest(target)
        listing = vm.command("install", raw=True, timeout=60)
        match = re.search(r"3 PARTITIONS  TO INSTALL: INSTALL (\d+), THEN TYPE (NVME 1024 [0-9A-F]{4})", listing)
        assert match, listing
        number, words = match.groups()
        for mode in ("escape", "wrong", "decline"):
            vm.send("install " + number + "\n")
            vm.expect("TYPE ITS WORDS: " + words + " (ESC: NO)", timeout=60)
            if mode == "escape":
                vm.send_bytes(b"\x1b")
            elif mode == "wrong":
                vm.send("NVME 1024 EMPTY\n")
            else:
                vm.send(words + "\n")
                vm.expect("ERASE THE 3 PARTITIONS OF DISK " + number + "? (Y/N)", timeout=60)
                vm.send("n")
            assert "INSTALL: NOT INSTALLED" in vm.expect("MIND> ", timeout=60)
            assert "INSTALL: WRITING" not in vm.log
    finally:
        vm.close()
    assert before == (digest(source), digest(target))
    print("PASS cancellation on partitioned NVMe, both images unchanged since prompt", flush=True)


def second_usb(args, source, other, clone):
    # In Live, usb_storage serves the first drive with media. Put the comparison disk on that port.
    if clone:
        shutil.copyfile(source, other)
    else:
        with other.open("wb") as f:
            f.truncate(source.stat().st_size)
    before = digest(source), digest(other)
    vm = smoke.VM(args, str(source), other=str(other), usb=True, snapshot=False, prompt=False, extra=("-nic", "none"))
    try:
        choose(vm)
        prompt(vm)
        listing = vm.command("install", raw=True, timeout=60)
        number, = re.findall(r"(\d+)  USB [^\n]*", listing)
        if clone:
            assert "REFUSED: THE MEDIUM" in listing, listing
            assert "IS REFUSED: THE MEDIUM" in vm.command("install " + number, raw=True, timeout=60)
        else:
            words = f"USB {other.stat().st_size >> 20} EMPTY"
            assert f"TO INSTALL: INSTALL {number}, THEN TYPE {words}" in listing, listing
            vm.send("install " + number + "\n")
            vm.expect("TYPE ITS WORDS: " + words + " (ESC: NO)", timeout=60)
            vm.send_bytes(b"\x1b")
            vm.expect("INSTALL: NOT INSTALLED", timeout=60)
    finally:
        vm.close()
    assert before == (digest(source), digest(other))
    print("PASS second USB " + ("same contents refused" if clone else "same size, empty, offered and cancelled"), flush=True)


def cut(args, source, other):
    with other.open("xb") as f:
        f.truncate(1024 << 20)
    before = digest(source)
    extra = ("-nic", "none", "-drive", f"file={other},format=raw,if=none,id=cut", "-device", "nvme,serial=MINDCUT,drive=cut")
    vm = smoke.VM(args, str(source), usb=True, snapshot=False, prompt=False, extra=extra)
    try:
        choose(vm)
        prompt(vm)
        listing = vm.command("install", raw=True, timeout=60)
        number, = re.findall(r"TO INSTALL: INSTALL (\d+), THEN TYPE NVME 1024 EMPTY", listing)
        vm.send("install " + number + "\n")
        vm.expect("TYPE ITS WORDS: NVME 1024 EMPTY (ESC: NO)", timeout=60)
        vm.send("NVME 1024 EMPTY\n")
        vm.expect("INSTALL: WRITING", timeout=60)
        end = time.monotonic() + 120
        while time.monotonic() < end and other.stat().st_blocks * 512 < 16 << 20:
            time.sleep(.01)
        vm.qmp("stop")
        assert 16 << 20 <= other.stat().st_blocks * 512 < 128 << 20
    finally:
        vm.close()
    with other.open("rb") as f:
        mbr = f.read(512)
    assert mbr[510:] == b"\x55\xaa" and mbr[466] == 0x0e and mbr[482] == 0x7f
    assert 0xef not in mbr[450:510:16]
    assert digest(source) == before
    print("PASS interrupted copy, no target ESP and no change to the source or its trial", flush=True)


def run(args, work):
    pair = args.pair.resolve()
    payloads = usb.slots(usb.read_payloads(smoke.ROOT / "usb_root"), "x86_64")
    payloads.update({name.replace("MIND/A/", "MIND/B/"): data for name, data in payloads.items() if name.startswith("MIND/A/")})
    payloads["MIND/BOOT1"] = slots.record(2, "B", fallback="A", confirmed=True)
    payloads[EFI] = (pair / EFI).read_bytes()
    payloads.update({name: b"DO NOT COPY" for name in PRIVATE})
    payloads["data/effector/agent_id"] = b"mind_0000000000000001\n"
    source = work / "portable.img"
    usb.pack(payloads, source, "qemu-img", "x86_64")
    volume = slots.Image(source)
    subprocess.run(["mmd", "-i", volume.drive, "::INSTALL"], env=slots.MTOOLS_ENV, check=True)
    iso = bytearray((pair / ISO).read_bytes())
    volume.write(ISO, iso)
    assert volume.read(ISO) == iso
    normal = volume.read("MIND/BOOT1")
    volume.write("MIND/BOOT1", slots.record(2, "B", fallback="A", tries=2))
    cut(args, source, work / "cut.img")
    second_usb(args, source, work / "other.img", True)
    second_usb(args, source, work / "other.img", False)
    volume.write("MIND/BOOT1", normal)
    for bus in ("NVME", "AHCI"):
        install(args, source, bus, work / (bus + ".img"))
    cancel(args, source, work / "NVME.img")
    for mode in ("default", "fallback", "floor", "keys", "corrupt", "short", "missing"):
        if mode == "fallback":
            sig = volume.read("MIND/B/MANIFEST.SIG")
            volume.remove("MIND/B/MANIFEST.SIG")
        if mode == "floor":
            volume.write("MIND/B/MANIFEST.SIG", sig)
            volume.write("MIND/BOOT1", slots.record(2, "B", confirmed=True, floor=1))
        if mode == "keys":
            volume.write("MIND/BOOT1", slots.record(2, "B", confirmed=True, keys=2))
        if mode == "corrupt":
            volume.write("MIND/BOOT1", normal)
            iso[-1024] ^= 1
            volume.write(ISO, iso)
        if mode == "short":
            volume.write(ISO, b"bad")
        if mode == "missing":
            volume.remove(ISO)
        vm = smoke.VM(args, str(source), usb=True, prompt=False, extra=("-nic", "none"))
        try:
            if mode in ("floor", "keys"):
                choose(vm)
                why = "INSTALLER BELOW VERSION FLOOR" if mode == "floor" else "below the key file version"
                vm.expect("BOOT: INSTALLER REFUSED: " + why, timeout=150)
                vm.logged("BOOT: RECORD ", 0, timeout=60)
                assert "BOOT: VOLUME EL TORITO" not in vm.log
                print("PASS", mode, flush=True)
                continue
            if mode in ("corrupt", "short"):
                choose(vm)
                vm.expect("BOOT: INSTALLER REFUSED:", timeout=150)
            vm.expect("BOOT: SLOT " + ("A" if mode == "fallback" else "B") + " LOADED", timeout=90)
            assert "BOOT: VOLUME EL TORITO" not in vm.log
            assert ("BOOT: USB INSTALLER CHOICE" in vm.log) == (mode != "missing")
        finally:
            vm.close()
        print("PASS", mode, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pair", type=Path)
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--firmware", default="/usr/share/ovmf/OVMF.fd")
    parser.set_defaults(cpus=4, memory="1536", arch="x86_64")
    with tempfile.TemporaryDirectory(prefix="mind-portable-") as d:
        run(parser.parse_args(), Path(d).resolve())
