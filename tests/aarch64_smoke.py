#!/usr/bin/env python3
"""aarch64 on QEMU `virt` (issue 201): boots to `[INIT] READY` on the PL011 console with the services that need no
devices, and a service that faults is ended, restarted and quarantined while the rest keeps running. The disk has no
shell, so the kernel keeps mirroring every log to the PL011 (the shell would take it over), and no PCI (`highmem` on
puts the ECAM above 4 GiB): the boot path without devices.

Needs `scripts/build_aarch64.sh --fixtures` first, qemu-system-aarch64 and AAVMF (qemu-efi-aarch64)."""
import argparse
import atexit
import re
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUILD = ROOT / "aarch64_root"
sys.path.insert(0, str(ROOT / "scripts"))
import sign_manifest  # noqa: E402
import boot_slots_check  # noqa: E402
FIRMWARE_WAIT, FIRMWARE_STARTS = 45, 4  # s and starts, as in qemu_smoke.py: AAVMF names what it boots within 6 to 15 s, or has stopped
# What each fault-test variant does and the exception class (ESR_EL1.EC) the kernel reports for it.
CASES = {"kernel_read": 0x24, "text_write": 0x24, "stack_exec": 0x20, "undefined": 0x00}


def boot(args, disk, until, timeout=90, decoy=None, raw=False, reboot=False):
    """Boots QEMU on `disk` and returns the console output once `until` appears, or every line of a tuple (or the
    timeout passes). AAVMF under TCG now and then stops before it names what it boots; such a machine is started again,
    FIRMWARE_STARTS times in all, as the QEMU suites do (000-KRN-0479, 000-KRN-0493). `decoy`: a directory served as another FAT disk ahead of `disk` (211-KRN-0012). `raw`:
    `disk` is a disk image, as every boot volume here is (000-KRN-0067). `reboot`: a restart boots again instead of
    ending QEMU."""
    for start in range(1, FIRMWARE_STARTS + 1):
        output = boot_once(args, disk, until, timeout, decoy, raw, reboot)
        if "BdsDxe" in output or "MIND CORE KERNEL" in output or start == FIRMWARE_STARTS:
            return output
        print(f"NOTE: the firmware stopped before loading the bootloader; start {start + 1} of {FIRMWARE_STARTS}", flush=True)


def boot_once(args, disk, until, timeout, decoy=None, raw=False, reboot=False):
    variables = Path(tempfile.mkdtemp()) / "vars.fd"
    shutil.copyfile(args.vars, variables)
    process = subprocess.Popen(
        [args.qemu, "-machine", "virt,gic-version=3", "-cpu", "max", "-m", "512", "-nographic", *([] if reboot else ["-no-reboot"]),
         "-drive", f"if=pflash,format=raw,readonly=on,file={args.code}", "-drive", f"if=pflash,format=raw,file={variables}",
         *(["-drive", f"format=raw,file=fat:{decoy},readonly=on"] if decoy else []),
         "-drive", f"format=raw,file={disk}" if raw else f"format=raw,file=fat:rw:{disk}", "-device", "ramfb", "-nic", "none"],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
    output, start = b"", time.monotonic()
    deadline = start + timeout
    try:
        import os, select
        os.set_blocking(process.stdout.fileno(), False)
        settle = None  # read on for a second after `until`, so lines printed around it are in
        while time.monotonic() < (settle or deadline):
            ready, _, _ = select.select([process.stdout], [], [], 0.2)
            if ready:
                output += process.stdout.read() or b""
            if time.monotonic() > start + FIRMWARE_WAIT and b"BdsDxe" not in output and b"MIND CORE" not in output:
                break  # the firmware has stopped
            if settle is None and all(line.encode() in output for line in ((until,) if isinstance(until, str) else until)):
                settle = time.monotonic() + 1
    finally:
        process.kill()
        process.wait()
        shutil.rmtree(variables.parent, ignore_errors=True)  # 64 MiB a boot
    return output.decode(errors="replace")


def disk_with(rtc=None):
    disk = Path(tempfile.mkdtemp()) / "root"
    atexit.register(shutil.rmtree, disk.parent, True)  # a copy of the build: removed when the test ends
    # Leftovers of an interrupted suite run (smoke-*, screen dumps) stay out: a big extra tree upsets QEMU 8.2.2's vvfat.
    shutil.copytree(BUILD, disk, ignore=shutil.ignore_patterns("fault-*.elf", "fixture-kernel-*.elf", "shell.elf", "smoke-*", "*.ppm"))
    if rtc:
        shutil.copyfile(BUILD / f"fault-{rtc}.elf", disk / "rtc.elf")
    sign_manifest.sign_volume(disk)  # signed as the build signs it (350-UPD-0002)
    return disk


def image_of(disk, megabytes=64, start=63):
    """A raw disk image holding the files of `disk`: an MBR with the signature and partition start QEMU's vvfat gave
    (the checks name them) and one FAT16 partition. QEMU's vvfat (`fat:rw:`) aborted on the guest's writes
    (000-KRN-0067): the test checks the system, not QEMU's directory emulation."""
    path = disk.with_name(disk.name + ".img")
    sectors = (megabytes << 20) // 512 - start
    with path.open("wb") as f:
        f.truncate(megabytes << 20)
        mbr = bytearray(512)
        mbr[440:444] = bytes.fromhex("FAFD1ABE")  # disk signature BE1AFDFA
        mbr[446:462] = struct.pack("<B3sB3sII", 0x80, b"\xfe\xff\xff", 0x0E, b"\xfe\xff\xff", start, sectors)
        mbr[510:512] = b"\x55\xaa"
        f.write(mbr)
    subprocess.run(["mkfs.fat", "-F", "16", "--offset", str(start), "-h", str(start), str(path), str(sectors // 2)], check=True, capture_output=True)
    subprocess.run(["mcopy", "-s", "-i", f"{path}@@{start * 512}", *[str(p) for p in sorted(disk.iterdir())], "::"], check=True,
                   capture_output=True, env=dict(os.environ, MTOOLS_SKIP_CHECK="1"))
    return path


def require(text, fragment):
    assert fragment in text, (fragment, text[-3000:])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qemu", default="qemu-system-aarch64")
    parser.add_argument("--code", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_CODE.fd")
    parser.add_argument("--vars", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_VARS.fd")
    args = parser.parse_args()
    log = Path(tempfile.gettempdir()) / "mind-core-aarch64.log"

    # The block store's READY may come after init's (it mounts its RAM disk meanwhile): both are waited for.
    output = boot(args, image_of(disk_with()), ("[INIT] READY", "[BLOCKSTORE] READY"), raw=True)
    log.write_text(output)
    for line in ("MIND CORE BOOT: USING GOP ", "MIND CORE BOOT: 1 CPUS; EXITING BOOT SERVICES",  # 211-KRN-0016
                 "MIND CORE KERNEL: INIT STARTED", "[INIT] STARTED logd", "[LOGD] READY", "[INIT] STARTED loader", "[LOADER] READY",
                 "[INIT] STARTED keystore", "[INIT] STARTED sysmon", "[INIT] READY", "[SYSMON] READY",
                 # 300-KRN-0001: the block store over its own RAM disk.
                 "[INIT] STARTED ramdisk#1", "[BLOCKSTORE] READY BLOCKS=0 NAMES=0 SECTORS=1/16384 CORRUPT=0 DAMAGED=0"):
        require(output, line)
    assert "KERNEL PANIC" not in output and "KERNEL EXCEPTION" not in output, output
    # A line goes out in one write (issue 209): no service's line lands inside init's.
    assert not re.search(r"^\[INIT\] STARTED \[", output, re.M), output
    # 350-UPD-0004: the launch record in the system log is the bootloader's serial line.
    serial = re.search(r"BOOT: MANIFEST (\S+ KEY \S+(?: \(THE TEST KEY\))? VERIFIED, \d+ IMAGES CHECKED)", output)
    assert serial, output[-3000:]
    require(output, f"[INIT] LAUNCH: MANIFEST {serial[1]}; THE VOLUME'S ROOT")
    # 210-KRN-0029: with ACPI the firmware hands over no device tree (the devicetree suite boots without ACPI).
    assert "DEVICE TREE" not in output, output[-3000:]
    entropy = "[KEYSTORE] DEVICE KEY READY" in output
    print(f"PASS: aarch64 boot to [INIT] READY on the PL011 console; logd, loader, keystore ({'device key from RNDR' if entropy else 'no RNDR'}) and sysmon run", flush=True)

    # 205-KRN-0376: a kernel that reads QEMU virt's PL011 ID register and the unassigned page after it through the
    # contained read at boot; the hole's abort resumes as an error with its syndrome, and the boot goes on.
    disk = disk_with()
    shutil.copyfile(BUILD / "fixture-kernel-contained-read.elf", disk / "kernel.elf")
    sign_manifest.sign_volume(disk)
    output = boot(args, image_of(disk), "[INIT] READY", raw=True)
    with log.open("a") as file:
        file.write(f"\n=== contained read\n{output}")
    require(output, "MIND CORE KERNEL: CONTAINED READ TEST AT 0x9000FE0: 0x00000011")
    found = re.search(r"MIND CORE KERNEL: CONTAINED READ TEST AT 0x9001000: SYNCHRONOUS ABORT \(ESR (0x[0-9A-F]+)\)", output)
    assert found and int(found[1], 16) >> 26 == 0x25, output[-3000:]
    store = re.search(r"MIND CORE KERNEL: CONTAINED STORE TEST AT 0x9001000: 1 ESR (0x[0-9A-F]+)", output)
    assert store and int(store[1], 16) >> 26 == 0x25 and int(store[1], 16) & 0x40, output[-3000:]
    assert "KERNEL PANIC" not in output and "KERNEL EXCEPTION" not in output, output[-3000:]
    # 205-KRN-0398: SPIs above 15 lent as lines past the MSI lines, the same SPI to the same line, one past the GIC's
    # lines refused; SPI 40 set pending at the distributor comes back as its line, masked until a driver acknowledges it.
    require(output, "MIND CORE KERNEL: NODE LINE TEST: SPI 40 AS LINE Some(32), AGAIN Some(32), SPI 41 AS Some(33), SPI 2000 AS None; RAISED AS LINE Some(32), MASKED AFTER: true")
    print("PASS: aarch64 node lines above SPI 15 (205-KRN-0398): SPI 40 lent as line 32 and again as 32, SPI 41 as 33, SPI 2000 "
          "refused; SPI 40 raised at the distributor is taken as line 32 and left masked", flush=True)
    print(f"PASS: aarch64 contained read: the PL011's ID register reads 0x11, the hole after it ends in a synchronous abort "
          f"(ESR {found[1]}) that resumes as an error, and the boot reaches [INIT] READY", flush=True)

    # 211-KRN-0012: the firmware lists another disk's EFI partition first; the loader reads its own volume.
    decoy = Path(tempfile.mkdtemp()) / "decoy"
    atexit.register(shutil.rmtree, decoy.parent, True)
    (decoy / "EFI/APPLE").mkdir(parents=True)
    output = boot(args, image_of(disk_with()), "[INIT] READY", decoy=decoy, raw=True)
    with log.open("a") as file:
        file.write(f"\n=== decoy disk first\n{output}")
    require(output, "[INIT] READY")
    assert "BOOT ERROR" not in output, output[-3000:]
    # Each VirtIO disk has its virtio_blk instance (211-DRV-0009): vfs_server gets both and mounts the boot volume,
    # the second disk, holding the manifest the bootloader verified (211-KRN-0012).
    require(output, "BOOT: VOLUME MBR PARTITION 1 AT LBA 63")
    require(output, "[VFS] MOUNTED FAT16 FROM VIRTIO AT LBA 63")
    require(output, "[VFS] THE BOOT VOLUME: MBR DISK BE1AFDFA, PARTITION 1 AT LBA 63, AND THE MANIFEST THE BOOTLOADER VERIFIED")
    require(output, "[VFS] NO UPDATE ZONE: THE SYSTEM DID NOT BOOT FROM A SLOT")  # 351-UPD-0008
    print("PASS: aarch64 bootloader reads its own volume when the firmware lists another disk's FAT volume first; "
          "vfs_server mounts that volume from the second VirtIO disk", flush=True)

    # 351-UPD-0006: slots A and B on a raw disk, where the bootloader counts a trial's tries and falls back.
    slots = Path(tempfile.mkdtemp(prefix="mind-slots-"))
    atexit.register(shutil.rmtree, slots, True)
    updater = BUILD / "fixture-updater.elf"  # scripts/build_aarch64.sh --fixtures
    boot_slots_check.run(lambda image, until: boot(args, image, until, raw=True), slots, disk_with(), "aarch64",
                         updater if updater.exists() else None)
    # 351-UPD-0010: a slot's own loader, started by the loader at EFI/BOOT/.
    loaders = Path(tempfile.mkdtemp(prefix="mind-loaders-"))
    atexit.register(shutil.rmtree, loaders, True)
    boot_slots_check.own_loaders(lambda image, until: boot(args, image, until, raw=True), loaders, disk_with(), "aarch64")
    # 351-UPD-0024: the version floor.
    floor = Path(tempfile.mkdtemp(prefix="mind-floor-"))
    atexit.register(shutil.rmtree, floor, True)
    boot_slots_check.version_floor(lambda image, until: boot(args, image, until, raw=True), floor, disk_with(), "aarch64")
    # 351-KRN-0167: slot B's kernel refuses the loader on a trial and restarts the machine through PSCI.
    refused = Path(tempfile.mkdtemp(prefix="mind-refused-"))
    atexit.register(shutil.rmtree, refused, True)
    boot_slots_check.refused_trial(lambda image, until: boot(args, image, until, timeout=180, raw=True, reboot=True), refused,
                                   disk_with(), BUILD / "fixture-kernel-loader-abi.elf", "aarch64")

    for case, code in CASES.items():
        output = boot(args, image_of(disk_with(case)), "QUARANTINED", timeout=120, raw=True)
        with log.open("a") as file:
            file.write(f"\n=== {case}\n{output}")
        require(output, "[FAULTTEST] RUNNING")
        require(output, "[INIT] READY")
        faults = [int(v) for v in re.findall(r"\[INIT\] rtc PID=\d+ FAULT VECTOR (\d+)", output)]
        assert len(faults) >= 3 and set(faults) == {code}, (case, faults, output[-2000:])
        require(output, "[INIT] rtc QUARANTINED")
        assert "NOT STOPPED" not in output and "KERNEL PANIC" not in output and "KERNEL EXCEPTION" not in output, output
        require(output, "[SYSMON] READY")
    print("PASS: aarch64 fault containment: kernel read, code write, stack execution and an undefined instruction end the task "
          "with its exception class; init restarts it and quarantines it after 3 restarts; the other services keep running", flush=True)
    print(f"QEMU log: {log}", flush=True)


if __name__ == "__main__":
    main()
