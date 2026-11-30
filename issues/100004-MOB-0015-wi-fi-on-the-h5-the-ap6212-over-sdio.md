# 100004-MOB-0015 — Wi-Fi on the Orange Pi Zero Plus 2: the AP6212's BCM43430 over SDIO

**Type:** driver (the board's own chip) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-11-30: phase 1 seen on the board, below; phase 2 not begun) · **Blocked by:** for a station, the interface a FullMAC chip serves (`NET`, below); `KRN`'s part for the first run is in `main` (100004-KRN-0306, and MOB's preboot 100004-MOB-0017) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-2.3, MC-11.5, MC-12.1, MC-12.3

## Problem

The maintainer (2026-11-29): Wi-Fi on the Orange Pi Zero Plus 2 (H5) first, then the Effector agent over it, so the
boards update fast and by themselves. Today the H5 has no network at all: no Ethernet, and its only link is UART0 at
115200 (about 9 KB/s, 100004-MOB-0005).

**The hardware**, from Linux v6.12's `sun50i-h5-orangepi-zero-plus2` tree (`tests/data/fdt/orangepi-zero-plus2-h5.dtb`):
- `mmc@1c10000` (mmc1, `allwinner,sun50i-h5-mmc`, SPI 61, four data lines, `non-removable`), and on it `wifi@1`,
  `brcm,bcm4329-fmac`: the AP6212 module, a Broadcom BCM43430A1, a FullMAC chip on SDIO. Its host-wake line is `r_pio`'s
  PL7 (not used: everything is polled);
- `mmc-pwrseq-simple`: `reset-gpios = <&pio 0 9 GPIO_ACTIVE_LOW>`, so **PA9 is the module's WL_REG_ON**, high to power
  it, then 200 ms (`post-power-on-delay-ms`);
- mmc1's pins PG0 to PG5 (`mmc1-pins`, pulled up), its bus gate and reset in the CCU (`clocks = <&ccu 23>, <&ccu 74>`,
  `resets = <&ccu 8>`).

A FullMAC chip runs 802.11 in its own firmware: scanning, association, the 4-way handshake if asked. The host loads the
firmware and an NVRAM text into the chip's RAM over SDIO and then talks to it in SDPCM frames: BCDC control messages
(get and set of variables, "iovars", and commands), events, and Ethernet frames. Nothing of MIND Core spoke SDIO yet:
`sunxi_mmc` drives SD memory cards only.

## Plan

1. **SDIO in `sunxi_mmc/src/sdio.rs`**, on the controller code of `host.rs`: the card's reset (IO_ABORT's RES), CMD0,
   CMD5 until ready on the board's 3.3 V, CMD3, CMD7; the CCCR and the common CIS (MANFID); four lines through the
   CCCR; CMD52 and CMD53 (byte and block modes, incrementing and fixed addresses, split as Linux's `sdio_memcpy_toio`
   splits); a function's enable with a deadline on its ready bit; its block size. `sunxi_mmc` itself does not compile it
   (it serves memory cards); `bcm_fmac` does.
2. **`bcm_fmac`**, a new service, the chip's bring-up in the order the public descriptions of these chips give:
   - function 1 (the backplane, a 32 KiB window, 32-bit words by CMD53) at 64-byte blocks, function 2 at 512;
   - ALP asked with the chip's own clock requests off, read back (a backplane not reached says so), then forced;
     SDIO's extra pull-ups off;
   - the chip's ID, which must be the 43430 revision 1 (A1) the firmware is for; the cores from the enumeration ROM
     (registers and wrapper of each);
   - an SDIO reset made to reset the backplane too (CCCR 0xF1), the PMU's resources reloaded with it;
   - the ARM CM3 held, the 802.11 core reset with its PHY clocked, the SOCRAM reset, the 43430's bank 3 not remapped;
   - RAM's size from the SOCRAM's bank registers; the firmware at RAM's start and the packed NVRAM at its end, each
     read back whole;
   - the ARM let run; HT asked and awaited; HT forced while function 2 comes up, the SDPCM version (4) told first in
     the SDIO core's mailbox; function 2's ready bit within 3 s says the firmware runs;
   - then BCDC on the control channel, polled through the SDIO core's interrupt status: `ver` and `cur_etheraddr`.
3. **The firmware's files**, proprietary-file rule (AGENTS.md, section 3): `scripts/firmware/bcm43430.py` fetches them
   by SHA-256 into `proprietary/firmware/brcm/`, called by `scripts/proprietary.sh fetch`; `copy` puts them on a written
   card's `data/firmware/brcm/`, `link` over the link into `firmware/brcm/` (the link's `FIRMWARE` right). The driver
   reads them from there and checks each by its size and SHA-256.
4. **The board** (below): needs `init` to start the driver on mmc1's node and the module powered.
5. **After phase 1:** the CLM blob (`clmload`), the country, the event mask, `escan`, the join (WPA2-PSK by the
   firmware's supplicant or by `wpa` through EAPOL frames), data frames to `netstack`, DHCP, the board's own MAC
   address; then the Effector agent over it.

## Acceptance criteria

- [x] **Phase 1, host tests:** the SDIO layer and the bring-up against models, the firmware's version and MAC address
      read through BCDC from a model (below).
- [x] **Phase 1, the board:** the log shows the SDIO card (MANFID `0x02d0:0xa9a6`), the chip 43430 revision 1, its
      cores, the RAM's size, the firmware and NVRAM read back, function 2 ready, the firmware's `ver` and the MAC
      address.
      Seen on 2026-11-30 ("The board run", below): `bcm_fmac` of `claude/100004-MOB-0015-h5-wifi-board` 8ae96644e
      replaced over the link on a card of `fast-test` afb3a8e54dc7.
- [ ] **Phase 2:** a scan's networks; a WPA2-PSK join; DHCP; a ping; then the Effector agent over Wi-Fi.
- **What is not tested** stays listed (MC-12.3): see "Not done, not tested".

## Read for this task

Written from these; no code is taken, so THIRD_PARTY.md names only the fetched files:
- **The SD Specifications Part E1, SDIO Simplified Specification:** CMD5 and R4, CMD52/CMD53 and R5, the CCCR, the
  FBRs, the CIS tuples (MANFID 0x20, FUNCE 0x22), IO_ABORT's RES, as this session knew them; not read from the document
  in this session.
- **Broadcom's FullMAC chips, as publicly described:** the SBSDIO function-1 registers (window, CLOCK_CSR, pull-ups,
  watermark, frame control), the AXI cores' wrapper registers (IOCTL, RESET_CONTROL), the enumeration ROM's
  descriptors, the SOCRAM's info and bank registers, the SDIO core's interrupt status and mailboxes, SDPCM's headers
  and window, BCDC's message, the NVRAM's packed form and length word. **Linux's brcmfmac** (`sdio.c`, `chip.c`,
  `bcdc.c`, `firmware.c`, GPL-2.0 / ISC) as this session knew it, for the order and the values: a check, not a source;
  not fetched in this session.
- **U-Boot v2026.10** (`~/.cache/mind-board-uboot/src/u-boot-v2026.10`): `drivers/mmc/sunxi_mmc.c`'s `sunxi_mmc_probe`
  (its bus gate enabled, its reset deasserted, its module clock set to 24 MHz, the controller reset) and
  `configs/orangepi_zero_plus2_defconfig` (`CONFIG_MMC_SUNXI_SLOT_EXTRA=2`). The driver's clocks come from there
  (below).
- **linux-firmware** at `599764611a8ac213c6aa6dad17c941c2f46b53cb`, its `WHENCE` (the files' licences), and the files
  (next section).

## The firmware's files

Fetched by `scripts/firmware/bcm43430.py` from `https://gitlab.com/kernel-firmware/linux-firmware/-/raw/599764611a8ac213c6aa6dad17c941c2f46b53cb/`,
kept in `proprietary/firmware/brcm/` (ignored by git), never committed nor in an image:

| Kept as | Upstream | Bytes | SHA-256 | Licence (WHENCE) |
|---|---|---|---|---|
| `brcmfmac43430-sdio.bin` | `cypress/cyfmac43430-sdio.bin` (linked as `brcm/brcmfmac43430-sdio.bin`) | 419798 | `93f3c40c94340c29a40714cb04e3e89974870fcae42a844b8a4544750159f40d` | redistributable, `LICENCE.cypress` |
| `brcmfmac43430-sdio.clm_blob` | `cypress/cyfmac43430-sdio.clm_blob` | 4733 | `3376b9c9b32d16bf762e21c7fafb665365070ae240d092498d0d1987c22022aa` | the same |
| `brcmfmac43430-sdio.AP6212.txt` | `brcm/brcmfmac43430-sdio.AP6212.txt` | 875 | `fdef0603345dd023ad28c0eff2d5167915c617bee2d6944da9a6da1c4ac87ca5` | GPLv2 (its header: GPL-2.0+, Linaro) |
| `LICENCE.cypress` | `LICENCE.cypress` | 8914 | `ae0db6cc4db33941148df0f67de53e76a77b1b5a46b3165edb7040aa2750015f` | — |

- The firmware is `43430a1-roml/sdio-g-pool-p2p-idsup-idauth-pktfilter-keepalive-aoe-lpc-swdiv-srfast-fuart-btcxhybridhw-noclminc-clm_min-fbt-mfp-sae-tko Version: 7.45.98.118 (7d96287 CY)`, by its own strings: built for the 43430A1, its CLM not included (`noclminc`), so the CLM blob is loaded after phase 1.
- The NVRAM is the AP6212 module's generic one (31 variables, 500 bytes packed by `nvram::pack`, checked on LEG9). Its
  `macaddr=00:90:4c:c5:12:38` is a placeholder: every board with this file has that address, unless the chip's OTP
  holds one. The driver says so when `cur_etheraddr` answers it.
- No file named for this board (`…xunlong,orangepi-zero-plus2.txt`) is in linux-firmware at this revision.

## Progress (2026-11-29)

**Made:**
- **`sunxi_mmc/src/sdio.rs`** (plan, item 1). Identification at the controller's divider 65 (184 kHz from the 24 MHz
  module clock U-Boot's probe leaves), then divider 1 (12 MHz), default speed: high speed would need a module clock
  the controller cannot set (no clock controller's service). Since 2026-11-30 the card clock is timed and the
  dividers chosen from it: the board's mmc1 runs at 200 kHz undivided ("The board run", below).
- **`bcm_fmac/`**, in `02_build.sh`'s list: `chip.rs` (the backplane, the cores, the bring-up, the control channel),
  `sdpcm.rs` (SDPCM and BCDC), `nvram.rs` (the packed NVRAM), `main.rs` (the service). It includes `sunxi_mmc`'s
  `host.rs` and `sdio.rs` by path.
  - **The waits:** each with a deadline: function 1 100 ms, ALP 100 ms, a core's reset 20 ms, HT 1 s, function 2 3 s,
    a request's credit and its answer 2 s each; polled without sleeping for 2 ms, then a sleep between polls.
  - **The frames** (MC-11.5): each header checked (the length's complement, the payload's offset within the frame);
    a frame longer than the 2 KiB buffer drained and dropped; a bad header ends the read (function 2 aborted, the
    frame terminated, not asked again, as Linux does for a bad header); a stale answer (an older id) passed over;
    events and data counted, not served; the firmware's window taken only within 0x40 of the host's sequence.
  - **A failure** names its stage. Function 2 never ready reads RAM's last word: still the NVRAM's length word means
    the firmware never ran or never took the NVRAM. No answer to CMD5 is said as the module unpowered, its clock or
    pins not set, or no card.
  - **`main.rs`:** its argument the node's compatible string; registers in SLOT_DEV0; the two files through SLOT_VFS,
    each read whole within 5 s and checked by size and SHA-256; then `ver` and `cur_etheraddr` said; then the frames
    polled every second. **It serves no interface yet** (below), and holds no DMA and no line (MC-1.5).
- **`scripts/firmware/bcm43430.py`**, called by `scripts/proprietary.sh fetch`; THIRD_PARTY.md's table names it.

**Tested** (LEG9's WSL2):
- `tests/sunxi_sdio_host.rs`, 17 tests, against `tests/sdio_model.rs` (the controller's model of
  `tests/sunxi_mmc_host.rs`, with an SDIO card: CMD5, CMD3, CMD7, CMD52, CMD53, the CCCR, the FBRs, a CIS):
  - the set-up from power-on and again from a card set up before (RES); each step's clock and width; an RCA of 0 asked
    again; one line where asked, or on a low-speed card without four;
  - CMD52; CMD53 as blocks then bytes, 511 blocks a command at most, 512 bytes as a count of 0, a fixed address; a
    length of no whole word refused before the card;
  - a function enabled and awaited, one never ready failing at its deadline;
  - a data CRC error, the function's transfer aborted, the next transfer going; R5's error flags; an empty slot; a card
    never ready; voltages refused; a CIS walked to its end, a looping one stopped.
- `tests/bcm_fmac_host.rs`, 23 tests, against a model of the chip behind the same SDIO model (made-up firmware of 70 002
  bytes over three windows, a made-up NVRAM):
  - the whole bring-up: the clocks' writes in order, the ARM held then let run once, the 802.11 core's PHY flags, bank
    3, the protocol's version before function 2, the PMU's reload (on chip common, or on its own core where the chip
    says so), RAM written only while the ARM was held; then `ver` and `cur_etheraddr`, two frames of sequences 0 and 1,
    the mailbox read and acknowledged; the bring-up again after a restart;
  - the enumeration ROM (an invalid word, a component without regions, a size descriptor, a 64-bit address, a bridge,
    a slave wrapper before a master's), and one that never ends; RAM's size for old and new SOCRAMs;
  - the NVRAM packed, its length word, its errors; SDPCM's headers, BCDC's messages, the window's wrap;
  - refused: another chip, revision or interconnect (nothing written to RAM); no ALP; a backplane that keeps nothing; a
    missing core; a firmware too big; a RAM byte that did not take (the ARM stays held); firmware that does not run
    (RAM's last word still the NVRAM's); no HT;
  - the control channel: events and a stale answer passed over; the firmware's error status; no credit, then credit
    from an event; a bad header (function 2 aborted, the read terminated), the next request going; a long answer read
    in blocks, a frame past the buffer drained; a halt in the mailbox.
- Builds: `bash ./02_build.sh` and `ARCH=aarch64 bash ./02_build.sh`; the full `scripts/host_tests.sh`.

**None of this is evidence for the board** (MC-12.1): both models are written from the same descriptions as the
driver, and the firmware in the tests is made-up bytes. QEMU has no Allwinner controller and no SDIO chip.

**Not done, not tested:**
- **A run on the board:** made on 2026-11-30 for phase 1 ("The board run", below), with what it did not show.
- **Not used:** the chip's interrupt (polled), high speed, CMD53 by DMA (the FIFO by the CPU), the SDIO core's
  save-restore and sleep (HT stays asked while the driver runs, so the chip never sleeps), a retransmission asked
  after a lost frame (NAK), glommed frames (dropped), Bluetooth (the AP6212's UART1).
- **No interface:** see the question for `NET`.

## Asked of `KRN` (for the run on the board)

The driver needs no ABI call that does not exist: one node's registers (`PLATFORM_MMIO`, 100000-KRN-0171) and the VFS.
1. **`common/abi.rs`:** `bcm_fmac` in `BOOT_SERVICES` and `bcm_fmac.elf` in `BOOT_FILES` (a new image; where is KRN's),
   started after `vfs_server` (it reads its files at its start). `02_build.sh` builds it on this branch.
2. **`init/src/hardware.rs`, `Nodes`:** the Allwinner SD/MMC node that has a `brcm,bcm4329-fmac` child, or else the
   second `allwinner,sun50i-h5-mmc` node: on this board `mmc@1c10000`. `init` keeps the first such node now for
   `sunxi_mmc` (100004-KRN-0299), and that stays.
3. **`init/src/main.rs`, a spawn arm** as `sunxi_mmc`'s: `SLOT_DEV0` mmc1's node's registers (`PLATFORM_MMIO`, page 0),
   `SLOT_VFS`, the argument the node's compatible string; no line, no DMA, no service endpoint yet. The `HOLDS` row:
   "the SDIO slot's registers (its device-tree node) and data/firmware/brcm/; polled, no line, no DMA".
4. **The module's power and mmc1's clocks and pins.** The driver holds mmc1's registers only:
   - **WL_REG_ON, PA9**, must be high before the driver starts (its pin controller is the kernel's, which already drives
     the status LED's `PA17` on the same port, 100004-PRT-0019). Either the kernel or `init` sets it from the
     `mmc-pwrseq-simple` node (`reset-gpios`, then `post-power-on-delay-ms`), or MOB's card U-Boot does in its preboot
     (`gpio set PA9`, `scripts/board_uboot.sh`; needs a card written again). **KRN's choice;** MOB can do the second.
   - **mmc1's bus gate, reset and module clock:** U-Boot's `mmc_initialize` probes every MMC device, and the probe
     enables them and sets the module clock to 24 MHz, as read in its source; the driver relies on it. Not seen on the
     board.
   - **PG0 to PG5:** muxed to mmc1 by U-Boot's pin control as that probe selects the node's default pins: the card's
     U-Boot build has `CONFIG_PINCTRL_SUNXI` and `CONFIG_PINCTRL_SUN50I_H5` (its `.config`, `v2026.10-v2.15.0-s5`).
     Not seen on the board.
   - **The 32 kHz sleep clock** of the AP6212's LPO: where it comes from on this board is not known here (the tree's
     `pwrseq` has no `clocks`).

## The first run on the board (once `KRN`'s part exists)

- **The files:** `python3 scripts/firmware/bcm43430.py fetch`, then over the link into the card's `data/firmware/brcm/`
  (`mindlink … mkdir firmware/brcm`, then `put` of `brcmfmac43430-sdio.bin` and `brcmfmac43430-sdio.AP6212.txt`: about
  45 s at 9.3 KB/s). `scripts/proprietary.sh link` puts every file of the store, the Realtek and b43 ones too, which
  takes minutes at this rate.
- **What its log should show:** `[BCM_FMAC] allwinner,sun50i-h5-mmc: KEPT FROM U-BOOT: …`, `SDIO CARD: MANFID
  0x02d0:0xa9a6, 2 FUNCTIONS, …, 4 DATA LINES`, `CHIP 43430 (0xa9a6) REVISION 1, …`, the cores, `RAM: … BYTES`,
  `FIRMWARE: 419798 BYTES …, READ BACK THE SAME`, `NVRAM: 500 BYTES …`, `HT CLOCK AVAILABLE`, `FUNCTION 2 READY`,
  `FIRMWARE'S VERSION ("ver"): wl0: … 7.45.98.118 …`, `MAC ADDRESS ("cur_etheraddr"): …`. A failure names its stage.

## The board run (2026-11-30)

**The configuration:** the Orange Pi Zero Plus 2 H5 on LEG9's COM16 (UART0, 115200, MIND Link); its card written from
`fast-test` afb3a8e54dc7 (`init` starts `bcm_fmac` on the second `allwinner,sun50i-h5-mmc` node, 100004-KRN-0306; U-Boot
v2026.10's preboot sets PA9, 100004-MOB-0017); the firmware and the NVRAM put over the link into `data/firmware/brcm/`;
`bcm_fmac` replaced over the link (`mindlink replace`, not verified, until the next boot) by the builds below. The logs
are on LEG9 in `~/.local/share/mind-bench/logs-2026-11-30/`.

**First seen** (the card's own `bcm_fmac`, phase 1's e1079fb57): the card, the chip and its cores, then the first CMD53
write never ended, and `init` restarted the driver every 11 s:
```
4.240 bcm_fmac: [BCM_FMAC] allwinner,sun50i-h5-mmc: KEPT FROM U-BOOT: CLKCR 0x00010000, WIDTH 0, NTSR 0x81710000, SAMP_DL 0x00000080; FIRMWARE 419798 BYTES, NVRAM 33 VARIABLES (500 BYTES PACKED)
13.880 bcm_fmac: [BCM_FMAC] SDIO CARD: MANFID 0x02d0:0xa9a6, 2 FUNCTIONS, CCCR REVISION 0x32, CAPABILITY 0x02, RCA 0x0001, 4 DATA LINES
16.020 bcm_fmac: [BCM_FMAC] BRING-UP STOPPED AT THE CORES (THE ENUMERATION ROM): Sdio(Fault(Fault { what: Deadline(Done), index: 53, arg: 2500591620, rint: 20, status: 109830, response: 4096 }))
```

**What bench builds of the driver found** (diagnostic programs in place of `bcm_fmac`, not committed):
- **The card clock.** CMD0 with its 80-clock initialization sequence took 709.7 µs undivided, without it 309.2 µs: 80
  clocks in 400.5 µs, **a card clock of 200 kHz undivided** on mmc1 as U-Boot leaves it (not the 24 MHz its probe sets;
  which of its later uses of the controller set it was not looked into). The old dividers 65 and 1 made 1.5 kHz to
  identify, the 9.6 s before the SDIO card's line, and 100 kHz after.
- **The stall.** Sampled while it waited: right after the FIFO's reset (its GCTRL bit already clear) the word written
  to the FIFO was not there (STATUS's FIFO empty, level 0); after the response the data machine went busy, asked for
  data (RINT bit 4) and never got it, and the card stayed in its transfer state (R5 0x2800 on the next commands). The
  same word written 1 ms after the reset, or with no reset, or after the response, went out: the card's CRC status
  0b010, then data over. One line or four, divider 0 or 1, all alike. A CMD53 write to function 1's own registers
  stalled the same way; a CMD52 write to a backplane byte went.
- **The card after RES.** At 200 kHz the first CMD5 after RES and CMD0 is not answered and the second, 1 ms later, is
  (three rounds, with and without WLAN_RESET in CCCR 0xF1; OCR 0x20ffff00). At 1.5 kHz CMD0 alone outlasted it.

**The fixes**, one commit each, each with a model check that fails without it:
1. `sunxi_mmc/src/host.rs` (7357aaf70): a write's first word goes into the FIFO before the command and is written
   again until the FIFO holds it, within `RESET_NS`. The SDIO model's FIFO reset can end late (`fifo_lag`).
2. `sunxi_mmc/src/sdio.rs` (0617c36f4): the first CMD5 is asked again while unanswered, `RETRY_NS` apart, within
   `PROBE_NS` (50 ms); an empty slot still fails within 100 ms. The model's card can be deaf after RES.
3. `sdio.rs`, `bcm_fmac/src/chip.rs` (8ae96644e): `sdio::card_clock` times the 80 clocks (undivided where they take
   200 µs or more, else at a divider that makes them so long; the shortest of four each way), and `sdio::clocks` takes
   the least dividers that bring the clock, a quarter faster than timed, to 400 kHz to identify and 25 MHz after. The
   model's commands now take their card clocks' time; a test brings the chip up on mmc1 as the board has it.

**Seen at the end** (8ae96644e, `bcm_fmac` SHA-256 `2a7f5c7b3330aa7993760a075d4c065323d25bf3bb03e37cce2f689e85c1b815`,
the same bytes as the first run of these fixes at 1501 s, which showed the same lines):
```
2165.500 bcm_fmac: [BCM_FMAC] allwinner,sun50i-h5-mmc: KEPT FROM U-BOOT: CLKCR 0x00010000, WIDTH 1, NTSR 0x81710000, SAMP_DL 0x00000080; FIRMWARE 419798 BYTES, NVRAM 33 VARIABLES (500 BYTES PACKED)
2165.580 bcm_fmac: [BCM_FMAC] SDIO CARD: MANFID 0x02d0:0xa9a6, 2 FUNCTIONS, CCCR REVISION 0x32, CAPABILITY 0x02, RCA 0x0001, 4 DATA LINES; CARD CLOCK 199854 HZ UNDIVIDED (TIMED), DIVIDERS 0 TO IDENTIFY, 0 AFTER
2165.590 bcm_fmac: [BCM_FMAC] CHIP 43430 (0xa9a6) REVISION 1, PACKAGE 4, 5 CORES, INTERCONNECT 1 (ID 0x1541a9a6)
2165.640 bcm_fmac: [BCM_FMAC] CORE 0x800 REVISION 49 AT 0x18000000, WRAPPER 0x18100000
2165.640 bcm_fmac: [BCM_FMAC] CORE 0x812 REVISION 39 AT 0x18001000, WRAPPER 0x18101000
2165.640 bcm_fmac: [BCM_FMAC] CORE 0x829 REVISION 21 AT 0x18002000, WRAPPER 0x18102000
2165.640 bcm_fmac: [BCM_FMAC] CORE 0x82a REVISION 9 AT 0x18003000, WRAPPER 0x18103000
2165.640 bcm_fmac: [BCM_FMAC] CORE 0x80e REVISION 22 AT 0x18004000, WRAPPER 0x18104000
2165.670 bcm_fmac: [BCM_FMAC] RAM: 524288 BYTES (SOCRAM REVISION 22, INFO 0x0005a040)
2176.400 bcm_fmac: [BCM_FMAC] FIRMWARE: 419798 BYTES INTO RAM AT 0, READ BACK THE SAME
2176.420 bcm_fmac: [BCM_FMAC] NVRAM: 500 BYTES INTO RAM AT 0x7fe0c, READ BACK THE SAME
2176.470 bcm_fmac: [BCM_FMAC] HT CLOCK AVAILABLE (CLOCK_CSR 0xd0)
2176.560 bcm_fmac: [BCM_FMAC] FUNCTION 2 READY: THE FIRMWARE RUNS
2176.560 bcm_fmac: [BCM_FMAC] UP IN 11061 MS
2176.570 bcm_fmac: [BCM_FMAC] FIRMWARE'S VERSION ("ver"): wl0: Mar 30 2021 01:12:21 version 7.45.98.118 (7d96287 CY) FWID 01-32059766
2176.580 bcm_fmac: [BCM_FMAC] MAC ADDRESS ("cur_etheraddr"): b0:f1:ec:60:6e:a0
2176.580 bcm_fmac: [BCM_FMAC] CONTROL CHANNEL: 3 FRAMES (1 EVENTS, 0 STALE, 0 DROPPED, 0 BAD, 0 SEQUENCE GAPS), MAILBOX Some(262146); NOTHING SERVED YET (100004-MOB-0015 PHASE 1): FRAMES POLLED EVERY SECOND
```
- The MAC address is not the NVRAM's placeholder `00:90:4c:c5:12:38`; where the firmware took it from (the chip's OTP,
  likely) it does not say. The mailbox 0x00040002: ready, protocol version 4. The frames then polled every second for two
  minutes without a failure.
- At 200 kHz the firmware's 419 798 bytes and their read-back take 10.7 s of the 11.1.

**Not shown on the board:**
- **A cold start with these fixes:** each run came after earlier ones on the same boot (the card's own `bcm_fmac`
  first, then RES, which with WLAN_RESET resets the backplane too). The card's image still has the old driver until a
  card is written from a tree with these commits.
- **mmc0 with the first-word change:** `sunxi_mmc` (the boot card's driver) uses the same `host.rs`; its writes with
  the first word before the command pass `tests/sunxi_mmc_host.rs`, not run on the board (replacing the boot card's
  driver under a running `vfs_server` was not tried).
- **A faster card clock:** needs mmc1's module clock set (the CCU's SDMMC1 clock register, in the page the kernel's
  pin controller shares, so not lendable; `init`'s `NODE_UPDATE`, 100004-KRN-0305, would be the way). Not asked of
  `KRN` yet.

## A question for `NET`: the interface of a FullMAC chip

`wlanhw.wit` 2.0 moves raw 802.11 MPDUs; `wlan` does scanning, joining and WPA2 above it. A FullMAC chip has no raw
frames: it scans (`escan`), joins (`SET_SSID` or `join`), and does the 4-way handshake itself if asked (`sup_wpa`,
`wsec_pmk`), else hands the host EAPOL as Ethernet frames; its data are Ethernet frames. Two ways, `NET`'s to choose
(MC-2.3): a new versioned interface for FullMAC radios that `wlan` drives (scan results, join, keys or EAPOL), or the
driver serving `wifi.wit` and `net.wit` itself, as `wlan` does. To be asked on `internal-dev-messages`.

## Related

[100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) (the controller), [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md)
(Effector over the UART until then), [550-DRV-0027](550-DRV-0027-bcm4331-frame-service.md) (`bcm_wifi`,
the BCM4331's raw-frame radio), [100004](100004-two-allwinner-boards-before-the-phone.md).
