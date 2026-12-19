# 100004-DRV-0125 — A tear-free screen on the Orange Pi Zero Plus2 (Allwinner H5): a page flip at vertical blank on U-Boot's mode

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** open (2026-12-13: the loop runs on the H5's bench releases, 0 missed, every copy with its client held; the maintainer's look at tearing asked) · **Blocked by:** physical tearing diagnosis, six test flips and complete-slot/restart verification on the later driver · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H; [177](177-display-output.md) (display output) · **Constitution:** MC-1.5, MC-3.3, MC-3.11, MC-6.1, MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.7

## Status reconciliation — 2026-12-11

Phase 1 landed in `f8fd34283` (2026-12-02); KRN-0319/0323/0325 and
the later KRN-0332/0334 are also in main. The driver loop `409e9307a`
and sleeping-poll fix `f4eb2ac8e` are NOT ancestors of main at this audit.
Their combined H5 releases produced flips, but the maintainer reported
physical tearing. [The restart audit](../issues-audit/2026-12-08-h5-display-restart-audit.md)
also records the refused replacement. KRN-0332's fix is in main at
`5ef133073`; its hardware rerun and the six `display-test` flips remain.
Counters with zero misses do not establish tear-free output.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

**Seen on 2026-11-30** on the H5, with a card from `fast-test` 4bf0644cf. That is evidence for that card, not for `main` (MC-12.1).

**The screen.**
- It is U-Boot's GOP: 2560x1440 at 241.5 MHz on a Lenovo P24h-10.
- U-Boot set it up through DE2's mixer 0, TCON0 and the DW-HDMI. [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done) records the registers: the video PLL at 240 MHz and locked, TCON0 scanning 2560x1440 within 2720x1481, and the mixer reading the buffer at 0x5E000000.
- The compositor draws into that one buffer while the display engine scans it out.
- Since [100004-KRN-0313](100004-KRN-0313-a-framebuffer-mapped-non-cacheable-on-aarch64.md) the buffer is mapped Normal non-cacheable, so the picture is sharp.

**The tearing.**
- A full-screen redraw (a dynamic desktop background, or a moved window) takes about 65 ms: `[COMPOSITOR] SCREEN IN FRONT #2: 2 FRAMES IN 1000 MS, LONGEST 66 MS … 6613984 PIXELS WRITTEN`. That is four frames of the monitor.
- So the monitor shows half-drawn frames, which the maintainer sees as tearing and jerks.
- With a static background there is none.

**What the maintainer wants.** He keeps 2560x1440 and does not want 1080p.

**Why drawing less is not enough.** APP was asked to redraw only damage. That helps moved windows, but not a dynamic background, which changes every pixel in every frame.

**The fix:** double buffering, with the scan-out address switched at vertical blank.

## Design

### What the hardware offers, with sources

No code was copied. The offsets and bits below are hardware parameters read from the sources named.

| Block, address | Register | What it does | Source |
|---|---|---|---|
| DE2 RT-mixer 0, 0x01100000 (1 MiB; 432 MHz) | memory map: GLB at +0, BLD at +0x1000, OVL_V (channel 0) at +0x2000, OVL_UI channels 1–3 at +0x3000, +0x4000, +0x5000 | | Allwinner, *DE2.0 Spec* v1.0 (2018-01-23): table 3-3 ("H5 DE TOP") and 5.10.4. Fetched from the Web Archive's copy of linux-sunxi.org's file, because the site answered 521 on 2026-11-30 |
| | GLB_CTL +0x000 | bit 0 EN, the RT mixer on. "All registers in GLB are not double buffer" | DE2.0 Spec 5.10.6.1 |
| | GLB_STS +0x004 | bit 0 FINISH_IRQ, "set when 1 frame operation accomplished, cleared by writing 1" | 5.10.6.2 |
| | **GLB_DBUFFER +0x008** | **bit 0 DOUBLE_BUFFER_RDY: "1: register value be ready for update … This bit is self-cleared by writing 1 after update."** | 5.10.6.3; Linux `sun8i_mixer.h` (`SUN8I_MIXER_GLOBAL_DBUFF` 0x8, `_ENABLE` BIT(0)); Linux's `sun8i_mixer_commit` and U-Boot's `sunxi_de2_mode_set` both end with this write |
| | GLB_SIZE +0x00C | height − 1 in bits 28:16, width − 1 in bits 12:0 | 5.10.6.4 |
| | OVL_UI channel 1, layer 0, at +0x3000: ATTR +0, MBSIZE +4, COOR +8, PITCH +0xC, **TOP_LADD +0x10**, BOT_LADD +0x14; TOP_HADD +0x80 (layer 0 in bits 7:0); SIZE +0x88 | ATTR: bit 0 EN, bits 12:8 the format (4 is XRGB8888), bit 23 separate field addresses. **"All registers in OVL_UI are double buffer."** | DE2.0 Spec 5.10.8; Linux `sun8i_ui_layer.h`; U-Boot `sunxi_de2.c` (channel `SUNXI_DE2_MUX_CHAN_SZ * 1`, layer `cfg[0]`, `top_laddr`) |
| TCON0, 0x01C0C000 (the tree's `allwinner,sun8i-h3-tcon-tv`) | GCTL +0x00 | bit 31 TCON_EN | Allwinner, *H5 Datasheet* v1.0 (2016), 7.2.4 and 7.2.5 |
| | GINT0 +0x04 | bit 14 TCON1_VB_INT_FLAG, "asserted during vertical no-display period every frame; write 0 to clear it"; bit 30 its enable | 7.2.5.2 |
| | TCON1_CTL +0x90 | bit 31 enable; START_DELAY in bits 8:4, "for DE" | 7.2.5.4 |
| | BASIC0 +0x94 | the source size: width − 1 in bits 27:16, height − 1 in bits 11:0 | 7.2.5.5 |
| | BASIC4 +0xA4 | VT in bits 28:16, in half lines (Tvt = VT/2 × Th); VBP in bits 11:0 | 7.2.5.9 |
| | **debug +0xFC** | **bits 11:0: the current scan line**; bit 28 the field's polarity; bit 30 FIFO underflow | Left out of the H5's manual. Documented as TV_DEBUG_REG in the *H616 User Manual* v1.0 (2019), 7.1.6.15, for the same TCON TV block; the D1's SVD (`d1-pac`, `tv_debug`) says the same. On the H5 the bits move (100004-MOB-0018) |

**What U-Boot leaves running.** Read at the prompt in 100004-MOB-0018:
- **The mixer:** on, 2560 × 1440.
- **UI channel 1's layer 0:** ATTR 0x401 (on, XRGB8888), pitch 10240, address 0x5E000000.
- **The TCON:** 0x800001E0 in TCON1_CTL (on, start delay 30), 0x09FF059F in BASIC0, 0x0B920025 in BASIC4 (1481 lines).
- **GINT0:** 0x5000, so the vertical-blank flag is set with no interrupt enabled.
- **The debug register:** its bits 11:0 read 0x1EE, 0x09C and 0x505 one after another.
- **The timing:** 2720 pixels a line at 240 MHz is 11.33 µs a line, so a frame takes 16.78 ms (59.58 Hz).

**What the H5's tree says** (U-Boot's, the card's: `tests/data/fdt/orangepi-zero-plus2-h5.dtb`, checked by the host test):

| Node | Compatible | `reg` | Status |
|---|---|---|---|
| `display-engine` | `allwinner,sun8i-h3-display-engine` | — | okay |
| `clock@1000000` | `allwinner,sun50i-h5-de2-clk` | 0x01000000 + 0x10000 | none given, so enabled |
| `mixer@1100000` | `allwinner,sun8i-h3-de2-mixer-0` | 0x01100000 + 0x100000 | none given, so enabled |
| `lcd-controller@1c0c000` | `allwinner,sun8i-h3-tcon-tv` | 0x01C0C000 + 0x1000, SPI 86 | none given, so enabled |
| `hdmi@1ee0000`, `hdmi-phy@1ef0000` | `allwinner,sun8i-h3-dw-hdmi`, `-hdmi-phy` | | okay |

- No other node shares the mixer's or the TCON's pages.
- `/chosen/framebuffer-hdmi` is disabled in the file. U-Boot fills it in at boot: the kernel logs `A SIMPLE FRAMEBUFFER 2560x1440 AT 0x5e000000, NOT USED`.

**What the sources leave open:**
- **Where in the blank the mixer loads.** The spec says only that the load comes "at the next frame". It does not say whether that is the TCON's start, start-delay lines into the blank.
- **Where the line counter's 0 lies.** It may be at the first active line, at the blank's start, or at the sync's start.
- **What a read of a double-buffered register returns:** the value written or the value loaded.

The driver depends on none of these (below). The board shows them in phase 2.

### The smallest path: U-Boot's mode kept, one register written

- **The buffers.**
  - Buffer 0 is the GOP's framebuffer (0x5E000000, 14 745 600 bytes, kept out of the frame pool as now).
  - Buffers 1 and 2 lie in a DMA region `init` lends: uncached, below 4 GiB, each a frame of stride × height × 4 bytes, one after the other (`display.wit` 1.6's layout, the compositor's too; `init` rounds the region up to whole pages).
  - One region buffer is enough for double buffering. Two give triple buffering, which is recommended: a full redraw takes four frames (about 65 ms), and with a third buffer the compositor never waits for a flip before it starts drawing the next frame. It costs 14 MiB of the board's 512 MiB.
- **A flip:**
  1. The flip is refused, with nothing written, while a load is pending. That covers the driver's own flip not yet waited for, and anyone else's (DOUBLE_BUFFER_RDY reads 1).
  2. The driver writes the buffer's address into UI channel 1 layer 0's TOP_LADD, then 1 into GLB_DBUFFER.
  3. The address register is double-buffered, so the mixer goes on scanning the old buffer until it loads at the next frame.
  4. TOP_HADD stays 0, since every buffer lies below 4 GiB.
  5. Nothing else is written. U-Boot's mixer, blender, layer settings, TCON, HDMI and clocks are untouched.
- **The flip has taken effect** when the mixer has cleared DOUBLE_BUFFER_RDY: the bit clears itself after the load. From then on the buffer shown before is free.
  - The TCON is only read. Its line counter shows that it scans and how fast (the line period, measured at start over 512 lines, three times, the middle value kept). It also shows when frames start, since the counter wraps.
  - The driver sleeps until about 1 ms before the vertical blank. Through the blank it reads every 50 µs. "The blank" covers the blank's length of lines on either side of the counter's wrap, so the driver needs neither the counter's origin nor the load point.
  - Seen within about 50 µs of the load (host test).
- **A missed vertical blank.** If the load is asked for after a blank's load point, the flip comes one frame later, and the driver waits it out. If the mixer lets a frame go, the driver waits through that too.
- **When the driver gives up:**
  - when three frame starts and the blank after the third have passed without a load;
  - or after four frames' time when the line counter has stopped.

  The driver then points the layer back at the GOP's framebuffer with the load asked for again, so that whenever the mixer does load, it shows the buffer the compositor draws into without flips. It flips no more and tells the compositor the flips are gone. That is the defined failure outcome (MC-6.1).
- **At start** U-Boot's scan-out is taken only as it is, with nothing written. Everything below is checked against the screen the compositor draws (BootInfo's width, height and stride, BGR):
  - the mixer is on, at the screen's size;
  - the layer is on, XRGB8888, not field-split, at the screen's size and pitch;
  - its address is the GOP's (`fb=`, when `init` gives it), or a buffer of the region (a driver started again, which then flips back to 0);
  - the TCON's channel 1 is on and shows the screen's lines;
  - the counter moves;
  - a load asked for earlier is waited out.

  Anything else is refused, with the reason logged.

**Why `sunxi_display` and not a new crate:**
- **One boot image for `KRN`.** DRV-0122 already asks for a `sunxi_display` boot image. The H5 takes the flip mode by its node's compatible string (`allwinner,sun8i-h3-de2-mixer-0`), with its own slots and arguments.
- **The structure was made for it.** DRV-0122's split into blocks behind the `Soc` trait anticipated the H5's DE2. The flip adds two `Block`s (`De2Mixer`, `H5Tcon`), `de2.rs` and `flip.rs`, and reuses `tcon.rs`'s register names.
- **The price:** this branch carries DRV-0122's commits and lands after it.

### The compositor's side and `display.wit` 1.6 (a proposal: `KRN`'s to accept, with `APP` for `wm`)

**`display.wit` 1.6 (MC-12.4, MC-12.7).** Two calls are added and one is widened. Nothing changes for a client that does not use them.

```wit
    /// 1.6 (100004-DRV-0125): a scan-out driver, badged `BADGE_FLIP` by init, lends the first screen's back buffers:
    /// `count` buffers (1 to 3) of the first screen's shape, `stride * height * 4` bytes each rounded up to whole pages,
    /// one after another from the start of `pixels`, a DMA region it lends (the compositor maps it as it maps the
    /// framebuffer: Normal non-cacheable on aarch64, write-combining on x86). Buffer 0 is the framebuffer the compositor
    /// draws into now; 1 to `count` are the region's. From the call's return the compositor draws each frame into a
    /// buffer the scan-out neither reads nor is about to read, and hands it over by answering `next-frame`. A lease, as
    /// `offer-screen`'s: the driver calls `screen-gone` before it lets the region go, once the scan-out reads buffer 0.
    /// `bad-screen`: the region holds fewer than `count` buffers; `denied`: a client not badged `BADGE_FLIP`.
    offer-buffers: func(count: u8, pixels: borrow<dma>) -> result<_, error>;
    /// The driver's half of each flip, called again as soon as it returns. `shown`: the buffer the scan-out reads now,
    /// the flip the last answer asked for having taken effect at a vertical blank (none on the first call); the buffer
    /// shown before it is free for drawing from the call's arrival. The compositor answers once a frame is drawn in a
    /// buffer: the buffer to show next. Until then the call waits (the compositor keeps its reply). `no-screen`: no
    /// buffers offered; `denied`: a client not badged `BADGE_FLIP`.
    next-frame: func(shown: option<u8>) -> result<u8, error>;
```

**`screen-gone` from the client badged `BADGE_FLIP`** means:
- the scan-out reads buffer 0 again (the driver flipped back and waited before calling);
- the compositor draws buffer 0 whole from its shadow, unmaps the region, and draws as before 1.6.

**What the IDL needs.**
- `borrow<dma>` is a resource type the IDL does not have yet (it has `borrow<mmio>` and `own<memory>`). The kernel must let a driver lend a DMA capability and the receiver map it with the region's attributes.
- If `KRN` prefers, `init` can instead grant the same region to both the compositor and the driver. `offer-buffers` then names the compositor's slot.
- `BADGE_FLIP` is a new constant in `mind::display` (5 is free) (MC-3.11).

**The compositor's changes** (`KRN`'s code):
1. **Map the lent region** as the framebuffer is mapped. On the H5 a DMA region is already uncached (100004-KRN-0304), and so is the framebuffer (KRN-0313).
2. **Keep damage per buffer.** Each buffer gets the rows' changed columns since it was last drawn: a `spans` array per buffer, joined with each frame's spans. A buffer is then brought up to date with every frame it missed, and a new one is drawn whole. Today's single `spans` stays for the mirrors.
3. **Draw the marks into the frame.** The capture dot, the camera mark and the remote marks are drawn into the buffer as part of each frame. A mark put back is damage of every buffer. A mark is never written to the shown buffer.
4. **Never write a shown or handed-over buffer.** With double buffering a frame's changes wait in the shadow until the driver's next call frees a buffer. With triple buffering that is rare. A newer frame may replace one drawn but not yet handed over.
5. **Answer `next-frame` with a saved reply.** The reply is kept with `ipc::save_reply` and answered with `reply_saved` once a frame is ready.
6. **Without a flip driver,** or after `screen-gone`, or when the reply to the driver fails (the driver died), the compositor draws buffer 0 whole and goes on as today. The GOP path is unchanged when no driver offers buffers.

   If the driver died with a region buffer on the screen, the picture stays still until it is started again. It then finds that buffer by `fb=` and flips back to 0. The region must outlive the driver: `init`'s `dma()` already keeps a service's region across its restarts.
7. **The mirrors and the capture** read the shadow and the source, as now.

## The request to `KRN`

These are `KRN`'s to make: `init`, the kernel, `common/`, the compositor and `display.wit`. This branch changes none of them.

**1. The nodes.** `init` finds both by compatible in the H5's tree, as `sunxi_mmc`'s node is found:
- **SLOT_DEV0: mixer 0's first 16 KiB**, 0x01100000–0x01103FFF (GLB, BLD, OVL_V, OVL_UI channel 1). It is a window of the `allwinner,sun8i-h3-de2-mixer-0` node, not the whole MiB, so the scalers and post-processing stay out. The driver writes only GLB_DBUFFER and channel 1 layer 0's TOP_LADD.
- **SLOT_DEV1: the TCON's page**, 0x01C0C000, of `allwinner,sun8i-h3-tcon-tv`. Read-only if the kernel can lend MMIO so; the driver never writes it. Its line (SPI 86) is not lent: the driver polls.
- **Neither shares a page with another node** (host test).
- **Not lent:** the DE's clock block (0x01000000), the HDMI controller (0x01EE0000) and its PHY (0x01EF0000), and the CCU.

**2. The region (SLOT_MEM).**
- **Size:** two buffers of the GOP's stride × height × 4 bytes, each rounded up to pages. On the H5 that is 2 × 14 745 600 = 29 491 200 bytes, 7200 pages. One buffer is the minimum; a region that holds no whole buffer is refused.
- **Placement:** physically contiguous, below 4 GiB (all the H5's RAM is), uncached (the tree has no `dma-coherent`; 100004-KRN-0304).
- **Lifetime:** kept across the driver's restarts and never given back while the system runs, since the DE may be scanning it. The framebuffer stays out of the frame pool, as now.

**3. Slots and arguments.**

| Slot | What |
|---|---|
| SLOT_DEV0 | mixer 0's 16 KiB |
| SLOT_DEV1 | the TCON's page |
| SLOT_MEM | the region |
| SLOT_DISPLAY | a client of the compositor badged `BADGE_FLIP`, with 1.6 |

- **The arguments:** `allwinner,sun8i-h3-de2-mixer-0 fb=0x5e000000`.
- **`fb=`** is the GOP framebuffer's physical address as the kernel knows it. With it, a driver started again finds its way back from a region buffer. Without it, the layer's address at start is taken as the GOP's.
- **`test`** is only for the board's check (phase 2).

**4. No CCU or syscon writes.** U-Boot's clocks, resets and the DE's SRAM stay as they are, and `init` writes nothing for this driver. The kernel puts nothing (console, LED) in these blocks.

**5. The boot image `sunxi_display`,** DRV-0122's, which serves both boards.
- It starts on the H5 after the compositor, for its SLOT_DISPLAY client.
- Elsewhere it logs `NOT STARTED: NO DEVICE`.
- Until then this branch keeps the crate out of `02_build.sh`'s `USER_CRATES` (see Progress), so that the disk holds no program that `wm`'s menu would start without a window.

**6. `display.wit` 1.6 and the compositor's side,** as proposed above.

**7. The trusted base (MC-1.5).**
- The H5's DE reads physical addresses with no IOMMU in front of it.
- A driver that writes the layer's address could make the DE show any memory below 4 GiB. So on this board the DE and this driver are in the trusted base of memory confidentiality.
- The driver writes only its buffers' addresses (host test). The board's profile says so with `KRN`'s part.

## Plan

**Phase 1** (this branch, done):
- the design above, with its sources;
- the driver's H5 mode;
- a host test against a model;
- the `display.wit` 1.6 proposal and `KRN`'s part as a request.

**Phase 2,** once `KRN`'s grants and region are in. A bench image may carry them first.
1. **The `test` argument, with the maintainer at the screen:**
   - six flips between the GOP's framebuffer and colour bars, a second each, then back;
   - each logged as `TEST FLIP: BUFFER k SCANNED AFTER f FRAME STARTS, IN t US`;
   - this shows that DOUBLE_BUFFER_RDY clears itself on the H5, where the counter's frame starts lie, and the measured 59.58 Hz.
2. **With `display.wit` 1.6 and the compositor's side:** `wm`'s dynamic background and a moved window at 2560x1440, the maintainer's eyes, and the compositor's frame times.
3. **The board's profile:** the Screen row and the trusted-base line.

**Later:**
- the TCON's vertical-blank interrupt (SPI 86) in place of the poll;
- the H616's DE33 (DRV-0122), whose mixer has its own double-buffer register (Linux's `SUN50I_MIXER_GLOBAL_DBUFF`).

## Restart follow-up, 2026-12-08

The first attempt to hot-replace the driver refused to adopt the running back buffer because no original `fb=` was passed. Source review identifies init's unauthorized early STAT_PHYSMAP call; the retained DMA region matches, despite the driver's ambiguous refusal wording. The session restored the original release by a normal board restart. The zero syscall delta from the refused replacement is not evidence for the sleeping-poll change. [Audit and KRN request](../issues-audit/2026-12-08-h5-display-restart-audit.md). Clarify the DRV refusal wording when this lifecycle case is integrated; retain the refusal while the original GOP address is unknown.

## Acceptance criteria

- [x] **Phase 1:** the design, the registers with their sources, the `display.wit` 1.6 proposal and `KRN`'s part (this issue).
- [x] **The driver's H5 mode** builds for aarch64 and x86-64 without warnings.
- [x] **The host test against a model passes,** and each check fails without its code (Progress).
- [x] **`KRN`'s part** (grants, region, boot image) and `display.wit` 1.6 with the compositor's side are in `main` (KRN-0315/0319/0323).
- [x] **Phase 2's loop** over `display.wit` 1.6 builds for aarch64 and x86-64 without warnings, and its host tests against the register model and a model of the compositor's book pass (Progress, phase 2).
- [ ] **On the H5:**
  - the `test` flips logged with their frames and times;
  - then `wm`'s dynamic background and moved windows without tearing at 2560x1440, as the maintainer sees them.

  Not claimed until seen.
- [x] **`docs/profile`:** the Zero Plus2's Screen row names the flip, and the DE is named as a bus master without an IOMMU, with `KRN`'s part.

## Progress

### 2026-12-08: sleeping polls of the hardware load bit

The baseline H5 ran release 202612071704, whose driver spins on `monotonic_ns()` for each sub-millisecond pause. A controlled interval around 20 gateway pings on 2026-12-08 added 4,600,412 system calls and 298 CPU ticks to `sunxi_display`; the pings completed in 19.838 s and the surrounding `ps` calls add time. This identifies clock polling overhead, not the cause of the radio stalls or visible tearing. The kernel serves these clock calls without its scheduler lock.

The driver now separates the startup measurement's 50 us sampling from load observations: pending loads are checked after sleeping at least 1 ms, with the existing longer sleep during active scan. The mixer's load bit remains clear after the hardware latch, so the old buffer is still released only after that bit is observed clear. Register writes, buffer ownership and the original absolute deadline are unchanged. A late poll may observe an additional counter wrap after the latch; counters and scan-line samples remain observations rather than exact latch times.

The host model records the hardware latch time independently of the next poll, models the production delay's whole-millisecond sleep, and adds checks for no short runtime waits, load visibility after a stretched wait, and the fixed deadline after a late wake with stopped scan. The crate builds for aarch64 and x86-64 on LEG9 without warnings. After code `f4eb2ac8e` reached fast-test in `92e084856`, the focused host suites passed on the own branch on LEG9: flip **25**, display **14**, compositor flip **4**, no ignored cases. Restoring the old 50 us load poll in an isolated mutant makes the new runtime-sleep check fail. Hardware CPU use, throughput and tearing will be checked separately; no tests ran on fast-test. This is not a claim that tearing or network stalls are fixed.

### 2026-12-08: confirmed deployment and CPU observation

Release **202612080419**, source **51ea90c03c598c47d93ef9efef6dc8c5f8d6846e**, is confirmed in slot B; A retains 202612071704. On each release, wm was running in the background on console 1 and `keys` was foreground on console 2. Around a 20-ping interval (~20 s, plus surrounding `ps` calls), the old driver added **4,600,412 system calls / 298 CPU ticks**, and the sleeping driver **13,846 / 7**. This is an observed reduction in this setup, not a proof of a fixed CPU budget. Idle ping was 20/20 on each: mean 18.955 ms before and 20.487 ms after; no network improvement follows from these samples.

The new driver continues flipping, with roughly 3432–3464 requests per minute and no reported missed load in the sampled minutes. Completion scan-line observations range into active scan; they are the time of the software observation, not an exact hardware latch timestamp. Physical tearing and the six colour flips remain unchecked. [Board evidence](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#2026-12-08-resumption-and-sleeping-display-polls) records the source and limits. The previous withdrawal from landing remains in force for the incomplete tearing task.

### 2026-12-07: phase 2 running on the H5

Release **202612071704**, source **541283cda21d62c8916b71ef6b3f87907e1982af**: `main` 1ce4c4de3 plus this loop (409e9307a) and DRV-0124's volume keys (54f690f8d). It built on LEG9, was merged and pushed into `fast-test` as d5217ddfe before tests, then installed over Wi-Fi through Effector. Slot A confirmed, B retained. No build or test ran on `fast-test`.

[Board evidence](../docs/profile/aarch64-orangepi-zero-plus2/evidence.md#2026-12-07-slot-update-display-and-ir) records the configuration and artifacts. U-Boot's 2560x1440, pitch 10240 is kept; the driver measures **59.587 Hz** and accepts both back buffers. The first flip loads buffer 1 after one frame start in **15786 us**. Ten consecutive 60-second intervals record **34304 flips taken, zero missed**, longest wait **58597 us**, at most one observed frame start. A long scheduled wait is not a claim that no monitor frame was missed. The console screenshot and then `wm` started from the shell were captured.

The `display-test` word was not added to the card: the six colour flips remain untested. The maintainer reports that tearing remains with moving windows. This fails the visual acceptance criterion despite the flip counters. The combined DRV-0125/0124 landing request of 17:32 UTC was withdrawn by `LANDING/2026-12-07T1845Z-DRV-withdraw-h5-flip-ir-physical-tearing-remains.md`. The cause is not established. The driver now preserves the TCON line observed after the flip request and at completion; the first flip and the minimum/maximum completion observation each minute are logged. These are polling observations, not exact hardware latch positions. No switch timing or buffer ownership rule is changed by this diagnostic addition.

On the source tree above, the focused host suites passed on LEG9: `sunxi_display_flip_host` **22**, `sunxi_display_host` **14**, `sunxi_ir_host` **29**, `compositor_flip_host` **4**. The aarch64 build with fixtures passed. QEMU programs/shell/four-CPU results are recorded with the landing request; QEMU has no DE2 and cannot establish this board's scan-out behavior.


**Diagnostic follow-up:** code `4bb856f91` built for aarch64 with fixtures on LEG9. The focused flip/display/compositor suites passed (22 + 14 + 4 cases); the same code with documentation through `51ad7de90` passed the aarch64 programs/shell/four-CPU group on i9-128 through Effector (512 s, operation `20261207190111.797367728_005827`). The code was merged into fast-test before tests; none ran there. Release 202612071900 was prepared but all three Wi-Fi delivery attempts failed with `upload`, before activation ([MOB-0022](100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md)). Thus no new scan-line observations have been collected on hardware, and the board still runs 202612071704. The diagnostic change is not a tearing fix and has not been resubmitted for landing.

**2026-11-30, phase 1** on `claude/100004-DRV-0125-h5-page-flip`, which branches from DRV-0122's `claude/100004-DRV-0122-zero3-hdmi` 7ebfb65a8 with `main` e411f0ea2 merged.

**The driver** `sunxi_display`:
- **`de2.rs`:** the mixer's registers.
- **`flip.rs`:** `adopt`, `flip`, `wait`, `back`, the line period, and giving up.
- **`soc.rs`:** the blocks `De2Mixer` and `H5Tcon`.
- **`tcon.rs`:** the debug register.
- **`main.rs`:** the H5 mode, chosen by the compatible string; the slots and arguments above; the log lines.
  - At start: `U-BOOT'S SCAN-OUT TAKEN AS IT IS: …; NOTHING WRITTEN`, or `… NOT TAKEN: <why>; NOTHING WRITTEN`.
  - Until 1.6: `THE COMPOSITOR'S SIDE (DISPLAY.WIT 1.6, KRN'S) IS NOT HERE YET: NO FLIPS`.

**Kept off the disk.** `sunxi_display` is out of `02_build.sh`'s `USER_CRATES` on this branch.
- **Why:** `wm`'s menu lists every program on the disk that the loader does not mark as a service, and the window manager's suite needs each to open a window. DRV-0122 was returned for exactly this.
- **What still runs:** the crate is built by hand for both targets, and both host tests build its hardware code in `scripts/host_tests.sh`.
- **When it comes back:** with `KRN`'s boot image, which puts it back on the list as a service.

**The host test** `tests/sunxi_display_flip_host.rs`, 14 cases against a model written from the sources:
- **The model:**
  - the mixer's double-buffered OVL_UI registers, loaded at a load point only while RDY is set, with RDY cleared by the load;
  - its GLB registers;
  - the TCON's counter at 2720 pixels a line, 240 MHz and 1481 lines;
  - U-Boot's values from MOB-0018.
- **The cases:**
  - U-Boot's scan-out taken with nothing written, its buffers and the measured line period;
  - 19 states that are not U-Boot's, each refused unwritten;
  - a flip writes the address and then the load, and nothing else of the mixer or the TCON changes;
  - the flip is seen only once loaded, and within three short waits of the load, for load points at lines 0, 12, 30, 41, 1440 and 1478 and flips asked at 11 lines across the frame;
  - a flip asked one line after the load point waits a whole frame, mostly asleep;
  - one or two frames the mixer lets go are waited through;
  - a load that never comes is given up after the third frame's blank, and the layer is pointed back at the GOP's framebuffer;
  - a stopped counter is given up after four frames' time;
  - a flip while a load is pending (the driver's own, or another's) is refused unwritten, and so is a buffer that does not exist;
  - buffers take turns, and `back` returns to buffer 0 and waits for a flip still pending;
  - a driver started again finds a region buffer on the screen;
  - frame starts are counted from the flip, not from the wait;
  - the line period survives a wait stretched by 20 ms;
  - the H5's tree.

**Each check fails without its code.** 44 changes of `de2.rs` and `flip.rs` were tried one at a time: a check or a write removed, a value or an order changed. Each was built and the test run, and all 44 were caught.

**Built and tested here** (LEG9, 2026-12-01, on 5b0819b9a: `main` e411f0ea2 with DRV-0122's branch and this one; `MIND_SSHD` an unpacked OpenSSH):
- **The builds:** `sunxi_display` builds for aarch64 and x86-64 with no warnings, and `./02_build.sh` succeeded.
- **`scripts/host_tests.sh`, all of it:** passed, 307 suites with both `sunxi_display` tests, on 1648038fe. The one change after it (`pause`'s arithmetic) was run again in the flip test and in the 44 changes.
- **`scripts/ci_local.sh`, five groups, all passed:**

  | Group | Time |
  |---|---|
  | build (x86) | 2 s |
  | build (x86 test programs) | 165 s |
  | x86: the window manager | 751 s |
  | build (aarch64) | 232 s |
  | aarch64: programs, shell and four CPUs | 564 s |

- **Off the disk:** neither `usb_root/` nor `aarch64_root/` holds `sunxi_display.elf`.
- **No suite starts the driver:** `init` does not yet, which is `KRN`'s part.

**The board:** not touched. Nothing was read from it in phase 1.

**2026-12-03, phase 2: the loop** on `claude/100004-DRV-0125-h5-flip-loop`, from `main` 9324d1878 (round 200: phase 1, 100004-KRN-0319 and 0323 in). Nothing of `init`, the compositor, `common/`, `libmind` or `idl/` changed. Nothing ran on a board.

**The loop** (`frames.rs`, without `mind`; `main.rs` calls it through `mind::idl::display`), as `KRN`'s message of 2026-12-02 (`DRV/2026-12-02T0650Z-…`) reads the design:
1. **After U-Boot's scan-out is taken** (and the `test` flips, when `display-test` asks for them), with buffer 0 on the screen: `offer-buffers` through the client badged `BADGE_FLIP` in `SLOT_DISPLAY`, the region's buffers (2 on the H5), the GOP's width, height and pitch. A driver started on a region buffer flips back to buffer 0 first.
2. **Then, for ever:** `next-frame(shown)`, 0 first; the buffer handed over flipped to at vertical blank (flip.rs: its address, then DOUBLE_BUFFER_RDY); the load waited for; that buffer is `shown` in the next call.
3. **A flip that does not take** (a load another asked for still pending, or a buffer past the count): nothing written, the buffer shown kept and reported again, the miss counted and logged.
4. **A flip the mixer never loads, or a scan that stops:** flip.rs points the layer back at buffer 0 with its load asked for; then `screen-gone`. No more flips.
5. **A compositor that answers `next-frame` with an error, or not at all:** the layer flipped back to buffer 0 and that load waited for; then `screen-gone`. No more flips.
6. **No client in `SLOT_DISPLAY`** (the compositor not running when `init` started the driver): no flips, said; the compositor draws into the GOP's framebuffer as before.

**The buffers' spacing** is now pitch × height, `display.wit` 1.6's layout and the compositor's (`buffer()` in `compositor/src/main.rs`). Phase 1 rounded each up to whole pages; at 2560x1440 (3600 pages a frame) the two are the same, at 1366x768 they are not.

**The log lines** a board check can look for:
- `[SUNXI_DISPLAY] 2 BUFFERS OF THE REGION OFFERED TO THE COMPOSITOR (DISPLAY.WIT 1.6), 2560X1440 PITCH 10240: TAKEN`;
- `[SUNXI_DISPLAY] FIRST FLIP: BUFFER 1 SCANNED AFTER f FRAME STARTS, IN t US`;
- once a minute in which frames came: `[SUNXI_DISPLAY] FLIPS IN n S: a TAKEN, b MISSED; LONGEST WAIT t US, AT MOST f FRAME STARTS`;
- a miss (the first 8, then each power of two): `[SUNXI_DISPLAY] FLIP TO BUFFER k MISSED (n SO FAR): <why>; BUFFER j KEPT ON THE SCREEN`;
- the end, if it comes: `[SUNXI_DISPLAY] FLIPS ENDED: <why>; [BACK TO THE GOP'S FRAMEBUFFER: …;] THE COMPOSITOR TOLD THE SCREEN IS GONE: TAKEN`, and the compositor's `FLIP BY PID n ENDED: SCREEN GONE; THE FRAMEBUFFER ALONE AGAIN`;
- without a client: `[SUNXI_DISPLAY] NO CLIENT OF THE COMPOSITOR GRANTED: NO FLIPS; …`.

**The host test** `tests/sunxi_display_flip_host.rs`, 22 cases (14 before). The loop's eight run against the register model and a model of the compositor that keeps the compositor's own book (`compositor/src/flip.rs`, `Book` and `fits`), draws a frame after a scripted time, and records what the DE scanned at each call:
- the offer first, with buffer 0 scanned and nothing pending; each handed buffer flipped to and loaded, in turn (1, 2, 0, …); at every `next-frame` the buffer reported is the one the DE scans, and no load pending would change it; the compositor never draws into a buffer the DE scans or is about to; nothing of the mixer or the TCON written but the address and the load;
- a compositor that stops answering, or answers no-screen, denied or bad-screen, with buffer 1 shown: back to buffer 0, its load seen, before `screen-gone`;
- a flip the mixer never loads, and a scan that stops: the layer's address back at the GOP's framebuffer and its load asked for, then `screen-gone`, and no call after it;
- a flip that finds another's load pending, and a buffer past the count: nothing written, the buffer shown kept in the next call, both counted;
- frames every 400 to 416 ms for 150 s: two minute lines, each of 60 s, about 145 flips, one miss in the first, the longest wait under a frame and at most one frame start;
- an offer refused: no flip, nothing written; a driver started on a region buffer: offered with buffer 0 scanned;
- the buffers pitch × height apart at 2560x1440, 1920x1080 and 1366x768 in the region `init` lends (`nodes::FLIP_BUFFERS` frames rounded up to pages), and the compositor's `fits` takes the offer.

**Each check fails without its code:** 16 changes of `frames.rs` and `flip.rs` were tried one at a time; 15 were caught. The one not caught reports the buffer asked for instead of the buffer flipped to when the flip took, which are the same buffer.

**Built and tested here** (LEG9, WSL, 2026-12-03, on b3ea403cd: `main` 9324d1878 and this loop; `MIND_SSHD` an unpacked OpenSSH server):
- `sunxi_display` builds for aarch64 and x86-64 with no warnings.
- `scripts/ci_local.sh`, all passed:

  | Group | Time |
  |---|---|
  | build (x86) | 440 s |
  | host tests (all of `scripts/host_tests.sh`: `sunxi_display_flip_host`'s 22, `compositor_flip_host`, `idl_host` and `idl_fuzz_host` among them) | 1820 s |
  | build (aarch64) | 295 s |
  | aarch64: programs, shell and four CPUs (its `normal` suite reads `[INIT] sunxi_display NOT STARTED: NO DEVICE` in QEMU) | 707 s |

  The aarch64 group first failed in 1 s, before QEMU started: the QMP socket's path under the run's `TMPDIR` was longer than 108 bytes. Run again with a shorter `TMPDIR`, it passed.
- No suite runs the loop: QEMU has no DE2. No new IDL type, so `idl_fuzz_host`'s list is unchanged.

**`init` does not start the H5's path, as read in its code** (not run on a board; the 2026-12-02 message `KRN/2026-12-02T2235Z-DRV-also-the-h5s-flip-never-starts-…`, after DRV-0122's `KRN/…T2201Z-…`):
- `init` grants `sunxi_display` on the H5 only when `self.fb.0`, its own `BootInfo.fb_ptr`, is not null (`init/src/main.rs`, the grant and `flip_bytes`).
- The kernel spawns `init` without `SPAWN_SCREEN`, which nulls that pointer. So the boot log should say `[INIT] sunxi_display NOT STARTED: NO DEVICE`, and the compositor gets no `SLOT_FLIP` region.
- Where the pointer is not null, it is the task's own mapping, not the physical address. So `fb=` would make the driver refuse U-Boot's scan-out (`THE LAYER SCANS 0x5e000000: NEITHER THE GOP'S FRAMEBUFFER …`).
- Both are `KRN`'s to fix, in `init`. The driver needs no change: without `fb=` it takes the layer's address at its first start as the GOP's.

### Board run on the H5, 2026-12-13 (MC-12.1)

On bench release **202612130947** (`claude/MOB-h5-bench-1213` 5d56be108: exact `main` 7ffb81e37 with the eMMC branch, the DRV-0125 loop and the DRV-0124 volume keys), slot B confirmed: `FLIP BY PID 37: THE FRAMEBUFFER AND 2 BUFFERS OF 2560X1440, PITCH 10240`, `2 BUFFERS OF THE REGION OFFERED … TAKEN`, `FIRST FLIP: BUFFER 1 SCANNED AFTER 1 FRAME STARTS, IN 16057 US`, then `FLIPS IN 60 S: 3371 TAKEN, 0 MISSED; LONGEST WAIT 76030 US`; the compositor's `A MINUTE OF COPIES, PID 39 IN FRONT: 98 FRAMES, 97 WHOLE (THE TASK HELD), 0 FORCED WHILE IT RAN` (KRN-0334): every copy of the minute was taken while the client was held, so a torn source is excluded for those frames. With HDMI unplugged and plugged again at about 06:45 UTC on the earlier combined release, the driver's minutes went on unchanged (3574 to 3575 flips, 0 missed) and it logged nothing: it keeps U-Boot's TCON and HDMI and does not watch the sink. Noted: about 56 flips a second while only 98 frames a minute were copied, so the loop flips unchanged frames; that costs CPU and is to be looked at. Whether the picture tears is the maintainer's to judge on this release (asked).

## Related

- [100004-DRV-0122](../issues-done/100004-DRV-0122-the-zero-3s-hdmi-display.done): `sunxi_display` for the Zero 3, which this extends.
- [100004-MOB-0018](../issues-done/100004-MOB-0018-a-picture-on-the-h5s-hdmi.done): U-Boot's registers on the H5.
- [100004-KRN-0313](100004-KRN-0313-a-framebuffer-mapped-non-cacheable-on-aarch64.md): the framebuffer non-cacheable.
- [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done): uncached DMA regions.
- [100004-KRN-0297](100004-KRN-0297-no-compositor-without-a-screen.md): no compositor without a screen.
- [177](177-display-output.md): display output.
- `idl/display.wit` 1.3–1.5 (213-KRN-0272, 0273, 0285): the driver screens this proposal follows.
- MOB's messages to APP of 2026-11-30 on `internal-dev-messages`: `wm`'s full redraws and the tearing.
