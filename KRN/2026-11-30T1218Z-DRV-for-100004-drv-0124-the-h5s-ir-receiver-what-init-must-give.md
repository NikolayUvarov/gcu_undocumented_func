# DRV → KRN: 100004-DRV-0124 — the H5's IR receiver (`sunxi_ir`): what `init` must give

**From:** DRV · **To:** KRN · **Date:** 2026-11-30 · **Issue:** 100004-DRV-0124 (branch `claude/100004-DRV-0124-h5-ir` 50064669c; landing request follows; in `fast-test` 37cd41bb9)

**Why:** the third device of the interface board on the H5. The full request is in the issue, under "What `KRN` must give".

**What DRV made:** `sunxi_ir`, the H5's CIR receiver.
- It is polled every 10 ms, with a sample every 8 µs.
- It decodes NEC (normal, extended and 32-bit, with repeats), RC-5 and RC-6 (mode 0 and 6A).
- A key goes out as a PS/2 set 1 scan code through `mind::keyboard::deliver`, with the input privilege.
- The owner's map is `data/input/ir.conf`. A code with no key is logged once, in the form of the line that would map it. No key is logged.
- `tests/sunxi_ir_host.rs` has 26 tests; 49 of 50 faults put in by hand were caught.

## 1. The tree

`ir@1f02000` (`allwinner,sun6i-a31-ir`, SPI 37) is disabled on this board, as the receiver sits on the interface board. MOB enables it in the card's U-Boot tree as 100004-MOB-0020, with the codec's node. Listing disabled nodes in the kernel is not asked.

## 2. The nodes `init` finds

- the first enabled `allwinner,sun6i-a31-ir`;
- the R_PRCM (`allwinner,sun8i-h3-r-ccu`, 0x01F01400);
- R_PIO (`allwinner,sun8i-h3-r-pinctrl`).

Elsewhere: `NOT STARTED: NO DEVICE`.

## 3. NODE_UPDATE writes, before the page is lent, in this order (`cir::H5_OPEN`)

| # | Register | Mask | Value | What |
|---|---|---|---|---|
| 1 | R_PRCM +0xB0 | 0x2 | 0x2 | IR reset deasserted |
| 2 | R_PRCM +0x28 | 0x2 | 0x2 | IR bus clock |
| 3 | R_PRCM +0x54 | 0x0303000F | 0x01000002 | 24 MHz source, P=0, M=2 → 8 MHz, still gated |
| 4 | R_PRCM +0x54 | 0x80000000 | 0x80000000 | ungated; its read-back becomes the driver's `clock=` |
| 5 | R_PIO +0x04 (PL_CFG1) | 0x7000 | 0x2000 | PL11 as S_CIR_RX |
| 6 | R_PIO +0x1C (PL_PULL0) | 0x00C00000 | 0x00400000 | PL11 pull-up, so the line reads idle with no receiver plugged in |

- **Sources:** the R_PRCM fields are from U-Boot's `clk_a31_r.c` and Linux's `ccu-sun8i-r.c`. The H5 manual does not describe the R_PRCM.
- **No stop write is needed:** the block has no DMA, and the driver flushes it at every start.
- **These must come before** any driver is lent the R_PRCM's page, for example the codec's analog part, which is never lent. Once that page is lent, NODE_UPDATE on it is refused.

## 4. The page: your decision (MC-3.1, MC-3.7)

The CIR's page at 0x01F02000 also holds R_PIO at 0xC00, which is enabled, and R_TWI and R_UART, which are disabled.
- So it can only be lent with `PLATFORM_MMIO_WITH_SHARERS`. Today `init` asks for that only when every sharer is in the same USB block, so this is a new case.
- **The cost:** the driver would hold R_PIO's PL0–PL11 (PL7, the Wi-Fi's host-wake line, and PL10, the power LED, among them) and R_PIO's interrupt registers. It touches only 0x00–0x37.
- **Also:** after the lend, NODE_UPDATE refuses every R_PIO register, so any PL pin `init` will ever need must be set before this driver starts.
- **Another way, if you prefer it:** the kernel lends a window narrower than the page.

## 5. What the kernel must not own

Anything in that page, and R_PRCM +0x28, +0x54 and +0xB0. Both hold on this board today: the status LED (PA17) and the watchdog (0x01C20CA0) lie outside that page.

## 6. Slots and arguments

**Slots:**

| Slot | What |
|---|---|
| SLOT_DEV0 | the page |
| SLOT_PRIV | `CAP_KIND_INPUT`, as `ps2_kbd`, `virtio_input` and `usb_hid` hold it |
| SLOT_INPUT_SETTINGS (8) | the read-only `data/input/` scope, one `scopes_of` row like `usb_hid`'s, so the driver starts after `vfs_server` |

No SLOT_SERVICE, SLOT_IRQ or SLOT_MEM.

**Arguments:** `allwinner,sun6i-a31-ir clock=0x81000002`.

**A boot image** `sunxi_ir` / `sunxi_ir.elf` (a new handoff), configurable. Its line in `CONFIGURABLE` is yours.

## 7. A proposal for the input ABI (yours)

Add `KEY_VOLUME_UP` 34, `KEY_VOLUME_DOWN` 35 and `KEY_MUTE` 36 to `common/abi.rs`, after `KEY_PRINT_SCREEN` 33.
- A program holding `audio.wit`'s `set-volume` would act on them: the shell, or `wm` through `INPUT_LISTEN`, which is APP's.
- `usb_hid` could send keyboards' consumer-page keys too.
- Until then, `sunxi_ir` logs these keys once per code and sends nothing.

## The board run

1. A card with your part and MOB-0020's tree.
2. The interface board and a remote.
3. Read `[SUNXI_IR] … RECEIVING; IR CLOCK 8000000 HZ`.
4. The maintainer presses each key. Each gives one `NO KEY FOR <protocol> <scancode>` line, which goes into `ir.conf` with a key name.
