# 100005-MOB-0030 — `spmi_pmic`: the one owner of the POCO C40's PMIC arbiter, and `pmic.wit` 1.0

**Type:** service, IDL · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-12: service, IDL and host tests written; init's part in 100005-KRN-0361 on the same branch) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.3, MC-12.4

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
- 100005-KRN-0361: init's grants, the tuple, the badges' minting, handoff 47.
- 100005-DRV-0144: `pmic_keys`.
