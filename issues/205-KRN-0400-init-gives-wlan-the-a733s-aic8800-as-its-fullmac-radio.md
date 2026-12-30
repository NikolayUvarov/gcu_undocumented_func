# 205-KRN-0400 — `init` gives `wlan` the A733's `aic8800` as its FullMAC radio

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** in progress (2026-12-30: in `main` since 13f6ae31f, 2026-12-24, with 178-KRN-0341's part B and 205-DRV-0141; joined on the board from `main` on 2026-12-30, both bands; for KRN to close) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request: `KRN/2026-12-16T1404Z-MOB-request-init-gives-wlan-aic8800-as-its-fullmac-radio.md`, for 205-DRV-0141.

- `aic8800` serves `idl/wlanfm.wit` 1.1 when it finds an endpoint in `SLOT_SERVICE`. Without one, it keeps its passive bench scans.
- That code is on `claude/205-DRV-0141-aic8800-wlanfm`, host-tested only.
- On the A733, `init` gives it no endpoint, and `wlan` does not take it as a radio.
- 100004-KRN-0318 did the same for the H5's `bcm_fmac`.

## Plan

KRN's decisions of 2026-12-16:

1. **The endpoint.** `aic8800` gets a server endpoint in `SLOT_SERVICE`, as `bcm_fmac` does. Its other grants stay as on the bench branch (205-KRN-0388/0389):
   - SDC1's page;
   - the `sunxi_i2c#1` client;
   - R_PIO's page;
   - the read-only firmware scope.
2. **The radio.**
   - `aic8800` joins `RADIOS`, before `wlansim`, and `FULLMAC_RADIOS`.
   - `wlan` is then started with `fullmac`.
   - wlanfm 1.1 keeps 1.0's calls, so `wlan` takes it unchanged.
3. **The order: by start order, not by waiting.**
   - Through `services::MOVED`, `sunxi_i2c#1` and `aic8800` start before `wlan` and after `vfs_server`.
   - `init`'s SDC1 set-up keeps its place before the privilege drop.
   - `wlan` gets no code that waits for a late radio.
   - A board where `aic8800` does not start (no card, a refused grant) starts `wlan` as today: with another radio, or not at all when there is none.
   - Nothing else moves, and other platforms' order is unchanged.
4. **A safe start** leaves `aic8800` out like the other radios: the firmware load is its risky step.
   - The left-out set is a bit mask (`SAFE_LEFT_OUT`, `radio_bits`).
   - If adding it needs the mask widened, tell KRN before widening it: that changes a recorded format.
5. **The stack.** The ELF's 512 KiB stack is within `STACK_MAX_BYTES`. Any change to `init`'s or the kernel's accounting it needs is part of this task. There is no ABI change.
6. **Landing.** It lands with 205-DRV-0141 or after it, since `aic8800` is not in main. KRN reviews the `init` diff before the landing request.

## Acceptance criteria

1. `services_host`, on the A733's service set: `aic8800` before `wlan`, after `vfs_server` and `sunxi_i2c#1`. The other platforms' order is unchanged.
2. `init` builds for both architectures. The QEMU suites pass with `wlan` still taking `wlansim` there.
3. On the A733 (MC-12.1): `wlan` started with `fullmac` over `aic8800`, then a scan through `wifi`.
   - The join is the maintainer's, with his own script.
   - Nothing is claimed until it is seen.

## Progress, 2026-12-19 (MOB)

Branch `claude/205-KRN-0400-aic8800-wlan`, on `claude/205-DRV-0141-aic8800-wlanfm`; f29c4c29a is init's part.

1. **The endpoint.** The `aic8800` arm adds `SLOT_SERVICE`, a server endpoint, as `bcm_fmac`'s; its other grants are as
   on the bench branch. `HOLDS` names it.
2. **The radio.** `RADIOS` is `bcm_wifi, bcm_fmac, rtw88_wifi, rtw89_wifi, aic8800, wlansim`; `FULLMAC_RADIOS` is
   `bcm_fmac, aic8800`; `BEFORE` has `(wlan, aic8800)`. `wlan` is unchanged.
3. **The order.** `services::MOVED` may now name an instance, and a moved unit may follow another:
   `services::Order` places each image, its instances, then what MOVED puts after each, and init's `boot_order` and
   `services_host` both use it. `("sunxi_i2c#1", "vfs_server")` and `("aic8800", "sunxi_i2c#1")`: S_TWI0 starts after
   `vfs_server` and `usb_hid`, `aic8800` right after it, both before `wlan`. On the board (boot 1, `[INIT] STARTED
   sunxi_i2c#1` at 3.74 s, the rails read at 3.75 s, `wlan` at 4.99 s) `wlan` came up before the firmware load ended,
   said `THE RADIO HAS NOT ANSWERED IN 2 S: SERVING WITHOUT IT, ASKING AGAIN`, and took the radio at 8.5 s, with no
   waiting code added.
4. **The safe start: not done then, KRN's to decide; decided and done since (below).** The recorded mask is a `u8` (`safe::bit` gives 0 from index 8), and
   `SAFE_LEFT_OUT` already has nine entries (`display` at 8, without a bit). Putting `aic8800` among the radios would
   move `video_gw`'s to `bt_hci`'s recorded bits and push `bt_hci` out. So `aic8800` stands at index 9, without a bit:
   no recorded bit moves, and a safe start does not leave it out. Widening the mask is a change of the recorded mark,
   asked of KRN (`KRN/2026-12-19T…-MOB-…` on internal-dev-messages).
5. **The stack.** The ELF asks 512 KiB through PT_GNU_STACK, within `STACK_MAX_BYTES` (8 MiB); the kernel takes it
   (`kernel/src/elf.rs`). No accounting change was needed; it ran in the five boots.
6. **ABI.** `aic8800` was handoff 54 then; the numbers of this branch now are below. The syscall ABI does not change.

**Tests.** `services_host` 28 (two new: the A733's radio and its bus after `vfs_server` and before `wlan`, the other
units in the image-only order; a moved unit after an instance or another moved one), `svc_host` 7, `boot_abi_host`,
`fdt_host` 22, `safe_start_host` 8; the full host suite and the builds as the landing request says.

**On the board (MC-12.1):** `wlan` started with `fullmac` over `aic8800`, joined the maintainer's network, DHCP, a ping
of the gateway and Effector over Wi-Fi: 205-DRV-0141, "The join on the board, 2026-12-19". The join was the
maintainer's network by his file, allowed that day ("пароль уже передавался агентам, можно его использовать").

## KRN's and NET's review, 2026-12-20, and what was done, 2026-12-23

`MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md` accepted KRN's part with conditions. KRN's decisions:

1. **`services::Order` is accepted.** Asked: say an incomplete order at boot, and name the iterator.
   - `init` says once `THE START ORDER HOLDS n UNITS, NOT m` when a unit besides itself has no place, and starts the
     placed ones only.
   - The iterator is `units()`.
2. **The safe start's mark is widened to `u16`, version 3.** Six bytes: the version, the slot, and two little-endian masks.
   - `aic8800` stands with the radios, and `display` keeps its place with a bit of its own.
   - A version 2 mark is not read. It gives `Unknown` for that one boot, and init's line names the version (MC-12.4).
   - With ten names, three of init's lines passed logd's 200 bytes. Their texts are shorter, and a compile-time check
     holds the list to sixteen entries and to the record.
3. **R_PIO's whole page is held only with the TCB stated.** `docs/profile/aarch64/README.md`, its `tcb.md` and
   `bootstrap.md` say so.
   - KRN asked which other functions the page reaches. The table is in `hwdocs/aic8800.md`: S_TWI0 (PL0, PL1), so the
     AXP8191's bus, is among them. So are the NVMe slot's power (PL3), the clock's bus (PL10, PL11) and the Bluetooth
     pins.
   - Narrowing the grant to PM1 is a KRN task to come, numbered after this lands.
4. **The handoff, on top of part B.** KRN named 55, on a `main` at 53. `msgd` has taken 54 since (950-KRN-0425), so part B
   is 55 and `aic8800` is **handoff 56**: 71 images, `BootInfo` 1688 bytes, `ABI_AT_THE_HANDOFF` 49. There are nine
   service instances, `sunxi_mmc#1` and `sunxi_i2c#1` among them.
5. **205-KRN-0375 goes on its own.** Its kernel change, and 205-KRN-0350's NVMe policy that needs it, left this branch
   for a branch and a request of their own.
6. **NET's three conditions** are 205-DRV-0141's.

7. **The clock chip's bus, found on 2026-12-23 after the first landing request.** With `aic8800` started first, R_TWI2 was
   refused and the A733's HYM8563 was not read. The chip has no battery, so what was lost is the time across a restart
   without a power loss; after a power-off the time comes from NTP either way. The board's logs of 2026-12-19 and
   2026-12-20 already showed it, and the request missed it. Fixed in `init/src/r_pio.rs`; the account is in
   [205-KRN-0360](205-KRN-0360-a733s-r-twi2-in-init.md).

**What had not run on the board then** (the mark's version 3, the HYM8563's read beside `aic8800`, the order's line, the changed `aic8800`) ran there on 2026-12-30, below.

## The A733 on `main`, 2026-12-30 (MOB)

The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board). Criterion 3 is met for that board and those builds.

- **The radio's start and the order.** `aic8800` before `wlan`, which logged `FULLMAC RADIO …, 38 CHANNELS OF ITS OWN`; no `THE START ORDER HOLDS` line. On the same boot (image M) `sunxi_i2c` started and `rtc` read the clock chip.
- **The start marks.** `EVERY START OF THE SAFE START'S LIST SETTLED` at 37 s and `A MINUTE PAST READY: THE RUN'S MARK CLEARED` at 67.5 s; no `NO RUN MARK`.
- **The safe start** (image S, the mark's bytes put by the bench loader). `NOT STARTED: aic8800, display`, the agent online over the wire, `aic8800 STARTED AGAIN BY ITSELF 120 S PAST READY`, then a join.
- **2.4 GHz** (images S and T). Joined on the first try. On T, with `default card 2`, 205 of 205 gateway pings over Wi-Fi in 17 minutes, three group rekeys answered, no link lost, no frame dropped.
- **5 GHz** (image M). Joined on the third try, held 28 s, then deauthenticated by an access point that left the air within two minutes; the long hold at 5 GHz is that of 2026-12-19, on its own build.

## Related

- 100004-KRN-0318 (the same for `bcm_fmac`).
- 205-DRV-0141.
- 205-KRN-0388 and 205-KRN-0389 (the radio's other grants).
- [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done) (the A733's interrupt lines above SPI 15, in `main` since round 246; SDC1's SPI 162 may be lent to `aic8800` through `PLATFORM_NODE_IRQ`, not yet shown on the board).
- NET's wlanfm 1.1 review: `ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md`.
