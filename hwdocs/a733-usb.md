# Allwinner A733 USB hosts on the Orange Pi 4 Pro: DWC3, two EHCI with their OHCI companions — 205-DRV-0157, 205-DRV-0138

What `usb_host` found on the A733's USB controllers as the firmware (EDK2 856589050d26) left them, and what ran over
them on the bench boots of 2026-12-16. Each fact is for this board and these boots (MC-12.1). Logs are private, on LEG9
in `~/mind-wt/a733-notes/`, named by their SHA-256 prefix: the 2nd bench boot `6bfae612…`, the display boot
`7d04f1c7…`, the EDID boot `208b428c…`. The capture stick on EHCI 1 has its own note:
[ms2109-hdmi-capture.md](ms2109-hdmi-capture.md).

## The controllers (`6bfae612…`, every boot alike)

| Controller | Base | Node | As the firmware left it |
|---|---|---|---|
| DWC3 (USB 3 / xHCI) | 0x06A00000, 1 MiB | 49 | GSNPSID 0x33313130, version 0x3230302A, GCTL 0x30C11004 (host), GSTS 0x7E800001, GUCTL1 0x81001988, GUSB2PHYCFG 0x02102400, GUSB3PIPECTL 0x01001102, GHWPARAMS0/1/3 0x4020800A / 0x01032486 / 0x90420086 |
| EHCI 0 with OHCI 0 at +0x400 | page 0x04101000 | 44 (EHCI), 45 (OHCI) | EHCI halted: USBCMD 0x00080B00, USBSTS 0x1000, CONFIGFLAG 0. OHCI: revision 0x10, HcControl 0xC0, FmInterval 0x2EDF. The PHY's PMU at +0x800 0x8B01, +0x810 0x34810 |
| EHCI 1 with OHCI 1 at +0x400 | page 0x04200000 | 46, 47 | the same words |

- **EHCI, both:** CAPLENGTH 0x10, HCIVERSION 0x100, HCSPARAMS 0x1101 (one port, one companion), HCCPARAMS 0xA026
  (32-bit DMA). Isochronous scheduling threshold of 1 microframe: a TD at least 8 microframes ahead, a stream's first
  16.
- **OHCI, both:** HcRhDescriptorA 0x02001201, one port.
- **Lending.** The kernel lends each EHCI node with its page, and the OHCI's registers come inside it
  (`PLATFORM NODE 44 (allwinner,sunxi-ehci0) LENT WITH ITS PAGES AT 0x4101000, NODE 45'S REGISTERS … IN THEM`).
- **DWC3.** `usb_host` keeps the firmware's host mode: it sets the PHY words without a core soft reset, and GSTS shows
  host after 2 µs. The clocks and PHYs are the firmware's; the controllers are polled.

## What hangs off them (every boot of 2026-12-16)

| Port | Device | Speed | Notes |
|---|---|---|---|
| DWC3 port 1 | 0BDA:3035 "USB 2.0 RDSC Camera" | high | UVC 1.00, isochronous IN endpoint 0x81. Settings up to 3072 bytes a microframe |
| EHCI 0 port 1 to OHCI 0 | 1A86:7523, a CH340 USB-serial adapter: MIND's link (effector485's line) runs over it | full | Handed to the companion by EHCI's port owner bit (PORTSC 0x3002). Interface FF:01:02, bulk 0x82/0x02, interrupt 0x81 |
| EHCI 1 port 1 | 1A40:0101 hub, then 534D:2109 "USB Video" | high | The HDMI capture stick ([ms2109-hdmi-capture.md](ms2109-hdmi-capture.md)) |

## Isochronous streams on them

- **DWC3, 0BDA:3035** at 320x240 MJPEG, 512 bytes every 125 µs: a 10 s clip of 80 good frames, 0 broken. 3,032,160
  bytes, 0 missed, 0 with errors (`6bfae612…`). One TD ended with completion code 15 during a still (3rd bench boot,
  `8eda53aa…` era logs); the still was whole.
- **EHCI 1, 534D:2109**: see the capture stick's note. Its stream needs the 64-frame isochronous ring that `usb_host`
  sizes since bdfdd117b.

### Two isochronous streams on one EHCI (205-DRV-0170)

On EHCI 1 the capture stick's sound (256 bytes a millisecond) ran beside its own video (3072 bytes a microframe) and
beside V's bulk stream too, whichever started first (image AB, log `6a3b3d9a…`): the sound without an error or a
packet dropped, the video 158 good / 1 broken in 16 s, 98 / 1 in 10 s and 198 / 1 in 20 s, against 79 / 0 in 8 s alone.
The one broken frame is the stream's first, 4 KB longer than a frame; the stick sent such a one without the sound too
(image Z). V gave 330 / 5: the five are pieces before its first whole frame, as on image Z, this being its first stream
after Ubuntu's.

## Open (205-DRV-0138's leftovers)

- A key report from the maintainer's Logitech receiver behind the hub (needs his hands).
- Unplug and recovery on each controller.
- The A733's USB 3 PHY at SuperSpeed: no SuperSpeed device was attached.
