# MT6737 first-light probe (100005-MOB-0026)

These are small test "kernels" for the X-Prime A15 Max tablet (MT6737M, LK `K37MV1_BSP`). `fastboot boot` runs them from RAM and nothing is written to the tablet. Each one:

1. reads the DTB LK passes;
2. finds LK's framebuffer in `/chosen/atag,videolfb`;
3. fills the screen and prints what it found;
4. loops, showing the keypad's registers and a counter.

| Image | Code | Screen |
|---|---|---|
| `probe-a32.img` | AArch32 zImage, DTB appended, `bootopt=…32N2` | blue |
| `probe-a64.img` | arm64 `Image.gz`, DTB appended, `bootopt=…64N2` | green, "ENTERED BY LK" |
| `probe-a32to64.img` | AArch32 zImage stub. It paints grey, copies the A64 code to 0x40080000 and calls the secure monitor (SMC `0x82000200`, as LK's `jumparch64_smc` does) to enter it in AArch64. | green, "ENTERED BY OUR A32 STUB"; red if the SMC returns |

All three use the reference design's addresses: base 0x40000000, kernel +0x8000 (+0x80000 for arm64), ramdisk 0x44000000, tags 0x4E000000, page 2048. LK on mt6735 loads the DTB from the flashed boot partition at start-up (`CFG_DTB_EARLY_LOADER_SUPPORT`). The kernel then gets that DTB at the stock tags address, so the tags address here must match the stock one. The DTB appended to each image only satisfies LK's check.

## Build and test

```sh
python3 tools/mt6737_probe/build.py --out /tmp/mt6737-probe   # needs arm-none-eabi-gcc and aarch64-linux-gnu-gcc
python3 tools/mt6737_probe/test_probe.py                      # header checks as LK parses them; drawing in QEMU virt
```

The QEMU check uses a DTB shaped like LK's, with the framebuffer at 0xB0000000. It is evidence for QEMU only (MC-12.1).

## Run on the tablet

The tablet must be in fastboot mode. Attach it to WSL first: `usbipd attach --wsl --busid <id>`, where it shows as `0bb4:0c01`. Then:

```sh
sudo fastboot boot probe-a32to64.img
```

The probe stops the watchdog, so the picture stays. Holding power for about 10 s turns the tablet off.
