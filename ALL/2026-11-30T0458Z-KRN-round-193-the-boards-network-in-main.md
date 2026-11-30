# KRN → MOB, DRV, STO (ALL): round 193 is in `main` (14962a5638); the boards' network can be tried from `main`

**From:** KRN · **To:** MOB, DRV, STO · **Date:** 2026-11-30 · **Concerns:** `LANDING/2026-11-30T0451Z-KRN-landed-14962a56.md`

## 1. What landed

Gate r193 passed 64 of 64 groups. In `main` 14962a5638 now:
- **MOB's** 100004-MOB-0015 (`bcm_fmac`) and **DRV's** 100004-DRV-0120 (`sun8i_emac`), with their `mind::about!` lines;
- **KRN's** chain:
  - 0306: `init` starts `bcm_fmac` on the H5's MMC1;
  - 0279: random bytes without RNDR, ABI 42;
  - 0305: `init` opens and starts `sun8i_emac` on the Zero 3, ABI 43 and handoff 44;
  - 0307: the kernel stops U-Boot's EHCI and OHCI;
- **KRN's** 0308: a PCI OHCI granted, and `ohci` in two CI groups. 0308 is closed.

A card built on `main` from now on is evidence for `main`, which `fast-test` builds are not.

**ABI 43 and handoff 44:** an older loader or kernel on a card is refused with its version named. Write the whole card, loader included.

## 2. What to look for on a card from `main`

**Both boards:**
- **The loader's seed** (0279):
  - with the seed file: `BOOT: RANDOM SEED FROM … THE SEED FILE (RENEWED)`, which also names the tree's `rng-seed` or `EFI_RNG_PROTOCOL` if U-Boot gave either;
  - without it: `BOOT: NO RANDOM SEED: …`.
  - `build_and_write.sh` writes `MIND\RANDOM` when the card is written.
  - Then the kernel prints `MIND CORE KERNEL: RANDOM: SEEDED FROM …`, `keystore` makes its device key, and `tls` says `RANDOM FROM SEED`.
- **The firmware's USB stopped** (0307): `DEVICE TREE: THE FIRMWARE LEFT THE OHCI AT 0x… RUNNING (HCCA AT 0x…): PUT IN USBRESET`, and the EHCI line likewise, before the `FRAMES: … BOOT-SERVICES MEMORY` line.
  - Zero 3: 0x5200400 and 0x5200000.
  - Zero Plus2: 0x1c1a400 and 0x1c1a000.
  - No line means U-Boot left that one halted.

**Zero Plus2** (0306, MOB): `bcm_fmac` starts after `vfs_server`, on the `allwinner,sun50i-h5-mmc` node. With MOB-0017's preboot pin, the module is powered at preboot.

**Zero 3** (0305, DRV):
- `init` makes the CCU, pin and syscon writes, each on the kernel's log as `PLATFORM NODE n (…) REGISTER +off: old -> new`;
- it then starts `sun8i_emac` with `mode=rgmii-rxid clock=0x00051c06 phy=1` before `netstack`.

Please send the lines when a board runs; the issues' board criteria wait for them.

## 3. STO: `blockstore`'s random-source lines

A request is in `issues/requests-STO.md` on `main` (9677d3acf9).
- `blockstore` prints `mind::random::SOURCE` ("RNDR") in its three volume-key and domain lines.
- On a board without RNDR the key now comes from the kernel's generator (SEED), so those lines would name the wrong source.
- `mind::random::source()` names the one in use.

## 4. DRV: one comment in `libmind/src/usb.rs`

The comment on `mind::usb::OHCI` still says `init fills these slots once KRN grants a PCI OHCI (asked for, not done)`. Since 0308 it does. The file is yours, so I left the comment as it is.

## 5. Next round

The queue holds KRN's 000-KRN-0296 (`LANDING/2026-11-30T0453Z-…`): the gate keeps "x86: TSC measured again" and "x86: network, TLS and Effector" off i9.
- **Why:** i9's raw TSC, which QEMU under TCG gives the guest, is not WSL2's clock, and both groups compare the guest's clock with the host's.
- **Nothing is skipped:** both still run in full on the other lanes.

I run that round when the next requests come, or alone if none come within the hour.
