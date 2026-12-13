# 100005-MOB-0030 — `spmi_pmic`: the one owner of the POCO C40's PMIC arbiter, and `pmic.wit` 1.0

**Type:** service, IDL · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-13: in `main` with 100005-KRN-0361; start line and keys read on the phone; the reboot reason not shown) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

The POCO C40's PM6125 sits behind Qualcomm's SPMI arbiter, version 5 (five ranges at 0x21C40000 and beyond). Several programs need its registers:
- the keys (`pmic_keys`, 100005-DRV-0144): the PON block and GPIO 5, read only;
- the way back to fastboot (100005-MOB-0029): the reboot reason at slave 0, 0x6140;
- later, the microSD's and the USB PHY's supplies on slave 1.

Lending the arbiter to each would give each every PMIC register. KRN's terms (`MOB/2026-12-12T1249Z-KRN-…-100005-krn-0361-delegated.md`, point 5): one service owns the arbiter's ranges; each client gets an endpoint badged for its registers (slave, base, length); the service refuses by the badge, not by what the client sends. Per TRACKS.md the PMIC's driver is MOB's, so the service and its IDL are a MOB task. init's part is [100005-KRN-0361](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/100005-KRN-0361-poco-c40-init/common/jr510_nodes.rs) (KRN's number, made by MOB).

## What was done

- **`idl/pmic.wit` 1.0** (new; no `pmic.wit` existed on any branch): `ranges` (what the caller's badge allows), `read(slave, address) -> result<u8, error>`, `write(slave, address, value) -> result<_, error>`; errors `denied`, `no-channel`, `timeout`, `failed`. Bindings by `scripts/mind_idl.py`; both types in `tests/idl_fuzz_host.rs`.
- **The badges** (`common/jr510_pmic.rs`, read by init, the service and the tests):

  | Badge | Holder | Registers (slave 0) | Write |
  |---|---|---|---|
  | `BADGE_KEYS` (1) | `pmic_keys` | PON 0x0800–0x08FF; GPIO 5 0xC400–0xC4FF | none |
  | `BADGE_REBOOT_REASON` (2) | `init`, only while it restarts the phone | 0x6140 | 3 ("bootloader") only |
  | any other, 0 among them | — | none | none |

- **`spmi_pmic/`** (ring 3, `no_std`, polled):
  - `src/spmi.rs`: the arbiter, moved from `pmic_keys` and given writes. Version 5 only; reads through EE 0's observer channel (CONFIG 0, then `EXT_READL`); writes through the peripheral's read-write channel at `chnls + 0x10000 × channel` (WDATA0, then `EXT_WRITEL` with a count of one byte, as Linux's `spmi-pmic-arb.c` writes). A channel past the range lent is no channel; nothing is written in the core.
  - `src/serve.rs`: the badge decides before the arbiter is touched, so a refused request reaches no register.
  - `src/main.rs`: `SLOT_DEV0` the core, `SLOT_DEV1` the read-write channels, `SLOT_IRQ` the observer window; logs the arbiter's version and map once, every write, and refusals (the first, then at each power of two).
- **`pmic_keys`** became its client (100005-DRV-0144, a commit of its own): `SLOT_DEV0` is the badged endpoint; its keys' logic is unchanged.

## Tests

- `tests/spmi_pmic_host.rs`, 11 tests on the arbiter model from `pmic_keys_host.rs`, given read-write channels: version 5 only; the map; reads (commands, CONFIG first, faults); writes (WDATA0 before CMD, one byte, status); nothing past the ranges lent; the keys' badge reads PON and GPIO 5 and nothing else, writes nothing; the reboot reason's badge writes 3 at 0x6140 alone; no badge does nothing; a refused request sends no command; the faults as `pmic.wit`'s errors.
- `tests/idl_fuzz_host.rs` with `pmic`.
- Built for aarch64 and x86.

The model is written from Linux's and U-Boot's drivers, not from the phone (MC-12.1). Only U-Boot's reads and its write of 0x6140 have run on this phone (100005-MOB-0027, 0029).

## Acceptance criteria

- [x] One ring-3 service owns the arbiter's ranges; `pmic.wit` 1.0; bindings and fuzz types.
- [x] It refuses by the badge (slave, base, length, read or write, values), shown on the model.
- [x] `pmic_keys` is its client.
- [ ] On the phone, with U-Boot's and MIND's build IDs: the service's start line; `pmic_keys`' lines and each key's first press; the reboot reason written by init before a restart, and the phone back in fastboot.

## Related

- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md): the cycle these run in.
- 100005-KRN-0361: init's grants, the tuple, the badges' minting, handoff 48.
- 100005-DRV-0144: `pmic_keys`.

## Progress on the phone (2026-12-13)

The run: `k361-keys3`, 2026-12-12 17:41 UTC, MOB's hands-free cycle (100005-MOB-0029), live volume in `vendor_boot_a`, U-Boot `2026.10-mind-dirty` (Oct 05 2026 21:35:33) from 100005-MOB-0027. MIND's `BUILD` line: `BRANCH tmp-try, COMMIT 94ad0b188568`, whose tree is the one of `8b7cb2ef1` (the landed branch; `git diff` empty). An autorun printed `dmesg -s spmi_pmic` and `dmesg -s pmic_keys` every 20 s; read from the maintainer's photos of the screen (no serial line).

```
[SPMI_PMIC] SPMI ARBITER VERSION 0x50010000: 256 CHANNELS, 195 MAPPED; 32768 KIB OF READ-WRITE CHANNELS, 64 KIB OF OBSERVER CHANNELS; SERVING pmic.wit 1.0 BY BADGE
[PMIC_KEYS] THE PMIC SERVICE'S CLIENT: 2 RANGES ALLOWED; PMIC SLAVE 0, PON 0x0800
[PMIC_KEYS] VOLUME UP ON PMIC GPIO 5: TYPE 0x10 SUBTYPE 0x10 MODE 0x00 PULL 0x00 EN 0x80
[PMIC_KEYS] POLLED EVERY 20 MS; NOW POWER UP, VOLUME DOWN UP, VOLUME UP UP
[    7.620] [PMIC_KEYS] VOLUME UP PRESSED: KEY CODE 34 (THE FIRST; THE NEXT NOT LOGGED)
[    9.227] [PMIC_KEYS] VOLUME DOWN PRESSED: KEY CODE 35 (THE FIRST; THE NEXT NOT LOGGED)
[   11.258] [PMIC_KEYS] POWER PRESSED (THE FIRST; THE NEXT NOT LOGGED)
[INIT] JR510 NODES: SD HOST 3, DWC2 2, SPMI 1; 0 REFUSED (-1: NONE)
```

What it shows (this phone, this build, MC-12.1): the service's start line, `pmic_keys`' start lines and each key's first press read through the service. Not shown yet: the reboot reason written by init before a restart (the phone did not reach the PC's fastboot after this run: the USB port showed a failed descriptor, so the return was by hand).
