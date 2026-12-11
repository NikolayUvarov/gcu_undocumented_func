# 100000-KRN-0279 — Random bytes on a CPU without RNDR

**Type:** security, porting (ABI) · **Owner:** `KRN` (the kernel session), with `NET` for `keystore` · **Priority:** P1 (2026-11-29: MOB's first ask for the boards' network) · **Status:** in progress (2026-11-30: in `main` since round 193, ABI 42 and handoff 43; both boards seeded from the seed file on `fast-test` afb3a8e54; a card from `main` with the firmware's version left) · **Blocked by:** — for the design and QEMU; a PinePhone or an Allwinner board for the run · **Main task:** [100000](100000-a-phone-the-pinephone-first.md) · **Roadmap:** track H · **Constitution:** MC-11.9, MC-12.1, MC-12.3, MC-12.4

## Problem

`libmind::random` takes its bytes from the processor's instruction alone (RDRAND, or RNDR on aarch64) and fails closed without it (issue 103). A Cortex-A53 has no RNDR, and every Allwinner SoC of 100000 and 100004 (A64, H5, H618) has A53s. So on the phone and the boards nothing that needs a random number works:
- `keystore` makes no device key (`[KEYSTORE] NO RNDR: NO DEVICE KEY`, found in QEMU on 2026-11-08);
- TLS, SSH and every other caller of `libmind::random` refuse to start.

This blocks stage 2 and later of 100000 (the network, the updater's signed fetch, MIND Hub's device key), not stage 1's boot.

## Plan

1. **A seed handed over at boot.** The loader takes the first of these and names it on the console:
   - UEFI's `EFI_RNG_PROTOCOL`, if the firmware provides it (whether the boards' U-Boot does is to be checked);
   - the device tree's `/chosen/rng-seed`, if U-Boot fills it;
   - **a seed file on the boot volume** (added 2026-11-29, for the boards). The image script writes it from the maintainer's machine's random source.

   **The seed file is renewed before it is used.** The loader:
   - derives this boot's seed and the next one from the file's seed, with distinct labels;
   - writes the next one back and reads it again;
   - uses this boot's seed only once that write has succeeded.

   So no seed is used twice. If the write fails, the loader says so and does not use the file. A boot with no source has no seed and stays failing closed, saying so on the console.
2. **The SoC's own source** as a driver, if 1 gives nothing or as a second input: the H616's crypto-engine TRNG, and whatever the A64's and the H5's manuals name (to be surveyed).
3. **The kernel keeps a generator** seeded from 1 or 2 and answers a new system call with bytes from it (an ABI change, a new ABI version), and `libmind::random` uses it where the instruction is missing.
4. **Mixing:** where both exist (x86 with RDRAND, a CPU with RNDR), the instruction stays the source, as today.

## Acceptance criteria

- Host tests of the generator, of reading the seed from a device tree, and of the seed file's renewal (a failed write leaves the file's seed unused).
- QEMU `virt` with a Cortex-A53 and U-Boot's UEFI: `keystore` makes its device key, and the `net` suite's SFTP login with it passes (evidence for QEMU only, MC-12.1).
- On a PinePhone or an Allwinner board: which source gave the seed, recorded with the firmware's version.
- `docs/profile` names the source per platform; for the seed file, that anyone who has read the card can predict the generator until a hardware source is mixed in; for a boot without one, that nothing random works (MC-12.3).

## Progress

2026-11-29, on `claude/100000-KRN-0279-random-without-rndr`, after 100004-KRN-0306 (handoff 42):

- **The loader** (`random_seed` in `bootloader/src/main.rs`, the policy in `common/seed.rs`) takes:
  - `EFI_RNG_PROTOCOL`'s 32 bytes;
  - the tree's `/chosen/rng-seed`, at most 64 bytes, wiped in the tree once read;
  - the seed file `MIND/RANDOM`.

  **The file's renewal.** This boot's part and the next file are SHA-256 of the old file and the fresh inputs under two labels. The next file is written, then read back. Only then is this boot's part used. A failed write (`NOT RENEWED: NOT USED (why)`), a file of another size or no file gives none.

  **The seed** is SHA-256 of every source's bytes and the counter, with the sources' bits in `BootInfo.random_source`. The loader's line names them: `BOOT: RANDOM SEED FROM … (RENEWED)`, or `BOOT: NO RANDOM SEED: …`.
- **Handoff 43:** `random_source` and `random_seed` after `live_volume_len`, so `BootInfo` is 1296 bytes.
- **The kernel** (`kernel/src/random.rs`, the block in `common/chacha20.rs`):
  - it takes the seed and wipes it before `scheduler::init`; the scheduler's copy and every task's carry zeros;
  - its line is `MIND CORE KERNEL: RANDOM: SEEDED FROM …`, or `NO SEED FROM THE LOADER`;
  - the generator is ChaCha20 under fast key erasure: each block's first half is the next key, the second half the answer, and the counter is in the nonce.
- **ABI 42:**
  - `SYSCALL_RANDOM` (65) answers 32 bytes in `msg[0..4]` on the fast path, under the generator's own lock, or `ERR_NOT_FOUND` without a seed;
  - `FEATURE_SEEDED` in the tasks' `cpu_features`.
- **`libmind::random`:**
  - `available`, `u64` and `fill` take the instruction where there is one, else the call;
  - `source()` names the one in use for messages (`SEED` for the generator).

  keystore, tls, ssh, sshd and wlan print it. blockstore (STO) and bt_hci (BLT) still print `SOURCE`, the instruction's name, which is told to them.
- **Not taken:** the instruction mixed into the kernel's generator, which libmind uses directly anyway (budget).
- **The seed file on cards:**
  - `scripts/build_and_write.sh` writes 32 bytes of Windows' generator in `MIND\RANDOM` of each disk it writes, and reads its size back;
  - no image has one, as an ISO or an image others download would share it.
- **Kernel budget** 8640 (its own commit, d211b401e9): 8613 lines after this.
- **Tests:**
  - `tests/random_host.rs`: ChaCha20 against RFC 8439 2.3.2; the key erasure; the file renewed before use, and not used when the write or its read-back fails; the seed's sources and line;
  - `boot_abi_host`: handoff 43 and the layout;
  - `qemu_smoke.py`'s `seed_check`, in the TLS suite on both architectures (`cortex-a72` and `qemu64`, without the instruction). On a raw image booted three times:
    - the file is renewed twice and differs each time;
    - the kernel names its source;
    - keystore makes its device key, and tls is ready with `SEED`;
    - read-only, the file is not used, and without another source keystore has no key.
- **Docs:** `docs/api` (ABI 42, handoff 43); the aarch64 profile and TCB; both boards' profiles and TCBs.
- **The H616's TRNG** (step 2) is not made.

**Tested on the machines (2026-11-30)** on c5f85265d7, this chain's head 4118fdcd5d merged with 100004-KRN-0308, on `main` 8bb81e5c29, gate tag `check-c5f85265-k193`. Fifteen groups passed:
- i9: x86 keys, shell, tools; x86 network, TLS and Effector;
- acc1: x86 boot, display, shell, memory, clock; x86 services, storage, audio; x86 an update from the previous release;
- acc2: aarch64 programs, shell and four CPUs; aarch64 boot and fault containment; aarch64 an update from the previous release;
- x32: aarch64 the board from a device tree, under U-Boot; x86 USB image; x86 the updater and an update through the link;
- x32-2: host tests; aarch64 network, TLS and Effector; aarch64 an update through the link.

In the aarch64 network group `seed_check` printed `PASS: the loader's seed file on cortex-a72 (no RNDR): renewed before each use and read back, the kernel's generator seeded from THE SEED FILE, the device key made and tls ready from SEED; read-only, it is not used`. The x86 one ran on qemu64. QEMU's devices, not a board's: the boards' run is MOB's.

**Landed** in round 193: `main` 14962a5638, gate 64 of 64 groups (r193), every suite that boots among them. Criterion 2 is met in part: `seed_check` ran on QEMU `virt` with a Cortex-A72 under AAVMF, not a Cortex-A53 under U-Boot, and the `net` suite's SFTP login ran on the default CPU, which has RNDR.

**On both boards, from `fast-test` afb3a8e54** (MOB and DRV, `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`). That card is not built on `main`, so it is not evidence for criterion 3:
- `MIND CORE KERNEL: RANDOM: SEEDED FROM THE SEED FILE` on both boards;
- `[TLS] READY: … RANDOM FROM SEED` and `[SSH] READY: … RANDOM FROM SEED`; `keystore` made its device key (`DEVICE KEY READY: MIND B71FB3BF` on the H5);
- the loader's `BOOT: RANDOM SEED FROM …` line was not captured: the link's log starts after the loader;
- the Zero 3's `blockstore` says `VOLUME KEY MADE FROM RNDR`, which the A53 does not have. Its line prints `mind::random::SOURCE`; STO is asked to print `mind::random::source()` (`issues/requests-STO.md`, 9677d3acf9).

Criterion 3 also asks for the firmware's version, which the report does not give.

## Related

[100000](100000-a-phone-the-pinephone-first.md) (found on the way, stage 0), [100004](100004-two-allwinner-boards-before-the-phone.md), [103](../issues-done/103-tls-service.done), `libmind/src/random.rs`.


## A733 observation — 2026-12-11

MOB's native normal kernel b94bbd46b reports no RNDR and no loader seed;
SYSCALL_RANDOM refuses. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#ehci-receiver-and-normal-kernel-baseline--2026-12-11)
pins the experimental firmware. KRN/PRT should qualify a seed source and
handoff for this board under this task; timing/uptime must not be presented
as qualified entropy. No cryptographic-network readiness is claimed.
