#!/usr/bin/env python3
"""Fetch/check the POCO C40's touch firmware (nvt_ts, 100005-DRV-0145) into the ignored personal firmware store.

The NT36525B keeps no firmware: Xiaomi's driver writes novatek_ts_fw_lv.bin into it at each start. The file is Xiaomi's
and Novatek's and is not redistributable, so it never enters the repository or an image (AGENTS.md, section 3). Its
source is the phone's own build, MIUI V13.0.17.0.RGFRUXM: the vendor_boot partition of the OTA package on Xiaomi's CDN,
read by HTTP ranges from its payload.bin (about 40 MB of 2.6 GB) and checked against the payload's manifest and the pin
below; or, with --vendor-boot, vendor_boot.img of the same build's fastboot package. The vendor ramdisk (LZ4, legacy
frames) holds the files at system/etc/firmware/. scripts/proprietary.sh copies them to a disk's data/firmware/novatek/.
"""

import argparse
import bz2
import hashlib
import lzma
import os
import struct
import sys
import tempfile
import urllib.request
from pathlib import Path

STORE = Path(__file__).resolve().parents[2] / "proprietary/firmware/novatek"
OTA_URL = ("https://cdnorg.d.miui.com/V13.0.17.0.RGFRUXM/"
           "miui_FROSTRUGlobal_V13.0.17.0.RGFRUXM_d1fa23bb88_11.0.zip")
# vendor_boot of V13.0.17.0.RGFRUXM, as the fastboot package's images/vendor_boot.img (MD5 of the package
# f27c240ddb8077e74311957407fa63a1, Xiaomi's) and the OTA's payload give it.
VENDOR_BOOT_SHA256 = "4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8"
# (name in the store, path in the vendor ramdisk, size, SHA-256), read from that vendor_boot on 2026-12-12.
ASSETS = (
    ("novatek_ts_fw_lv.bin", "system/etc/firmware/novatek_ts_fw_lv.bin", 118784,
     "7eee0b71d8733fc84d1ae7a4385b401711e09337410c688af21b07de1375b08e"),
    ("novatek_ts_fw.bin", "system/etc/firmware/novatek_ts_fw.bin", 118784,
     "6bca0caa5a345f783672a05367549a4d4c5df1ec1eadd7fbfb12202d64f47159"),
)
USER_AGENT = "curl/8"


def get_range(url, offset, length):
    request = urllib.request.Request(url, headers={"Range": f"bytes={offset}-{offset + length - 1}", "User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=120) as response:
        data = response.read()
    if len(data) != length:
        raise ValueError(f"range {offset}+{length}: {len(data)} bytes")
    return data


def varint(data, i):
    value = shift = 0
    while True:
        byte = data[i]
        i += 1
        value |= (byte & 0x7F) << shift
        shift += 7
        if byte < 0x80:
            return value, i


def fields(data):
    """A protobuf message's (field, value) pairs, as update_metadata.proto's DeltaArchiveManifest encodes them."""
    i = 0
    while i < len(data):
        key, i = varint(data, i)
        number, kind = key >> 3, key & 7
        if kind == 0:
            value, i = varint(data, i)
        elif kind == 2:
            length, i = varint(data, i)
            value, i = data[i:i + length], i + length
        elif kind == 1:
            value, i = data[i:i + 8], i + 8
        elif kind == 5:
            value, i = data[i:i + 4], i + 4
        else:
            raise ValueError(f"protobuf wire type {kind}")
        yield number, value


def payload_offset(url):
    """Where payload.bin's bytes start in the OTA zip (stored, not compressed), by its central directory."""
    request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": USER_AGENT})
    size = int(urllib.request.urlopen(request, timeout=60).headers["Content-Length"])
    tail = get_range(url, size - 65536, 65536)
    end = tail.rfind(b"PK\x05\x06")
    directory_size, directory_offset = struct.unpack("<II", tail[end + 12:end + 20])
    if directory_offset == 0xFFFFFFFF:
        locator = tail.rfind(b"PK\x06\x07")
        record = get_range(url, struct.unpack("<Q", tail[locator + 8:locator + 16])[0], 56)
        directory_size, directory_offset = struct.unpack("<QQ", record[40:56])
    directory = get_range(url, directory_offset, directory_size)
    i = 0
    while directory[i:i + 4] == b"PK\x01\x02":
        method, = struct.unpack("<H", directory[i + 10:i + 12])
        name_length, extra_length, comment_length = struct.unpack("<HHH", directory[i + 28:i + 34])
        header, = struct.unpack("<I", directory[i + 42:i + 46])
        name = directory[i + 46:i + 46 + name_length].decode()
        extra = directory[i + 46 + name_length:i + 46 + name_length + extra_length]
        if name == "payload.bin":
            if method != 0:
                raise ValueError("payload.bin is compressed in the zip")
            if header == 0xFFFFFFFF:
                j = 0
                while j + 4 <= len(extra):
                    tag, length = struct.unpack("<HH", extra[j:j + 4])
                    if tag == 1:
                        body = extra[j + 4:j + 4 + length]
                        sizes = struct.unpack("<II", directory[i + 20:i + 28])
                        k = 8 * sum(1 for s in sizes if s == 0xFFFFFFFF)
                        header, = struct.unpack("<Q", body[k:k + 8])
                    j += 4 + length
            local = get_range(url, header, 30)
            name_length, extra_length = struct.unpack("<HH", local[26:30])
            return header + 30 + name_length + extra_length
        i += 46 + name_length + extra_length + comment_length
    raise ValueError("no payload.bin in the zip")


def vendor_boot_from_ota(url):
    base = payload_offset(url)
    head = get_range(url, base, 24)
    if head[:4] != b"CrAU":
        raise ValueError("payload.bin has no CrAU magic")
    version, manifest_size = struct.unpack(">QQ", head[4:20])
    signature_size = struct.unpack(">I", head[20:24])[0] if version >= 2 else 0
    header_size = 24 if version >= 2 else 20
    manifest = get_range(url, base + header_size, manifest_size)
    data_start = base + header_size + manifest_size + signature_size
    block = 4096
    for number, value in fields(manifest):
        if number == 3:
            block = value
    for number, value in fields(manifest):
        if number != 13:
            continue
        partition = dict((n, v) for n, v in fields(value) if n in (1, 7))
        if partition.get(1) != b"vendor_boot":
            continue
        info = dict(fields(partition[7]))
        image = bytearray(info[1])
        for n, operation in fields(value):
            if n != 8:
                continue
            op = {"type": 0, "offset": 0, "length": 0, "extents": []}
            for g, w in fields(operation):
                if g == 1:
                    op["type"] = w
                elif g == 2:
                    op["offset"] = w
                elif g == 3:
                    op["length"] = w
                elif g == 6:
                    extent = dict(fields(w))
                    op["extents"].append((extent.get(1, 0), extent.get(2, 0)))
            raw = get_range(url, data_start + op["offset"], op["length"]) if op["length"] else b""
            kinds = {0: lambda d: d, 1: bz2.decompress, 8: lzma.decompress}
            if op["type"] in (6, 7):  # ZERO, DISCARD
                continue
            if op["type"] not in kinds:
                raise ValueError(f"payload operation type {op['type']}")
            out, at = kinds[op["type"]](raw), 0
            for start, count in op["extents"]:
                image[start * block:(start + count) * block] = out[at:at + count * block].ljust(count * block, b"\0")
                at += count * block
        if hashlib.sha256(image).hexdigest() != info[2].hex():
            raise ValueError("vendor_boot does not match the payload's manifest")
        return bytes(image)
    raise ValueError("no vendor_boot in the payload")


def lz4_block(source):
    out, i = bytearray(), 0
    while i < len(source):
        token = source[i]
        i += 1
        literal = token >> 4
        if literal == 15:
            while True:
                literal += source[i]
                i += 1
                if source[i - 1] != 255:
                    break
        out += source[i:i + literal]
        i += literal
        if i >= len(source):
            break
        offset = source[i] | source[i + 1] << 8
        i += 2
        match = token & 15
        if match == 15:
            while True:
                match += source[i]
                i += 1
                if source[i - 1] != 255:
                    break
        match += 4
        start = len(out) - offset
        if offset >= match:
            out += out[start:start + match]
        else:
            for k in range(match):
                out.append(out[start + k])
    return bytes(out)


def lz4_legacy(data):
    if data[:4] != b"\x02\x21\x4c\x18":
        raise ValueError("the vendor ramdisk is not LZ4 in legacy frames")
    out, i = bytearray(), 4
    while i + 4 <= len(data):
        size, = struct.unpack_from("<I", data, i)
        if size == 0x184C2102:
            i += 4
            continue
        if size == 0 or i + 4 + size > len(data):
            break
        out += lz4_block(data[i + 4:i + 4 + size])
        i += 4 + size
    return bytes(out)


def ramdisk_files(vendor_boot, wanted):
    """The wanted paths from a vendor_boot v3 image's ramdisk (a newc cpio)."""
    if vendor_boot[:8] != b"VNDRBOOT":
        raise ValueError("no vendor_boot image")
    version, page, _, _, ramdisk_size = struct.unpack_from("<5I", vendor_boot, 8)
    header_size, = struct.unpack_from("<I", vendor_boot, 8 + 20 + 2048 + 4 + 16)
    if version != 3:
        raise ValueError(f"vendor_boot header version {version}")
    start = -(-header_size // page) * page
    cpio = lz4_legacy(vendor_boot[start:start + ramdisk_size])
    found, i = {}, 0
    while i + 110 <= len(cpio) and cpio[i:i + 6] in (b"070701", b"070702"):
        size, name_length = int(cpio[i + 54:i + 62], 16), int(cpio[i + 94:i + 102], 16)
        name = cpio[i + 110:i + 110 + name_length - 1].decode("latin1")
        data_at = (i + 110 + name_length + 3) & ~3
        if name == "TRAILER!!!":
            break
        if name in wanted:
            found[name] = cpio[data_at:data_at + size]
        i = (data_at + size + 3) & ~3
    return found


def stored(name, size, digest):
    try:
        data = (STORE / name).read_bytes()
    except FileNotFoundError:
        return False
    return len(data) == size and hashlib.sha256(data).hexdigest() == digest


def keep(name, data):
    STORE.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=STORE, prefix=name + ".", delete=False) as output:
        output.write(data)
        output.flush()
        os.fsync(output.fileno())
    os.replace(output.name, STORE / name)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("action", choices=("fetch", "check"))
    parser.add_argument("--vendor-boot", type=Path, help="vendor_boot.img of MIUI V13.0.17.0.RGFRUXM's fastboot package, read instead of the OTA")
    args = parser.parse_args()
    try:
        missing = [a for a in ASSETS if not stored(a[0], a[2], a[3])]
        if missing and args.action == "fetch":
            vendor_boot = args.vendor_boot.read_bytes() if args.vendor_boot else vendor_boot_from_ota(OTA_URL)
            if hashlib.sha256(vendor_boot).hexdigest() != VENDOR_BOOT_SHA256:
                raise ValueError("vendor_boot is not V13.0.17.0.RGFRUXM's (SHA-256)")
            found = ramdisk_files(vendor_boot, {a[1] for a in missing})
            for name, path, size, digest in missing:
                data = found.get(path)
                if data is None or len(data) != size or hashlib.sha256(data).hexdigest() != digest:
                    raise ValueError(f"{path} not found in the vendor ramdisk, or not the pinned file")
                keep(name, data)
        for name, _, size, digest in ASSETS:
            if not stored(name, size, digest):
                raise ValueError(f"{name} is not in {STORE}: run fetch")
            print(f"verified {digest}  {STORE / name}")
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"nt36525b firmware: {error}\n")
    print("Personal store only; no disk or image was changed.")


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    main()
