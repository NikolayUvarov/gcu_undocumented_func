#!/usr/bin/env python3
"""Verify the packaged files, then boot the actual RAW image as a USB device (x86_64, or aarch64 with --arch aarch64)."""
import argparse
import datetime
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import uuid
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from scripts.make_usb_image import ARCHES, LOG_SECTORS, ROOT, check_image, find_qemu_img, pack, qemu_path, read_payloads, slots, store_superblock
import qemu_smoke
sys.path.insert(0, str(ROOT / "scripts"))
import release as release_tool  # noqa: E402
import sign_manifest  # noqa: E402
from qemu_smoke import MTOOLS_ENV, VM, canon, files_check, fsck_volume, heap_used, other_disk, require, screen_text, status_line, task_rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=sorted(ARCHES), default="x86_64")
    parser.add_argument("--image", type=Path, help="default: dist/mind-core-usb.img (dist/mind-core-usb-aarch64.img)")
    parser.add_argument("--qemu", default=os.environ.get("QEMU"))
    parser.add_argument("--firmware", default="OVMF.fd")
    parser.add_argument("--aavmf-code", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_CODE.fd")
    parser.add_argument("--aavmf-vars", default=os.environ.get("MIND_AAVMF", "/usr/share/AAVMF") + "/AAVMF_VARS.fd")
    parser.add_argument("--cpus", type=int, default=4)
    args = parser.parse_args()
    args.image = args.image or ROOT / ARCHES[args.arch]["image"]
    args.qemu = args.qemu or f"qemu-system-{args.arch}"
    check_image(args.image, read_payloads(ROOT / ARCHES[args.arch]["root"], args.arch))
    qemu_smoke.IMAGE, qemu_smoke.BOOT_EFI = ARCHES[args.arch]["root"], ARCHES[args.arch]["efi"]  # what files_check compares
    with args.image.open("rb") as image:
        image.seek(450)
        assert image.read(1) == b"\xef", "USB image must mark the UEFI system partition"
    # A copy boots without a snapshot, so that what the system writes on its log partition can be read back.
    work = Path(tempfile.mkdtemp(prefix=".mind-usb-image-", dir=args.image.parent))
    booted = work / args.image.name
    shutil.copyfile(args.image, booted)
    try:
        run(args, booted)
        other_stick_check(args, work)
        store_partition_check(args, work)
        gpt_log_check(args, work)
        slots_check(args, work)
        if args.arch == "x86_64":
            gone_on_ehci_check(args, work)
    finally:
        shutil.rmtree(work, ignore_errors=True)


def partitions(image):
    """The MBR's entries, (number, type, first sector, count), and the disk's signature."""
    with Path(image).open("rb") as f:
        mbr = f.read(512)
    entries = [(i + 1, mbr[446 + i * 16 + 4], *struct.unpack_from("<II", mbr, 446 + i * 16 + 8)) for i in range(4) if mbr[446 + i * 16 + 4]]
    return entries, struct.unpack_from("<I", mbr, 440)[0]


def sector(image, lba):
    with Path(image).open("rb") as f:
        f.seek(lba * 512)
        return f.read(512)


def store_lines(vm):
    """The block store's READY line, once it is up, and init's lines: through dmesg, which `logs` does not drain."""
    for _ in range(60):
        ready = vm.command("dmesg -s blockstore", raw=True)
        if "[BLOCKSTORE] READY" in ready:
            return ready, vm.command("dmesg -s init", raw=True)
        time.sleep(1)
    raise AssertionError(f"the block store never got ready: {ready[-1500:]}")


def other_stick_check(args, work):
    """000-DRV-0179: a second stick of the same layout on the port before the boot stick's. usb_storage serves the one the
    system was started from, before and after restarts of the driver, one of them idle and two in the middle of a command
    (000-DRV-0180), and says so; the other is never written. Started from another bus, with that other stick alone on xHCI, it serves the stick and says that it is the first."""
    stick = work / "stick-beside-another.img"
    shutil.copyfile(args.image, stick)
    other = other_disk(stick, work / "another-stick.img")
    before = hashlib.sha256(other.read_bytes()).hexdigest()
    vm = VM(args, qemu_path(stick, args.qemu), usb=True, snapshot=False, other=qemu_path(other, args.qemu))
    try:
        def chosen():
            log = vm.service_logs("usb_storage", "[USB] MASS STORAGE: ").replace("\r", "")
            assert re.search(r"\[USB\] STORAGE: \w{4}:\w{4}, \d+ SECTORS, IS NOT THE DISK THE SYSTEM WAS STARTED FROM; THE NEXT DEVICE\n"
                             r"(?:.*\n)*\[USB\] MASS STORAGE: .*, THE DISK THE SYSTEM WAS STARTED FROM\n", log), log
            return log
        chosen()
        vfs = vm.command("dmesg -s vfs_server", raw=True)
        require(vfs, "[VFS] MOUNTED FAT16 FROM USB")
        assert "ON NO BLOCK DEVICE" not in vfs, vfs[-2000:]
        require(vm.command("write log:beside.txt SECOND-STICK-CHECK"), "WROTE")
        require(vm.command("sync"), "OK")
        # Killed with nothing asked of the stick, then twice while it is in the middle of a command: the disk is slowed to 3
        # requests a second as the log's lines are saved, and the next instance has to reset the stick (000-DRV-0180).
        for rate in (0, 3, 3):
            if rate:
                vm.qmp("block_set_io_throttle", device="usbdisk", bps=0, bps_rd=0, bps_wr=0, iops=rate, iops_rd=0, iops_wr=0)
                require(vm.command("logger IN-A-COMMAND"), "LOGGED")
                time.sleep(2.5)  # the log is saved every 2 s
            require(vm.command(f"kill {vm.services()['usb_storage']}", raw=True), "KILLED PID=")
            time.sleep(1)
            vm.qmp("block_set_io_throttle", device="usbdisk", bps=0, bps_rd=0, bps_wr=0, iops=0, iops_rd=0, iops_wr=0)
            require(vm.service_logs("init", "usb_storage RESTARTED"), "usb_storage RESTARTED")
            assert "WAS HELD BY A DRIVER THAT ENDED: ITS PORT IS RESET BEFORE ANYTHING IS ASKED OF IT" in chosen()  # 000-DRV-0181
            # vfs_server compares the medium first, and asks a drive that did not answer in time again after 10 s.
            for _ in range(20):
                if "SECOND-STICK-CHECK" in (read := vm.command("cat log:beside.txt", raw=True, timeout=30)):
                    break
                time.sleep(1)
            require(read, "SECOND-STICK-CHECK")
    finally:
        vm.close()
        (Path(tempfile.gettempdir()) / f"mind-core-usb-beside{'' if args.arch == 'x86_64' else '-' + args.arch}.log").write_text(vm.log)
    assert hashlib.sha256(other.read_bytes()).hexdigest() == before, "the other stick was written"
    vm = VM(args, qemu_path(stick, args.qemu), raw=True, extra=(
        "-drive", f"format=raw,file={qemu_path(other, args.qemu)},if=none,id=other", "-device", "qemu-xhci", "-device", "usb-storage,drive=other"))
    try:
        log = vm.service_logs("usb_storage", "[USB] MASS STORAGE: ").replace("\r", "")
        assert re.search(r"\[USB\] MASS STORAGE: .*, THE FIRST: NO USB DISK IS THE ONE THE SYSTEM WAS STARTED FROM\n", log), log
        vfs = vm.command("dmesg -s vfs_server", raw=True)
        assert "[VFS] THE BOOT VOLUME: MBR DISK" in vfs and "MOUNTED FAT16 FROM USB" not in vfs, vfs[-2000:]
    finally:
        vm.close()
    print(f"PASS ({args.arch}): a second stick of the same layout on an earlier port (000-DRV-0179): the stick the system was started from "
          "served, before and after usb_storage was killed, idle and in the middle of a command (000-DRV-0180); the other named in the log and never written; with the system on another bus the only stick served as the first", flush=True)


def store_partition_check(args, work):
    """307-KRN-0177, on fresh copies of the stick: a blank NVMe disk beside it is not given to the store, which takes the
    stick's partition; a second disk with a partition of the store's type and superblock makes two candidates, and init
    takes the one on the boot volume's disk, the stick's, and leaves the other unwritten (307-KRN-0377); two candidates
    on that second disk alone, with the stick's made blank, are both refused and named, so the store runs on ramdisk#1;
    the stick's partition made blank is not taken, until store.txt names it: then the store takes it blank and formats it."""
    entries, signature = partitions(args.image)
    _, kind, first, count = entries[2]
    assert kind == 0x7F, entries
    taken = f"[INIT] THE BLOCK STORE'S PARTITION: usb_storage PARTITION 3 ({{}}), {count} SECTORS FROM {first}, WINDOW 1"

    def boot(name, extra=None, change=None, during=None):
        stick = work / f"stick-{name}.img"
        shutil.copyfile(args.image, stick)
        if change:
            change(stick)
        nvme = ("-drive", f"format=raw,file={qemu_path(extra, args.qemu)},if=none,id=storecheck", "-device", "nvme,serial=storecheck,drive=storecheck") if extra else ()
        vm = VM(args, qemu_path(stick, args.qemu), usb=True, snapshot=False, extra=nvme)
        try:
            lines = store_lines(vm)
            return (stick, *lines, during(vm)) if during else (stick, *lines)
        finally:
            vm.close()

    # A blank NVMe disk: no table, so nothing of it is the store's; the stick's partition is taken, and the disk stays blank.
    blank = work / "nvme-blank.img"
    with blank.open("wb") as f:
        f.truncate(16 << 20)
    stick, ready, init = boot("blank-nvme", blank)
    require(init, "[INIT] nvme: NO PARTITION TABLE, 0 PARTITIONS")
    require(init, taken.format("ITS TYPE AND SUPERBLOCK"))
    require(ready, f"SECTORS=1/{count} ")
    assert not any(blank.read_bytes()), "the blank NVMe disk was written"
    # Two candidates: the one on the boot volume's disk, the stick's, is taken; the NVMe disk's is named and not written
    # (307-KRN-0377: an installer stick or a second card no longer costs a board its store).
    def nvme_with(name, *parts):
        disk = work / name
        with disk.open("wb") as f:
            f.truncate(16 << 20)
            mbr = bytearray(512)
            for slot, (lba, sectors) in enumerate(parts):
                mbr[446 + slot * 16 + 4] = 0x7F
                struct.pack_into("<II", mbr, 446 + slot * 16 + 8, lba, sectors)
            struct.pack_into("<I", mbr, 440, 0x5EC0DD15)
            mbr[510:512] = b"\x55\xaa"
            f.write(mbr)
            for lba, _ in parts:
                f.seek(lba * 512)
                f.write(store_superblock())
        return disk
    other = nvme_with("nvme-candidate.img", (2048, 30720))
    before = hashlib.sha256(other.read_bytes()).hexdigest()
    stick, ready, init = boot("two", other)
    require(init, "[INIT] 2 CANDIDATES FOR THE STORE'S PARTITION: THE ONE ON THE BOOT VOLUME'S DISK TAKEN")
    require(init, "[INIT] LEFT: nvme PARTITION 1 (ITS TYPE AND SUPERBLOCK)")
    require(init, taken.format("ITS TYPE AND SUPERBLOCK"))
    require(ready, f"SECTORS=1/{count} ")
    assert hashlib.sha256(other.read_bytes()).hexdigest() == before, "the NVMe disk's candidate was written"
    # Two candidates on the NVMe disk alone, the stick's made blank: none on the boot volume's disk, so both are refused
    # and named; the store on ramdisk#1 (8 MiB), and neither written.
    others = nvme_with("nvme-two-candidates.img", (2048, 14336), (16384, 14336))
    before = hashlib.sha256(others.read_bytes()).hexdigest()
    stick, ready, init = boot("two-elsewhere", others, change=lambda image: _blank(image, first))
    require(init, "[INIT] THE STORE'S PARTITION REFUSED: 2 CANDIDATES, 0 ON THE BOOT VOLUME'S DISK, 1 DISKS HOLD THAT VOLUME: NONE TAKEN")
    require(init, "[INIT] A CANDIDATE: nvme PARTITION 1 (ITS TYPE AND SUPERBLOCK)")
    require(init, "[INIT] A CANDIDATE: nvme PARTITION 2 (ITS TYPE AND SUPERBLOCK)")
    require(ready, "SECTORS=1/16384 ")
    assert hashlib.sha256(others.read_bytes()).hexdigest() == before, "the NVMe disk's candidates were written"
    # The stick's partition made blank: the store's type alone is not enough...
    stick, ready, init = boot("blank", change=lambda image: _blank(image, first))
    require(init, "[INIT] usb_storage PARTITION 3: THE STORE'S TYPE WITHOUT ITS SUPERBLOCK: NOT TAKEN, UNLESS store.txt NAMES IT")
    require(init, "[INIT] NO PARTITION OF THE STORE'S")
    require(ready, "SECTORS=1/16384 ")
    assert not any(sector(stick, first)), "the blank partition was written"
    # ...until store.txt at the boot volume's root names it by its PARTUUID: the store takes it blank and formats it.
    def named(image):
        _blank(image, first)
        word = work / "store.txt"
        word.write_text(f"# the block store's own partition\npartition {signature:08x}-03\n")
        subprocess.run(["mcopy", "-i", f"{image}@@{entries[0][2] * 512}", str(word), "::store.txt"], check=True, env=MTOOLS_ENV)
    stick, ready, init = boot("named", change=named)
    require(init, taken.format("NAMED IN STORE.TXT"))
    require(ready, f"SECTORS=1/{count} ")
    assert sector(stick, first).startswith(b"MIND-STO"), "the store did not format the partition store.txt names"
    # 307-KRN-0229: log:'s boot sector claims 256 sectors past its partition, and every free cluster inside it is marked
    # bad, so the first free one lies in the store's partition. vfs_server mounts it at the size it claims; what it writes
    # there (this boot's log, then a file) is refused at its window's end, named in its log and dropped, the write says
    # so, and nothing of it reaches the sectors after the partition.
    _, _, log_first, log_count = entries[1]
    marker, extra = b"PAST-THE-WINDOW-307-KRN-0229", 256
    claimed = {}
    def past(image):
        with Path(image).open("r+b") as f:
            f.seek(log_first * 512)
            boot_sector = bytearray(f.read(512))
            spc, fats = boot_sector[13], boot_sector[16]
            (reserved,), (roots,), (fat_size,) = (struct.unpack_from("<H", boot_sector, at) for at in (14, 17, 22))
            data = reserved + fats * fat_size + roots * 32 // 512
            assert struct.unpack_from("<H", boot_sector, 19)[0] == 0, "a FAT16 volume's sectors in the 32-bit field"
            struct.pack_into("<I", boot_sector, 32, log_count + extra)
            claimed["clusters"] = (log_count + extra - data) // spc
            assert (claimed["clusters"] + 2) * 2 <= fat_size * 512, "the FAT has no entries for the clusters claimed"
            outside = -(-(log_count - data) // spc) + 2  # the first cluster wholly past the partition's end
            f.seek(log_first * 512)
            f.write(boot_sector)
            for copy in range(fats):
                f.seek((log_first + reserved + copy * fat_size) * 512)
                fat = bytearray(f.read(fat_size * 512))
                for cluster in range(2, outside):
                    if struct.unpack_from("<H", fat, cluster * 2)[0] == 0:
                        struct.pack_into("<H", fat, cluster * 2, 0xFFF7)
                f.seek((log_first + reserved + copy * fat_size) * 512)
                f.write(fat)
            claimed["kb"] = claimed["clusters"] * spc * 512 // 1024
    def write_past(vm):
        wrote = vm.command(f"write log:past.txt {marker.decode()}")
        return wrote + vm.command("sync"), vm.command("dmesg -s vfs_server", raw=True)
    stick, ready, init, (answers, vfs) = boot("past", change=past, during=write_past)
    require(vfs, f"[VFS] MOUNTED FAT16 AT LBA {log_first} AS LOG: ({claimed['kb']} KB)")
    require(init, f"[INIT] usb_storage PARTITION 2: WINDOW 3 FOR VFS_SERVER, {log_count} SECTORS FROM {log_first}")
    assert "ERROR" in answers, answers
    refused = [int(lba) for lba in re.findall(r"\[VFS\] THE USB DRIVE REFUSED \d+ SECTORS FROM LBA (\d+): PAST ITS REACH, NOT WRITTEN", vfs)]
    assert refused and min(refused) >= log_first + log_count, vfs[-2000:]
    with stick.open("rb") as f:
        f.seek((log_first + log_count) * 512)
        assert marker not in f.read(), "vfs_server wrote past its window"
    print(f"PASS ({args.arch}): the store's own partition (307-KRN-0177): a blank NVMe disk not given to it; of two candidates the "
          "boot volume's disk's taken, the other named and not written; two elsewhere refused (307-KRN-0377); a blank partition of its type not taken, then taken and formatted once store.txt names it; "
          "a log: volume claiming sectors past its partition written to and refused at vfs_server's window (307-KRN-0229)", flush=True)


# GPT's type GUIDs: the EFI system partition, Microsoft basic data (a FAT volume), Linux data, the store's (partition.rs).
GPT_TYPES = {0xEF: "c12a7328-f81f-11d2-ba4b-00a0c93ec93b", 0x0E: "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7", 0x7F: "27d2c2a1-7133-4d3d-a6ed-1de599cabdb7"}
GPT_LINUX = "0fc63daf-8483-4772-8e79-3d69d8477de4"


def gpt_copy(source, out, names, linux_sectors=8192):
    """The stick's partitions at the same sectors on a GPT disk (a protective MBR, the primary table and the backup), named
    `names` in order, then a Linux partition of seeded random bytes, as Ubuntu's beside MIND Core's (211-KRN-0256).
    Returns the Linux partition's first sector and count."""
    import random
    entries, _ = partitions(source)
    data = bytearray(Path(source).read_bytes())
    assert min(first for _, _, first, _ in entries) >= 34, entries
    linux_first = -(-max(first + count for _, _, first, count in entries) // 2048) * 2048
    sectors = max(len(data) // 512, linux_first + linux_sectors) + 34
    data += bytes(sectors * 512 - len(data))
    rand = random.Random("211-KRN-0256")
    data[446:510] = struct.pack("<B3sB3sII", 0, b"\x00\x02\x00", 0xEE, b"\xff\xff\xff", 1, min(sectors - 1, 0xFFFFFFFF)) + bytes(48)
    table = bytearray(128 * 128)
    rows = [(GPT_TYPES[kind], first, count, name) for (_, kind, first, count), name in zip(entries, names)] + [(GPT_LINUX, linux_first, linux_sectors, "ubuntu")]
    for i, (kind, first, count, name) in enumerate(rows):
        table[i * 128:(i + 1) * 128] = (uuid.UUID(kind).bytes_le + uuid.UUID(int=rand.getrandbits(128)).bytes_le
                                        + struct.pack("<QQQ", first, first + count - 1, 0) + name.encode("utf-16-le").ljust(72, b"\0"))
    disk = uuid.UUID(int=rand.getrandbits(128)).bytes_le

    def header(current, backup, at):
        head = bytearray(struct.pack("<8sIIIIQQQQ16sQIII", b"EFI PART", 0x10000, 92, 0, 0, current, backup, 34, sectors - 35, disk, at, 128, 128, zlib.crc32(table)))
        head[16:20] = struct.pack("<I", zlib.crc32(head))
        return bytes(head)
    data[512:1024] = header(1, sectors - 1, 2).ljust(512, b"\0")
    data[1024:1024 + len(table)] = table
    data[(sectors - 33) * 512:(sectors - 1) * 512] = table
    data[(sectors - 1) * 512:] = header(sectors - 1, 1, sectors - 33).ljust(512, b"\0")
    data[linux_first * 512:(linux_first + linux_sectors) * 512] = rand.randbytes(linux_sectors * 512)
    Path(out).write_bytes(data)
    return linux_first, linux_sectors


def expired_reports(work, disk, log_first):
    """000-KRN-0423: the log partition of a machine at its boot 154, its current hardware reports first in the directory,
    46 expired ones after them on later pages of the listing; the names of both."""
    names = [f"hw{n:04}.txt" for n in (*range(106, 155), *range(60, 106))]
    fixture = work / "log-fixture"
    fixture.mkdir()
    for name in ("boot0154.log", "hw12.txt", *names):
        (fixture / name).write_text(f"{name}\n")
    subprocess.run(["mcopy", "-i", f"{disk}@@{log_first * 512}", *(str(fixture / name) for name in ("boot0154.log", "hw12.txt", *names)), "::"], check=True, env=MTOOLS_ENV)
    return names[:49], names[49:]


def gpt_log_check(args, work):
    """211-KRN-0256: the stick's partitions on a GPT disk, as MIND Core's beside Ubuntu's: init gives vfs_server a window
    for the boot partition and for the one GPT names MIND LOG, which vfs_server mounts as log: and this boot's log is
    written there; the Linux partition gets no window and, as the tables, is not written. The same disk with the log
    partition named otherwise: no window for it, no log:, and it is not written."""
    entries, _ = partitions(args.image)
    (_, _, boot_first, _), (_, _, log_first, log_count) = entries[0], entries[1]
    shown = []
    for name in ("MIND LOG", "MIND DATA"):
        disk = work / f"gpt-{name.replace(' ', '-').lower()}.img"
        linux_first, linux_count = gpt_copy(args.image, disk, ("MIND CORE", name, "MIND STORE"))
        reports = expired_reports(work, disk, log_first) if name == "MIND LOG" else None
        before = disk.read_bytes()
        vm = VM(args, qemu_path(disk, args.qemu), usb=True, snapshot=False)
        try:
            ready, init = store_lines(vm)
            require(init, "[INIT] usb_storage: GPT, 4 PARTITIONS")
            require(init, f"[INIT] usb_storage PARTITION 1: WINDOW 2 FOR VFS_SERVER, ")
            assert "usb_storage PARTITION 4: WINDOW" not in init, init[-3000:]
            vfs = vm.command("dmesg -s vfs_server", raw=True)
            require(vfs, f"[VFS] MOUNTED FAT16 FROM USB")
            if name == "MIND LOG":
                require(init, f"[INIT] usb_storage PARTITION 2: WINDOW 3 FOR VFS_SERVER, {log_count} SECTORS FROM {log_first}")
                require(vfs, f"[VFS] MOUNTED FAT16 AT LBA {log_first} AS LOG:")
                log = re.search(r"GOES TO LOG:(boot\d{4}\.log)", vfs)[1]
                require(vm.command("logger GPT-LOG-PARTITION-CHECK"), "LOGGED")
                require(vm.command("sync"), "OK")
                require(vm.command(f"cat log:{log}", raw=True), "THE SYSTEM LOG OF ONE BOOT")
                saved = saved_line(vm, log, "GPT-LOG-PARTITION-CHECK")
                require(vm.command("dmesg -s init", raw=True), f"[INIT] {len(reports[1])} HARDWARE REPORTS PAST THE LAST 50 BOOTS REMOVED, 0 NOT")
                require(vm.command("sync"), "OK")
                time.sleep(3)  # the journal's last save, flushed
            else:
                assert "usb_storage PARTITION 2: WINDOW" not in init, init[-3000:]
                assert "AS LOG" not in vfs, vfs[-2000:]
        finally:
            vm.close()
            (Path(tempfile.gettempdir()) / f"mind-core-usb-gpt-{name.split()[1].lower()}{'' if args.arch == 'x86_64' else '-' + args.arch}.log").write_text(vm.log)
        now = disk.read_bytes()
        assert now[:boot_first * 512] == before[:boot_first * 512], f"{name}: the protective MBR or the GPT was written"
        assert now[-33 * 512:] == before[-33 * 512:], f"{name}: GPT's backup was written"
        span = slice(linux_first * 512, (linux_first + linux_count) * 512)
        assert now[span] == before[span], f"{name}: the Linux partition was written"
        if name == "MIND LOG":
            read = subprocess.run(["mtype", "-i", f"{disk}@@{log_first * 512}", f"::{log}"], check=True, capture_output=True, env=MTOOLS_ENV).stdout
            require(read.decode(errors="replace"), "GPT-LOG-PARTITION-CHECK")
            assert log == "boot0155.log", log
            listed = subprocess.run(["mdir", "-b", "-i", f"{disk}@@{log_first * 512}", "::"], check=True, capture_output=True, text=True, env=MTOOLS_ENV).stdout.lower()
            left = set(re.findall(r"hw\d{4}\.txt|hw12\.txt", listed))
            assert left == {*reports[0], "hw12.txt", "hw0155.txt"}, (sorted(left), reports)
            shown.append(f"named MIND LOG: window 3, log: mounted, {log} written and read on the host, the {len(reports[1])} expired hardware "
                         f"reports behind {len(reports[0])} current ones gone (000-KRN-0423)")
        else:
            span = slice(log_first * 512, (log_first + log_count) * 512)
            assert now[span] == before[span], f"{name}: the partition not named MIND LOG was written"
            shown.append(f"named {name}: no window, no log:, not written")
    print(f"PASS ({args.arch}): a GPT boot disk beside a Linux partition (211-KRN-0256): the log partition {'; '.join(shown)}; "
          "the Linux partition, the tables and the backup never written", flush=True)


def _blank(image, lba):
    with Path(image).open("r+b") as f:
        f.seek(lba * 512)
        f.write(bytes(512))


def slots_check(args, work):
    """351-UPD-0016: the same build packed as `make_usb_image.py --slots --channel --keys` packs it, with a channel of
    release 1 naming its manifest, signed with the public test release key under the test key file (351-UPD-0026): it
    boots from slot A,
    vfs_server's update zone is slot B, and the updater knows the running version."""
    payloads = read_payloads(ROOT / ARCHES[args.arch]["root"], args.arch)
    expires = (datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(days=30)).strftime("%Y-%m-%dT%H:%M:%SZ")
    body = release_tool.channel_bytes("stable", 1, 1, expires, {args.arch: hashlib.sha256(payloads["MANIFEST"]).hexdigest()})
    channel = body + release_tool.signature_lines(body, [release_tool.TEST_RELEASE_SEED])
    image = work / "slots.img"
    pack(slots(payloads, args.arch, channel, release_tool.test_keys_file()), image, find_qemu_img(os.environ.get("QEMU_IMG")), args.arch)
    x86 = args.arch == "x86_64"
    vm = VM(args, qemu_path(image, args.qemu), usb=True, snapshot=False, extra=("-no-shutdown",) if x86 else ())
    try:
        require(vm.log.replace("\r", ""), "BOOT: SLOT A LOADED\n")
        require(vm.service_logs("vfs_server", "UPDATE ZONE"), "[VFS] UPDATE ZONE: MIND/B AND THE BOOT RECORDS, FOR THE UPDATER'S BADGE")
        require(vm.service_logs("updater", "[UPDATER] SLOT A"), "[UPDATER] SLOT A, VERSION 1; THE NEWER RECORD: SLOT A CONFIRMED")
        # 351-UPD-0023: the applications are packed into slot A with the services, and the loader opens them there.
        require(vm.service_logs("loader", "[LOADER] APPLICATIONS FROM"), "[LOADER] APPLICATIONS FROM MIND/A/")
        # 109-KRN-0117: the updater read the channel through a parser of its own, started with its loader client, which
        # carries BADGE_HELPERS_ONLY (1); the parser ended with the check, so the shared parse service runs alone.
        real = vm.services()
        servers = {int(ep): int(server) for ep, server in re.findall(r"^EP=(\d+) .*SERVER=(\d+)", vm.command("endpoints", raw=True), re.M)}
        held = re.search(r"^SLOT=5 GEN=\d+ KIND=1 .*BADGE=1 EP=(\d+)", vm.command(f"stat caps {real['updater']}", raw=True), re.M)
        assert held and servers.get(int(held[1])) == real["loader"], held
        for _ in range(20):
            parsers = len(re.findall(r"^\d+ parse ", vm.command("ps", raw=True), re.M))
            if parsers == 1:
                break
            time.sleep(.25)
        assert parsers == 1, parsers
        # 351-APP-0088: files reads the kernel from the slot that booted, whole; the root has none.
        pid = int(re.search(r"PID=(\d+) NAME=files BACKGROUND", vm.command("run files &"))[1])
        # Until its last line, not for a count of looks: after the start the block store, the report and the updater read
        # the same stick, and the kernel's 792 KiB took 2 to 9 s here, past 10 on a loaded machine (000-DRV-0188).
        output, until = "", time.monotonic() + 60
        while "[FILES] DONE" not in output and time.monotonic() < until:
            output += vm.command(f"logs {pid}")
            time.sleep(.2)
        # The path names the slot; the line's end may come in the next `logs`, which drains as the output arrives.
        size = len(payloads["kernel.elf"])
        require(output, f"READ MIND/A/kernel.elf {size}/{size} BYTES MAGIC=7F454C46")
        vm.command(f"kill {pid}")
        assert "PANIC" not in vm.log, vm.log[-2000:]
        if x86:
            vm.hmp("system_powerdown")
            deadline = time.monotonic() + 90
            while vm.qmp("query-status")["status"] != "shutdown":
                assert time.monotonic() < deadline, vm.log[-3000:]
                time.sleep(.5)
    finally:
        vm.close()
        log = Path(tempfile.gettempdir()) / f"mind-core-usb-slots{'' if args.arch == 'x86_64' else '-' + args.arch}.log"
        log.write_text(vm.log)
    if x86:
        powered_off(image)
    print(f"PASS ({args.arch}): the image packed with slots boots from slot A; the update zone is slot B; the updater reads "
          "the running version from the release channel kept in slot A; its applications run from slot A; files reads slot A's kernel whole", flush=True)


def gone_on_ehci_check(args, work):
    """211-DRV-0021: the boot stick unplugged from an EHCI controller, whose QEMU model never ends a transfer to a device that
    is gone: usb_host ends it itself and removes the device at once, so a program on the stick is refused as soon as on xHCI
    (`unplugged`), not after 40 s; the stick plugged in again is read as before."""
    stick = work / "stick-on-ehci.img"
    shutil.copyfile(args.image, stick)
    path = qemu_path(stick, args.qemu)
    vm = VM(args, path, raw=True, snapshot=False, drive=",if=none,id=usbdisk", extra=(
        "-device", "usb-ehci,id=ehci", "-device", "usb-storage,drive=usbdisk,bus=ehci.0,bootindex=1,id=usbstick"))
    try:
        require(vm.command("dmesg -s vfs_server", raw=True), "[VFS] MOUNTED FAT16 FROM USB")
        assert vm.hmp("device_del usbstick").strip() == ""
        # Under the 30 s one transfer waited before; each client whose request stands before the shell's costs CLAIM_WAIT.
        started = time.monotonic()
        require(vm.command("run memmap", timeout=25), "CANNOT READ THE PROGRAM")
        took = time.monotonic() - started
        host = vm.service_logs("usb_host", "DEVICE 1 GONE").replace("\r", "")
        assert re.search(r"\[USB\] EHCI 0 PORT \d+: DISCONNECTED .*\n\[USB\] EHCI 0 DEVICE 1 GONE\n", host), host[-2000:]
        # Not removed at once, the stick was claimed again and passed for one that is back: 10 s more.
        vfs = vm.service_logs("vfs_server", "DRIVE DOES NOT ANSWER")
        assert "ANSWERED NOT FOUND" not in vfs, vfs[-1500:]
        for command in (f"drive_add 0 if=none,id=usbagain,format=raw,file={path}", "device_add usb-storage,drive=usbagain,bus=ehci.0,id=again"):
            answer = vm.hmp(command)
            assert answer.strip() in ("", "OK"), (command, answer)
        for _ in range(40):  # vfs_server asks the drive again after its quiet time
            time.sleep(2)
            if "NAME=memmap" in vm.command("run memmap &"):
                break
        else:
            raise AssertionError("memmap does not start after the stick is plugged in again")
        require(vm.service_logs("vfs_server", "DRIVE ANSWERS AGAIN"), "DRIVE ANSWERS AGAIN WITH THE SAME MEDIUM")
    finally:
        vm.close()
        (Path(tempfile.gettempdir()) / "mind-core-usb-ehci-gone.log").write_text(vm.log)
    print(f"PASS ({args.arch}): the boot stick unplugged from an EHCI controller: run memmap refused in {took:.1f} s; plugged in again, it runs (211-DRV-0021)", flush=True)


def powered_off(image):
    """100005-KRN-0459, after the power button: init writes the volumes a second time just before vfs_server stops, so the
    saved log holds the stops of the services before it, loader's the last of them, and both FAT volumes are clean."""
    entries, _ = partitions(image)
    for _, _, first, count in entries[:2]:
        fsck_volume(image, first, count)
    saved = subprocess.run(["mtype", "-i", f"{image}@@{entries[1][2] * 512}", "::boot0001.log"], check=True, capture_output=True, env=MTOOLS_ENV).stdout.decode(errors="replace")
    require(saved, "[INIT] TURNING OFF THE MACHINE")
    require(saved, "[INIT] STOPPED loader PID=")
    print("PASS (x86_64): the power button (100005-KRN-0459): the saved log holds the stops of the services before "
          "vfs_server's, and the boot and log volumes are clean", flush=True)


def saved_line(vm, name, text):
    """The record `logger text` left in log:name, read whole through a pipe: `cat` shows a file's first 16 KiB on the
    screen, and a boot on a loaded host logs more before it, its compositor's frame lines among them (000-KRN-0293, as
    000-KRN-0254 found for the debug mode's check). Waited for, as the journal saves within its 2 s."""
    for _ in range(20):
        saved = vm.command(f"cat log:{name} | grep {text}", raw=True)
        if re.search(rf"^\[ *\d+\.\d+\] .*(?<![\w-]){re.escape(text)}\b", saved.replace("\r", ""), re.M):
            return saved
        time.sleep(.5)
    raise AssertionError((text, saved[-2000:]))


def debug_mode(vm, name):
    # 211-KRN-0053: with log:debug.txt the loader gives programs a log client, so what uptime prints reaches this boot's
    # log file; without it, a program's lines stay on its console.
    require(vm.command("run uptime"), "up ")
    require(vm.command("write log:debug.txt on"), "WROTE")
    require(vm.command("run uptime"), "up ")
    require(vm.command("sync"), "OK")  # ordinary records wait up to 30 s; a flush saves them (211-KRN-0223)
    # Read whole through a pipe: `cat` shows a file's first 16 KiB on the screen, and a slow boot's log is longer (000-KRN-0254).
    for _ in range(20):
        saved = vm.command(f"cat log:{name} | grep uptime", raw=True)
        if re.search(r"uptime\(\d+\) up \d", saved):
            break
        time.sleep(.5)
    assert re.search(r"uptime\(\d+\) up \d", saved), saved[-1500:]
    assert len(re.findall(r"uptime\(\d+\) up \d", saved)) == 1, "only the run in debug mode is logged"
    require(vm.command(f"cat log:{name} | grep DEBUG", raw=True), "DEBUG MODE ON (log:debug.txt)")
    # A program that asks for the log keeps the shell's client, which reads: dmesg still shows the system log.
    require(vm.command("dmesg -s loader"), "[LOADER] DEBUG MODE ON")
    require(vm.command("rm log:debug.txt"), "OK")


# 211-KRN-0050: a program on a disk that is gone is refused within 15 s; the harness's own 8 s fell short on a loaded lane (000-KRN-0254).
REFUSED_WAIT = 15
# usb_storage's wait for a device that does not answer: CLAIM_TRIES (20) claims, Claims::pause (100 ms) apart.
CLAIM_WAIT = 1.9
# A stick usb_host set up this long before usb_storage gave up was there for its last claims (000-DRV-0134).
SET_UP_SLACK = .5


def unplugged(vm, booted, name):
    # 211-KRN-0050: with the boot disk unplugged, a program on it is refused soon, with the reason, and the shell answers;
    # plugged in again, programs start again. memmap was not run before, so none of it is in vfs_server's cache.
    # Only the shell's built-in commands from here until the disk is back: dmesg is a program on the disk.
    vm.hmp("device_del usbstick")
    require(vm.service_logs("usb_host", "DISCONNECTED"), "DISCONNECTED")
    times = []
    refused(vm, times)
    require(vm.command("ps"), "shell")
    require(vm.service_logs("vfs_server", "DRIVE DOES NOT ANSWER"), "DRIVE DOES NOT ANSWER")
    print(f"unplugged: run memmap refused in {times[0]:.1f} s")
    vm.hmp(f"drive_add 0 if=none,id=usbdisk2,format=raw,file={booted}")
    vm.hmp("device_add usb-storage,drive=usbdisk2,id=usbstick")
    for _ in range(40):  # vfs_server asks the drive again after its quiet time
        time.sleep(2)
        if "NAME=memmap" in vm.command("run memmap &"):
            break
    else:
        raise AssertionError("memmap does not start after the disk is plugged in again")
    require(vm.service_logs("vfs_server", "DRIVE ANSWERS AGAIN"), "DRIVE ANSWERS AGAIN")
    # 000-DRV-0058: the stick came back enumerated again, so usb_storage ran nothing on it and ended; init started it again
    # and set the windows again over the same partitions, and vfs_server found the same medium.
    came_back(vm, 1)
    require(vm.command("sync"), "OK")
    # The records of the time without the disk reach this boot's log once it is back (the journal kept them). Read
    # whole through a pipe: `cat` shows a file's first 16 KiB on the screen, and by now this boot's log is longer.
    for _ in range(40):
        saved = vm.command(f"cat log:{name} | grep DRIVE", raw=True)
        if "DRIVE ANSWERS AGAIN" in saved:
            break
        time.sleep(1)
    require(saved, "DRIVE DOES NOT ANSWER")
    # The journal leaves the log volume marked dirty between its saves (211-KRN-0223): a flush marks it clean, as
    # before a stick is taken out; the image is read on the host as this leaves it.
    require(vm.command("sync"), "OK")
    # 000-DRV-0058: the same stick out and in again at once, so that vfs_server asks nothing of it meanwhile (QEMU lets
    # go of a USB drive just after device_del). The next request finds it enumerated again, not gone: usb_storage runs nothing
    # on it and ends, init starts it again, and a file written before reads back as it was.
    before = vm.command("dmesg -s usb_storage", raw=True).splitlines()
    host_before = vm.command("dmesg -s usb_host", raw=True).splitlines()
    # Not paced as typed (000-DRV-0134): at hmp's 10 ms a byte the stick stayed out over 2 s, past usb_storage's wait.
    started = time.monotonic()
    answer = vm.qmp("human-monitor-command", **{"command-line": "device_del usbstick"})
    assert answer.strip() == "", ("device_del usbstick", answer)
    while any(drive["device"] == "usbdisk2" for drive in vm.qmp("query-block")):  # QEMU lets go of the file ~60 ms later
        assert time.monotonic() - started < 10, "QEMU kept the stick's drive after device_del"
        time.sleep(.005)
    for command in (f"drive_add 0 if=none,id=usbdisk4,format=raw,file={booted}", "device_add usb-storage,drive=usbdisk4,id=usbstick4"):
        answer = vm.qmp("human-monitor-command", **{"command-line": command})
        assert answer.strip() in ("", "OK"), (command, answer)
    swapped = time.monotonic() - started
    require(vm.service_logs("usb_host", "SUPER SPEED"), "SUPER SPEED")
    for _ in range(40):
        if "NAME=memmap" in vm.command("run memmap &"):
            break
        time.sleep(2)
    else:
        raise AssertionError("memmap does not start after the same stick was put back")
    came_back(vm, 2)
    swap = [line for line in vm.command("dmesg -s usb_storage", raw=True).splitlines() if line not in before]
    assert any("NO ANSWER TO" in line for line in swap), swap
    gone = [line for line in swap if line.endswith("[USB] STORAGE: THE DEVICE IS GONE")]
    if gone:  # only when the stick stayed out past usb_storage's wait (000-DRV-0134)
        gone_while_out(swap, gone, [line for line in vm.command("dmesg -s usb_host", raw=True).splitlines() if line not in host_before], swapped)
    require(vm.command("cat log:note.txt"), "written on MIND CORE")
    print(f"the same stick out and in: swapped in {swapped:.3f} s on the host; {'gone, then back' if gone else 'never gone'}", flush=True)
    # 000-DRV-0058: a copy of the stick one MiB longer swapped in at once: another capacity is not used at all, as
    # before, while vfs_server checks a medium only after it saw the drive not answer. No restart; nothing written.
    longer = booted.with_name(booted.stem + "-longer" + booted.suffix)
    shutil.copyfile(booted, longer)
    with longer.open("ab") as f:
        f.write(bytes(1 << 20))
    longer_sectors, longer_before = longer.stat().st_size // 512, hashlib.sha256(longer.read_bytes()).hexdigest()
    # The copy goes in before the stick comes out, so the request that finds the stick gone finds the copy set up: a
    # request between them found neither in usb_storage's 2 s of claims, which then names no other medium (000-KRN-0254).
    for command in (f"drive_add 0 if=none,id=usbdisk5,format=raw,file={longer}", "device_add usb-storage,drive=usbdisk5,id=usbstick5"):
        answer = vm.hmp(command)
        assert answer.strip() in ("", "OK"), (command, answer)
    require(vm.service_logs("usb_host", "SUPER SPEED"), "SUPER SPEED")
    # Flushed before it goes out, as above: a journal save since the last flush left it marked dirty on a loaded host (000-DRV-0134).
    require(vm.command("sync"), "OK")
    answer = vm.hmp("device_del usbstick4")
    assert answer.strip() in ("", "OK"), ("device_del usbstick4", answer)
    require(vm.service_logs("usb_host", "DISCONNECTED"), "DISCONNECTED")
    # usb_storage meets the copy at a request that reads; vfs_server, which compares the medium before it asks again
    # (000-KRN-0085), sends one only after its wait, so the program is asked for until the copy is met.
    usb = ""
    for _ in range(15):
        refused(vm, times)
        usb += vm.service_logs("usb_storage")
        if "IS NOT USED" in usb:
            break
        time.sleep(2)
    require(usb, f"[USB] STORAGE: ANOTHER MEDIUM ({longer_sectors} SECTORS) IS NOT USED")
    assert "usb_storage" not in vm.service_logs("init"), "no restart for another capacity"
    # 000-KRN-0079: another medium in its place, as a stick rewritten with another build elsewhere and put back: the
    # same partition table and disk signature, another commit in the boot manifests. vfs_server, which saw the drive
    # not answer, finds it is not the stick it mounted: nothing it cached is written to it, its volumes fail. The new
    # stick gets another device ID: QEMU may not have let go of the old one yet.
    vm.hmp("device_del usbstick5")
    require(vm.service_logs("usb_host", "DISCONNECTED"), "DISCONNECTED")
    # A device gone may answer "not found" at once: vfs_server says it does not answer once that lasts 10 s.
    log = ""
    for _ in range(20):
        refused(vm, times)
        log += vm.service_logs("vfs_server")
        if "DRIVE DOES NOT ANSWER" in log:
            break
        time.sleep(1)
    require(log, "DRIVE DOES NOT ANSWER")
    other = another_manifest(booted, "-other")
    before = hashlib.sha256(other.read_bytes()).hexdigest()
    for command in (f"drive_add 0 if=none,id=usbdisk3,format=raw,file={other}", "device_add usb-storage,drive=usbdisk3,id=usbstick3"):
        answer = vm.hmp(command)
        assert answer.strip() in ("", "OK"), (command, answer)
    require(vm.service_logs("usb_host", "SUPER SPEED"), "SUPER SPEED")
    for _ in range(40):  # vfs_server asks the drive again after its quiet time
        time.sleep(2)
        vm.command("ls log:", raw=True)
        log = vm.service_logs("vfs_server")
        if "ANOTHER MEDIUM" in log:
            break
    require(log, "CAME BACK WITH ANOTHER MEDIUM")
    refused(vm, times)
    vm.command("sync")
    time.sleep(3)
    assert hashlib.sha256(other.read_bytes()).hexdigest() == before, "the old volumes wrote to another medium"
    assert hashlib.sha256(longer.read_bytes()).hexdigest() == longer_before, "a medium of another capacity was written"
    other.unlink()
    longer.unlink()
    print(f"unplugged: run memmap refused in {', '.join(f'{t:.1f}' for t in times)} s, the slowest {max(times):.1f} s (the limit {REFUSED_WAIT} s)")


def refused(vm, times):
    # `run memmap` refused for its disk within 211-KRN-0050's limit; how long it took goes into `times`.
    started = time.monotonic()
    require(vm.command("run memmap", timeout=REFUSED_WAIT), "CANNOT READ THE PROGRAM")
    times.append(time.monotonic() - started)


def gone_while_out(swap, gone, host, swapped):
    # 000-DRV-0134: "gone" in the swap is right only after usb_storage's whole wait, the stick set up as it gave up, then back.
    at = lambda line: float(re.search(r"^\s*\[ *(\d+\.\d+)\]", line)[1])
    asked = next(line for line in swap if "NO ANSWER TO" in line)
    back = next((line for line in swap if "A DEVICE CAME BACK, ENUMERATED AGAIN" in line), None)
    ready = next((line for line in host if re.search(r"ON PORT \S+ \(SUPER SPEED\)", line)), None)
    order = len(gone) == 1 and back and ready and swap.index(asked) < swap.index(gone[0]) < swap.index(back)
    assert order, ("not one gone between the request and the return", swapped, swap, host)
    waited, out = at(gone[0]) - at(asked), at(ready) - at(asked)
    assert waited >= CLAIM_WAIT, (f"usb_storage gave up {waited:.3f} s after the request, before its whole wait", swapped, swap)
    assert out >= waited - SET_UP_SLACK, (f"usb_host set the stick up {out:.3f} s after the request, usb_storage gave up at {waited:.3f} s", swapped, swap, host)
    print(f"the same stick out and in: a request while it was out; usb_storage gave up after {waited:.3f} s, usb_host set the "
          f"stick up {out:.3f} s after the request, and the next request found it back", flush=True)


def another_manifest(image, name):
    # A copy of `image` with another commit in its boot manifests: its partition table and sector 0 are the stick's.
    other = image.with_name(image.stem + name + image.suffix)
    data = bytearray(image.read_bytes())
    manifests = [m for m in re.finditer(rb"MIND-MANIFEST \d+\nkey [0-9a-f]{16}\ncommit ", data) if m.start() % 512 == 0]
    assert manifests, "no boot manifest found in the image"
    for m in manifests:
        data[m.end()] = ord("0") if data[m.end()] != ord("0") else ord("1")
    other.write_bytes(data)
    assert other.read_bytes()[:512] == image.read_bytes()[:512], "the copy keeps the stick's sector 0"
    return other


def came_back(vm, times):
    # usb_storage saw the stick come back `times` times in all, ran nothing on it, and ended for init to start it again
    # (000-DRV-0058); init set the store's and vfs_server's windows again only over the partitions they had.
    init = vm.service_logs("init", "usb_storage RESTARTED")
    require(init, "[INIT] usb_storage RESTARTED PID=")
    require(init, "[INIT] usb_storage: WINDOW 1 SET AGAIN FOR THE BLOCK STORE (PARTITION 3)")
    for window, number in ((2, 1), (3, 2)):
        require(init, f"[INIT] usb_storage: WINDOW {window} SET AGAIN FOR VFS_SERVER (PARTITION {number})")
    usb = vm.command("dmesg -s usb_storage", raw=True)
    assert usb.count("[USB] STORAGE: A DEVICE CAME BACK, ENUMERATED AGAIN") == times, usb[-3000:]
    assert usb.count("[BLOCK] THE MEDIUM WENT AWAY AND CAME BACK") == times, usb[-3000:]
    assert "QUARANTINED" not in init and "THE DEVICE IS BACK" not in usb, (init, usb[-3000:])


def run(args, booted):
    vm = VM(args, qemu_path(booted, args.qemu), usb=True, snapshot=False)
    try:
        # The baseline once the boot has settled (on aarch64 a service still frees memory of its start a moment later).
        baseline = heap_used(vm)
        for _ in range(10):
            time.sleep(1)
            if heap_used(vm) == baseline:
                break
            baseline = heap_used(vm)
        cpus = vm.command("cpus")
        assert cpus.count("ONLINE=true") == args.cpus, cpus
        # By a mask: the shell's list holds 64 programs and aarch64's image with fixtures has 73, so a plain list drops 9 in
        # the order vvfat read the host's directory (000-KRN-0336; the shell's bound is APP's, issues/requests-APP.md).
        listing = vm.command("list app*,*clock")
        require(listing, "PROGRAMS ON DISK MATCHING app*,*clock (4):")
        for name in ["app", "app2", "clock", "dzen-clock"]:
            require(listing, f"  {name} ")
        for pid, name in enumerate(["app", "app2", "clock", "dzen-clock"], 1):
            require(vm.command(f"run {name} &"), f"PID={pid} NAME={name} BACKGROUND")
        first = task_rows(vm)
        time.sleep(1.2)  # a clock wakes when its second changes (000-APP-0012)
        second = task_rows(vm)
        assert set(second) == {1, 2, 3, 4}, second
        assert all(int(second[p][-1]) > int(first[p][-1]) for p in second), (first, second)
        require(vm.command("logs 2"), "PRIVATE HEAP SPRITE READY")
        require(vm.command("logs 3"), "[CLOCK]")
        require(vm.command("logs 4"), "[DZEN-CLOCK]")
        vm.send("fg 2\n")
        vm.expect("FOREGROUND PID=2")
        vm.send("\x1b\n")
        vm.expect("PID=2 EXITED. SHELL RESUMED.")
        time.sleep(.1); vm.collect(); vm.output = ""
        for pid in [1, 3, 4]:
            require(vm.command(f"kill {pid}"), f"KILLED PID={pid}")
        for _ in range(20):  # the kernel reclaims a killed task's memory as other suites wait for it
            if heap_used(vm) == baseline:
                break
            time.sleep(.1)
        assert heap_used(vm) == baseline, (heap_used(vm), baseline)
        # Files are read from the same USB drive: xHCI -> usb_host -> usb_storage -> vfs_server (issue 164).
        require(vm.service_logs("usb_host", "SUPER SPEED"), "(SUPER SPEED)")
        usb = vm.service_logs("usb_storage", "[USB] MASS STORAGE: ")
        require(usb, "[USB] MASS STORAGE: ")
        require(vm.service_logs("vfs_server", "[VFS] MOUNTED FAT16 FROM USB"), "[VFS] MOUNTED FAT16 FROM USB")
        # 307-KRN-0177: the store on its own partition, window 1 of the usb_storage vfs_server reads its volumes from. Read
        # with `logs`, a built-in (`logs` drains, so usb_storage's window line is in the output read above): the PIDs the
        # next checks expect stay free.
        entries, signature = partitions(booted)
        _, _, store_first, store_count = entries[2]
        ready = vm.service_logs("blockstore", "[BLOCKSTORE] READY")
        require(usb + vm.service_logs("usb_storage"), f"[BLOCK] WINDOW 1 SET: {store_count} SECTORS FROM {store_first}")
        # 307-KRN-0229: vfs_server holds the boot and log partitions as windows 2 and 3 of the same driver, its slots 16 and
        # 17, written through (badges 5 and 7), and no client of the whole disk.
        windows = [(number, window, first, count) for (number, _, first, count), window in zip(entries[:2], (2, 3))]
        for number, window, first, count in windows:
            require(usb + vm.service_logs("usb_storage"), f"[BLOCK] WINDOW {window} SET: {count} SECTORS FROM {first}")
        real = vm.services()
        held = lambda name: re.findall(r"^SLOT=(\d+) GEN=\d+ KIND=1 .*BADGE=(\d+) EP=(\d+)", vm.command(f"stat caps {real[name]}", raw=True), re.M)
        stick = {ep for slot, _, ep in held("blockstore") if slot == "2"}
        assert len(stick) == 1, held("blockstore")
        vfs_held = sorted((int(slot), int(badge)) for slot, badge, ep in held("vfs_server") if ep in stick)
        assert vfs_held == [(16, 5), (17, 7)], vfs_held
        require(ready, f"SECTORS=1/{store_count} ")
        require(vm.command("run files &"), "PID=5 NAME=files BACKGROUND")
        files_check(vm, 5)
        vm.command("kill 5")
        assert "FAULT PID=" not in vm.command("faults")
        # init's lines from the system log: `logs` keeps the last 4096 bytes, and each service not started adds a line to them
        # (100006-KRN-0417). dmesg is a program, so not before the PIDs above were checked.
        init = vm.command("dmesg -s init", raw=True)
        require(init, "[INIT] usb_storage: MBR, 3 PARTITIONS")
        require(init, f"[INIT] usb_storage PARTITION 3: TYPE 7F, {store_count} SECTORS FROM {store_first}, PARTUUID {signature:08x}-03")
        require(init, f"[INIT] THE BLOCK STORE'S PARTITION: usb_storage PARTITION 3 (ITS TYPE AND SUPERBLOCK), {store_count} SECTORS FROM {store_first}, WINDOW 1")
        for number, window, first, count in windows:
            require(init, f"[INIT] usb_storage PARTITION {number}: WINDOW {window} FOR VFS_SERVER, {count} SECTORS FROM {first}")
        # The log partition (211-PRT-0006, 211-KRN-0019): mounted as log:, this boot's system log saved there.
        vfs = vm.command("dmesg -s vfs_server", raw=True)  # its buffered output was read above
        require(vfs, "[VFS] MOUNTED FAT16 AT LBA ")
        name = re.search(r"GOES TO LOG:(boot\d{4}\.log)", vfs)[1]
        require(vm.command("logger LOG-PARTITION-CHECK"), "LOGGED")
        require(vm.command("sync"), "OK")  # an ordinary record waits up to 30 s; a flush saves it (211-KRN-0223)
        require(vm.command(f"cat log:{name}", raw=True), "THE SYSTEM LOG OF ONE BOOT")
        saved_line(vm, name, "LOG-PARTITION-CHECK")
        require(vm.command("write log:note.txt written on MIND CORE"), "WROTE")
        log_tools_check(vm, name)
        require(vm.command("sync"), "OK")
        time.sleep(3)  # the journal's last save, flushed
        debug_mode(vm, name)
        unplugged(vm, booted, name)
    finally:
        vm.close()
        log = Path(tempfile.gettempdir()) / f"mind-core-usb-image{'' if args.arch == 'x86_64' else '-' + args.arch}.log"
        log.write_text(vm.log)
        print(f"QEMU log: {log}")
    # On the host, as any computer reads it: the boot log and the note on a clean FAT16 volume.
    with booted.open("rb") as image:
        mbr = image.read(512)
    assert mbr[466] == 0x0E, "the log partition"
    start = struct.unpack_from("<I", mbr, 470)[0]
    read = lambda file: subprocess.run(["mtype", "-i", f"{booted}@@{start * 512}", f"::{file}"], check=True, capture_output=True, env=MTOOLS_ENV).stdout
    require(read(name).decode(errors="replace"), "LOG-PARTITION-CHECK")
    assert read("note.txt") == b"written on MIND CORE\n", read("note.txt")
    # The hardware report (174-KRN-0038): this boot's beside its system log, and the firmware's ACPI tables.
    report = read(f"hw{name[4:8]}.txt").decode(errors="replace")
    for section in ("MIND CORE HARDWARE REPORT 1", "\nCPU\n", "Memory map (the firmware's)", "ACPI tables", "PCI functions", "The kernel's choices", "Kernel lines", "MIND CORE KERNEL: INIT STARTED"):
        assert section in report, (section, report[:2000])
    assert re.search(r"USB controller", report), report
    if args.arch == "x86_64":
        # 000-KRN-0081: the firmware's MTRRs and the PAT the kernel set, entry 1 write-combining for the framebuffer.
        assert re.search(r"\n  MTRR {14}\d+ variable ranges", report), report[:3000]
        require(report, "\n  PAT               0007040600070106\n")
        # 000-KRN-0220: each CPU's CR0 once it started, CD (bit 30) and NW (bit 29) clear: caching on.
        cr0 = re.search(r"\n  CR0 after start  ((?: [0-9A-F]{8})+)\n", report)
        assert cr0 and all(int(v, 16) & (3 << 29) == 0 for v in cr0[1].split()), report[:3000]
    # 550-KRN-0070: no function a driver was not granted masters the bus, bridges and display controllers aside.
    functions = re.findall(r"class ([0-9A-F]{6}) .*? command ([0-9A-F]{4}) status [0-9A-F]{4}(.*)", report)
    assert functions, report[:3000]
    masters = [(c, cmd, note) for c, cmd, note in functions if int(cmd, 16) & 4 and "granted" not in note and c[:2] not in ("03", "06")]
    assert not masters, masters
    for table in ("FACP", "DSDT", "APIC"):
        data = read(f"acpi/{table}.bin")
        assert data[:4] == table.encode() and len(data) == struct.unpack_from("<I", data, 4)[0], (table, len(data))
    assert read("acpi/RSDP.bin").startswith(b"RSD PTR ")
    fsck_volume(booted, start, LOG_SECTORS)
    # 307-KRN-0177: the store wrote its key into its own superblock, in place; the table and the boot volume are intact.
    entries, _ = partitions(booted)
    assert sector(booted, 0) == sector(args.image, 0), "the stick's table changed"
    superblock = sector(booted, entries[2][2])
    assert superblock.startswith(b"MIND-STO") and superblock != store_superblock(), "the store's key not in its superblock"
    fsck_volume(booted, entries[0][2], entries[0][3])
    print(f"PASS ({args.arch}): exact image contents; UEFI boot from USB RAW image; CPUs, all programs, private heap, fg/exit/kill/reclaim; "
          "VFS over xHCI USB mass storage through usb_host; the disk unplugged (a program refused with the reason, the shell answering) "
          "and plugged in again, the same stick out and in while unused, each return ending usb_storage for a fresh instance, one of another capacity not used, another medium in its place left untouched; the boot's system log, the hardware report, the ACPI tables and a file on the log partition, read on the host; "
          "log: in help, df, fsck and fm; the block store on the stick's partition 3, window 1 of the same drive, its key in its superblock, the boot volume clean; "
          "vfs_server's boot and log partitions as windows 2 and 3, no client of the whole stick")


def log_tools_check(vm, name):
    """The tools on log: (211-APP-0013): help, df and fsck name it; fm lists it and shows the boot log in its viewer."""
    require(vm.command("help ls"), "log: the boot disk's log partition")
    assert re.search(r"log:\s.*FAT16", vm.command("df")), vm.command("df")
    require(vm.command("fsck log:"), "clean")
    def keys(data, text):
        vm.send_bytes(data)
        return status_line(vm, text)
    vm.send("fm\n")
    status_line(vm, "[FM] READY")
    keys(b"\x1b[12;3~", "DIALOG=VOLUME")  # Alt+F2: A:, ram:, log: (no model disk here)
    keys(b"\x1b[B", "DIALOG=VOLUME")
    keys(b"\x1b[B", "DIALOG=VOLUME")
    keys(b"\r", "RIGHT=/log: BRIEF")
    line = keys(b"\t", "ACTIVE=R")
    for _ in range(8):
        if f"CURRENT={name} " in line:
            break
        line = keys(b"\x1b[B", "ACTIVE=R")
    require(line, f"CURRENT={name} ")
    keys(b"\x1bOR", "VIEW=1")  # F3
    time.sleep(.3)
    screen = screen_text(vm)
    vm.serial()
    assert any(canon("THE SYSTEM LOG OF ONE BOOT") in row for row in screen), screen
    keys(b"\x1b", "VIEW=0")
    vm.send_bytes(b"\x1b[21~")  # F10
    require(vm.expect("EXITED. SHELL RESUMED."), "[FM] DONE")
    time.sleep(.1); vm.collect(); vm.output = ""


if __name__ == "__main__":
    main()
