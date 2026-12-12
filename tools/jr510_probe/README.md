# JR510 first-light probe (100005-MOB-0027)

This is a small test "kernel" for the maintainer's POCO C40 phone (Xiaomi `frost`, JLQ JR510). Nothing in this directory writes to the phone. Running the probe needs a boot path into RAM, and on this phone `fastboot boot` is refused (see the issue). The image runs from whatever slot loads it.

The probe:

1. reads the DTB the bootloader passes in x0: the model, `/memory`, `/reserved-memory` (`logo_mem_region` among them), `/chosen/bootargs`, and `jlq,board-id` / `jlq,panel-id`;
2. reads the display controller, an ARM Mali-D32 at 0x30600000. It walks the D32's blocks and reads each layer's control, format, input size, plane-0 address and stride. The register layout comes from JLQ's komeda driver in Xiaomi's `frost-r-oss` kernel (`drivers/soc/jlq/display/komeda/d71/d71_regs.h`). Only offsets are used here; no code is copied;
3. draws on the largest enabled layer that is linear, not behind the SMMU, and has its plane in DRAM, in that layer's own pixel format. The background colour says how the framebuffer was found:

   | Colour | How the framebuffer was found |
   |---|---|
   | green | from a D32 layer |
   | magenta | from `logo_mem_region`, assuming 720x1650 ARGB8888 |
   | grey | the default 0xA0000000 |

   Before it reads the D32, it paints a dark frame with the line `READING THE D32...` at the fallback address. If the screen stops at that frame, the D32 read hung;
4. prints:
   - the EL, SCTLR, MIDR and MPIDR;
   - its own load address;
   - x0–x3 and CNTFRQ;
   - the DTB's facts;
   - every D32 layer, marked `*` for the one it uses;
   - three bars, red, green and blue, drawn in the layer's format;
5. turns off the AP watchdog (a DesignWare WDT at 0x30707000, as `jlq_wdt_disable` does). If it cannot, it kicks the watchdog in its loop. This happens after the first picture is drawn, so a fault here still leaves the picture on screen;
6. lists the reserved regions and the full command line in a small font, then loops on an `ALIVE` counter with the seconds from CNTPCT.

The probe is one position-independent arm64 Image: `text_offset` 0x80000, flags 0xA, like the stock kernel. `build.py` links it at two bases and requires identical bytes. It gzips the Image, as the stock kernel is gzipped, and wraps it in an Android boot image with header v3 (page 4096), as frost's boot partition uses. The flashed `vendor_boot` supplies the DTB. The font is `tools/mt6737_probe/src/font.h`.

## Build and test

```sh
python3 tools/jr510_probe/build.py --out /tmp/jr510-probe   # needs aarch64-linux-gnu-gcc
python3 tools/jr510_probe/test_probe.py                     # the v3 header as a parser reads it; drawing in QEMU virt
```

The QEMU check gives the probe a fake D32 register file and watchdog in RAM. It runs at EL2 on a Cortex-A55. It is evidence for QEMU only (MC-12.1).
