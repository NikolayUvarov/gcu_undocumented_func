#!/usr/bin/env python3
"""352-UPD-0048: run the USB installer in QEMU on scratch files only. Pass the staged pair, never a device."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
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
    installed = slots.Image(target)
    assert installed.read("MIND/A/MANIFEST")
    for name in ("data/effector/agent_id", "data/probe.txt", ISO):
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


def run(args, work):
    pair = args.pair.resolve()
    payloads = usb.slots(usb.read_payloads(smoke.ROOT / "usb_root"), "x86_64")
    payloads.update({name.replace("MIND/A/", "MIND/B/"): data for name, data in payloads.items() if name.startswith("MIND/A/")})
    payloads["MIND/BOOT1"] = slots.record(2, "B", fallback="A", confirmed=True)
    payloads[EFI] = (pair / EFI).read_bytes()
    payloads["data/probe.txt"] = b"DO NOT COPY"
    payloads["data/effector/agent_id"] = b"mind_0000000000000001\n"
    source = work / "portable.img"
    usb.pack(payloads, source, "qemu-img", "x86_64")
    volume = slots.Image(source)
    subprocess.run(["mmd", "-i", volume.drive, "::INSTALL"], env=slots.MTOOLS_ENV, check=True)
    iso = bytearray((pair / ISO).read_bytes())
    volume.write(ISO, iso)
    assert volume.read(ISO) == iso
    for bus in ("NVME", "AHCI"):
        install(args, source, bus, work / (bus + ".img"))
    cancel(args, source, work / "NVME.img")
    for mode in ("default", "fallback", "corrupt", "short", "missing"):
        if mode == "fallback":
            sig = volume.read("MIND/B/MANIFEST.SIG")
            volume.remove("MIND/B/MANIFEST.SIG")
        if mode == "corrupt":
            volume.write("MIND/B/MANIFEST.SIG", sig)
            iso[-1024] ^= 1
            volume.write(ISO, iso)
        if mode == "short":
            volume.write(ISO, b"bad")
        if mode == "missing":
            volume.remove(ISO)
        vm = smoke.VM(args, str(source), usb=True, prompt=False, extra=("-nic", "none"))
        try:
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
