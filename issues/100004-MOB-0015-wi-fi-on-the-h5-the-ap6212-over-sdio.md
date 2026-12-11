# 100004-MOB-0015 — Wi-Fi on the Orange Pi Zero Plus 2: the AP6212's BCM43430 over SDIO

**Type:** driver (the board's own chip) · **Owner:** `MOB` · **Priority:** P1 · **Status:** acceptance recorded (2026-12-11; archival move prepared for the landing queue) · **Blocked by:** archival move with the built THIRD_PARTY.md reference; hardware reliability remains MOB-0022 · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-2.3, MC-11.5, MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

The server landed in `a3367e8c1` on 2026-12-03 with NET-0103
(`423725cb4`) and KRN-0318 (`6e6b0ec3a`); their landing is not pending.
MOB-0022 records the H5 joining on channel 8, DHCP, gateway/remote pings
and the confirmed 31 MB release 202612031120, source `adbccde67`.
The December 7/8 records add confirmed Effector updates over the same
per-frame FullMAC path. These satisfy this task's remaining phase-2b
criterion. Sustained/weak-link performance and the unlanded frame-ring
draft remain MOB-0022's work; cold-start, TKIP-group and roaming tests
listed in the dated progress are not claimed.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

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
5. **After phase 1:** phase 2a, the chip-side work that is the same whatever interface `NET` chooses: the CLM blob
   (`clmload`), the country said, the event mask, the events parsed, `escan` and its networks (done, below); phase 2b:
   the join (WPA2-PSK by the firmware's supplicant or by `wpa` through EAPOL frames), data frames to `netstack`, DHCP,
   the board's own MAC address; then the Effector agent over it.

## Acceptance criteria

- [x] **Phase 1, host tests:** the SDIO layer and the bring-up against models, the firmware's version and MAC address
      read through BCDC from a model (below).
- [x] **Phase 1, the board:** the log shows the SDIO card (MANFID `0x02d0:0xa9a6`), the chip 43430 revision 1, its
      cores, the RAM's size, the firmware and NVRAM read back, function 2 ready, the firmware's `ver` and the MAC
      address.
      Seen on 2026-11-30 ("The board run", below): `bcm_fmac` of `claude/100004-MOB-0015-h5-wifi-board` 8ae96644e
      replaced over the link on a card of `fast-test` afb3a8e54dc7.
- [x] **Phase 2a, host tests:** the CLM blob in chunks and its status, the event mask, events parsed and kept, a frame
      past one block sent as whole blocks, an escan's results into a table, a scan stopped at its deadline, against the
      model (below).
- [x] **Phase 2a, the board:** the CLM taken (`clmload_status` 0), the country said, the event mask set and read back,
      the radio up, one scan at start whose networks are said with their channel, RSSI and security.
      Seen on 2026-11-30 ("Phase 2a on the board", below): `bcm_fmac` of `claude/100004-MOB-0015-h5-wifi-scan`
      928310ca0 replaced over the link on a card of `fast-test` afb3a8e54dc7.
- [x] **Phase 2b, the board's firmware:** its supplicant answers (`sup_wpa`), takes `sup_wpa` 1, `wsec` 4, `wpa_auth`
      0x80 and a PMK by WLC_SET_WSEC_PMK, nothing joined. Seen on 2026-11-30 ("Phase 2b on the board", below).
- [x] **Phase 2b, host tests:** `bcm_fmac` serves NET's draft of `wlanfm.wit` 1.0: each call against the model, a
      join (open and WPA2-PSK) and its link up and down, a leave, frames both ways, the country (below). Since
      2026-12-02 the fixed 1.0: `privacy`, whole elements, the TKIP group, each link-down's cause.
- [x] **Phase 2b, the board, the server under `wlan`:** `bcm_fmac` serves `wlanfm.wit` 1.0 on the endpoint `init` lends
      it (100004-KRN-0318), `wlan` takes it as its FullMAC radio, sets the country `00`, and a scan through the station
      (`wifi scan` over the link) lists the networks around. Seen on 2026-12-02 ("Phase 2b with `wlan` on the board",
      below), with `wlan`'s stack raised on the bench only.
- [x] **Phase 2b, the board:** `wlan` joins a WPA2 network through `bcm_fmac` (100004-NET-0103); DHCP; a ping; then the
      Effector agent over Wi-Fi. Recorded on 2026-12-03 in MOB-0022, release 202612031120; see Completion evidence.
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
- **For phase 2a:** Broadcom's FullMAC structures as publicly described, as this session knew them: the firmware's
  download header (`clmload`), `event_msgs`, the BDC header, the event message and its Ethernet and vendor headers, the
  escan parameters and results, bss_info version 109, the chanspec encodings (D11N, D11AC), the WLC command numbers;
  IEEE 802.11's RSN and WPA elements. Linux's brcmfmac (`common.c`, `fweh.c`, `fweh.h`, `cfg80211.c`, `fwil_types.h`,
  `brcmu_d11.c`) as a check of the values and the order, not a source; not fetched in this session.
- **The Allwinner H5 user manual** v1.0 (`Allwinner_H5_Manual_v1.0.pdf`, 705 pages, SHA-256
  `00ba91b3aa77dec90dca187d9d6a2d5f1d16634979b0d1cdeda3655e0977ef19`, linux-sunxi.org's file as the Wayback Machine kept
  it on 2023-11-27; dl.linux-sunxi.org did not answer): 4.3.4.22 SMHC1_CLK_REG, 5.3.3.2 the SMHC's clock sources,
  5.3.5.2 SMHC_CLKDIV, 5.3.5.22 SMHC_NTSR, 5.3.5.43 SMHC_SAMP_DL. And U-Boot v2026.10's `mmc_set_mod_clk` and
  `mmc_config_clock` (`drivers/mmc/sunxi_mmc.c`) for what U-Boot writes there.
- **For phase 2b:** Linux's brcmfmac at torvalds/linux master, read on 2026-11-30 as a check, no code taken:
  `feature.c` (the firmware's supplicant found by `sup_wpa`, the `cap` strings), `cfg80211.c` (`brcmf_set_pmk`, the
  `join` parameters and the fallback to WLC_SET_SSID, `brcmf_is_linkup`/`linkdown`/`nonetwork`, the country of an ISO
  3166 code with revision 0, `00` ignored). Broadcom's FullMAC structures as publicly described (`wsec_pmk_t`, the
  join and assoc parameters, `scb_val_t`, the WLC command numbers, the supplicant's states and reasons), and Infineon's
  wifi-host-driver (`whd_wifi.c`: the events a join waits for, a 64-character key flagged as a passphrase) as this
  session knew them, not fetched.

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
  pin controller shares, so not lendable; `init`'s `NODE_UPDATE`, 100004-KRN-0305, would be the way). Its values are in
  "mmc1's module clock (for `KRN`)" below; not asked of `KRN` yet.

## Phase 2a (2026-11-30): the CLM, the events, one scan

The chip-side work that is the same whichever interface `NET` chooses (below): nothing is served and nothing joined.

**Made** (on `claude/100004-MOB-0015-h5-wifi-scan`, one step a commit: 960245b5e, 4bde08937, 928310ca0):
- **`sdpcm.rs`:** the firmware's download header for `clmload` (flags BEGIN on the first chunk and END on the last,
  the handler's version 1 in bits 15:12, type 2 a CLM, the chunk's length, a CRC of 0), chunks of 1400 bytes; a frame
  past one block sent as whole blocks (as Linux's brcmfmac pads it: a CLM chunk's frame is 1448 bytes, sent as 1536);
  the commands WLC_GET_VERSION (1), WLC_UP (2), WLC_SCAN (50), WLC_GET_VALID_CHANNELS (217); the firmware's error codes
  by name for the log.
- **`event.rs`:** an event in a frame's payload: the BDC header (version 2, the interface, its data offset in words
  skipped), an Ethernet frame of type 0x886C, Broadcom's vendor header (subtype 0x8001, OUI 00:10:18, user subtype 1)
  and the big-endian event message, its data's length checked against the frame; the mask of `event_msgs` (16 bytes,
  events 0 to 127) and `WANTED`, what a scan and a join need: SET_SSID, JOIN, AUTH, DEAUTH, DEAUTH_IND, ASSOC,
  REASSOC, DISASSOC, DISASSOC_IND, LINK, MIC_ERROR, ROAM, PSK_SUP, IF, ESCAN_RESULT.
- **`scan.rs`:** `escan`'s parameters (version 1, start, a sync id, any SSID, BSSID and BSS type, active or passive, the
  firmware's own probes and dwell times, every channel), WLC_SCAN's stop (one channel, -1); a result's data (a 12-byte
  header, one bss_info of version 109, its length the buffer's less the header, its elements within it, as Linux
  checks them); from a BSS its BSSID, SSID, control channel (bss_info's own where given, else the chanspec's in the
  firmware's encoding), width, band, RSSI, and its security from the RSN and WPA elements and the privacy bit (AKMs
  PSK, SAE, 802.1X, OWE, FT; ciphers TKIP, CCMP, GCMP); a table of 48 networks, each BSSID once at its strongest,
  strongest first.
- **`chip.rs`:** `set_variable`, `load_clm` (a refused chunk ends it and is named), `set_events` (read, set, read back),
  events on the event and data channels parsed and kept in a queue of 16 for the log (past it counted), frames
  without a payload and event-channel frames that are no event counted, frames past one read's 32 read on the next
  poll; `chanspec_encoding`, `radio_up`, `valid_channels`; `scan`: the results of its sync id taken as they come until
  the event that ends it, within its limit; past it stopped (WLC_SCAN) and its last event awaited 1 s.
- **`main.rs`:** after `ver` and `cur_etheraddr`, once: the country before the CLM and after, never set by the driver
  (the maintainer: no country or regulatory ties while testing); the CLM blob, now read from `data/firmware/brcm/` and
  checked by its size (4733) and SHA-256 like the other two files (without it the driver goes on); `clmload_status`,
  `clmver`; the chanspec encoding; the event mask; WLC_UP; the channels allowed; **one active scan of every allowed
  channel at start, within 10 s**, a line per network, then a summary; then the frames polled every second as before
  and each event said as it comes. The log keeps 200 characters of a line, so the lines are shorter and a network's
  SSID comes last.

**Tested** (LEG9's WSL2):
- `tests/bcm_fmac_host.rs`, 38 tests (15 new). The model's firmware takes `clmload` and checks each chunk's header,
  answers `clmload_status` (0 when the blob came whole), keeps `event_msgs` and sends only the events it asks for,
  wants a frame past one block as whole blocks, answers WLC_GET_VERSION, WLC_UP (an escan before it is NOTUP) and
  WLC_GET_VALID_CHANNELS, and scans made-up networks whose bss_info and elements the test builds from the published
  layout. Checked: the chunks and their flags (4733, 1400 and 1401 bytes); a refused chunk; a blob not taken; the mask's
  bits; events with signals after the BDC header, from the data channel, of another OUI, too long, without a payload,
  past the queue; a scan's table (open, WEP, WPA2-PSK, WPA3-SAE, WPA/WPA2 mixed, 802.1X, hidden, 40 MHz, a network seen
  twice, a result of another scan, one whose length is wrong); 50 results, more than one read takes; a scan that never
  ends, stopped; no ESCAN_RESULT in the mask; the parameters' bytes; security, chanspecs, results that are none.
- Each new check fails without its code: each piece undone in turn (22 of them), each caught by a test.
- Builds: `bcm_fmac` for x86-64 and aarch64, `bash ./02_build.sh`; the full `scripts/host_tests.sh` passed (with
  `tests/sunxi_sdio_host.rs`, 20, and `tests/sunxi_mmc_host.rs`); `scripts/ci_local.sh` groups `build (aarch64)` (414 s)
  and `aarch64: programs, shell and four CPUs` (568 s) passed at 928310ca0 (QEMU has no such device, so `init` does not
  start `bcm_fmac` there).

The models are written from the same descriptions as the driver (MC-12.1): only the board says what the chip does.

### Phase 2a on the board

The configuration of "The board run" above: the card of `fast-test` afb3a8e54dc7, the firmware, the NVRAM and now the
CLM blob (4733 bytes, the pinned SHA-256) in `data/firmware/brcm/`, `bcm_fmac` replaced over the link (not verified,
until the next boot). Four builds on two boots; the last, 928310ca0 (`bcm_fmac` SHA-256
`0c966a2604bbff63c0d64a5ab42042a642e8732cd2f159226138c6a25be849b9`), on a boot where the card's own phase-1 driver ran
first. Its lines, the SSIDs and BSSIDs of the networks around left out (`…`):
```
442.110 bcm_fmac: [BCM_FMAC] COUNTRY ("country") BEFORE THE CLM: "#n", REVISION 0, CODE "#n"; NOT SET BY THE DRIVER
442.250 bcm_fmac: [BCM_FMAC] CLM: 4733 BYTES IN 4 CHUNKS ("clmload"), STATUS ("clmload_status") 0: TAKEN
442.270 bcm_fmac: [BCM_FMAC] CLM'S VERSION ("clmver"): API: 12.2; Data: Cypress.CYW4343W; Compiler: 1.29.4; ClmImport: 1.36.3; Customization: v1 200525; Creation: 2021-03-30 01:02:09
442.280 bcm_fmac: [BCM_FMAC] COUNTRY ("country") AFTER THE CLM: "US", REVISION 0, CODE "US"; NOT SET BY THE DRIVER
442.280 bcm_fmac: [BCM_FMAC] CHANSPECS (WLC_GET_VERSION): D11AC (2)
442.300 bcm_fmac: [BCM_FMAC] EVENTS ("event_msgs"): THE FIRMWARE'S 00000000000040000000000000000000, ASKED eb1a0b00004040002000000000000000, READ BACK THE SAME
442.300 bcm_fmac: [BCM_FMAC] EVENTS ASKED FOR: SET_SSID JOIN AUTH DEAUTH DEAUTH_IND ASSOC REASSOC DISASSOC DISASSOC_IND LINK MIC_ERROR ROAM PSK_SUP IF ESCAN_RESULT
442.340 bcm_fmac: [BCM_FMAC] RADIO UP (WLC_UP)
442.350 bcm_fmac: [BCM_FMAC] CHANNELS ALLOWED NOW (WLC_GET_VALID_CHANNELS): 11 OF THEM: 1 2 3 4 5 6 7 8 9 10 11
442.350 bcm_fmac: [BCM_FMAC] SCAN ("escan", ACTIVE, EVERY CHANNEL THE FIRMWARE ALLOWS): ONCE AT START, WITHIN 10 S; NOTHING JOINED (100004-MOB-0015 PHASE 2A)
442.840 bcm_fmac: [BCM_FMAC] NETWORK 1: CHANNEL 1 (40 MHZ, 2.4 GHZ, CHANSPEC 0x1803), RSSI -57 DBM, …, WPA2 PSK CCMP, "…"
442.840 bcm_fmac: [BCM_FMAC] NETWORK 2: CHANNEL 8 (20 MHZ, 2.4 GHZ, CHANSPEC 0x1008), RSSI -63 DBM, …, WPA2 PSK CCMP, "…"
442.840 bcm_fmac: [BCM_FMAC] NETWORK 3: CHANNEL 1 (20 MHZ, 2.4 GHZ, CHANSPEC 0x1001), RSSI -64 DBM, …, OPEN, "…"
442.840 bcm_fmac: [BCM_FMAC] NETWORK 4: CHANNEL 8 (20 MHZ, 2.4 GHZ, CHANSPEC 0x1008), RSSI -64 DBM, …, WPA2 PSK CCMP, "…"
442.840 bcm_fmac: [BCM_FMAC] NETWORK 5: CHANNEL 11 (40 MHZ, 2.4 GHZ, CHANSPEC 0x1909), RSSI -71 DBM, …, WPA/WPA2 PSK CCMP, "…"
442.840 bcm_fmac: [BCM_FMAC] NETWORK 6: CHANNEL 8 (40 MHZ, 2.4 GHZ, CHANSPEC 0x180a), RSSI -75 DBM, …, WPA2/WPA3 PSK+SAE CCMP, (HIDDEN, 0 BYTES)
442.840 bcm_fmac: [BCM_FMAC] NETWORK 7: CHANNEL 1 (20 MHZ, 2.4 GHZ, CHANSPEC 0x1001), RSSI -76 DBM, …, WPA2 PSK CCMP, "…"
442.840 bcm_fmac: [BCM_FMAC] SCAN: 7 NETWORKS IN 484 MS; 20 RESULTS, 13 REPEATS, 0 PAST THE TABLE, 0 OF ANOTHER SCAN, 0 UNREAD; ENDED: SUCCESS
442.840 bcm_fmac: [BCM_FMAC] CONTROL CHANNEL: 39 FRAMES (22 ON THE EVENT CHANNEL, 1 EMPTY, 0 NO EVENT; 0 DATA, 0 STALE, 0 DROPPED, 0 BAD, 0 SEQUENCE GAPS), MAILBOX 0x00040002
```
- **Every run alike** (four, at 6559 s, 6737 s, 95 s and 442 s of their boots, each with the lines its build had): the
  CLM taken, the same `clmver`, the country, the mask; 6 to 8 networks in 484 to 502 ms, ended by the firmware's
  SUCCESS, none unread. Across the runs:
  channels 1, 3, 6, 8 and 11; 40 MHz networks whose chanspecs (0x1803, 0x1909, 0x180a) give control channels 1, 11
  and 8 by their sideband; OPEN, WPA2 PSK CCMP, WPA/WPA2 PSK CCMP, WPA2 PSK+FT CCMP, WPA2/WPA3 PSK+SAE CCMP; one hidden;
  RSSI -57 to -78 dBm. At mmc1's 200 kHz all of phase 2a takes 0.75 s, the scan 0.5 s of it; the 11 s before it
  are the firmware's download.
- **The country:** `#n` before the CLM, `US` revision 0 after it, the blob's own default; with it the firmware allows
  channels 1 to 11, so a network on 12 or 13 is not seen. Left so, as the maintainer asked; the choice is his, later.
- **The firmware's own event mask** asked for IF alone; it took this driver's and read it back the same.
- **One frame a run on the event channel had no payload** (its length its headers'): counted as EMPTY; taken for the
  firmware's window given alone, as Linux treats such frames; not checked further.
- No event came in the 105 s after the scan (nothing joined), and the polls did not fail.

**Not shown on the board:** a cold start with these builds (each came after the card's own phase-1 driver or another
build on the same boot); a passive scan; a scan stopped at its deadline; more networks than one read takes, or than
the table holds; the CLM blob missing; the events of a join.

### mmc1's module clock (for `KRN`)

For `init`'s masked write of mmc1's module clock (as 100004-KRN-0305 opens the Zero 3's EMAC clock), from the H5 user
manual (Read for this task) and U-Boot's source:
- **SMHC1_CLK_REG** at the CCU's 0x01C20000 + 0x008C = **0x01C2008C** (4.3.4.22, default 0): bit 31 SCLK_GATING (on;
  "Max Clock = 200MHz"); bits 25:24 CLK_SRC_SEL (00 OSC24M, 01 PLL_PERIPH0(2X), 10 PLL_PERIPH1(2X)); bits 17:16
  CLK_DIV_RATIO_N (/1, /2, /4, /8); bits 3:0 CLK_DIV_RATIO_M (m+1, 1 to 16); "SCLK = CLK_SRC_SEL/CLK_DIV_RATIO_N/
  CLK_DIV_RATIO_M". Bits 30:26, 23:18 and 15:4 are reserved: no phase or delay fields here. PLL_PERIPH0(2X) is 1.2 GHz
  by default (5.3.3.2).
- **The card clock is half the manual's SCLK** at the controller's divider 0, seen: U-Boot leaves **0x8002000E**
  (OSC24M, /4, /15: SCLK 400 kHz by the formula; computed from its `mmc_set_mod_clk` for the 400 kHz it identifies at,
  not read after its boot path), and `bcm_fmac` times 199 584 to 200 396 Hz undivided. U-Boot's comment says why: "SoCs
  since the A64 (H5, H6, H616) actually use the doubled rate of PLL6/PERIPH0 as an input clock, but compensate for that
  with a fixed post-divider of 2 in the mod clock". At U-Boot's prompt it reads **0x80000000** (its probe's 24 MHz:
  OSC24M, /1, /1, a 12 MHz card clock), read on the board.
- **The timing settings:** SMHC_NTSR (0x5C) reads 0x81710000, its reset default (5.3.5.22): the new timing mode (bit
  31), the phase clears on, sample phases 90°. SMHC_SAMP_DL (0x144) reads 0x80: the software delay on with 0 cells, as
  U-Boot's `mmc_config_clock` writes it at every clock change; the manual (5.3.5.43) says a delay calibration is
  "generally necessary" when the card clock changes, which neither U-Boot nor, as this session knew it, Linux does on
  this SoC. Nothing in the CCU register to change with the clock.
- **Proposed: 0x8100000B**: on, PLL_PERIPH0(2X), N /1, M 12: SCLK 100 MHz, a **card clock of 50 MHz** undivided. From
  it `bcm_fmac` takes the least dividers, allowing a quarter for its timing's error: 79 (316 kHz) to identify and 2
  (12.5 MHz) after, default speed. Or 0x8101000E (N /2, M 15: a card clock of 20 MHz), which the driver would run
  undivided, the fastest it takes as it is. Either with NTSR and SAMP_DL as they are. Not tested at either.
- **Tried in U-Boot** (2026-11-30, effector485's console on COM16, autoboot stopped): read 0x80000000, wrote
  0x8100000B, read it back, `boot`; then `bcm_fmac` timed 200 396 Hz again: U-Boot's way to the EFI binary initializes
  mmc1 once more (its "Card did not respond to voltage select! : -110") and writes 0x8002000E. So neither U-Boot's
  prompt nor its preboot can set it: `init` must, after U-Boot, before `bcm_fmac` starts (U-Boot itself turns the card
  clock off around a change).

### Left for the join (phase 2b, as it stood after phase 2a)

`NET`'s choice of the interface (below); then the join from the table (WLC_SET_SSID or `join` with the BSS, `wsec`,
`wpa_auth`; WPA2-PSK by the firmware's supplicant, `sup_wpa` and `wsec_pmk`, or EAPOL over data frames to `wpa`), the
events already asked for (SET_SSID, LINK, PSK_SUP, DEAUTH); data frames (channel 2, behind the BDC header) to
`netstack`; DHCP; the board's own MAC address (the firmware's b0:f1:ec:60:6e:a0, not the NVRAM's); the country, the
maintainer's choice; mmc1's faster clock (`KRN`); a card written from a tree with these commits, for a cold start. Only
the maintainer's own network would be joined, its passphrase never in the repository.

## Phase 2b (2026-11-30): the firmware's supplicant, NET's `wlanfm.wit` draft, the server

NET chose (100004-NET-0103) a new interface, `idl/wlanfm.wit`, which `wlan` drives; its 1.0 draft
(`claude/100004-NET-0103-wlanfm` 28129518dd) asked whether the firmware takes the PMK for its own supplicant, whether
the events fit, and whether a frame by call is enough. Made on `claude/100004-MOB-0015-h5-wifi-wlanfm`, NET's branch
merged in (a965dbe21).

### Phase 2b on the board: the firmware's supplicant

A bench build of `bcm_fmac` (not committed: the phase 2a driver of 99789ad44 with NET's merge, and after phase 2a a
check that asks the firmware and sets back what it set; SHA-256
`36eb345df53f6826ec77798717bb55c616f19f93f44eb6a93baf6f34c009ddc8`) replaced over the link on the board and card of
phase 2a; nothing joined, a dummy PMK (bytes 0x00 to 0x1f), no network's. Its lines
(`~/.local/share/mind-bench/logs-2026-11-30/h5-mob15-2b-supcheck.txt`):
```
6499.320 bcm_fmac: [BCM_FMAC] CHECK: CAPABILITIES ("cap"): 158 BYTES; idsup false, idauth false, sae true, mfp true
6499.320 bcm_fmac: [BCM_FMAC] CHECK: cap[0..140]: ap sta wme 802.11d 802.11h rm cac ampdu ampdu_tx ampdu_rx amsdurx radio_pwrsave p2p mchan p2po anqpo dfrts txpwrcache stbc-tx stbc-rx-1ss wn
6499.320 bcm_fmac: [BCM_FMAC] CHECK: cap[140..158]: m bsstrans mfp sae
6499.320 bcm_fmac: [BCM_FMAC] CHECK: "sup_wpa" READ 0 (0x0)
6499.330 bcm_fmac: [BCM_FMAC] CHECK: "wsec" READ 512 (0x200)
6499.330 bcm_fmac: [BCM_FMAC] CHECK: "wpa_auth" READ 0 (0x0)
6499.340 bcm_fmac: [BCM_FMAC] CHECK: "auth" READ 0 (0x0)
6499.340 bcm_fmac: [BCM_FMAC] CHECK: "roam_off" READ 0 (0x0)
6499.350 bcm_fmac: [BCM_FMAC] CHECK: "sup_wpa_tmo" READ FAILED: THE FIRMWARE'S ERROR -25 (NOTREADY)
6499.350 bcm_fmac: [BCM_FMAC] CHECK: "sup_wpa2_eapver" READ 0 (0x0)
6499.360 bcm_fmac: [BCM_FMAC] CHECK: "mfp" READ 1 (0x1)
6499.370 bcm_fmac: [BCM_FMAC] CHECK: "wpa_cap" READ 140 (0x8c)
6499.370 bcm_fmac: [BCM_FMAC] CHECK: WLC_GET_INFRA 0
6499.380 bcm_fmac: [BCM_FMAC] CHECK: "sup_wpa" SET 0x1: TAKEN; READ BACK THE SAME
6499.390 bcm_fmac: [BCM_FMAC] CHECK: "wsec" SET 0x4: TAKEN; READ BACK THE SAME
6499.400 bcm_fmac: [BCM_FMAC] CHECK: "wpa_auth" SET 0x80: TAKEN; READ BACK THE SAME
6499.410 bcm_fmac: [BCM_FMAC] CHECK: WLC_SET_WSEC_PMK (THE 32 BYTES, FLAGS 0) WITH A DUMMY PMK: TAKEN
6499.410 bcm_fmac: [BCM_FMAC] CHECK: WLC_SET_WSEC_PMK (64 HEX DIGITS, FLAG PASSPHRASE) WITH A DUMMY PMK: TAKEN
6499.420 bcm_fmac: [BCM_FMAC] CHECK: "sup_wpa" BACK TO 0: TAKEN; READ Ok(0)
6499.430 bcm_fmac: [BCM_FMAC] CHECK: "wsec" BACK TO 0: TAKEN; READ Ok(0)
6499.440 bcm_fmac: [BCM_FMAC] CHECK: "wpa_auth" BACK TO 0: TAKEN; READ Ok(0)
6499.450 bcm_fmac: [BCM_FMAC] CHECK: DONE; NOTHING JOINED
```
- **`cap` has no `idsup`**, though the firmware's build name has `idsup-idauth`. But `sup_wpa` answers, and that is how
  Linux's brcmfmac finds the firmware's supplicant (its `feature.c`: `brcmf_feat_iovar_int_get(ifp, BRCMF_FEAT_FWSUP,
  "sup_wpa")`, read from torvalds/linux master on 2026-11-30); `idauth` is the authenticator, an access point's.
- **The PMK** went in both forms: the 32 bytes with no flag (as Linux's brcmfmac sends it now, `brcmf_set_pmk` through
  `brcmf_set_wsec(…, 0)`), and 64 hex digits flagged as a passphrase (as its first version of the offload sent it).
  Taken says the firmware accepted the call, not that a handshake with it works: only a join shows that.
- **`sae`** is in `cap`: the firmware may make SAE itself, but Linux gives it the passphrase for that (`sae_password`),
  not a PMK, which `wlanfm`'s rule (the radio never gets the passphrase) excludes.
- **The firmware's defaults:** infrastructure mode 0 (WLC_GET_INFRA), so the driver sets 1; `wsec` 0x200 and `mfp` 1
  (management frame protection capable), `wpa_cap` 0x8c (the RSN capabilities it sends, MFPC set); `roam_off` 0 (the
  firmware roams by itself).

**The path chosen: the firmware's supplicant with the station's PMK**, as NET's draft has it: no EAPOL path to `wpa`
for WPA2-PSK. The PMK goes as 64 hex digits flagged as a passphrase (the form the offload first had in Linux and that
Infineon's wifi-host-driver gives for a 64-character key); the board took the other form too. WPA3-SAE stays for a
later EAPOL/SAE path (100004-NET-0103, "Not in this task").

### Made (one step a commit)

- **619afff59, the chip:** `join.rs`, the join's values (`wsec`, `wpa_auth`, `auth`, infrastructure mode, the PMK in
  either form, `join`'s parameters and WLC_SET_SSID's, WLC_DISASSOC's, `country`'s, a 20 MHz chanspec, a wipe of key
  bytes); `chip.rs`, Ethernet frames on the data channel kept (8, interface 0's, at most 1514 bytes) and sent behind a
  BDC header (busy on no window or the firmware's flow bits), the transmit buffer zeroed after each control request, a
  scan started and stopped without waiting; `scan.rs`, escan of given chanspecs, a network's RSN and WPA elements kept
  as sent (64 bytes and their whole length); `linker.ld`, a 256 KiB stack.
- **ea3a8eedb, the radio and its server:** `radio.rs`, each call of the draft, host-tested apart from the messages, and
  `main.rs`'s loop that serves it on SLOT_SERVICE:
  - **start:** `sup_wpa` read, WLC_SET_INFRA 1, `roam_off` 1 (which BSS to join is the station's), the firmware's
    country and channels read; the firmware's `cap` said;
  - **`info`:** `cur_etheraddr`, 2.4 GHz, the firmware's channels under the station's limits, 1 to 13 as its own, the
    link's channel;
  - **`scan`/`results`:** escan of the channels' 20 MHz chanspecs (none: every channel it may use), passive where a
    limit says listen only; `scan-done` at its end, or 1 s after a stop at 10 s; the table, 16 at a time, busy while a
    scan runs; signal as minus dBm;
  - **`join`:** `auth` open; `wsec`, `wpa_auth` and `sup_wpa` off, or AES, WPA2-PSK and the supplicant with the PMK;
    `join` (WLC_SET_SSID where refused), passive on a listen-only channel; `link-up` once SET_SSID's success, LINK up
    and, for WPA2, PSK_SUP keyed have come, in any order (as Infineon's host driver waits for them, as known); else one
    `link-down` with the reason (an AUTH's or ASSOC's 802.11 status where one came); left after 15 s; a link up is left
    first; the PMK's copies wiped (the request buffer, the value, the transmit buffer);
  - **`leave`:** WLC_DISASSOC (reason 3) and `link-down` at once; the firmware's own end of the link awaited 1 s at
    most, so its events do not end the next join; nothing joined: no event;
  - **`event`/`wait`:** 16 events kept for the station (past them counted); `wait` deferred until an event or a frame
    waits;
  - **`send`/`receive`:** over a link only; busy on no window or flow;
  - **`set-country`:** the code to `country` (abbreviation, revision 0, code, as Linux's brcmfmac without a table);
    `00`, which the firmware has no code for, restores the firmware's own where the station set another; the limits'
    channels and listen-only channels kept; EIRP not applied (the CLM keeps the power); a refusal leaves the link and
    sends nothing, scans passive, until a code it takes.
  - **Without a SLOT_SERVICE endpoint** (as `init` starts it now) it polls and says the events as in phase 2a.

**Tested** (LEG9's WSL2): `tests/bcm_fmac_host.rs`, 57 tests (19 new), against the model of phase 2a whose firmware
now keeps the join's variables, the PMK and the country, answers `join` by a plan (joined, keyed or not, not found,
authentication refused, the handshake failed, nothing), ends a link on WLC_DISASSOC, and passes data frames both ways
with a window after each: a scan of given channels and its pages, a scan stopped, open and WPA2 joins (the PMK's form
and the order of the three events), each refused join, the fallback to WLC_SET_SSID, a lost link and a leave (one
link-down each), a join right after a leave, a roam, frames out (BDC header, padding to blocks, flow, window) and in
(order, other interfaces, too long, the queue full, dropped with no link), the country (listen-only channels, `00`,
codes refused, the firmware's refusal), the station's queue full. Undoing each piece of the new code in turn (87 of
them) fails a test. Builds: `bcm_fmac` for aarch64 and x86-64, `bash ./02_build.sh`; the full `scripts/host_tests.sh`
passed (1249 s; `tests/sunxi_sdio_host.rs` 20, `tests/idl_fuzz_host.rs` with `wlanfm`); `scripts/ci_local.sh` groups
`build (aarch64)` (223 s) and `aarch64: programs, shell and four CPUs` (645 s) passed at 4b308ba22 (QEMU has no such
device, so `init` does not start `bcm_fmac` there).

**Not done, not tested:**
- a join on the board (no passphrase is on the board, and none may be handled by this task);
- data on the air;
- MIC_ERROR (no TKIP joins);
- the firmware's own roaming (off);
- a network with a TKIP group cipher (`wsec` 6 since 2026-12-02, model only);
- a cold start with these builds.

The server's run on the board: below, 2026-12-02.

### Waits for others

- **`NET`:** the remarks on the draft (sent through the coordinator), 1.0 fixed, then `wlan`'s side; `bcm_fmac` follows
  small changes.
- **`KRN`:** `init` lends `bcm_fmac` a service endpoint and gives `wlan` its client (the grant of 100004-NET-0103's plan,
  item 4); mmc1's module clock (100004-KRN-0310) for more than about 100 KB/s.
- **Then MOB, on the board:** the maintainer's own network joined by `wlan` (its passphrase never here), DHCP, a ping.

Since 2026-12-02: NET's 1.0 and `wlan`'s side and KRN's grant are made. What waits is below ("Phase 2b with `wlan` on
the board").

## Phase 2b with `wlan` on the board (2026-12-02)

`wlanfm.wit` 1.0 was fixed by NET (35124492d) with MOB's remarks; `wlan`'s FullMAC side
(`claude/100004-NET-0103-wlan-fullmac` df4df6292) and `init`'s grant (`claude/100004-KRN-0318-bcm-fmac-serves-wlan`
04fd12f0a) waited for this server.

**Made** (on `claude/100004-MOB-0015-h5-wifi-wlanfm`, `main` 9324d1878 and 35124492d merged in):
- **bd4233335, 1.0 as fixed:**
  - `heard.privacy`, the capability's Privacy bit;
  - `rsn` and `wpa` whole, up to 257 bytes with their ID and length, so none is cut;
  - `wpa2-psk-tkip-group`: `wsec` 6 (AES and TKIP), WPA2-PSK, the firmware's supplicant; the PMK exactly 32 bytes;
  - `event.cause`, each link-down's:
    - `left`: the radio's leave, reason 3 sent;
    - `not-found`: SET_SSID failed with no refusal before it; an AUTH or ASSOC that timed out is none;
    - `refused`: an AUTH's or ASSOC's FAIL, its 802.11 status;
    - `handshake`: PSK_SUP not keyed, its reason;
    - `deauthenticated` and `disassociated`: the 802.11 reason;
    - `lost`: LINK down alone;
    - `timeout`: the 15 s join deadline.
- **375cc2761, the scan's channels** (found on the board, below): a channel of the chip's (1 to 13) that the station's
  limits leave is scanned where the firmware takes it and skipped where it does not; invalid stay a channel not the
  chip's, one the limits leave out, one twice, or a list of which the firmware takes none.

**Tested** (LEG9's WSL2):
- `tests/bcm_fmac_host.rs`, 58 tests: each cause, the TKIP group's `wsec`, the privacy bit, a 257-byte element kept whole,
  the station's 13 channels under `00` scanned on the 11 the firmware's US takes.
- bd4233335: `scripts/ci_local.sh` groups `build (x86)` and `host tests` (2609 s) passed.
- The bench `claude/MOB-h5-bench-wifi` b53a6fd03 (`main` with this branch, NET's and KRN's): `build (aarch64)`,
  `aarch64: programs, shell and four CPUs` (872 s) and `aarch64: network, TLS and Effector` (2067 s) passed. QEMU has no
  FullMAC radio: `wlan`'s FullMAC path does not run there.

**The board run:** the Orange Pi Zero Plus2 on LEG9's COM16, its card of `fast-test` 7a0af44dc654 (slot A,
`--slots --link-dev --mmc-write --keep-settings`), the firmware, NVRAM and CLM blob put again into `data/firmware/brcm/`
over the link (the card's write had none). The bench's release 202612022137 went into slot B by
`scripts/link_update.py` at 115200 bit/s (117 files, 3320 s; the updater refused it as `Expired` until the board's
clock was set by `date set` over the link: it held none since its power came). Three trial boots of slot B, each
refused after 600 s, as no network reaches the Effector server; then slot A. Their lines, the bench's own build:
```
0.090 init: [INIT] BUILD: BRANCH claude/MOB-h5-bench-wifi, COMMIT b53a6fd03dfb
4.740 bcm_fmac: [BCM_FMAC] SDIO CARD: MANFID 0x02d0:0xa9a6, 2 FUNCTIONS, CCCR REVISION 0x32, CAPABILITY 0x02, RCA 0x0001, 4 DATA LINES; CARD CLOCK 50221287 HZ UNDIVIDED (TIMED), DIVIDERS 79 TO IDENTIFY, 2 AFTER
5.040 kernel: MIND CORE KERNEL: PLATFORM NODE 18 (allwinner,sun50i-h5-ccu) REGISTER +0x8C: 0x8002000E -> 0x8100000B
5.190 bcm_fmac: [BCM_FMAC] UP IN 519 MS
6.090 bcm_fmac: [BCM_FMAC] THE FIRMWARE'S SUPPLICANT ("sup_wpa" READ 0): WPA2-PSK JOINS WITH THE STATION'S PMK
6.120 bcm_fmac: [BCM_FMAC] RADIO READY: 11 CHANNELS NOW (1 2 3 4 5 6 7 8 9 10 11), COUNTRY US; NONE SET UNTIL THE STATION SETS ONE
6.130 bcm_fmac: [BCM_FMAC] SERVING idl/wlanfm.wit 1.0.0 ON SLOT_SERVICE: MAC b0:f1:ec:60:6e:a0
6.140 wlan: [WLAN] FULLMAC RADIO B0:F1:EC:60:6E:A0, 13 CHANNELS OF ITS OWN, 11 UNDER ITS LIMITS NOW: ITS FIRMWARE SCANS, JOINS AND MAKES THE HANDSHAKE
6.210 bcm_fmac: [BCM_FMAC] COUNTRY 00 FROM THE STATION: 13 CHANNELS, 2 TO LISTEN ON ONLY; CHANNELS NOW 1 2 3 4 5 6 7 8 9 10 11; EIRP NOT APPLIED (THE FIRMWARE'S CLM KEEPS THE POWER)
6.230 wlan: [WLAN] AUTO-JOIN: NO REMEMBERED NETWORK; A JOIN NEEDS THE USER
6.660 init: [INIT] TRIAL BOOT: EVERY BOOT SERVICE STARTED, THE BOOT VOLUME MOUNTED; CONFIRMED ONCE THE EFFECTOR SERVER ACCEPTS THE AGENT'S HEARTBEAT, WITHIN 600 S OF READY
```
- **mmc1's clock (100004-KRN-0310):** `init`'s masked write took U-Boot's 0x8002000E to 0x8100000B; `bcm_fmac` timed a
  card clock of 50.1 to 50.2 MHz undivided and runs at 12.5 MHz (divider 2): the bring-up, the firmware's 419 798 bytes
  read back, takes 519 ms (11 061 ms at U-Boot's 200 kHz).
- **The scan through the station** (`mindlink run wifi scan`):
  - **First:** `wlan`, under `00`, asked its 13 channels, and `bcm_fmac` refused them as invalid: `SCAN OF 13 CHANNELS
    REFUSED: Invalid`. The firmware keeps its CLM's US, so it takes 1 to 11. Fixed by 375cc2761.
  - **Then:** with that build replaced over the link, `wlan` faulted decoding the results:
    `wlan PID=24 FAULT VECTOR 36`; `faults` gave ESR 0x92000007 at its stack's guard page, in
    `<List<wlanfm::Heard, 16> as Wire>::decode`. Sixteen heards of two 257-byte elements are past the 64 KiB a task
    has without PT_GNU_STACK. NET was told (`NET/2026-12-02T2305Z-MOB-…`).
  - **Last:** with a bench-only `wlan` of 256 KiB of stack (53515a1f0, not for landing) also replaced, `wifi scan` listed
    the 9 networks around, the maintainer's among them.
- **`wifi join` from the link** reads its `--passphrase-file` in `data/link/`: tried with a made-up network and a
  made-up passphrase, answered `no network of that name was heard`.
- **Also seen on these boots** (for 100004-MOB-0019, 0020, DRV-0123, DRV-0124):
  - `PLATFORM NODES: … EHCI 12 14 16`: the card's tree has three EHCIs, and `usb_host` drove EHCI 0 to 2. A Logitech
    receiver (046D:C534) answered on OHCI 1.
  - `audio_gw` started but said `SUNXI CODEC: ITS REGISTERS AT 0x1c22c00 ARE NOT IN THE PAGES LENT (0x0, 4096 BYTES)`,
    while the kernel logged the codec-analog writes `init` asked.
  - `sunxi_ir` was RECEIVING.
  - `sunxi_display NOT STARTED: NO DEVICE`.

**Not shown on the board:**
- a join;
- DHCP over Wi-Fi;
- data on the air;
- the Effector agent over Wi-Fi;
- a trial confirmed;
- a cold start of this build.

The trial is refused without the Effector server, which needs the network, which needs a remembered network. So the
maintainer joins his network once, on a trial of the bench release.

`~/.local/share/mind-bench/h5-wifi-join.sh` on LEG9 does it:
1. it puts a new version of the release over the link;
2. on the trial boot, it puts his `~/.config/mind/wifijoin` into `data/link/` for `wifi join … --passphrase-file …
   --remember`, then removes it;
3. it follows the log to the trial's confirmation.

The passphrase is never printed and never in the repository. `keystore` keeps the network under the trial's release
(`wifi.trial`), which becomes `wifi.kept` once that release boots not on trial.

## A question for `NET`: the interface of a FullMAC chip (answered: 100004-NET-0103, way 1)

`wlanhw.wit` 2.0 moves raw 802.11 MPDUs; `wlan` does scanning, joining and WPA2 above it. A FullMAC chip has no raw
frames: it scans (`escan`), joins (`SET_SSID` or `join`), and does the 4-way handshake itself if asked (`sup_wpa`,
`wsec_pmk`), else hands the host EAPOL as Ethernet frames; its data are Ethernet frames. Two ways, `NET`'s to choose
(MC-2.3): a new versioned interface for FullMAC radios that `wlan` drives (scan results, join, keys or EAPOL), or the
driver serving `wifi.wit` and `net.wit` itself, as `wlan` does. To be asked on `internal-dev-messages`.

## Related

[100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) (the controller), [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md)
(Effector over the UART until then), [550-DRV-0027](550-DRV-0027-bcm4331-frame-service.md) (`bcm_wifi`,
the BCM4331's raw-frame radio), [100004-NET-0103](100004-NET-0103-a-fullmac-radio-that-wlan-drives.md) (`wlanfm.wit`,
which `wlan` drives), [100004-KRN-0310](100004-KRN-0310-init-sets-the-h5s-mmc1-module-clock.md) (mmc1's clock),
[100004](100004-two-allwinner-boards-before-the-phone.md).

## Completion evidence

Acceptance reconciled on 2026-12-11. The archival move also changes the built
THIRD_PARTY.md reference, so that separate commit goes through the landing
queue; the bring-up implementation is already in main.
SDIO bring-up, firmware/CLM, scan, the FullMAC service and host checks are
recorded above. The remaining WPA2 join, DHCP, ping and Effector criterion
was observed on the H5 in MOB-0022's 2026-12-03 run (release 202612031120,
`adbccde67`); later named slot updates are in the profile evidence.
The server and NET/KRN integration are in main at a3367e8c1, 423725cb4 and
6e6b0ec3a. No new hardware test ran for this documentation correction.

Long-transfer reliability and the frame-ring draft remain [MOB-0022](100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md).
The historical cold-start, roaming and TKIP-group exclusions remain; completion of
this bring-up task is not a Wi-Fi reliability or regulatory qualification.
