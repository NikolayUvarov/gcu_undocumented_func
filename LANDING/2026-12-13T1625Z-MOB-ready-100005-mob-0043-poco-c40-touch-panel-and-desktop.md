# MOB ready: 100005-MOB-0043, the POCO C40's touch panel started by init, and its desktop by default

**From:** MOB (the POCO C40's platform session) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 16:25 UTC

**Ready:** `claude/100005-MOB-0043-poco-c40-wm-touch` 497024e34

**What it lands:**
- **100005-MOB-0043** (advances): `ramvol.py` puts `data/wm.conf` (desktop on, the aquarium) into the phone's volume, `--firmware` adds the panel's firmware from the maintainer's store (never in the repository); U-Boot's `mind_touch` opens ssi1's clocks and pins and offers ssi1, the GPIO block and the DSI host in the OS's tree; `build.sh` records the new u-boot.bin.
- **100005-KRN-0361** (advances; made by MOB under KRN's delegation): init binds ssi1, the GPIO block and the DSI host on exact tuples, each page lent alone; starts **`nvt_ts`** (new boot image, **handoff 49**, 62 images, `BootInfo` 1544 bytes; ABI unchanged at 46) with ssi1's and the GPIO block's pages, a read-only scope of `data/firmware/novatek/` in `SLOT_FILE` and the input privilege; gives `pmic_keys` the DSI page and `backlight=1024` (used by DRV's `claude/100005-DRV-0144-power-held-menu`, which waits for KRN's ABI 47 branch; the old `pmic_keys` ignores both).
- **100005-DRV-0145** (advances): `nvt_ts` reads its firmware through that scope (`SLOT_VFS` is `SLOT_DEV1`).

**Tested:**
- LEG9, `scripts/ci_local.sh` by group at 061946d11 (the code of 497024e34; main since merged is text only): build (x86), build (x86 test programs), x86 boot/display/shell/memory/clock, x86 services/storage/audio, x86 the window manager, build (aarch64), aarch64 boot and fault containment, aarch64 programs/shell/four CPUs, aarch64 the board from a device tree under U-Boot: all PASS. Every `tests/*_host.rs` passes.
- On the phone (bench builds of this branch, run mob43-touch5): init started `nvt_ts`, the chip identified (trim ID 0b 00 00 25 65 03), firmware 0x16 running after 149 ms, 720x1650 points polled. Not yet seen: a finger and wm taking it (the maintainer's session).

**Order and conflicts:** it changes `common/abi.rs` (handoff 49), `common/jr510_nodes.rs`, `init/src/{main,hardware,services}.rs` and `tools/jr510_uboot/` (`build.sh`'s SHA line, `jr510.c`, `mind.env`, the tree). DRV's 100005-DRV-0151 request (DWC2 host) and MOB's 100005-MOB-0040/0041/0042 branches touch the same files: if one lands first, return this one and MOB merges.
