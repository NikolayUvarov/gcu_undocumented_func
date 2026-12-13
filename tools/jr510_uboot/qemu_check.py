#!/usr/bin/env python3
"""Runs the JR510 U-Boot in QEMU virt at EL2 on a Cortex-A55 and saves its screen as a PNG (100005-MOB-0027).

QEMU's RAM (4 GiB from 0x40000000) holds the phone's DRAM addresses, so the framebuffer at 0xA0000000 is plain RAM.
The phone's registers (0x2xxxxxxx, 0x3xxxxxxx) fall in virt's empty PCIe window: they read as all ones and take no
writes, so the PMIC, the keys and the SD host fail there, as expected. With --dtb (a phone's tree, such as the stock
one), QEMU passes that tree in x0 as the bootloader does; without it, QEMU's own. With --ramdisk FILE@ADDR the file
is put in RAM at ADDR and the tree's /chosen names it (linux,initrd-start/end), as the phone's bootloader does with
vendor_boot's ramdisk (100005-MOB-0029). Evidence for QEMU only (MC-12.1).
"""
import argparse
import pathlib
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zlib

FB, W, H, STRIDE = 0xA0000000, 720, 1650, 2880


def png(path, raw):
    """XRGB8888 rows to an RGB PNG."""
    rows = b"".join(b"\0" + bytes(c for x in range(W) for c in (raw[y * STRIDE + x * 4 + 2], raw[y * STRIDE + x * 4 + 1],
                                                                 raw[y * STRIDE + x * 4])) for y in range(H))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) +
                     chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b""))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("uboot", help="u-boot.bin")
    ap.add_argument("--dtb", help="the tree QEMU passes in x0")
    ap.add_argument("--ramdisk", help="FILE@ADDR: a ramdisk at ADDR, named in the tree's /chosen (needs --dtb, fdtput)")
    ap.add_argument("--load", action="append", default=[], help="FILE@ADDR: a file put in RAM at ADDR (repeatable)")
    ap.add_argument("--seconds", type=float, default=12)
    ap.add_argument("--png", default="jr510-uboot-qemu.png")
    args = ap.parse_args()
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    cmd = ["qemu-system-aarch64", "-M", "virt,virtualization=on", "-cpu", "cortex-a55", "-m", "4096", "-nographic",
           "-monitor", f"tcp:127.0.0.1:{port},server,nowait", "-serial", "null", "-kernel", args.uboot]
    work = tempfile.TemporaryDirectory(prefix="jr510-qemu-")
    dtb = args.dtb
    if args.ramdisk:
        path, addr = args.ramdisk.rsplit("@", 1)
        addr = int(addr, 0)
        size = pathlib.Path(path).stat().st_size
        if not dtb:
            sys.exit("--ramdisk needs --dtb")
        # dtc from PATH, else the one U-Boot's build made: the tree as text, the two properties added to /chosen.
        dtc = shutil.which("dtc") or str(pathlib.Path.home() / ".cache/mind/jr510-uboot/build/scripts/dtc/dtc")
        text = subprocess.run([dtc, "-q", "-I", "dtb", "-O", "dts", dtb], check=True, capture_output=True, text=True).stdout
        props = "".join(f"\t\t{n} = <0x{v >> 32:x} 0x{v & 0xFFFFFFFF:x}>;\n" for n, v in
                        (("linux,initrd-start", addr), ("linux,initrd-end", addr + size)))
        if "\n\tchosen {\n" not in text:
            sys.exit("the tree has no /chosen")
        text = text.replace("\n\tchosen {\n", "\n\tchosen {\n" + props, 1)
        dtb = str(pathlib.Path(work.name) / "tree.dtb")
        subprocess.run([dtc, "-q", "-I", "dts", "-O", "dtb", "-o", dtb], input=text, check=True, text=True)
        cmd += ["-device", f"loader,file={path},addr={addr:#x},force-raw=on"]
    for item in args.load:
        path, addr = item.rsplit("@", 1)
        cmd += ["-device", f"loader,file={path},addr={int(addr, 0):#x},force-raw=on"]
    if dtb:
        cmd += ["-dtb", dtb]
    q = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    out = pathlib.Path(args.png).resolve()
    raw_path = out.with_suffix(".raw")
    try:
        time.sleep(args.seconds)
        mon = socket.socket()
        for _ in range(50):
            try:
                mon.connect(("127.0.0.1", port))
                break
            except OSError:
                time.sleep(0.1)
        mon.settimeout(30)

        def prompt():
            got = b""
            while not got.endswith(b"(qemu) "):
                chunk = mon.recv(4096)
                if not chunk:
                    break
                got += chunk
            return got.decode(errors="replace")

        prompt()
        # The file name is quoted: unquoted, "/tmp/..." parses as a division of the size.
        mon.sendall(f'pmemsave {FB:#x} {STRIDE * H} "{raw_path}"\n'.encode())
        prompt()
        mon.sendall(b"info registers\n")
        regs = prompt()
        mon.close()
    finally:
        q.kill()
        q.wait()
    raw = raw_path.read_bytes()
    raw_path.unlink()
    png(out, raw)
    el2 = "EL2h" in regs
    lit = sum(1 for i in range(0, len(raw), 4 * 97) if raw[i:i + 3] != b"\0\0\0")
    print(f"{out}: {lit} sampled pixels lit; the CPU {'at EL2' if el2 else 'NOT at EL2'}")
    sys.exit(0 if el2 and lit > 100 else 1)


if __name__ == "__main__":
    main()
