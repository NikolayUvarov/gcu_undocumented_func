"""Stop QEMU at the timer after running the complete handset translation probe at EL1."""
from pathlib import Path
import hashlib
import struct
import subprocess
import sys
import tempfile
import time
import zlib

import build


def exercise(work, code, dtb, base, outcome, *, dirty=False, translation_fault=False):
    image = work / "Image"
    tree = work / "tree"
    blob = bytearray(dtb)
    reg = blob.index(struct.pack(">II", 3, 16), blob.index(b"memory\0") + 7) + 12
    if blob[reg:reg + 16] != bytes(16):
        raise ValueError("memory placeholder")
    struct.pack_into(">QQ", blob, reg, 0x40000000, 0x10000000)
    tree.write_bytes(blob)
    image.write_bytes(code[:-1] + b"!" if dirty else code)
    socket = work / "debug"
    socket.unlink(missing_ok=True)
    stop = base + code.index(bytes.fromhex("01e03bd5"), 64, 512)
    root = base + len(code) - 65536
    script = work / "commands"
    script.write_text(f"""set confirm off
set architecture aarch64
target remote {socket}
set $x0 = 0x48000000
set $pc = {base:#x}
hbreak *{stop:#x}
""" + (f"""hbreak *{base + code.index(bytes.fromhex('002018d5')):#x}
continue
set {{unsigned long long}}{root + 3*4096 + (((root+4*4096)>>12)&511)*8:#x} = 0
""" if translation_fault else "") + f"""continue
printf "RESULT %lu %lu\\n", $pc, $x0
dump binary memory {work / 'after'} {root:#x} {root + 65536:#x}
disconnect
quit
""")
    with subprocess.Popen(["qemu-system-aarch64", "-machine", "virt,virtualization=off", "-cpu", "cortex-a53",
                           "-m", "256M", "-smp", "1", "-accel", "tcg", "-nodefaults", "-display", "none",
                           "-S", "-gdb", f"unix:{socket},server=on,wait=off", "-no-reboot",
                           "-device", f"loader,file={image},addr={base:#x},force-raw=on",
                           "-device", f"loader,file={tree},addr=0x48000000,force-raw=on"]) as guest:
        try:
            deadline = time.monotonic() + 5
            while not socket.exists():
                if guest.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("guest unavailable")
                time.sleep(.02)
            log = subprocess.check_output(["gdb-multiarch", "-nx", "-batch", "-x", script],
                                          text=True, timeout=10, stderr=subprocess.STDOUT)
            if f"RESULT {stop} {outcome}" not in log.splitlines():
                raise RuntimeError(log)
            if (work / "after").read_bytes() != bytes(65535) + (b"!" if dirty else b"\0"):
                raise RuntimeError("unexpected scratch contents")
            print(f"EL1 at {base:#x}, return {outcome}, workspace checked")
        except subprocess.CalledProcessError as ex:
            print(ex.stdout)
            raise
        finally:
            if guest.poll() is None:
                guest.kill()


def main(image, digest, mode="--translation"):
    if mode not in ("--translation", "--compare"):
        raise ValueError("unexpected mode")
    compare = mode == "--compare"
    payload = Path(image).read_bytes()
    if hashlib.sha256(payload).hexdigest() != digest:
        raise ValueError("unexpected image")
    reader = zlib.decompressobj(31)
    code = reader.decompress(payload[4096:4096 + struct.unpack_from("<I", payload, 8)[0]])
    if not reader.eof or code != build.handoff_image(True, True, True, translation=not compare, compare=compare) or build.wrap(code, True) != payload:
        raise ValueError("unexpected payload")
    with tempfile.TemporaryDirectory() as tmp:
        def check(base, result, **kw):
            exercise(Path(tmp), code, reader.unused_data, base, result, **kw)
        check(0x40480000, 12)
        check(0x44280000, 12)
        check(0x40480000, 24, dirty=True)
        if compare:
            return
        check(0x401ff000, 36)
        check(0x40480000, 48, translation_fault=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
