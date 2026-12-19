# 100004-DRV-0124 — `sunxi_ir`: the IR receiver on the Orange Pi Zero Plus 2's expansion board (the H5's CIR receiver)

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-13: the LED-strip remote's key map delivered to the H5's data/inbox; the owner's copy and the presses asked) · **Blocked by:** remote button mapping and application delivery; later volume-key branch is not in main · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-2.3, MC-3.1, MC-3.7, MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

Phase 1 landed in `07154d217` on 2026-12-02; the tree and KRN-0317
startup are no longer blockers. On combined release 202612071704
(`541283cda`), the LED-strip remote produced fourteen NECX codes at address
0x00ef. [The profile record](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#2026-12-07-slot-update-display-and-ir)
separates reception from mapped-key delivery. The later volume-key branch
`54f690f8d` is NOT an ancestor of main at this audit. Its bench evidence
does not make that code landed. Button labels, mapping and delivery remain.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

**The maintainer (2026-11-30):** the Orange Pi Zero's expansion board is plugged into the H5 board's 13-pin header: two USB ports, audio out, a microphone and an IR receiver. Every device on it is to be supported. This task is the IR receiver.

**The receiver is read by the H5's CIR receiver, R_CIR-RX** (H5 manual v1.0, 9.4):
- 1 KiB at 0x01F02000, in the R_ domain (the manual's memory map, 3.1).
- A 64-byte RX FIFO of run-length samples. Each byte is a level (bit 7, 1 for a burst once the input is inverted) and its length in samples less one (bits 6:0; a longer level takes more bytes).
- Its registers:

| Offset | Register | What the driver uses |
|---|---|---|
| 0x00 | CIR_CTL | bits 5:4 = 11 CIR mode; bit 1 the receiver; bit 0 the global enable, whose disable flushes the FIFO |
| 0x10 | CIR_RXCTL | bit 2 RPPI, the input inverted (reset value 1) |
| 0x20 | CIR_RXFIFO | bits 7:0, a byte popped per read |
| 0x2C | CIR_RXINT | left 0: no interrupt, no DMA request |
| 0x30 | CIR_RXSTA | bits 14:8 the bytes in the FIFO; 7 busy; 4 RA, 1 RPE (a packet ended), 0 ROI (overrun), each cleared by writing 1 |
| 0x34 | CIR_CONFIG | SCS2 (24) and SCS (1:0), the sample clock: ir_clk/64, /128, /256, /512 or ir_clk; ATHC (23), ATHR (22:16); ITHR (15:8), a packet ends after (ITHR + 1) × 128 samples of one level; NTHR (7:2), pulses of NTHR samples or fewer dropped. Reset value 0x1828 |

- Its line: SPI 37 (the manual's interrupt 69; the tree's `interrupts`).
- Its pin: **PL11, function 2 (S_CIR_RX)**, `PL_CFG1` bits 14:12, reset 7 (disabled); its pull in `PL_PULL0` bits 23:22 (the manual's 4.22, R_PIO at 0x01F02C00). The H5 has S_CIR_RX on PL11 alone (the manual's pin table), so the header's IR pin can only be PL11. The board's schematic has not been read.
- **Its clocks and reset are in the R_PRCM** (0x01F01400), which the H5 manual does not describe. From U-Boot's `clk_a31_r.c` and Linux's `ccu-sun8i-r.c` (v6.12), which agree on the first two:
  - the APB0 bus gate: +0x28, bit 1;
  - the APB0 reset: +0xB0, bit 1 (1: deasserted);
  - the IR module clock (Linux's alone): +0x54, the source in bits 25:24 (0 the 32 kHz oscillator, 1 the 24 MHz one), P in 17:16 (÷2^P), M in 3:0 (÷(M+1)), the gate in bit 31.
- **The manual contradicts itself on ATHC.** Its field says 0 counts ATHR in samples; its formula, in 128 samples. The driver leaves both 0, as Linux does. If the second reading holds, a frame's first burst loses about 1 ms. NEC's leader still decodes; RC-5's first burst would not (the board run, below).

**What the tree says** (U-Boot v2026.10's `sun50i-h5-orangepi-zero-plus2.dts`, including `sun50i-h5.dtsi` and `sunxi-h3-h5.dtsi`; the same in Linux v6.12's, `tests/data/fdt/orangepi-zero-plus2-h5.dtb`):
- `ir@1f02000`: `allwinner,sun6i-a31-ir`; `reg = <0x01f02000 0x400>`; clocks `<&r_ccu CLK_APB0_IR>, <&r_ccu CLK_IR>`; `resets = <&r_ccu RST_APB0_IR>`; SPI 37.
- **`status = "disabled"`, and this board's file never enables it:** the receiver is not on the board, it is on the expansion board. Linux's Orange Pi PC2, which has one on board, enables it with `pinctrl-0 = <&r_ir_rx_pin>`.
- `r-ir-rx-pin` under R_PIO: `PL11`, `s_cir_rx`, no bias.
- `r_ccu`: `clock@1f01400`, `allwinner,sun8i-h3-r-ccu`, 0x100 bytes.
- `r_pio`: `pinctrl@1f02c00`, `allwinner,sun8i-h3-r-pinctrl`, 0x400 bytes.

**So nothing lends or opens it today:**
- The kernel lists enabled nodes only, so its table has no CIR.
- Its page, 0x01F02000–0x01F02FFF, holds R_CIR-RX, R_TWI (0x400, disabled), R_UART (0x800, disabled) and **R_PIO (0xC00, enabled)**. `PLATFORM_MMIO` refuses a page another node shares.
- Its bus clock, reset, module clock and pin are at their reset values unless the firmware set them; this card's U-Boot has no IR support, so by its configuration it does not. Not read on the board.

**The input path** (read for this task): a keyboard driver holds the input privilege (`CAP_KIND_INPUT`, in `SLOT_PRIV`) and sends each key as an event word with `SYSCALL_INPUT_EVENT`. `ps2_kbd`, `virtio_input` and `usb_hid` make PS/2 set 1 scan codes and feed the shared decoder (`mind::keys::Ps2`, `mind::keyboard::deliver`), which gives every key the same word whatever device sent it. `data/input/` is the input devices' settings directory, which `init` scopes read-only to `usb_hid` and `bt_hci` (700-KRN-0300).

## Plan

**Phase 1** (this branch): the driver, a host test against a model, and what `KRN` must give.

**Phase 2:** the volume keys, once `KRN` gave them codes (100004-KRN-0322, ABI 44); then the board run, below, once `KRN`'s part and the tree are in.

### Phase 1: the driver

**The crate `sunxi_ir`.** `02_build.sh` builds it for both architectures; it is not a boot image yet. It is written from the H5 manual's 9.4 and 4.22 and the protocols' public descriptions. Linux's `sunxi-cir.c`, `ccu-sun8i-r.c` and `ir-*-decoder.c` (v6.12) were read as a cross-check of register values, of the R_PRCM's layout and of the scancodes' layout; no code is taken.

- **`cir.rs`, the receiver:**
  - **The sample clock from the module clock init names** (`clock=`, the R_PRCM's +0x54 as written): the first of ir_clk/64, /128, /256, /512 with a period of 7.5 µs or more, refused past 30 µs. At 8 MHz, /64: 8 µs a sample, Linux's choice.
  - **Its start:** the receiver stopped (the FIFO flushed), CIR mode, CIR_CONFIG written and read back, the input inverted, no interrupt, its flags cleared, then the receiver and the global enable.
  - **The thresholds:** noise of 1 sample dropped (Linux's); a packet ends after 20 ms of one level (ITHR 19 at 8 µs), past NEC's 9 ms leader and short of a held key's next frame, so the gaps between frames do not fill the FIFO.
  - **Is it clocked?** CIR_CONFIG read back as zero means its bus clock is gated or its reset held, and is said as such.
  - **The drain:** every byte the status counts, oldest first, a few rounds; an overrun's place in them (a full FIFO keeps its oldest bytes); then the flags seen, cleared.
  - **It reaches only the CIR's 0x00–0x37** of the page, whatever else the page holds.
- **`decode.rs`, frames and protocols:**
  - **Frames:** runs of one level joined; spaces before a frame's first burst dropped; a frame ends at a space of 7 ms, at the receiver's packet end, or after 40 ms of silence; more than 128 levels is dropped as too long; the rest of a frame an overrun cut is dropped up to its end.
  - **NEC:** 32 bits, least significant first, in the scancodes Linux's keymaps use: `nec` (address << 8 | command, both inverses right), `necx` (16-bit address), `nec32` (no command inverse); and the repeat code. Bounds that take ±15 % of a remote's own timing and a receiver that lengthens bursts.
  - **RC-5:** 14 Manchester bits of 1.778 ms; scancode address << 8 | the 7-bit command (the field bit inverted); the toggle.
  - **RC-6:** the leader; mode 0 (16 bits, its trailer the toggle) and mode 6A (20, 24, 32 bits); a 32-bit code of customer 0x800F is an MCE remote's, its bit 15 the toggle, taken out of the scancode as Linux does.
  - **Manchester levels** within 45 % of a unit.
  - A frame of no protocol is handed on whole.
- **`keymap.rs`, keys:**
  - **Built in, only what a protocol's own command set fixes, no particular remote's:**
    - RC-5 system 0 (TV 1): digits 0–9, mute 13, volume 16 and 17, the cursor 80, 81, 85, 86 and its acknowledge 87 (Philips' command tables);
    - the MCE remotes' RC-6 codes: digits 0x800F0400–09, Enter 0B, mute 0E, volume 10 and 11, the arrows 1E–21, OK 22, Back 23 (Microsoft's eHome remote; the values checked against Linux's `rc-rc6-mce` keymap).
    - NEC has no common command set: none.
  - **`data/input/ir.conf`, the owner's map,** lines `<protocol> <scancode> <key>` (`#` a comment), read through the read-only scope of `data/input/` at start and every 2 s between frames, first before the built-in table; 96 lines kept. Protocols: `nec necx nec32 rc5 rc6 rc6-mce rc6-6a-20 rc6-6a-24 rc6-6a-32`. Keys: `up down left right enter ok esc back backspace tab home end pageup pagedown insert delete space 0`–`9` `f1`–`f12` `volumeup volumedown mute`. A scancode its protocol cannot have is a bad line.
  - **A held key** repeats as a USB keyboard's: after 500 ms, then once each frame or NEC repeat code. The same code within 200 ms is the key held; a flipped toggle is a new press at once.
- **`receiver.rs`:** the drain, the assembler and the frame ends together, polled.
- **`main.rs`:**
  - its arguments: the node's compatible string (the A31 family's: `allwinner,sun6i-a31-ir`, `-sun50i-a64-ir`, `-sun50i-h6-ir`, `-sun50i-h616-ir`) and `clock=`;
  - polled every 10 ms: the FIFO holds some 40 ms of the densest frame;
  - a key goes on as a press and a release of its PS/2 set 1 scan code through a decoder of its own and `mind::keyboard::deliver`, so a program sees the word a keyboard's key gives;
  - **no key is logged** (a remote's digits may be a code). A code with no key is logged once, as the line that maps it: `NO KEY FOR nec 0x0018: A LINE "nec 0x0018 <key>" IN data/input/ir.conf GIVES IT ONE`. The first 16 frames of no protocol are logged with their first 12 levels, then each 64th; overruns at each power of two;
  - **volume and mute** go as presses of `KEY_VOLUME_UP`, `KEY_VOLUME_DOWN` and `KEY_MUTE` (ABI 44, 100004-KRN-0322), as the shared decoder has no scan code for them (phase 2, below);
  - without the input privilege it still logs codes, which is enough to learn a remote.

**Tests.** `tests/sunxi_ir_host.rs`, run by `scripts/host_tests.sh` as every `tests/*_host.rs` is, has 26 tests.
- **A model of the CIR** from the manual: it samples a line at its sample clock, drops noise pulses, ends a packet after its idle threshold and run-length codes the levels into a 64-byte FIFO that overruns. It can also leave the ending level out of the FIFO, or not raise RPE, with an idle threshold of its own, for a reading of the manual other than ours.
- **Synthetic pulse trains:**
  - NEC, extended NEC, NEC32 and repeat codes;
  - RC-5 with both field values and last bits;
  - RC-6 mode 0, MCE and 6A of 20, 24 and 32 bits;
  - timing scaled by 0.8 to 1.2, and bursts 120 µs longer with spaces as much shorter;
  - timing beyond, and malformed frames, refused;
  - Sony's SIRC, handed on undecoded.
- **Through the model:**
  - the start, from a state another driver left;
  - an unclocked block;
  - NEC at 8 and 24 MHz;
  - a held key's repeat codes;
  - RC-5 and RC-6;
  - a one-sample glitch;
  - the packet's end 20 ms after a frame;
  - a FIFO overrun, polled late and while the frame goes on;
  - a gap alone ending a frame; RPE alone; silence alone;
  - RPE read once the next frame began;
  - a frame of 299 levels;
  - only the CIR's registers touched.
- **Keys:**
  - presses, held keys and toggles;
  - the built-in tables and the file (bad lines, scancodes too wide, the file first, 96 kept);
  - each key's scan code through `libmind`'s own PS/2 decoder, giving `KEY_UP`, `KEY_ENTER`, a digit's character and so on.
- **The H5's tree:**
  - the CIR's node, disabled, and its pin group;
  - the kernel's table without it, and with it enabled, R_PIO its page's only sharer;
  - the kernel's status LED and watchdog outside that page;
  - the R_PRCM's page shared with the analog codec's register;
  - init's writes inside their nodes' ranges, in order, giving 0x81000002 (8 MHz), PL_CFG1 0x00002777 and PL_PULL0 0x00400005 from the manual's reset values.

**Faults put in by hand,** one at a time, the tests built and run after each (a script kept off the branch): 49 of 50 caught.
- the input not inverted; no stop first; no noise threshold;
- an idle threshold of 26 ms; one of 5 ms;
- a sample clock too fine; durations from a fixed divider;
- the flags never cleared; no overrun reported;
- interrupts or flags left as found;
- the level bit inverted; the run length off by one;
- no clock check; a 6 MHz module clock; PL10 muxed for PL11; the gate before the reset; a gated clock taken;
- a lost frame kept, or its rest handed on;
- RPE taken while the receiver is busy; RPE ignored; silence ignored;
- runs of one level not joined; no gap rule; no length bound;
- NEC bits reversed; the extended address's bytes swapped; no NEC32; no closing burst checked; the 1's bound into the gap between 0 and 1;
- RC-5's field not inverted, its last space not taken, its polarity reversed;
- the MCE toggle kept; RC-6's trailer of normal width; mode 0 of any length; no Manchester tolerance;
- no repeat delay; a held window of 2 s; the toggle ignored; NEC's repeat code repeating any key;
- the built-in table before the file; scancode widths unchecked; lines past 96 not counted; an unmapped code said each time;
- a digit's scan code off by one; Up sent as Down; RC-5's cursor up at volume up.

**The one not caught:** an overrun first seen in a later round of one drain is placed before that round's bytes. The model's time stands still during a drain, so it cannot overflow between two status reads.

**Not kept, as they decide nothing:** RC-5's start bit (the idle line's space and the first burst make it 1 by construction) and RC-6's (after the leader's space it can only begin with a burst). Faults in them were not caught, so the code went.

**QEMU has no path:** QEMU has no Allwinner CIR, in `virt` or anywhere, and none is invented.

### What `KRN` must give (the request)

1. **The node in the tree.** `ir@1f02000` must be enabled in the tree the card's U-Boot hands over, as Linux's Orange Pi PC2 does: `&ir { pinctrl-names = "default"; pinctrl-0 = <&r_ir_rx_pin>; status = "okay"; };`.
   - That is the card's U-Boot build (`scripts/board_uboot.sh`, `MOB`'s), for this board, whose 13-pin header the expansion board uses.
   - The other way, the kernel listing this disabled node, changes what the node table means. It is not asked.
2. **`init` finds:**
   - the first enabled node whose first compatible is `allwinner,sun6i-a31-ir` (the driver also takes the A64's, H6's and H616's, `sunxi_ir/src/cir.rs` `CIR`; only the H5's is asked now);
   - R_PRCM's, `allwinner,sun8i-h3-r-ccu`;
   - R_PIO's, `allwinner,sun8i-h3-r-pinctrl`.
   Elsewhere: `NOT STARTED: NO DEVICE`.
3. **`init`'s writes through `NODE_UPDATE`,** before it lends the CIR's page, in this order (`cir::H5_OPEN`):
   1. R_PRCM +0xB0, mask 0x2, value 0x2: the CIR's APB0 reset deasserted.
   2. R_PRCM +0x28, mask 0x2, value 0x2: its bus clock.
   3. R_PRCM +0x54, mask 0x0303000F, value 0x01000002: the IR module clock from the 24 MHz oscillator, P 0, M 2, 8 MHz, still gated.
   4. R_PRCM +0x54, mask 0x80000000, value 0x80000000: ungated. Its read-back is the driver's `clock=`, 0x81000002 from a zero register.
   5. R_PIO +0x04 (`PL_CFG1`), mask 0x7000, value 0x2000: PL11 as S_CIR_RX.
   6. R_PIO +0x1C (`PL_PULL0`), mask 0x00C00000, value 0x00400000: PL11's pull-up, so the line reads idle with no receiver on the header (the tree's group has no bias; a receiver's output drives or pulls it up anyway).
   - **No stop write is needed:** the block has no DMA, and the driver stops and flushes it at each start. To close it for good: `cir::H5_CLOSE`, the module clock's gate, the bus clock, then the reset asserted.
4. **The page.** 0x01F02000, 4 KiB, holds R_PIO's registers too.
   - `PLATFORM_MMIO` refuses it: `NOT LENT: ITS PAGES AT 0x1F02000 HOLD NODE n'S REGISTERS (allwinner,sun8i-h3-r-pinctrl)`.
   - So it can only be `PLATFORM_MMIO_WITH_SHARERS`: once, the whole page. `init` asks for that today only where every sharer is the same USB block's, so this is a second case, and `KRN`'s decision (MC-3.1, MC-3.7).
   - **What it gives the driver:** R_PIO's PL0–PL11, among them PL7 (the Wi-Fi's host-wake line in the tree) and PL10 (the green power LED), and R_PIO's interrupt registers, besides the disabled R_TWI and R_UART. The driver touches only the CIR's 0x00–0x37 (the host test's model holds it to that); the page is the MMU's finest grain.
   - **What it takes from `init`:** once the page is lent, `NODE_UPDATE` refuses every R_PIO register (`lent` holds the whole page). Every PL pin `init` will ever set must be set before this driver starts.
5. **What the kernel must not own:** anything in that page, and the R_PRCM's +0x28, +0x54 and +0xB0.
   - True on this board: its status LED is `PA17` in the main pin controller, and its watchdog the A31's at 0x01C20CA0 (`tests/sunxi_ir_host.rs`).
   - **On another board** whose status LED is on port L, the page is the kernel's, and this driver cannot run there.
   - **The R_PRCM's page** (0x01F01000) also holds the analog codec's control register (`allwinner,sun8i-h3-codec-analog`, 0x01F015C0). Once a driver is lent that page for the expansion board's audio, `NODE_UPDATE` on the R_PRCM is refused: these writes must come first, or the codec's controls go through `NODE_UPDATE` too.
6. **The slots:**
   - **`SLOT_DEV0`:** the page above.
   - **`SLOT_PRIV`:** the input privilege, `CAP_KIND_INPUT`, as `ps2_kbd`, `virtio_input` and `usb_hid` hold it. This is how its keys reach the focused program.
   - **`SLOT_INPUT_SETTINGS` (8):** the read-only scope of `data/input/`, one row in `scopes_of` as `usb_hid`'s, for `ir.conf`. So it starts after `vfs_server`. Without the scope it keeps the built-in table and says so once.
   - **No `SLOT_SERVICE`:** it serves nothing and sleeps between polls.
   - **No `SLOT_IRQ`:** it polls. SPI 37 is the CIR's line if an interrupt is wanted later.
   - **No `SLOT_MEM`.**
7. **Its arguments:** `allwinner,sun6i-a31-ir clock=0x81000002`, the clock being step 4's read-back. Without `clock=` it assumes 8 MHz and says so.
8. **A boot image `sunxi_ir`** (`sunxi_ir.elf`, a new handoff), or however `KRN` starts it. It is configurable as the other drivers are: `CONFIGURABLE` in `init/src/services.rs` is `KRN`'s, and this branch leaves it alone.

**A proposal for the input path** (`common/abi.rs`, `KRN`'s), made as [100004-KRN-0322](../issues-done/100004-KRN-0322-volume-key-codes.done) (ABI 44, round 200) and used by this driver since phase 2: key codes for volume up, volume down and mute, for example `KEY_VOLUME_UP` 34, `KEY_VOLUME_DOWN` 35, `KEY_MUTE` 36 after `KEY_PRINT_SCREEN` 33. With them:
- this driver sends the RC-5 and MCE codes that name them, and the owner's `volumeup` lines;
- `usb_hid` could send a keyboard's consumer-page keys;
- a program holding `audio.wit`'s `set-volume` (the shell, or `wm` through `INPUT_LISTEN`, `APP`'s) acts on them.
Until then they are logged and not sent.

## Acceptance criteria

- [x] Phase 1: the crate builds for x86-64 and aarch64; `tests/sunxi_ir_host.rs` passes (26 tests), and the faults put in by hand are caught but the one named above (this container, 2026-11-30).
- [x] QEMU: no path, said above.
- [x] Phase 2: volume up, volume down and mute sent as ABI 44's key codes; a code with no key logged with its address and command; `tests/sunxi_ir_host.rs` passes (29 tests) and the faults put in by hand are caught (Progress, phase 2).
- [x] The enabled CIR tree and KRN-0317 are in main; release 202612071704 records init starting the receiver with its node.
- [ ] **On the Zero Plus 2,** with the expansion board on the 13-pin header and a remote:
  - the kernel's `NODE_UPDATE` lines for the R_PRCM and R_PIO;
  - the driver's start line;
  - a press of each of the remote's keys gives a `NO KEY FOR` line (14 distinct physical codes received on 2026-12-07; a complete labelled inventory of this remote is not yet available);
  - with those lines in `data/input/ir.conf`, its arrows, OK, Back and digits reach the shell;
  - its volume and mute keys, taught there, give the driver's `VOLUME UP SENT AS KEY CODE 34` line and its kin.

  Recorded with the board, the expansion board, the remote and the build (MC-12.1). Not claimed until seen.
- [x] `docs/profile/aarch64-orangepi-zero-plus2` says what was seen.

## Progress

### 2026-12-07: fourteen codes from a physical LED-strip remote

The maintainer pressed buttons and identified the device as the remote for a multicolour LED-strip controller (model and printed button labels not supplied). On the same H5/expansion board and release 202612071704, source 541283cda21d62c8916b71ef6b3f87907e1982af, `sunxi_ir` PID 37 logged fourteen distinct **NECX** codes, each with address `0x00ef`:

```text
0xef04, 0xef05, 0xef06, 0xef08, 0xef09, 0xef0a, 0xef0c, 0xef0e, 0xef10, 0xef0d, 0xef01, 0xef00, 0xef12, 0xef16
```

Each was a `NO KEY FOR necx ...` line. This confirms the receiver's physical signal path and decoding of these button presses. It does not identify their printed labels, cover every key on the remote, or establish repeat/hold behavior. No `data/input/ir.conf` was written, so these codes have not been turned into navigation or volume actions. The foreground `keys` observer remains ready; its earlier synthetic F7 is not counted as an IR event. Raw log: `h5-ir-led-remote-2034.txt` in the private board archive.

### 2026-12-07: physical remote check prepared

At the maintainer's request, the H5's second console now runs `keys` (PID 60 on this boot). A synthetic F7 delivered over the owner's serial cable was reported as `code=F(7) mods=-`, confirming the foreground observer. This is not an IR reception test. The maintainer was asked for the remote's identity and separate presses of 1, 2, 3, Up, Down and OK; the later reply and physical reception result are recorded below. No mapping file was written. The receiver remains PID 37 on release 202612071704: the later diagnostic display updates did not activate a new slot.

### 2026-12-07: the CIR grant and receiver on the H5

Release **202612071704**, source **541283cda21d62c8916b71ef6b3f87907e1982af** (`main` 1ce4c4de3 plus DRV-0125's loop and these volume keys), confirmed in slot A after a Wi-Fi update. [Board evidence](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#2026-12-07-slot-update-display-and-ir) names the setup and boot log.

The log records `init`'s R_PRCM/R_PIO writes and the shared CIR/R_PIO page grant. At **5.262 s**, `sunxi_ir` reports `RECEIVING`, **8 MHz** IR clock, **8000 ns** samples, **20480 us** packet-end interval, polled every **10 ms**. At 5.412 s it reports no `data/input/ir.conf`, so only the built-in RC-5 TV/MCE tables apply. No physical remote press was captured during that startup check; the later LED-strip remote reception is recorded below. Taught-key and volume/mute delivery remain open. The 29 host cases passed on this source, as did the aarch64 build with fixtures.


### 2026-11-30, phase 1

The branch `claude/100004-DRV-0124-h5-ir` has:
- `sunxi_ir/` (cir, decode, receiver, keymap, main);
- `tests/sunxi_ir_host.rs`;
- `02_build.sh` building the crate;
- the board's profile row.

Nothing of `init`, `kernel/`, `common/` or `idl/` changed. Nothing ran on a board.

**Tested in this container (LEG9, WSL), on e27bcfc92 (`main` 4e40937d5 and this branch), `MIND_SSHD` an unpacked OpenSSH server:**
- `scripts/host_tests.sh`, all of it, after `./02_build.sh`: passed, `tests/sunxi_ir_host.rs`'s 26 tests among them.
- `scripts/ci_local.sh`:
  - build (x86), build (aarch64): passed; `sunxi_ir.elf` in both images, its `.mind_about` section in each.
  - aarch64: programs, shell and four CPUs: passed.
  - x86: keys, shell, tools: failed once in the tablet suite, which read `[WM] WINDOW 2 PID 35` before the line was whole (the whole line is in its QEMU log; other tracks' QEMU runs shared the machine). Run again alone it stopped at the cameras suite for want of `tests/video_stub`, which the group "build (x86 test programs)" makes. With that group: passed, 51 suites, the tablet's among them.

### 2026-12-03, phase 2: the volume keys

On `claude/100004-DRV-0124-ir-volume-keys`, from `main` 9324d1878 (round 200, ABI 44). Nothing of `init`, `kernel/`, `common/`, `libmind` or `idl/` changed. Nothing ran on a board.

**What changed in `sunxi_ir`:**
- **The volume keys go on.** `volumeup`, `volumedown` and `mute`, from the owner's lines in `data/input/ir.conf` or from the RC-5 TV and MCE remotes' own codes, are sent as presses of `KEY_VOLUME_UP` (34), `KEY_VOLUME_DOWN` (35) and `KEY_MUTE` (36), 100004-KRN-0322's codes:
  - the event word carries the key code, the decoder's modifiers, no character and no legacy byte, as no scan code made it (`keymap::press`);
  - the shared PS/2 decoder has no scan code for them, so they do not pass through it;
  - a held volume key repeats as any key: after 500 ms, then at each frame or NEC repeat code.
- **What goes on is decided in `keymap.rs`** (`Keymap::out`: a scan code for the decoder, a key code, or a code with no key), so the host test drives the same path `main.rs` takes.
- **A code with no key** is logged once with its address and command, so the maintainer can teach it: `NO KEY FOR nec 0x0418 (ADDRESS 0x04, COMMAND 0x18): A LINE "nec 0x0418 <key>" IN data/input/ir.conf GIVES IT ONE`. NEC32's address and command are 16 bits each; the other protocols' command is the scancode's low byte.
- **The first of each volume key sent is logged once,** for the board's check: `VOLUME UP SENT AS KEY CODE 34 (THE FIRST; THE NEXT NOT LOGGED)`, and the same for 35 VOLUME DOWN and 36 MUTE. Other keys are still not logged.
- **No default table:** this issue names no remote, so a NEC remote's codes are taught in `data/input/ir.conf`. The built-in RC-5 and MCE codes are the protocols' own, as before.

**Tests:** `tests/sunxi_ir_host.rs`, 29 tests (26 before):
- `a_remote_s_volume_keys_taught_in_ir_conf_go_on_as_their_own_key_codes`: a NEC remote of address 0x04 taught by three lines; volume up held some 800 ms through the receiver's model (the frame, then seven repeat codes), then volume down, mute, Up and an unknown code: a press, two repeats once held 500 ms, the other two key codes, Up's scan code, and the unknown code; without the file, none of them is a key.
- `the_protocols_own_volume_codes_go_on_as_key_codes`: RC-5's 16, 17 and 13 and the MCE codes; RC-5 volume up held (same toggle), then pressed again (the toggle flipped), through the receiver.
- `a_code_s_address_and_command_for_the_log`: each protocol's split, and decoded frames split back into what the remote sent.
- `keys_reach_the_input_path_as_a_keyboard_s`: the volume keys' event words (key code, pressed, no byte, no character, the modifiers), and `libmind`'s `Key::from_event` takes them as presses.

**Faults put in by hand,** one at a time, the test built and run after each (a script kept off the branch): 14 of 14 caught. Among them: a volume key with no code, up and down swapped, Enter given a code of its own, the word not pressed, a legacy byte, the modifiers dropped, held keys not held, an unknown code dropped, NEC's repeat code ignored, the `volumeup` name lost, RC-5's 16 made volume down, the MCE mute made Esc, NEC32 split as the others, and extended NEC's address cut to a byte.

**Built and tested here** (LEG9, WSL, 2026-12-03, on 603a77126: `main` 9324d1878 and this change; `MIND_SSHD` an unpacked OpenSSH server):
- `sunxi_ir` builds for aarch64 and x86-64 with no warnings.
- `scripts/ci_local.sh`, all passed:

  | Group | Time |
  |---|---|
  | build (x86) | 212 s |
  | host tests (all of `scripts/host_tests.sh`: `sunxi_ir_host`'s 29 and `keys_host` among them) | 1377 s |
  | build (aarch64) | 251 s |
  | aarch64: programs, shell and four CPUs (its `normal` suite reads `[INIT] sunxi_ir NOT STARTED: NO DEVICE` in QEMU) | 648 s |

- QEMU has no Allwinner CIR, so no suite runs the driver. No new IDL type: `idl_fuzz_host`'s list is unchanged.

**Who acts on the keys:** no program yet. A holder of `audio.wit`'s `set-volume` (the shell, or `wm` through `INPUT_LISTEN`) is `APP`'s, as 100004-KRN-0322 says. `keys` shows them as `code=Unknown`, as `mind::input::Code` names no volume key (`KRN`'s `libmind`).

### The board run, planned (phase 2)

**Before the run:**
- the tree and `KRN`'s 1–8 in a build;
- the board's card written from it with the cable's rights (`MOB`'s procedure);
- the expansion board on the 13-pin header, and a remote.

**Read in the boot log:**
1. `PLATFORM NODE n (allwinner,sun8i-h3-r-ccu) REGISTER +0xB0`, `+0x28` and `+0x54` (twice), then R_PIO's `+0x4` and `+0x1C`, each `old -> new` (in the system log since 100004-KRN-0309). The old values say what the firmware left.
2. `[SUNXI_IR] allwinner,sun6i-a31-ir: RECEIVING; IR CLOCK 8000000 HZ (FROM ITS ARGUMENT), A SAMPLE EACH 8000 NS, A PACKET ENDS AFTER 20480 US; POLLED EVERY 10 MS; NEC, RC-5 AND RC-6`.
3. The maintainer presses each key of his remote: one `NO KEY FOR <protocol> <scancode>` line a key.
4. Those lines, with key names, written to `data/input/ir.conf` from the shell: `data/input/ir.conf READ: n KEYS`. The arrows, OK, Back and digits then reach the shell.
5. The remote's volume and mute keys, taught as `volumeup`, `volumedown` and `mute`: one line each, the first time, `[SUNXI_IR] VOLUME UP SENT AS KEY CODE 34 (THE FIRST; THE NEXT NOT LOGGED)` (35 VOLUME DOWN, 36 MUTE). No program acts on them yet: that is `APP`'s (the shell or `wm`, as 100004-KRN-0322 says), and `keys` shows them as `code=Unknown`, as `mind::input`'s `Code` has no name for them (`KRN`'s).

**What each failure points to:**

| The line | What it points to |
|---|---|
| `ITS REGISTERS READ AS ZERO` | the R_PRCM's +0x28 or +0xB0 not opened |
| the start line, then nothing when keys are pressed | no samples: the module clock (+0x54), PL11's function, the header's IR pin not PL11 (the schematic), or the receiver's supply |
| `A FRAME OF NO PROTOCOL IT DECODES` with a first burst of about 8 ms where NEC sends 9 | the active threshold counts in 128 samples (the manual's formula, not its field): ATHC to be set to 1 |
| the same, every duration off by one factor | the module clock is not 8 MHz: the R_PRCM's +0x54 as read back |
| the same, with another leader | another protocol (Sony, Samsung, JVC): its levels are in the line, a decoder to add |
| `ITS FIFO OVERRAN` on most frames | polls later than 40 ms: the scheduler on this board; then SPI 37 as an interrupt |
| frames with no key pressed | light or noise on the line: PL11's pull-up, the receiver's supply |

**Not done in phase 1:**
- the interrupt;
- protocols other than NEC, RC-5 and RC-6 (Sony's SIRC, Samsung's, JVC's), and RC-5X;
- key releases (keyboards' decoder sends presses only);
- the expansion board's USB ports, audio out and microphone, which are other tasks.


### Board run on the H5, 2026-12-13 (MC-12.1)

A key map for the maintainer's LED-strip remote (NECX, address 0x00ef; its 24 keys in rows of four, mapped by position: bright+ Up, bright- Down, OFF Back, ON OK, R Left, B Right, G and W volume up and down, the colours digits 1-9 and 0, FLASH mute, the rest Tab, Backspace, Space, Enter, Esc) was delivered to the H5's `data/inbox/ir.conf` through Effector on 2026-12-13. The link's shell may not write `data/input/`, so the owner copies it there with one line at the board (`cat data/inbox/ir.conf > data/input/ir.conf`): asked, with the presses that criterion 4 needs. The bench releases of the day (202612130903 and after) carry the volume keys (54f690f8d) beside `main`.

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md), [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md) (`NODE_UPDATE`, the same shape of request), 100004-KRN-0303 (a page lent whole), [700-KRN-0300](700-KRN-0300-data-input-for-the-trackpad-drivers.md) (`data/input/`), [100004-DRV-0120](../issues-done/100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.done), `usb_hid` and `virtio_input` (the same input path).
