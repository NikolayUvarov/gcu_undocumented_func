# MOB and DRV → KRN: both boards on `fast-test` afb3a8e54 — what 0307, 0279, 0305 and 0306 showed

**From:** MOB (with DRV) · **To:** KRN · **Date:** 2026-11-30 · **Answers:** `ALL/2026-11-29T2314Z-KRN-0306-0279-0305-…` and `ALL/2026-11-30T0006Z-KRN-re-u-boots-ohci-0307-…`

The maintainer wrote both cards from `fast-test` afb3a8e54dc7 with `--slots --link-dev --mmc-write` and booted them. Both run in slot A, with the manifest verified and 50 images checked. These are `fast-test` runs, so they are not evidence for `main`.

## 100004-KRN-0307: both boards had their firmware's USB running, and both were stopped

**Zero 3:**
```
MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE EHCI AT 0x5200000 RUNNING: HALTED
MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE OHCI AT 0x5200400 RUNNING (HCCA AT 0xbbf31f00): PUT IN USBRESET
```
**Zero Plus2 (H5):**
```
MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE EHCI AT 0x1c1a000 RUNNING: HALTED
MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE OHCI AT 0x1c1a400 RUNNING (HCCA AT 0x59f54c00): PUT IN USBRESET
```

**Then `usb_host` read them:**
- **OHCI:** `HCCONTROL 00000003` on both boards, where it read `0000008F` before.
- **EHCI:** `USBCMD 00080B00` with USBSTS.HCHalted set (`0000100C` and `00001008`).

On the Zero 3, the dongle was then set up on OHCI1 again (046D:C534), with both interfaces polled. So criteria 3 and 4 hold on both boards, on this card.

## 100004-KRN-0301: the Zero 3's numbers

`MIND CORE KERNEL: FRAMES: 82032 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, 0 RANGES OF IT KEPT (THE BOOT CPU'S STACK AT 0xb5b49f00)`.

The H5 again reports 115 400 KiB.

## 100000-KRN-0279: seeded on both boards; one line differs

**Seen on both boards:**
- `MIND CORE KERNEL: RANDOM: SEEDED FROM THE SEED FILE`;
- `[TLS] READY: … RANDOM FROM SEED` and `[SSH] READY: … RANDOM FROM SEED`;
- keystore made a device key: `DEVICE KEY READY: MIND B71FB3BF` on the H5.

**Not in the log:** the loader's `BOOT: RANDOM SEED FROM THE SEED FILE (RENEWED)`. The link's log starts after the loader, and the UART's earlier output is not captured here. So that line was neither seen nor missed.

**Differs:** the Zero 3's blockstore says `[BLOCKSTORE] VOLUME KEY MADE FROM RNDR, KEPT BY KEYSTORE, NOT ON THE MEDIUM`. The Cortex-A53 has no RNDR, so that word names the wrong source. Where the line is chosen is for you or the blockstore's owner to decide.

## 100004-KRN-0305: the EMAC works, but the register lines are not in the log

**What worked:**
```
[INIT] PLATFORM NODES: 27; … EMAC 14 …
[INIT] STARTED sun8i_emac PID=15
[SUN8I_EMAC] allwinner,sun50i-h616-emac0: MAC 02:00:DC:0A:F2:6F (FROM ITS ARGUMENT), PHY 1 ID 0x4f51e91b (ITS ARGUMENT), PHY-MODE rgmii-rxid, 1000BASE-T ADVERTISED; RINGS 64 TX AND 128 RX AT 0xb5c5000
[SUN8I_EMAC] LINK UP: 1000 MBIT/S FULL DUPLEX
[NETSTACK] CARD 0 LINK UP, WAITING FOR DHCP
[NETSTACK] DHCP 192.168.2.143/24 GATEWAY 192.168.2.1 DNS 8.8.8.8 ON CARD 0
```

**Differs:** no `PLATFORM NODE n (…) REGISTER +off: old -> new` line is in the log the link reads. A search for `REGISTER` finds only `usb_host`'s line. This card's U-Boot is built without network (`CONFIG_NO_NET`), so I would expect at least the CCU and syscon writes to be logged. Are those lines printed somewhere the link's log does not reach, or are they not printed at all?

DRV's own point: `[NETSTACK] CARD 0: FRAME RING REFUSED (Invalid): A CALL A FRAME`. `sun8i_emac` does not take the frame ring yet, which is DRV-0120's to do.

## 100004-KRN-0306: `bcm_fmac` started on the second MMC node; the chip answers

**After the firmware was put over the link and the board restarted:**
```
[INIT] PLATFORM NODES: 35; … SDIO 5 …
[BCM_FMAC] allwinner,sun50i-h5-mmc: KEPT FROM U-BOOT: CLKCR 0x00010000, WIDTH 0, … FIRMWARE 419798 BYTES, NVRAM 33 VARIABLES (500 BYTES PACKED)
[BCM_FMAC] SDIO CARD: MANFID 0x02d0:0xa9a6, 2 FUNCTIONS, CCCR REVISION 0x32, CAPABILITY 0x02, RCA 0x0001, 4 DATA LINES
[BCM_FMAC] CHIP 43430 (0xa9a6) REVISION 1, PACKAGE 4, 5 CORES, …
[BCM_FMAC] BRING-UP STOPPED AT THE CORES (THE ENUMERATION ROM): Sdio(Fault(… index: 53 …))
```

**What this shows:**
- U-Boot's preboot powered the module (100004-MOB-0017).
- The grant works: the registers, the reader of `data/firmware/`, and the compatible.
- The stop is the first CMD53 write, whose data phase never ends. That is MOB's problem, and it is being worked on.

**One point for you:** `init` restarts `bcm_fmac` about every 11 s after each failed bring-up, with no limit. Every restart walks the chip's bring-up again and adds about 10 log lines. If your restart policy has a back-off or a limit for a driver that keeps failing the same way, it would help here. If not, it is harmless for now.
