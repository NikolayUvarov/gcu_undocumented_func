# USB HDMI capture stick 534D:2109 ("USB Video", MS2109) — 205-DRV-0157, 205-DRV-0142

A USB 2.0 HDMI capture stick plugged into the Orange Pi 4 Pro's EHCI 1 behind a 1A40:0101 hub, with the board's own
HDMI output fed into it. MIND uses it to see its own screen (the self-view, `knowledge/11-hdmi-self-view-loop.md`). Facts
are for this stick on this board (MC-12.1). Logs are private on LEG9 in `~/mind-wt/a733-notes/`, by SHA-256 prefix.

## Identity

- **USB.** 534D:2109, product "USB Video", high speed.
- **Chip.** Linux's ALSA lists its audio function as card `MS2109`, so the chip is a MacroSilicon MS2109
  (`audio-linux.txt`, `166cc4ff…`; 534D is MacroSilicon's vendor ID).
- **Its EDID to the board's HDMI.** 256 bytes, name "HDMI TO USB", preferred 1920x1080 at 148.5 MHz, totals 2200x1125
  (the EDID boot, `208b428c…`, read by `sunxi_display`).

## As a UVC camera (`video_gw`)

- UVC 1.00, interfaces 0 and 1, isochronous IN endpoint 0x83.
- Alternate settings: 1 = 800, 2 = 2048, 3 = 3072 bytes a microframe.
- MJPEG from 640x480 up to 1920x1080, at up to 60/s. YUY2 640x480 at 30/s, and larger sizes at lower rates.
- `video_gw` offers 47 of its 77 modes. The rest are beyond 1280x1024 at 60/s or the settings.
- `camera -c 1` opens it at **640x480 YUY2, setting 3** and scales it to 320x240. That is 614,400 bytes a frame at
  about 3 KiB a microframe: the full high-bandwidth rate.

## As a sound device (205-DRV-0170)

- **What it describes** (its configuration descriptor, read under Ubuntu on 2026-12-30): UAC 1, control interface 2,
  streaming interface 3, setting 1 with an asynchronous isochronous IN endpoint 0x82 of 256 bytes every 1 ms; one
  channel, 16 bits, one rate, 96000 Hz. The endpoint takes no rate by request (bmAttributes 0).
- **What it sends:** two channels at 48000 Hz. Linux says so of this ID (`sound/usb/quirks-table.h`, v6.12, GPL-2.0:
  facts only), skips the first two bytes of a stream, which belong to no frame (`quirks.c`, `pcm.c`), and lets a packet
  end within a frame.
- **Under MIND** (image AB of 2026-12-30 on the A733's EHCI 1, log `6a3b3d9a…`), read as two channels, the first two
  bytes skipped:

  | Stream | Packets | Bytes | With errors |
  |---|---|---|---|
  | alone, 10 s | 10003 | 1920752 | 0 |
  | beside its own video, started after it, 10 s | 10005 | 1921152 | 0 |
  | beside its own video, started before it, 16 s | 16001 | 3072400 | 0 |
  | beside its video and another camera's bulk stream, 10 s | 10003 | 1920748 | 0 |

  That is one packet a millisecond, 192 bytes on average: 48 frames, 48000 a second.
- **Not shown:** the sound itself. The board's HDMI carried none under MIND, and the loudest sample was 7 to 14 of 32767
  (113 in the first second of the first stream). So which channel is left, and that the two bytes are rightly skipped,
  rest on Linux's word.

## The isochronous ring it needs

- **Before.** With `usb_host`'s EHCI isochronous ring at 16 frames (768 KiB of DMA room), its stream fell behind
  (`850 TIMES BEHIND`). Frames broke by size: 25 good and 200 broken in 10 s (1st bench boot, `2b752eca…`).
- **The change.** bdfdd117b gives the ring 64 frames (2304 KiB beside the OHCI companion's loan).
- **After.** 98 good of 100, 0 behind, 0 dropped (3rd bench boot, `8eda53aa…`). `tests/usb_ehci_host.rs` checks the
  room.

## Lost frames: they follow the reads, not the HDMI mode

Four 10 s clips (`camera -c 1 -r 10 -t 10`, 320x240):

| Boot (log) | Window | Board's HDMI | Reads answered | Most apart | Dropped (queue full) | Behind | Good / broken |
|---|---|---|---|---|---|---|---|
| 3rd bench (`8eda53aa…`) | 36–46 s | 1080p | 67 | 166 ms | 0 | 0 | 98 / 1 |
| display (`7d04f1c7…`) | 36–47 s | 720p, cropped | 38 | 654 ms | 120 | 33 | 94 / 18 |
| EDID (`208b428c…`) | 28–39 s | 1080p | 22 | 660 ms | 1061 | 65 | 78 / 40 |
| EDID (`208b428c…`) | 57–68 s | 720p, scaled | 70 | 640 ms | 251 | 15 | 97 / 10 |

- The drops are `usb_host`'s queue to `video_gw` filling up, so `video_gw` was not draining it in time.
- The guess, not yet shown: `video_gw` takes packets and builds frames in one loop, so slow frame work starves
  draining.
- Next: per-read timing and queue depth in `video_gw` (205-DRV-0157).

## The self-view

- With the board's shell in front, the stick's frames show it whole: at 1080p, and at 720p when `sunxi_display` scales
  the boot screen to it.
- Without the scaler, 720p showed the boot screen's top left.
- A camera opened in the foreground shows its own picture back: a black loop. Run it in the background.
