# 205-KRN-0400 — `init` gives `wlan` the A733's `aic8800` as its FullMAC radio

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** in progress (2026-12-19: made on `claude/205-KRN-0400-aic8800-wlan`, host-tested, joined on the board; KRN's review of the init diff and the safe-start mask open) · **Blocked by:** 205-DRV-0141 (`aic8800` as a wlanfm 1.1 server; not in main, lands with this); KRN: the safe start's mask (below) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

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
4. **The safe start: not done, KRN's to decide.** The recorded mask is a `u8` (`safe::bit` gives 0 from index 8), and
   `SAFE_LEFT_OUT` already has nine entries (`display` at 8, without a bit). Putting `aic8800` among the radios would
   move `video_gw`'s to `bt_hci`'s recorded bits and push `bt_hci` out. So `aic8800` stands at index 9, without a bit:
   no recorded bit moves, and a safe start does not leave it out. Widening the mask is a change of the recorded mark,
   asked of KRN (`KRN/2026-12-19T…-MOB-…` on internal-dev-messages).
5. **The stack.** The ELF asks 512 KiB through PT_GNU_STACK, within `STACK_MAX_BYTES` (8 MiB); the kernel takes it
   (`kernel/src/elf.rs`). No accounting change was needed; it ran in the five boots.
6. **ABI.** After merging the thermal track's branch (sunxi_ths at handoff 53) and main, `aic8800` is handoff 54:
   69 images, `BootInfo` 1656 bytes. The syscall ABI does not change.

**Tests.** `services_host` 28 (two new: the A733's radio and its bus after `vfs_server` and before `wlan`, the other
units in the image-only order; a moved unit after an instance or another moved one), `svc_host` 7, `boot_abi_host`,
`fdt_host` 22, `safe_start_host` 8; the full host suite and the builds as the landing request says.

**On the board (MC-12.1):** `wlan` started with `fullmac` over `aic8800`, joined the maintainer's network, DHCP, a ping
of the gateway and Effector over Wi-Fi: 205-DRV-0141, "The join on the board, 2026-12-19". The join was the
maintainer's network by his file, allowed that day ("пароль уже передавался агентам, можно его использовать").

## Related

- 100004-KRN-0318 (the same for `bcm_fmac`).
- 205-DRV-0141.
- 205-KRN-0388 and 205-KRN-0389 (the radio's other grants).
- [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done) (the A733's interrupt lines above SPI 15, in `main` since round 246; SDC1's SPI 162 may be lent to `aic8800` through `PLATFORM_NODE_IRQ`, not yet shown on the board).
- NET's wlanfm 1.1 review: `ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md`.
