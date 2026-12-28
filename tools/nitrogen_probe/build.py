#!/usr/bin/env python3
"""Build the Mi Max 3 RAM timer. No phone access."""

import argparse
import gzip
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
PAGE = 4096
OS_VERSION = (10 << 25) | (20 << 4) | 8


def pad(data, alignment):
    return data + bytes(-len(data) % alignment)


def assemble(symbol, *extra):
    with tempfile.TemporaryDirectory() as tmp:
        obj = Path(tmp) / "timer.o"
        out = Path(tmp) / "Image"
        subprocess.run(["aarch64-linux-gnu-as", "-I", HERE, "--defsym", symbol,
                        *(arg for name in extra for arg in ("--defsym", name)),
                        "-o", obj, HERE / "timer.S"], check=True)
        elf = Path(tmp) / "timer.elf"
        subprocess.run(["aarch64-linux-gnu-ld", "-Ttext=0", "-o", elf, obj], check=True)
        subprocess.run(["aarch64-linux-gnu-objcopy", "-O", "binary", "-j", ".text", elf, out], check=True)
        return out.read_bytes()


def timer(seconds):
    if seconds not in (3, 9):
        raise ValueError("select the 3 or 9 second trial")
    return assemble(f"WAIT_SECONDS={seconds}")


def clock_image():
    return assemble("SDC2_GCC=0x114000")


def pad_image():
    return assemble("SDC2_PADS=1")


def map_image():
    return assemble("SDC2_MAP=1")


def owner_image():
    return assemble("SDC2_MAP=1", "SDC2_OWNERS=1")


def observer_image():
    return assemble("SDC2_MAP=1", "SDC2_OWNERS=1", "SDC2_OBSERVER=1")


def setpoint_image():
    return assemble("SDC2_MAP=1", "SDC2_OWNERS=1", "SDC2_OBSERVER=1", "SDC2_SETPOINT=1")


def band_image():
    return assemble("SDC2_MAP=1", "SDC2_OWNERS=1", "SDC2_OBSERVER=1",
                    "SDC2_SETPOINT=1", "SDC2_BAND=1")


def source_image():
    return assemble("SDC2_SOURCE=1")


def gated_image():
    return assemble("SDC2_SOURCE=1", "SDC2_GATED=1")


def running_image():
    return assemble("SDC2_SOURCE=1", "SDC2_GATED=1", "SDC2_RUNNING=1")


def lines_image(*extra):
    return assemble(*extra, "SDC2_SOURCE=1", "SDC2_GATED=1", "SDC2_RUNNING=1", "SDC2_LINES=1",
                    "SDC2_MAP=1", "SDC2_OWNERS=1", "SDC2_OBSERVER=1", "SDC2_SETPOINT=1")


def bias_image():
    return lines_image("SDC2_BIAS=1")


def pull_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1")


def internal_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1")


def settle_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1")


def cycle_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1", "SDC2_CYCLE=1")


def sector_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1",
                       "SDC2_CYCLE=1", "SDC2_BUS=1", "SDC2_POWERED=1", "SDC2_SECTOR=1")


def powered_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1",
                       "SDC2_CYCLE=1", "SDC2_BUS=1", "SDC2_POWERED=1")


def bus_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1",
                       "SDC2_CYCLE=1", "SDC2_BUS=1")


def identify_image():
    return lines_image("SDC2_BIAS=1", "SDC2_PULL=1", "SDC2_INTERNAL=1", "SDC2_SETTLE=1",
                       "SDC2_CYCLE=1", "SDC2_IDENT=1")


def power_image():
    return assemble("SDC2_POWER=1")


def host_image():
    return assemble("SDC2_HOST=1")


def kernel_env(tmp, kernel):
    env = os.environ.copy()
    if kernel is not None:
        import placement
        flat, (dyn, size, rela, length) = placement.flatten(kernel)
        path = Path(tmp) / "flat"
        path.write_bytes(flat)
        env["NITROGEN_IMAGE"] = str(path)
        layout = Path(tmp) / "layout.rs"
        layout.write_text(f"pub const SIZE: usize = {len(flat)};\npub const DYNAMIC: u64 = {dyn};\n"
                          f"pub const DYNAMIC_LEN: usize = {size};\npub const RELA: usize = {rela};\n"
                          f"pub const BYTES: usize = {length};\npub const HASH: [u8; 32] = {list(hashlib.sha256(flat).digest())};\n")
        env["NITROGEN_LAYOUT"] = str(layout)
    return env


def handoff_image(board=False, scratch=False, draft=False, kernel=None, translation=False, interrupt=False, compare=False, pending=False, ppi=False, banked=False, single=False):
    if single and (not draft or kernel is not None or interrupt or translation or compare):
        raise ValueError("single CPU tree needs an isolated handoff draft")
    if banked and (not pending or ppi):
        raise ValueError("banked observation requires only the read-only pending probe")
    if ppi and not pending:
        raise ValueError("PPI needs the pending-line check")
    if pending and not interrupt:
        raise ValueError('pending requires GIC preflight')
    if compare and (interrupt or translation or kernel is not None or not draft):
        raise ValueError("timer comparison requires the standalone draft")
    if interrupt and (translation or kernel is not None or not draft):
        raise ValueError('GIC identification requires the standalone draft')
    if translation and (not draft or kernel is not None):
        raise ValueError('translation requires the standalone draft')
    if kernel is not None and not draft:
        raise ValueError("kernel placement needs the EL1 controls check")
    if draft and not scratch:
        raise ValueError("boot draft needs the scratch check")
    if scratch and not board:
        raise ValueError("scratch needs the nitrogen board checks")
    with tempfile.TemporaryDirectory() as tmp:
        env = kernel_env(tmp, kernel)
        if single:
            env["NITROGEN_SINGLE"] = str(Path(tmp) / "single.dtb")
            subprocess.run(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                            "-o", env["NITROGEN_SINGLE"], HERE / "nitrogen-single.dts"], check=True)
        elf = Path(tmp) / "handoff"
        out = Path(tmp) / "Image"
        subprocess.run(["rustc", "--edition=2021", "--target=aarch64-unknown-none-softfloat",
                        *(["--cfg", "nitrogen_board"] if board else []),
                        *(["--cfg", "nitrogen_scratch"] if scratch else []),
                        *(["--cfg", "nitrogen_single"] if single else []),
                        *(["--cfg", "nitrogen_draft"] if draft else []),
                        *(["--cfg", "nitrogen_compare"] if compare else []),
                        *(["--cfg", "nitrogen_banked"] if banked else []),
                        *(["--cfg", "nitrogen_ppi"] if ppi else []),
                        *(["--cfg", "nitrogen_pending"] if pending else []),
                        *(["--cfg", "nitrogen_interrupt"] if interrupt else []),
                        *(["--cfg", "nitrogen_translation"] if translation else []),
                        *(["--cfg", "nitrogen_place"] if kernel is not None else []),
                        "-Copt-level=s", "-Cpanic=abort", "-Ccodegen-units=1", "-Clto=yes",
                        "-Crelocation-model=pic", "-Clink-arg=-no-pie", "-Clink-arg=-T" + str(HERE / "handoff.ld"),
                        "-o", elf, HERE / "handoff.rs"], check=True, env=env)
        subprocess.run(["aarch64-linux-gnu-objcopy", "-O", "binary", elf, out], check=True)
        image = out.read_bytes()
        if len(image) != struct.unpack_from("<Q", image, 16)[0]:
            raise ValueError("handoff stack missing from Image")
        return image


def wrap(image, board=False):
    tree = subprocess.check_output(["dtc", "-I", "dts", "-O", "dtb", "-Wno-unit_address_vs_reg",
                                    HERE / ("nitrogen-board.dts" if board else "nitrogen.dts")])
    kernel = gzip.compress(image, mtime=0) + tree
    # An empty newc archive, with no executable or filesystem payload.
    fields = (0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 11, 0)
    trailer = b"070701" + b"".join(b"%08x" % n for n in fields) + b"TRAILER!!!\0"
    ramdisk = gzip.compress(pad(trailer, 512), mtime=0)
    # The v0 identifier covers each section followed by its unpadded size.
    ident = hashlib.sha1(usedforsecurity=False)
    for section in (kernel, ramdisk, b""):
        ident.update(section)
        ident.update(struct.pack("<I", len(section)))
    header = struct.pack("<8s10I16s512s32s1024s", b"ANDROID!", len(kernel), 0x8000,
                         len(ramdisk), 0x1000000, 0, 0xf00000, 0x100, PAGE, 0, OS_VERSION,
                         b"", b"androidboot.hardware=qcom", ident.digest(), b"")
    return pad(header, PAGE) + pad(kernel, PAGE) + pad(ramdisk, PAGE)


def boot_image(seconds):
    return wrap(timer(seconds))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    probes = parser.add_mutually_exclusive_group()
    probes.add_argument("--sdc2-pads", action="store_true", help="read TLMM card detect and SDCC2 pads only")
    probes.add_argument("--sdc2-setpoint", action="store_true", help="read two enabled L660 PLDO setpoints")
    probes.add_argument("--sdc2-observer", action="store_true", help="sample L2 and L5 type and enable via EE 0")
    probes.add_argument("--sdc2-owners", action="store_true", help="read v3 ownership for unique SDCC2 rail IDs")
    probes.add_argument("--sdc2-map", action="store_true", help="look for SDCC2 rail IDs in the SPMI core map")
    probes.add_argument("--sdc2-power", action="store_true", help="sample SDCC2 power events and pad state")
    probes.add_argument("--sdc2-host", action="store_true", help="sample SDHCI with temporary SDCC2 gates")
    probes.add_argument("--sdc2-clocks", action="store_true", help="build only the nitrogen GCC reader")
    probes.add_argument("--sdc2-band", action="store_true", help="compare enabled L2 and L5 settings")
    probes.add_argument("--sdc2-source", action="store_true", help="inspect the SDCC2 APPS source clock without enabling it")
    probes.add_argument("--sdc2-gated", action="store_true", help="temporarily select 400 kHz with both branches halted")
    probes.add_argument("--sdc2-running", action="store_true", help="check SDCC2 with temporary 400 kHz source and gates")
    probes.add_argument("--sdc2-lines", action="store_true", help="check paired supplies, clock and SDCC2 line levels")
    probes.add_argument("--sdc2-bias", action="store_true", help="read TLMM pulls together with host line state")
    probes.add_argument("--sdc2-pull", action="store_true", help="temporarily select only the stock CMD and DATA pulls")
    probes.add_argument("--sdc2-internal", action="store_true", help="cycle the SDCC2 internal clock with card clock disabled")
    probes.add_argument("--sdc2-settle", action="store_true", help="time internal clock waits and classify restoration")
    probes.add_argument("--sdc2-cycle", action="store_true", help="distinguish stop status from the internal clock enable")
    probes.add_argument("--sdc2-sector", action="store_true", help="check MBR and exFAT geometry by two fixed PIO reads")
    probes.add_argument("--sdc2-powered", action="store_true", help="try CMD0 and CMD8 only after the bus handshake")
    probes.add_argument("--sdc2-bus", action="store_true", help="request SDCC2 bus power without card clock or commands")
    probes.add_argument("--sdc2-identify", action="store_true", help="try CMD0 and SD CMD8 without data transfer")
    probes.add_argument("--banked", action="store_true", help="sample GICD pending PPIs with affinity routing off, no GIC writes")
    probes.add_argument("--ppi", action="store_true", help="temporarily enable boot PPI 19 with DAIF masked")
    probes.add_argument("--pending", action="store_true", help="compare two pending timer PPIs without CPU delivery")
    probes.add_argument("--compare", action="store_true", help="arm the masked virtual timer twice, verify expiration and restore")
    probes.add_argument("--interrupt", action="store_true", help="read GICv3 identity and boot CPU readiness without writes")
    probes.add_argument("--translation", action="store_true", help="exercise a temporary in-Image EL1 identity map")
    probes.add_argument("--place-kernel", type=Path, metavar="ELF", help="relocate an in-Image MIND kernel, then erase it without entry")
    probes.add_argument("--single", action="store_true", help="check a private one-CPU kernel tree in the BootInfo draft")
    probes.add_argument("--boot-draft", action="store_true", help="sample EL1 controls and check an in-Image BootInfo draft")
    probes.add_argument("--scratch", action="store_true", help="verify a 64 KiB in-Image workspace at EL1")
    probes.add_argument("--board-tree", action="store_true", help="check nitrogen platform fields after ABL")
    probes.add_argument("--handoff", action="store_true", help="classify the ABL memory description in RAM")
    args = parser.parse_args()
    if args.single:
        images = {"nitrogen-single.img": wrap(handoff_image(True, True, True, single=True), True)}
    elif args.banked:
        images = {"nitrogen-banked.img": wrap(handoff_image(True, True, True, interrupt=True, pending=True, banked=True), True)}
    elif args.ppi:
        images = {"nitrogen-ppi.img": wrap(handoff_image(True, True, True, interrupt=True, pending=True, ppi=True), True)}
    elif args.pending:
        images = {"nitrogen-pending.img": wrap(handoff_image(True, True, True, interrupt=True, pending=True), True)}
    elif args.compare:
        images = {"nitrogen-compare.img": wrap(handoff_image(True, True, True, compare=True), True)}
    elif args.interrupt:
        images = {"nitrogen-interrupt.img": wrap(handoff_image(True, True, True, interrupt=True), True)}
    elif args.translation:
        images = {"nitrogen-translation.img": wrap(handoff_image(True, True, True, translation=True), True)}
    elif args.place_kernel is not None:
        image = handoff_image(True, True, True, args.place_kernel.read_bytes())
        images = {"nitrogen-placement.img": wrap(image, True)}
    elif args.boot_draft:
        images = {"nitrogen-boot-draft.img": wrap(handoff_image(True, True, True), True)}
    elif args.scratch:
        images = {"nitrogen-scratch.img": wrap(handoff_image(True, True), True)}
    elif args.board_tree:
        images = {"nitrogen-board-tree.img": wrap(handoff_image(True), True)}
    elif args.handoff:
        images = {"nitrogen-handoff.img": wrap(handoff_image())}
    elif args.sdc2_sector:
        images = {"nitrogen-sdc2-sector.img": wrap(sector_image())}
    elif args.sdc2_powered:
        images = {"nitrogen-sdc2-powered.img": wrap(powered_image())}
    elif args.sdc2_bus:
        images = {"nitrogen-sdc2-bus.img": wrap(bus_image())}
    elif args.sdc2_identify:
        images = {"nitrogen-sdc2-identify.img": wrap(identify_image())}
    elif args.sdc2_cycle:
        images = {"nitrogen-sdc2-cycle.img": wrap(cycle_image())}
    elif args.sdc2_settle:
        images = {"nitrogen-sdc2-settle.img": wrap(settle_image())}
    elif args.sdc2_internal:
        images = {"nitrogen-sdc2-internal.img": wrap(internal_image())}
    elif args.sdc2_pull:
        images = {"nitrogen-sdc2-pull.img": wrap(pull_image())}
    elif args.sdc2_bias:
        images = {"nitrogen-sdc2-bias.img": wrap(bias_image())}
    elif args.sdc2_lines:
        images = {"nitrogen-sdc2-lines.img": wrap(lines_image())}
    elif args.sdc2_running:
        images = {"nitrogen-sdc2-running.img": wrap(running_image())}
    elif args.sdc2_gated:
        images = {"nitrogen-sdc2-gated.img": wrap(gated_image())}
    elif args.sdc2_source:
        images = {"nitrogen-sdc2-source.img": wrap(source_image())}
    elif args.sdc2_band:
        images = {"nitrogen-sdc2-band.img": wrap(band_image())}
    elif args.sdc2_setpoint:
        images = {"nitrogen-sdc2-setpoint.img": wrap(setpoint_image())}
    elif args.sdc2_observer:
        images = {"nitrogen-sdc2-observer.img": wrap(observer_image())}
    elif args.sdc2_owners:
        images = {"nitrogen-sdc2-owners.img": wrap(owner_image())}
    elif args.sdc2_map:
        images = {"nitrogen-sdc2-map.img": wrap(map_image())}
    elif args.sdc2_power:
        images = {"nitrogen-sdc2-power.img": wrap(power_image())}
    elif args.sdc2_pads:
        images = {"nitrogen-sdc2-pads.img": wrap(pad_image())}
    elif args.sdc2_host:
        images = {"nitrogen-sdc2-host.img": wrap(host_image())}
    elif args.sdc2_clocks:
        images = {"nitrogen-sdc2-clocks.img": wrap(clock_image())}
    else:
        images = {f"nitrogen-ram-{n}s.img": boot_image(n) for n in (3, 9)}
    args.out.mkdir(parents=True, exist_ok=False)
    for name, image in images.items():
        path = args.out / name
        path.write_bytes(image)
        print(hashlib.sha256(image).hexdigest(), path.name)


if __name__ == "__main__":
    main()
