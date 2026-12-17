"""Check the signed POCO panel and station trial before installing the slot (100005-MOB-0069)."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import release
import sign_manifest

# Pin the order too, as unrelated branches can allocate the same handoff number.
ORDER = "736c055b866c76cffc96ea5a4464c4fa122b9316637746b588ef9478d870e58b"
OMITTED = {"ata.elf", "ps2_kbd.elf", "rtl8168.elf", "rtw89_wifi.elf", "bcm_wifi.elf", "wlansim.elf"}
LOADER = "EFI/BOOT/BOOTAA64.EFI"


def profile(revision):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("expected a full commit hash")
    abi = subprocess.check_output(["git", "-C", ROOT, "show", revision + ":common/abi.rs"], text=True)
    for name, value in (("BOOT_IMAGES", 68), ("BOOT_HANDOFF_VERSION", 56), ("ABI_VERSION", 48)):
        if not re.search(rf"^pub const {name}: (?:usize|u32) = {value};$", abi, re.M):
            raise ValueError(f"expected {name} {value}")
    names = re.search(r"BOOT_FILES[^=]*=\s*\[(.*?)\];", abi, re.S)
    files = re.findall(r'"([\w-]+\.elf)"', names[1]) if names else []
    if hashlib.sha256("\n".join(files).encode()).hexdigest() != ORDER:
        raise ValueError("POCO handoff 56 requires the ordered panel, accelerometer and station image table")
    return files


def check(volume, revision, require_usb=False, sd_power=False, panel_only=False, compare=False):
    if sum((sd_power, panel_only, compare)) > 1:
        raise ValueError("choose one enrolled diagnostic")
    files = profile(revision)
    keys, why = release.check_keys((volume / "KEYS").read_bytes())
    if not keys:
        raise ValueError(f"KEYS: {why}")
    public, threshold = keys["roles"]["boot"]
    text = (volume / "MANIFEST").read_bytes()
    sig = (volume / "MANIFEST.SIG").read_bytes()
    if threshold != 1 or not any(sign_manifest.verify(key, text, sig) for key in public):
        raise ValueError("bad boot signature")
    if release.manifest_commit(text) != revision:
        raise ValueError("wrong signed source revision")
    entries = release.manifest_files(text)
    names = [path for path, _, _ in entries]
    if names != sign_manifest.shipped(volume):
        raise ValueError("signed entries differ from distributable files")
    required = (set(files) - OMITTED) | {LOADER, "kernel.elf"}
    missing = required.difference(names)
    if missing:
        raise ValueError("missing signed files: " + ", ".join(sorted(missing)))
    if set(names).intersection(OMITTED | {"sunxi_ths.elf"}):
        raise ValueError("unexpected service in the panel and station trial")
    for name, size, digest in entries:
        data = (volume / name).read_bytes()
        if len(data) != size or hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"{name}: not as signed")
        if name == LOADER:
            offset = int.from_bytes(data[60:64], "little")
            if not data.startswith(b"MZ") or data[offset:offset + 6] != b"PE\0\0d\xaa":
                raise ValueError("expected aarch64 EFI")
            # This trial's pinned toolchain stores the ordered names together in its loader.
            if "".join(files).encode() not in data:
                raise ValueError("no matching image table in the slot loader")
        elif name in required and (data[:6] != b"\x7fELF\x02\x01" or data[18:20] != b"\xb7\0"):
            raise ValueError(f"{name}: expected aarch64 ELF")
        if name == "init.elf":
            build = revision[:12].encode()
            if build not in data or build + b"+CHANGES" in data or b"data/firmware/novatek" not in data:
                raise ValueError("expected clean init for the selected touch build")
            if compare != (b"WCN UZ COMPARISON B52" in data) or compare != (b"compare8-b52" in data):
                raise ValueError("wrong comparison init")
            if compare:
                if b"usb-net" not in data or b"station24" in data or b"passive24" in data or b"WCN SD POWER PROBE" in data:
                    raise ValueError("expected the isolated USB comparison")
            elif panel_only:
                # The plain passive survey is Live-only. Enrolled slots must have neither WCN opt-in.
                if (b"usb-net" not in data or b"passive24" not in data or b"passive24-" in data
                        or b"WCN SD POWER PROBE" in data or b"station24" in data):
                    raise ValueError("expected USB and default Live-only WCN for the enrolled panel control")
            elif sd_power:
                if (b"passive24-uz-power8" not in data or b"WCN SD POWER PROBE" not in data
                        or b"station24" in data or b"usb-net" not in data):
                    raise ValueError("build the standalone sd-power8 query with USB and no station")
            elif b"station24" not in data or b"passive24" in data or b"WCN SD POWER PROBE" in data:
                raise ValueError("build with MIND_POCO_WCN_STATION=1 and no scan bench")
            if require_usb and b"usb-net" not in data:
                raise ValueError("build with MIND_POCO_USB_NET=1")
        if name == "wcn_wifi.elf" and compare != (b"W8: UZ B52 CAP" in data):
            raise ValueError("wrong comparison driver")
        if name == "wcn_wifi.elf" and not panel_only and not sd_power and not compare:
            if b"W8: WLANFM 1.1 READY" not in data or b"W8: OFDM6" in data:
                raise ValueError("expected the station driver without a passive rate probe")
    return len(required) - 2


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("volume", type=Path, help="built or staged release with EFI/BOOT and MANIFEST")
    parser.add_argument("revision", help="full commit hash for the intended trial")
    parser.add_argument("--require-usb", action="store_true", help="also require the opt-in USB network")
    bench = parser.add_mutually_exclusive_group()
    bench.add_argument("--panel-only", action="store_true", help="require USB and no enrolled WCN opt-in")
    bench.add_argument("--compare", action="store_true", help="require the separate USB B52 comparison pair")
    bench.add_argument("--sd-power", action="store_true", help="require the separate SD power query and USB")
    args = parser.parse_args()
    try:
        present = check(args.volume, args.revision, args.require_usb, args.sd_power, args.panel_only, args.compare)
    except (OSError, ValueError, subprocess.CalledProcessError, release.ReleaseError) as e:
        parser.error(str(e))
    print(f"POCO release checked: 56/68 ABI 48, loader, kernel and {present} required aarch64 services")
