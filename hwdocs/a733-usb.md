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

## The cameras of 2026-12-30, and what the DWC3's wide streams needed (205-DRV-0167, 205-DRV-0168)

Logs are private, on LEG9 in `~/.local/share/mind-bench/a733-round1230/`: image W2 `cb7c9b68…`, X `ece24e48…`, Y `dd66dfec…`.

| Port | Device | Stream |
|---|---|---|
| DWC3 port 1 | 26E0:6203 "USB 2.0 Camera", UVC 1.00 | isochronous 0x81, YUY2 and MJPEG; YUY2 640x480 and 1280x720 take setting 6, 3x1024 bytes a microframe, 320x240 setting 5, 2400 bytes |
| EHCI 0 port 1 | 0471:A6CD "GDZS-DC004-EFVT-IR", UVC 1.00 | bulk 0x81, payloads of up to 65536 bytes |
| EHCI 1, behind the hub | 534D:2109 "USB Video" | isochronous 0x83 ([ms2109-hdmi-capture.md](ms2109-hdmi-capture.md)) |
| EHCI 1, behind the hub | 0471:A6CA "GDZS-DC004-EFVT-V", UVC 1.00 | bulk 0x81, payloads of up to 65536 bytes |

- **DMA memory is read slowly.** The kernel maps a driver's DMA region uncached here. 64 KiB of it, read by loads of one
  size each, five rounds 20 ms apart (image Y):

  | Bytes a load | 1 | 8 | 16 (`ldp x`) | 32 (`ldp q`) | 64 (`ld1`, four registers) |
  |---|---|---|---|---|---|
  | ms | 10.6–18.7 | 1.26–1.82 | 0.68–0.98 | 0.35–0.50 | 1.27–1.85 |

  The strict-alignment target copies byte by byte where the two addresses differ in alignment, so a take of 41 KiB took
  4 ms. `usb_host/src/words.rs` reads by 32 bytes into aligned memory.
- **A ring of 4 ms, looked at while it is copied.** With four TDs (half a millisecond) 26E0:6203 gave no frame at 640x480.
  With 32 TDs, wide loads and a look inside each long take (image Y), YUY2 frames good / broken: 640x480 at 10 73 / 0, at
  30 193 / 0 (119 MB, 0 packets missed, the ring never dry), 1280x720 at 10 75 / 0, 320x240 at 10 56 / 0, 640x480 at 30
  again 191 / 1. Under Ubuntu on the same port the camera gives 24.5 a second where 30 are asked, and 9.5 where 10 are.
- **26E0:6203 hangs when it is told to stop amid its own packets.** SET_INTERFACE 0 sent while the endpoints still ran
  ended with completion 4 after about 40 ms at the 320x240 setting (images W2 and X), and the camera answered no request
  after it; plugging it in anew or a power cycle brings it back. With the endpoints dropped first, as Linux does, six
  closes of six ended well (image Y): endpoints 1.3–4.2 ms, SET_INTERFACE 40–110 ms.

### The two bulk cameras need their endpoint kept polled (205-DRV-0169)

- **Read by one waiting transfer after another,** 0471:A6CD and 0471:A6CA mark nearly every frame with the payload
  header's error bit: IR 0 good / 142 broken, V 0 / 165 (image X). What such a camera cannot send at once it drops.
- **With transfers always waiting on the endpoint** (a ring of page-sized qTDs on EHCI, image Z, log `733b77ff…`), at
  640x480 YUY2, good / broken: IR 290 / 0 in 10 s, V 98 / 0 in 6 s, V beside the capture stick on the same controller
  131 / 0 with the stick at 159 / 0. All four cameras of the table at once: 26E0:6203 192 / 1, IR 577 / 1, the stick
  199 / 1, V 165 / 0. No transfer ended in error.
- **V gives 16.4 to 16.7 frames a second, whatever is asked,** under MIND and under Ubuntu alike (167 in 10.05 s with 25
  asked). The room was dark; that its exposure sets the pace is a guess.
- **V's first stream after a restart of the board began with nine broken pieces,** before the first whole frame. Ubuntu
  was reading the camera when it restarted, so they are most likely the rest of that stream. The port's reset does not
  empty the camera.

### Two isochronous streams on one EHCI (205-DRV-0170)

On EHCI 1 the capture stick's sound (256 bytes a millisecond) ran beside its own video (3072 bytes a microframe) and
beside V's bulk stream too, whichever started first (image AB, log `6a3b3d9a…`): the sound without an error or a
packet dropped, the video 158 good / 1 broken in 16 s, 98 / 1 in 10 s and 198 / 1 in 20 s, against 79 / 0 in 8 s alone.
The one broken frame is the stream's first, 4 KB longer than a frame; the stick sent such a one without the sound too
(image Z). V gave 330 / 5: the five are pieces before its first whole frame, as on image Z, this being its first stream
after Ubuntu's.

### The wide stream needs more than a time slice of TDs (000-DRV-0190)

26E0:6203 at 1280x720 in Motion JPEG on the DWC3's xHCI, one TD a microframe, four cameras at once and this one alone
(images AY and BA, 2026-12-31, one run each, logs `2714a6f6dd4a…` and `67f5955b1cab…`):

- **With 32 TDs, 4 ms,** the ring ran dry 3271 times in 130 s of streaming, for 7.2 s together and 12.1 ms at most: `usb_host` was
  woken in time and waited behind another service's slice of 10 ms. 1498 pictures were good and 865 broken; a picture needs
  every packet, so 1 % of the packets lost cost a third of the pictures.
- **With 128 TDs, 16 ms,** it never ran dry: 4214 good, 0 broken.
- **The controller takes 128 TDs an interval ahead** without an error, with an event for each TD (event ring of 1024).
- The camera gives about 25 pictures a second here where 30 are asked, as under Ubuntu.

### What the four cameras give in their modes (158-DRV-0083)

Each mode for 4 s, one camera at a time, every picture decoded (image RI53, 2027-01-01, log f7bfa782…). Whole pictures a second, the start of the stream in them:

| Camera | Asked → given | Remarks |
|---|---|---|
| 26E0:6203 | 30 and 25 → 23.6; 20 → 18.8; 15 → 11.3; 10 → 8.8; 5 → 3.3 | the same at every size from 320x184 to 1280x1024, Motion JPEG and YUY2; 960x720 at 20 gave 23.8 |
| 0471:A6CD | 30 → 27.9; 20 → 18.3; 15 → 13.5; 10 → 8.7; 5 → 4.0 | the same at every size |
| 534D:2109 | 60 → 59; 50 → 49.3; 30 → 29.5; 25 → 24.5; 20 → 19.6; 10 → 9.4; 5 → 4.5 | its picture was still |
| 0471:A6CA | 25 and 30 → 15.9; 15 → 13.8; 10 → 9.0; 9 → 8.0; 5 → 4.5 | 25.2 at 25 in image RI58, 45 minutes later; a guess: it exposes longer in weaker light |

- **534D:2109 fills its rate with frames that are no pictures.** At 1280x1024 and 1280x960 it gave 59 frames a second where 60 were asked. Half of them were too short for any picture: 298 of 596 in 10 s, the last of each stream of four bytes (image RI58, log a8e20fa4…). What the four bytes are was not logged.
- **26E0:6203 may commit to a payload of 0 bytes.** It did for YUY2 1280x720 at 5 a second. Setting 1 (128 bytes a microframe) then carried no picture at all.
- **0471:A6CA cuts pictures in YUY2 where the bus is nearly full:** of 1280x960 at 9 a second 27 were cut and 29 whole, of 1280x720 at 10 20 and 33, of 1024x768 at 15 16 and 49, of 800x600 at 20 10 and 55. `usb_host`'s ring never ran empty and had no error. Why is not known. A guess: it sends its 16 pictures a second whatever is asked, which is more than the bus carries.

## Open (205-DRV-0138's leftovers)

- A key report from the maintainer's Logitech receiver behind the hub (needs his hands).
- Unplug and recovery on each controller.
- The A733's USB 3 PHY at SuperSpeed: no SuperSpeed device was attached.
