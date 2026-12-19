# 100004-DRV-0123 — The H5's audio codec: the Orange Pi Zero interface board's line-out and microphone through `audio_gw`

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** open (2026-12-11: codec and register-page fix in `main`; tones and continuous microphone replay heard; channel routing and post-fix beep check remain) · **Blocked by:** controlled speaker/cable L/R check and H5 rerun of APP-0165; init/tree/DMA prerequisites are in main · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-6.1, MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

The codec landed in `e8a13d2dc` (2026-11-30), and its register-page fix in
`4c2216c66` (2026-12-03). KRN-0316, the enabled board tree and DMA support
are present. [The December 8 listening audit](../issues-audit/2026-12-08-h5-audio-listening-audit.md)
records release 202612080506 (`3d5312f92`): audible tones and intelligible,
continuous five-second microphone replay. L/R sounded reversed through
unverified speakers/cables, and the tones pulsed. APP-0165's stream fix
`3f4371afd` is in main; it still needs this H5 listening check. No channel
swap or gapless hardware acceptance is inferred.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

**The maintainer (2026-11-30)** plugged the Orange Pi Zero interface board into the Zero Plus2's 13-pin header and wants every device on it supported: two USB ports, a line-out jack, a microphone and an IR receiver. This task is the sound: the line-out and the microphone. The USB ports are EHCI2/3 and OHCI2/3, for [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done); the IR receiver is a task of its own.

**Both are the H5's own codec.** The line-out is LINEOUTL/R and the microphone MICIN1 with MBIAS, dedicated balls of the SoC (manual 3.1, Pin Characteristics: AA3, Y3, W2, Y1, W3), so no pin is muxed. The manual calls MBIAS the "bias voltage output for the main microphone", and its enable sits in MIC1's register. So the board's one microphone is taken to be on MIC1. No schematic of the interface board was read here (linux-sunxi refused the fetch): the board run confirms it, and MIC2 is the fallback, a change of init's analog values only.

### What the board's tree says

From U-Boot v2026.10's `sun50i-h5-orangepi-zero-plus2.dts`, `sun50i-h5.dtsi` and `sunxi-h3-h5.dtsi`, the tree the card's U-Boot hands over. Linux v6.12's tree of that name (`tests/data/fdt/orangepi-zero-plus2-h5.dtb`) says the same.

- **`codec@1c22c00`:**
  - compatible `allwinner,sun8i-h3-codec`: the H5 has no codec compatible of its own;
  - 1 KiB at 0x01C22C00, GIC SPI 29 level high;
  - clocks `CLK_BUS_CODEC` ("apb") and `CLK_AC_DIG` ("codec"), reset `RST_BUS_CODEC`;
  - `dmas = <&dma 15>, <&dma 15>` ("rx", "tx");
  - `allwinner,codec-analog-controls` names the analog node;
  - **`status = "disabled"`**, and the board's file does not enable it. The kernel's node table holds enabled nodes only (`fdt::devices`), so `init` cannot lend it.
- **Linux enables it with an overlay,** `sun8i-orangepi-zero-interface-board.dtso` (U-Boot carries a copy in `arch/arm/dts`). It sets `&codec`, `&ehci2`, `&ehci3`, `&ohci2`, `&ohci3`, `&de` and `&ir` (with `r_ir_rx_pin`) okay. It names the H2+ Zero and the H3 Zero Plus2 as its bases; every label it uses is in `sunxi-h3-h5.dtsi`, which the H5 Zero Plus2's tree includes too.
- **`codec-analog@1f015c0`:** `allwinner,sun8i-h3-codec-analog`, 4 bytes at 0x01F015C0, no status (enabled). Its page, 0x01F01000, also holds the R_CCU (`clock@1f01400`, `allwinner,sun8i-h3-r-ccu`): never lent.
- **`dma-controller@1c02000`:** `allwinner,sun8i-h3-dma` (none of the H5's own either), 4 KiB at 0x01C02000, SPI 50, `CLK_BUS_DMA` and `RST_BUS_DMA`, enabled. Its page is its own.
- **`clock@1c20000`:** `allwinner,sun50i-h5-ccu`, 1 KiB at 0x01C20000. Its page also holds the pin controller and the timer and watchdog: never lent.
- **The codec's page, 0x01C22000,** also holds `i2s@1c22000`, `i2s@1c22400` and `i2s@1c22800`, all disabled. With the codec alone enabled, the page is its own.

`tests/sunxi_codec_host.rs` checks each of these in Linux's tree. It also checks that the codec's node, its status made `okay`, is lent alone with SPI 29.

### What the H5 manual says

The H5 user manual v1.0: 8.1 (Audio Codec), 4.11 (DMA), 4.3.4 (CCU), 8.2 (I2S/PCM, for the audio PLL's order).

- **The codec:**
  - a stereo DAC, 8 to 192 kHz, and a stereo ADC, 8 to 48 kHz;
  - inputs: MIC1 and MIC2 (differential, each with a boost of 0 dB or 24 to 42 dB) and a stereo line-in;
  - one stereo line-out, its volume in 31 steps of 1.5 dB (0 dB at the top, mute at the two lowest);
  - no headphone amplifier.
- **The digital part** (8.1.4–8.1.5), offsets from 0x01C22C00:

  | Offset | Register | What the driver uses |
  |---|---|---|
  | 0x00 | AC_DAC_DPC | EN_DAC (31); DVOL (17:12) left at 0 dB; the high-pass filter off |
  | 0x04 | AC_DAC_FIFOC | DAC_FS (31:29); FIFO_MODE (25:24) 01: the 16-bit sample from TXDATA[15:0]; TX_TRIG_LEVEL (14:8) 0x40, the reset value; DAC_DRQ_EN (4); FIFO_FLUSH (0) |
  | 0x08 | AC_DAC_FIFOS | TXE_CNT (22:8): the free words of 128, "Stereo, 64 Levels FIFO" |
  | 0x10 | AC_ADC_FIFOC | ADFS (31:29); EN_AD (28); RX_FIFO_MODE (24) 1: the sample sign-extended in RXDATA[15:0]; RX_FIFO_TRG_LEVEL (12:8) 7; ADC_DRQ_EN (4); flush (0) |
  | 0x14 | AC_ADC_FIFOS | RXA_CNT (13:8): the words waiting of 32, "Stereo, 16 levels FIFO" |
  | 0x18 / 0x20 | AC_ADC_RXDATA / AC_DAC_TXDATA | the FIFOs, left sample first |

- **The rate codes** (DAC_FS and ADFS): 000 48 kHz, 001 32, 010 24, 011 16, 100 12, 101 8, 110 192 and 111 96 (the DAC only). 44.1, 22.05 and 11.025 kHz come from PLL_AUDIO set for them.
- **The trigger levels' wording:**
  - TX: "IRQ/DRQ generated when WLEVEL ≤ TXTL".
  - RX: the manual writes "when WLEVEL < RXTL", for a request named "FIFO Data Available". It is read here as more than RXTL waiting, as Linux's sun4i-codec sets 7 with bursts of 8.
- **The analog part** (8.1.6):
  - 25 8-bit registers behind AC_PR_CFG at 0x01F015C0: reset (28, 1 = deasserted), write (24), address (20:16), data in (15:8), data out (7:0);
  - powered by VDD-CPUS, on APB0.
- **The clocks** (4.3.4), offsets from the CCU at 0x01C20000:
  - **PLL_AUDIO_CTRL_REG** +0x008:
    - PLL_AUDIO = 24 MHz × N / (M × P), and the 8X output 2 × 24 MHz × N / M;
    - "must be in the range of 20 MHz–200 MHz";
    - LOCK in bit 28; the lock time 255 µs at reset (PLL_STABLE_TIME_REG0);
    - the reset value 0x00035514: N 86, M 21, P 4, 24.571 MHz, off.
  - **AC_DIG_CLK_REG** +0x140 bit 31: SCLK = PLL_AUDIO, the codec's module clock.
  - **BUS_CLK_GATING_REG2** +0x068 bit 0 (AC_DIG_GATING) and **BUS_SOFT_RST_REG3** +0x2D0 bit 0 (AC_RST): the codec's bus clock and reset.
  - **BUS_CLK_GATING_REG0** +0x060 bit 6 and **BUS_SOFT_RST_REG0** +0x2C0 bit 6: the DMA engine's.
  - **The order,** from the I2S chapter, which shares the PLL (8.2): the PLL stopped, its factors set, started; its module gate opened once LOCK reads 1; then the reset deasserted and the bus gate opened.
- **The DMA engine** (4.11):
  - 12 channels, each with its own interrupt bits;
  - descriptors of six words (configuration, source, destination, byte count, parameter, link), word-aligned; 0xFFFFF800 ends a list;
  - DRQ port 15 is the codec's DAC as a destination and its ADC as a source; port 1 is SDRAM (Table 4-2);
  - a channel's EN, DESC_ADDR (read back: the link of the package in transfer), CFG, CUR_SRC, CUR_DEST, BCNT_LEFT and PARA (wait cycles);
  - DMA_SEC_REG (a channel secure or not) and DMA_AUTO_GATE_REG.

**Linux v6.12 as a cross-check,** not code taken. Read for this issue: `sun4i-codec.c`, `sun8i-codec-analog.c`, `sun8i-adda-pr-regmap.c`, `sun6i-dma.c` and `ccu-sun8i-h3.c`. They agree on:
- the analog part's addresses and bits;
- AC_PR_CFG's write order: reset deasserted, address, data, write bit set, then cleared, as `analog_steps` does;
- the configuration word's layout;
- the descriptor's parameter word, 8 (NORMAL_WAIT);
- DMA_AUTO_GATE_REG set to 0x4 on the H3 (the MCLK interface's auto gating off);
- 16-bit samples through FIFO_MODE and RX_FIFO_MODE.

Linux runs PLL_AUDIO in sigma-delta mode, at patterns the manual does not describe; this driver does not.

### Why DMA, not FIFOs fed by the CPU

**A ring 3 process cannot meet the FIFOs' deadlines.** At 48 kHz the TX FIFO holds 64 frames, 1.33 ms, and asks for more at half full, 0.67 ms before it runs dry. The RX FIFO holds 16 frames, 0.33 ms. `audio_gw` is one thread that waits up to 20 ms between looks (POLL_MS), on a timer of 1 ms. Feeding the FIFOs by the CPU would take one of:
- **a worker spinning on a CPU of its own** (SYSCALL_WORKER_START): one of the H5's four cores, 25 % of the machine, for as long as sound plays;
- **interrupts:** about 1,500 a second for playback (one per 64 free words) and 2,000 to 4,000 for capture. Each comes as an IPC message to ring 3 and must be served within 0.67 ms and 0.17 ms.

Either way, each sample is also a device write or read: 96,000 of each a second at 48 kHz stereo.

**With DMA,** two channels run over rings in the gateway's DMA region, as HD Audio's streams do. The CPU's work is:
- one copy of the client's PCM into the ring, 192 KB/s at 48 kHz;
- clearing each buffer played, another 192 KB/s, into uncached memory;
- two register reads every 20 ms while a stream runs.

That is under 1 % of one core: an estimate, not measured. A ring holds 683 ms of playback and 341 ms of capture, so a look every 20 ms, or even every 250 ms (a test), keeps up.

**The DMA engine is driven by `audio_gw` itself,** two channels of it: no DMA engine service exists, and nothing else on the H5 uses the engine. Its page holds all 12 channels, so `audio_gw` can aim any channel at any address. With no IOMMU on the H5, it joins the TCB of every memory guarantee (MC-1.5), as `sun8i_emac` and `sunxi_mmc` would. A second user of the engine (SPI, a UART, I2S for HDMI audio) means a DMA engine service of its own, a task of its own.

## Plan

**Phase 1** (this branch): the back end, a host test against a model, and what `KRN` and MOB must give. Nothing runs on the board before that.

**Phase 2:** the board run, below.

### Phase 1: the back end

**Two modules in `audio_gw`, free of libmind** for the host test. A back end of the gateway, as `hda.rs`, `usbaudio.rs` and AC'97 are, so `audio.wit` 1.3 is served unchanged.

- **`sunxi_dma.rs`, a channel of the engine:**
  - the configuration word;
  - a list of descriptors closed in a circle, each one buffer;
  - the channel aimed at its list and read back (0 from an engine without its clock);
  - started, stopped (until `DMA_STA` says idle);
  - its current addresses, and its security bit.
- **`sunxi_codec.rs`, the codec:**
  - **The DMA region,** 49 pages (`DMA_BYTES` 200,704), below 4 GiB:
    - 32 buffers of 4 KiB to play;
    - 16 to capture;
    - both descriptor lists in the last page.
  - **Channel 0 plays:** SDRAM linear to TXDATA in IO mode, 16 bits, bursts of 8. The TX FIFO asks while 64 or more of its 128 words are free.
  - **Channel 1 captures:** RXDATA in IO mode to SDRAM, 16 bits, bursts of 4. The RX FIFO asks once 8 of its 32 words wait.
  - **At the start:**
    1. both channels stopped, so a gateway started again does not write a region a crashed one's channels still use;
    2. the region cleared, the lists written;
    3. the DMA engine's clock checked by DESC_ADDR read back, the codec's by DAC_FIFOC read back;
    4. the MCLK interface's auto gating turned off;
    5. the DAC's digital part on;
    6. both FIFOs set and flushed.
  - **Playback, as `hda.rs`:**
    - buffers are queued at the head;
    - the channel's CUR_SRC gives the buffer it is in, and the buffers it has left are cleared, so a ring the writer left plays silence;
    - after a whole ring of silence (683 ms) the channel stops, and the gateway's polling with it;
    - the next buffer starts it again at the first.
    - `stop` flushes the TX FIFO and the ring.
  - **Capture:** CUR_DEST gives the buffers written. A ring that fills drops its oldest and says so, as `hda.rs` does.
  - **A stream whose channel stays at one address for 200 ms is said once.** The FIFO's level tells:
    - a DAC or ADC without its module clock (the FIFO does not ask);
    - from a channel that does not move (the FIFO asks).
  - **Rates:** 48 kHz and its family on PLL_AUDIO's reset factors (24.5714 MHz, 186 ppm under 512 × 48 kHz); 44.1 kHz and its family on N 79 (22.5714 MHz, 344 ppm under).
    - Both keep P 4 and M 21, as at reset, so the 8X output stays under 200 MHz (196.6 and 180.6 MHz).
    - The exact 24.576 MHz needs N 128, M 25, P 5, whose 8X output is 245.76 MHz, or sigma-delta.
    - The gateway runs at 48 kHz (`AUDIO_RATE`, `audio.wit`); the others are there for a later interface.
  - **The levels:**
    - scaled samples, as a USB device's (`scaled` in `audio.wit` 1.2);
    - the analog part is init's, so the gateway cannot change the line-out's volume or the microphone's boost;
    - DVOL's 1.16 dB steps are no whole number of quarter dB, so `audio.wit`'s ranges could not tell them truly.
  - **`sunxi_codec::init`:** what init writes, the CCU's and the analog part's, for `KRN` to take as `common/emac_setup.rs` holds the EMAC's.
- **`main.rs`:**
  - the gateway takes the codec when its arguments name `allwinner,sun8i-h3-codec`, with `reg=` the registers' address (else 0xC00 into the page lent);
  - `SLOT_DEV0` the codec's page, `SLOT_DEV1` the DMA engine's, `SLOT_MEM` the region;
  - each fault and stall said in words.

**The tests.** `tests/sunxi_codec_host.rs`, 22 tests against a model of:
- the CCU's PLL, gates and resets;
- the codec's digital part and FIFOs;
- the analog part behind AC_PR_CFG, level-sensitive, the worst case for a write order;
- the DMA engine walking descriptor lists;
- all over host memory and a simulated clock.

init's writes go in as the kernel's NODE_UPDATE makes them. The gateway looks every 20 ms. The line-out and the microphone are the two ends. The model's constants are its own, from the manual.
- **Rates:** every rate within 400 ppm of its nominal. A PLL the firmware left running is stopped before its factors change. The module clock opens only after LOCK.
- **The analog part:** its ten registers written once each, the others left at their reset values; the line-out unattenuated from both DACs; MIC1 to both ADCs.
- **Playback:**
  - two seconds at 48 kHz, and one at 44.1 kHz, reach the line-out whole, in order, left and right in place, with no underrun;
  - the same with the gateway looking every 250 ms;
  - silence after the data; the idle stop, and a new start whole;
  - `stop` flushing what was queued;
  - the volume scaling.
- **Capture:**
  - MIC1 captured whole and in order, from the ADC's first frame;
  - a second capture without what the first left in the FIFO;
  - the gain scaling;
  - an unread ring that overflows and says so.
- **Stopping:** `record_stop`, and init's `CLOSE` after a gateway that ended, leave the region untouched. A second start stops the channels a first left running.
- **Faults:**
  - an unclocked codec or DMA engine refused, for each of its gate and reset;
  - a stall said, for playback and capture, without the module clock;
  - a region too small, one past 4 GiB and an unknown rate refused.
- **The tree:** as above.

**Faults put in by hand,** one at a time, the test built and run after each: 40 of 42 caught.
- **Samples:** FIFO_MODE and RX_FIFO_MODE wrong; no DAC or ADC request; no EN_DAC; no EN_AD.
- **Playback:** played buffers not cleared; no idle stop; `stop` doing nothing; no flush at the stop.
- **Rates:** both PLL factors off by one.
- **The analog part:** the line-out not enabled; no microphone bias; the right DAC into the left mixer; the right ADC off; the write bit never set; the analog part's reset asserted.
- **The DMA:**
  - burst and trigger levels that would read an empty RX FIFO or overrun the TX FIFO;
  - 32-bit widths;
  - TXDATA in linear mode;
  - DRQ port 14;
  - the width field one bit off;
  - the list not closed;
  - source and destination swapped.
- **Stalls:** no stall said; the stall's cause flipped.
- **Starting and stopping:**
  - the channels not stopped at the start;
  - no clock checks;
  - the capture channel not stopped;
  - `CLOSE` without the DMA reset;
  - the PLL's factors changed while it runs;
  - no RX flush at a capture's start.
- **The levels:** the volume not applied; the gain not applied.
- **The tree:** the codec's place in its page wrong.

**The two not caught:**
- **The wait for a channel's first descriptor** after its start. It keeps a stale CUR_SRC from being taken as the new run's position. The model loads a descriptor at once.
- **The MCLK interface's auto gating,** off as Linux has it for the H3. The model gives the bit no effect.

The barriers (`dmb oshst` before a channel starts, `dmb oshld` before captured buffers are read) are no-ops on the x86 host. They are the code's and sun8i_emac's, not this test's.

**QEMU has no path.** Its only H3 machine, `orangepi-pc`, has Cortex-A7 cores, 32-bit, where the aarch64 image cannot run, and `virt` takes no such device. None is invented.

### What `KRN` must give (the request)

1. **`audio_gw` on the aarch64 image.**
   - Today it is in `scripts/build_aarch64.sh`'s `X86_ONLY` and in `scripts/make_usb_image.py`'s aarch64 `missing`.
   - It builds for aarch64 as it is: its port I/O goes through system calls, and with no ports granted its AC'97 path never runs.
   - On aarch64, init starts it only for the codec's node, else `NOT STARTED: NO DEVICE`.
   - It is already in `CONFIGURABLE` (`init/src/services.rs`, KRN's, unchanged here).
2. **The nodes:**
   - the first enabled node whose compatible is `allwinner,sun8i-h3-codec`;
   - the node `allwinner,sun8i-h3-codec-analog`;
   - the node `allwinner,sun8i-h3-dma`;
   - the CCU, `allwinner,sun50i-h5-ccu`, as 100004-KRN-0310 already finds it.
3. **Before the start, the CCU,** each a NODE_UPDATE at an offset in the CCU node's first range, in this order:
   1. +0x008 mask 0x810F7F1F, value 0x00035514: PLL_AUDIO stopped, at N 86, M 21, P 4, sigma-delta off.
   2. +0x008 mask 0x80000000, value 0x80000000: PLL_AUDIO started.
   3. +0x008 read (mask 0) until bit 28, LOCK, is set: at most 10 reads 1 ms apart, against a lock time of 255 µs. Not locked: said on init's log, and `audio_gw` is not started on the codec.
   4. +0x140 mask 0x80000000, value 0x80000000: AC_DIG_CLK_REG, the codec's module clock.
   5. +0x2D0 mask 0x1, value 0x1: BUS_SOFT_RST_REG3, the codec's reset deasserted.
   6. +0x068 mask 0x1, value 0x1: BUS_CLK_GATING_REG2, its bus clock.
   7. +0x2C0 mask 0x40, value 0x40: BUS_SOFT_RST_REG0, the DMA engine's reset deasserted.
   8. +0x060 mask 0x40, value 0x40: BUS_CLK_GATING_REG0, its bus clock.
4. **Then the analog part,** NODE_UPDATEs at offset 0 of the analog node (AC_PR_CFG). For each register, three writes:
   1. mask 0x111FFF00, value 0x10000000 | address << 16 | value << 8: the reset deasserted, the address and data set, the write bit clear;
   2. mask 0x01000000, value 0x01000000: the write bit set;
   3. mask 0x01000000, value 0: cleared. Its read-back holds the register in bits 7:0.

   The registers, in this order:

   | Address | Value | Register and what it does |
   |---|---|---|
   | 0x01 | 0x02 | LOMIXSC: the left DAC into the left output mixer |
   | 0x02 | 0x02 | ROMIXSC: the right DAC into the right output mixer |
   | 0x03 | 0xF0 | DAC_PA_SRC: both DACs' analog parts and both output mixers on |
   | 0x09 | 0xF8 | LINEOUT_VOLC: 0 dB |
   | 0x0A | 0x4C | MIC2G_LINEOUT_CTR: line-out left and right selected, each from its own mixer; MIC2 as at reset, off |
   | 0x07 | 0x84 | PAEN_CTR: the line-out on, its anti-pop time as at reset (262 ms) |
   | 0x0B | 0x4C | MIC1G_MICBIAS_CTR: MBIAS on; MIC1's boost on, at 33 dB, its reset gain |
   | 0x0C | 0x40 | LADCMIXSC: MIC1's boost into the left ADC mixer |
   | 0x0D | 0x40 | RADCMIXSC: and into the right one |
   | 0x0F | 0xC3 | ADC_AP_EN: both ADCs on, their gain at 0 dB as at reset |

   Ten registers make 30 writes, so 30 kernel lines: `KRN` may prefer to log the analog part's writes as one line a register.
5. **The values** are in `audio_gw/src/sunxi_codec.rs`'s `init` module: `pll_writes`, `OPEN`, `CLOSE`, `ANALOG` and `analog_steps`. `tests/sunxi_codec_host.rs` tests them. `KRN` may move them to `common/`, as `common/emac_setup.rs`, and point the test there.
6. **The grants:**
   - **`SLOT_SERVICE`,** as now.
   - **`SLOT_DEV0`:** `PLATFORM_MMIO` of the codec node's range 0. That is the page at 0x01C22000, the registers at 0xC00 in it; no sharer while the I2S nodes stay disabled.
   - **`SLOT_DEV1`:** `PLATFORM_MMIO` of the DMA engine node's range 0, 0x01C02000, 4 KiB, no sharer.
   - **`SLOT_MEM`:** a DMA region of `AUDIO_DMA_BYTES` (204,800, at least `sunxi_codec::DMA_BYTES`, 200,704). It must be contiguous, below 4 GiB (the engine takes 32-bit addresses), and uncached (100004-KRN-0304).
   - **No `SLOT_IRQ`:** it polls. SPI 29 (the codec) and SPI 50 (the DMA engine) can be lent later.
   - **`SLOT_AUDIO_USB`,** as now, when `usb_host` runs.
7. **Its arguments:** `allwinner,sun8i-h3-codec reg=0x1c22c00`, the node's compatible string and its first range's base.
8. **What the kernel must not own:** the codec's page and the DMA engine's, which it does not now. The CCU's and the PRCM's pages stay unlent, written by NODE_UPDATE.
9. **Stopping:**
   - When `audio_gw` ends, and before its DMA region is cleared or given to another task: +0x2C0 mask 0x40, value 0 (the DMA engine's reset), then +0x2D0 mask 0x1, value 0 (the codec's).
   - The channels run in a circle until stopped, the capture one writing the region.
   - Its start again repeats 3–4.
10. **No ABI change** and no IDL change.

### What MOB must give

**The codec's node enabled in the tree the card's U-Boot hands over.** Without it, `init` cannot lend the codec's page, nor its line. The way the interface board's Linux overlay does it: `&codec { status = "okay"; }`, and with it `&ehci2`, `&ehci3`, `&ohci2`, `&ohci3` and `&ir` for the board's other devices.
- The codec is inside the SoC, so enabling it on a board without the interface board is harmless: its pins only lead nowhere.
- Asked of MOB, as `scripts/board_uboot.sh` is MOB's. It is not changed here.

## Acceptance criteria

- [x] Phase 1: `audio_gw` builds for x86-64 and aarch64; `tests/sunxi_codec_host.rs` passes (22 tests), and the faults put in by hand are caught but the two named above (this container, 2026-11-30).
- [x] QEMU: no path, said above.
- [x] `KRN`'s part and MOB's tree are in, and `init` starts `audio_gw` on the Zero Plus2 with the codec's node (Progress, 2026-12-03).
- [ ] **On the Zero Plus2,** with the interface board, headphones or a speaker on its jack, the maintainer at the board:
  - the kernel's NODE_UPDATE lines, PLL_AUDIO locked, and the analog registers read back as written;
  - `[AUDIO] SUNXI CODEC READY`, and no line of a secure DMA channel or a stall;
  - `beep 440`, then `beep left 440` and `beep right 880`: heard, on the side named;
  - `listen 5`, the maintainer speaking: the level shown, the recording played back and heard.

  Recorded with the board, the interface board, what was plugged in and the build (MC-12.1). Not claimed until heard.
- [x] `docs/profile/aarch64-orangepi-zero-plus2` says what was heard, and its TCB names `audio_gw` with the DMA engine.

## Progress

### Listening check, 2026-12-08 18:19–18:21 UTC

On installed release 202612080506 (source `3d5312f924737321a269ccf46cff2812425babb5`), the maintainer identified the output as speakers. Left 440 Hz / 2000 ms was heard on the right; right 880 Hz / 2000 ms on the left; both pulsed. The same speakers and cables have **not** been checked on another source (the maintainer's reply). This is an observed inversion in the complete path, not yet an established driver routing defect. Do not swap PCM channels without that control.

With explicit readiness and an announced lead, `listen 5` captured 240000 stereo frames / 5000 ms, peak 32768, RMS 1259, zero reported overflows, and replayed them. The maintainer heard the voice **intelligibly and continuously**. The gain stayed at 0 dB with boost off. The retained window was stopped after `DONE`; original unmuted 100% volume was restored. No captured speech was retained or uploaded.

The codec host model reproduces **320 silent frames (6.667 ms)** between beep's 4800-frame generation chunks. A 16 KiB stream of the same PCM is continuous in the control. Existing 23 cases plus the two diagnostics passed; this reproduces a defect, it does not establish a hardware fix. The minimal application correction belongs to APP: one `audio::Stream` across chunks and notes, flush at the end; [request](requests-APP.md#continuous-beep-output-between-generation-chunks-drv-2026-12-08). The task remains open for that fix and physical recheck. [Audit and retained evidence](../issues-audit/2026-12-08-h5-audio-listening-audit.md).

### 2026-12-07: playback on release 202612071704

The maintainer confirmed headphones or a speaker are attached to the expansion board. On source `541283cda21d62c8916b71ef6b3f87907e1982af`, the already running `audio_gw` accepted three separate `beep` runs over the serial owner link: 440 Hz for 500 ms on both channels, 440 Hz for 1000 ms on the left, and 880 Hz for 1000 ms on the right. Each reported `DEVICE=true RATE=48000`, the requested duration played, and `DONE`; each process ended with status 0. Before playback, the original unmuted 100% volume was reduced to the quantized 29% (-33 dB) setting. The original unmuted 100% was restored after the three completed runs, without playing another tone.

The initial runs had software completion observations only. The later repeat below establishes audible sound; physical channel order, silence and microphone capture remain untested. No recording was made.

### 2026-12-07: the maintainer heard the repeated tones

On the same H5 release 202612071704, the maintainer requested a repeat. Volume 50 was quantized to **52%, -22.50 dB**. The owner link ran `beep 440 1000`, then `beep left 440 1500`, then `beep right 880 1500`, with approximately one-second gaps. Each reported `DEVICE=true RATE=48000`, its duration played and `DONE`, and ended with status 0. The original unmuted 100% was then restored.

The maintainer confirmed that the tones were audible, and explicitly said the sides were not checked. This establishes sound through the attached speaker/headphones on the expansion board for this build; it does not establish physical left/right routing, absence of distortion, or microphone operation. No recording was made. Raw log: `h5-audio-repeat-2035.txt` in the private board archive.

### 2026-11-30, phase 1

The branch `claude/100004-DRV-0123-h5-audio-codec` has:
- `audio_gw/src/sunxi_dma.rs` and `audio_gw/src/sunxi_codec.rs`, and the gateway taking the codec in `audio_gw/src/main.rs`;
- `tests/sunxi_codec_host.rs`, run by `scripts/host_tests.sh` as every `tests/*_host.rs` is;
- `THIRD_PARTY.md`'s row for the tree the test reads;
- the board's profile rows.

Nothing of `init`, `kernel/`, `common/` or `idl/` changed. Nothing ran on a board.

**Run in this container (LEG9, WSL), 2026-11-30, on the branch's tree:**
- `./02_build.sh`: passed;
- all of `scripts/host_tests.sh`, with `MIND_SSHD` the unpacked OpenSSH server: passed, `tests/sunxi_codec_host.rs`'s 22 among them;
- `scripts/ci_local.sh` with the groups `build (x86)`, `x86: services, storage, audio`, `build (aarch64)` and `aarch64: programs, shell and four CPUs`: all four passed;
- `audio_gw` built by hand for `aarch64-unknown-none-softfloat`, which `build (aarch64)` skips while it is in `X86_ONLY`: no warning.

These say the change breaks nothing on x86-64 and `virt`, where the codec never starts. They say nothing of the H5 (MC-12.1).

### 2026-12-03, the first board start: the registers' page, fixed

On the Zero Plus2, `audio_gw` started with the codec's node (`init` 100004-KRN-0316, in `main` 9324d1878; bench `claude/MOB-h5-bench-wifi` 23bad0fed), and the kernel logged `init`'s writes to the analog node (`PLATFORM NODE 31 (allwinner,sun8i-h3-codec-analog) REGISTER +0x0: …`). Then:
```
[AUDIO] SUNXI CODEC: ITS REGISTERS AT 0x1c22c00 ARE NOT IN THE PAGES LENT (0x0, 4096 BYTES)
```
- **The cause, ours:** the gateway took the lent page's address from `CAP_INFO`, which the kernel answers 0 for an MMIO capability by design (`kernel/src/scheduler.rs`: a driver learns what it was granted "without seeing physical memory addresses").
- **The fix** on `claude/100004-DRV-0123-codec-page-offset` e6b07456b: `sunxi_codec::placed` takes the registers' offset in the page from `init`'s `reg=` (0x01C22C00 → 0xC00), and `reg=` is also the FIFO's address for the DMA engine. Without `reg=` the gateway refuses with its own line, as the DMA engine would have no address.
- **Tested** on LEG9 (WSL2), at e6b07456b: `tests/sunxi_codec_host.rs` 23 cases (the new one checks the offset, no `reg=`, TXDATA past the page, a 33-bit address); `scripts/ci_local.sh` "build (x86)", "host tests", "build (x86 test programs)", "x86: services, storage, audio" and "build (aarch64)": all passed.
- **Not run on the board yet:** the first release with it, 202612030802 to the H5 through Effector, did not arrive (the Wi-Fi's download was too slow; 100004-MOB-0015's follow-up).

### The board run, planned (phase 2)

**Before the run:**
- `KRN`'s part, MOB's tree and 100004-KRN-0304 in one build;
- the card written with it (MOB's procedure);
- the interface board on the 13-pin header, headphones or a speaker on its jack.

**If the line-out is silent:**
- **A stall line** names the clock or the channel.
- **No stall, but silence:** the analog registers' read-back in the kernel's lines.
- **Sound on one side only:** LOMIXSC and ROMIXSC.

**If the microphone gives nothing** (`listen` says SILENT, or `[AUDIO] CAPTURE: THE FIRST SECOND'S PEAK` under 64): MIC2 instead of MIC1, as init's values 0x0A = 0xCC (MIC2's boost on), 0x0C = 0x20, 0x0D = 0x20. MBIAS would then be the wrong bias, which the interface board's schematic settles.

## Not in this task

- **44.1 kHz and the other rates for clients.** `audio.wit` 1.3 names 48 kHz alone; a rate per stream is an interface change (a new version), to be proposed.
- **The line-out's volume and the microphone's boost in the analog part,** changed at run time. They need writes in the PRCM's page, which only init makes today. Either a kernel write in one node's registers for its driver (an ABI change), or levels through init.
- **Interrupts** instead of the 20 ms polling.
- **A DMA engine service** shared with other drivers.
- **The interface board's USB ports** (100004-DRV-0067) and its IR receiver.

## Related

- [100004-DRV-0120](../issues-done/100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.done): the same shape of request, for the Zero 3's EMAC.
- [100004-KRN-0305](100004-KRN-0305-init-starts-sun8i-emac-for-the-zero-3.md): NODE_UPDATE, the kernel's masked write in a node's registers.
- [100004-KRN-0310](../issues-done/100004-KRN-0310-init-sets-the-h5s-mmc1-module-clock.done): another H5 CCU write by init.
- [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done): uncached DMA regions.
- [551-DRV-0010](551-DRV-0010-hda-controller-and-codecs.md): HD Audio, whose ring this back end follows.
- [000-DRV-0057](000-DRV-0057-the-output-volume-and-the-microphones-gain.md): the levels.
- [100000-KRN-0171](../issues-done/100000-KRN-0171-platform-devices-from-the-device-tree.done): platform nodes from the device tree.
