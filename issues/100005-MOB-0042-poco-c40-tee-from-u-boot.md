# 100005-MOB-0042 — The POCO C40's TEE from U-Boot: boot it, load the vendor's TAs, start the modem through the verifier

**Type:** porting, research · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-13: Soter booted, read-only RPMB works, vendor TAs loaded, modem authenticated and started in `mob42-pil4` with `RMB_MBA_STATUS 0x3F` and SMEM partitions populated; KRN SMC request next) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

Stage W3 of [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md). The phone's Wi-Fi firmware runs on its modem, and the modem is started only through a Trusted Application of the phone's Microtrust TEE (iSEE 3.5, "Soter", in `tos_a`). The maintainer (2026-12-13): «Начни с TEE. Устройство твое, делай с ним все, что необходимо» (start with the TEE; the device is yours, do what is needed). He allowed MIND to talk to the TEE as Android does, including loading the vendor's TA. The order he set: Wi-Fi first, then the Effector agent over it; the cellular functions later. So the modem is started only as far as the WLAN firmware needs.

Before MIND gets a kernel path for these calls (a KRN ABI), the protocol is worked out in our U-Boot, which already runs on the phone and returns its console over USB.

## What the TEE needs from the normal world

From the stock kernel's isee driver (Xiaomi's `frost-r-oss`, `drivers/teei/300`, GPL-2.0), the stock bl31's `teeid` dispatcher (disassembly of `bl31.bin` from the ROM) and the stock `teei_daemon`'s `libteei_daemon_vfs.so` (disassembly, from the vendor partition). IDs, layouts and order only.

- **Calls.** Fast `0xB40000nn`: 0x02 the notify queues, 0x07 boot stage 1, 0x09 why the TEE returned, 0x0A its state, 0x0C "a queue entry waits". Standard `0x350000nn`: 0x00 resume, 0x02 serve the queue, 0x07 an image is loaded. The dispatcher refuses the others in the range (-1).
- **The loop.** A call returns 0x54 when an interrupt cut it short (resume). Otherwise 0x09 names the reason: 284 resume, 283 a boot step done, 282 entries in the TEE-to-REE queue, 281 load an image (a VFS request in the boot buffer), 276 an error. No interrupt is needed: polling works.
- **Boot stage 1:** x1 a 512 KiB buffer, x2 a 256 KiB log ring that the TEE writes (magic, size, `put`, text). The boot chain does not boot Soter: before the call its state and reason read 0.
- **Queues:** three 4 KiB pages (to the TEE, from the TEE, backward answers), a 64-byte head (type, max 63, put index) and 64-byte entries (cmd, sub, block, 5 params). Commands: 0x41 create a backward service, 0x42 the TEE's own TA load, 0x43 a client API request, 0x44 a backward call.
- **Backward services the TEE calls:** 7, the REE's time (4 KiB buffer); 8, the REE's files (512 KiB). A file request is `func` at +0, its args at +8, a path or data at +0x1000, the answer's value at +0. Functions: 0x11 open (paths relative to `/vendor/thh/`), 0x12 read, 0x13 write, 0x14 ioctl, 0x15 close, 0x16 truncate, 0x17 unlink, 0x18 lseek, 0x19/0x1A, 0x21–0x25 directories, 0x30–0x32, 0x300–0x306 RPMB.
- **The client API:** OP-TEE messages (`optee_msg_arg`) in the TEE's shared pool at 0x94E00000, 4 MiB inside jtee's range (`JLQ_SHARE_MEM_ADD`), registered with command 0x43 sub 2. Requests are 0x43 sub 0 (host name `bta_loader`) with the message's physical address. Memory references are temporary ones (physical addresses in the pool).
- **TAs come from the REE:** opening a session makes the TEE read `/vendor/thh/ta/<uuid>.ta` through service 8, verify it and start it.
- **The verifier TA** `4c4a23f2-3300-11ec-8a5a-17348e137fdd` (`include/soc/jlq/jlq_verifier.h`): command 1 `TZCMD_AUTH_BOOT` (`verifier_image_info`: subsystem, up to 8 RMB register writes, the signature header's address and size, the segment list), command 2 `TZCMD_OP_REG` (`{ssid, op, offset, value}`). It needs the image loader's driver TA, `c0177b3e356e11ecab9c7346c2fb4ef8` (driver 0x1998), which Android loads at boot from teei_daemon's `-r` list.
- **The modem's RMB registers** (`include/soc/qcom/subsystem_restart.h`): +0x00 MBA image, +0x04 PBL status, +0x08 command, +0x0C status, +0x10/0x14/0x18 the metadata and code, +0x4C/0x50/0x54 msadp. Status 0x1F is `STATUS_QTANG_PM_READY`.
- **The first boot of the modem** (`msm_subsystem_restart.c`, `peripheral-loader.c`, `subsys-pil-tz.c`): qbl and msadp are reloaded only on a restart; the first boot loads `modem.mdt` to the qbl region's last 64 KiB (0x881F0000) and each loadable segment `modem.bNN` to its address in the modem region, then `TZCMD_AUTH_BOOT` with RMB_PMI_META_DATA, RMB_PMI_CODE_START (0x80000000), RMB_PMI_CODE_LENGTH (0x6900000), RMB_MBA_COMMAND 3 and `modem.sig` as the header, then waits for RMB_MBA_STATUS bit 5.

## What was done

`tools/jr510_uboot/files/board/jlq/jr510/mind_tee.c`, branch `claude/100005-MOB-0042-poco-c40-tee`:

- `mind_tee probe | boot | init | ta NAME ADDR SIZE | load UUID | open | reg SSID OFFSET | pil PACK [load|auth] | log`.
- Its buffers are in a 2 MiB region it takes below 4 GiB, reserved no-map in MIND's tree as `mind-tee` (the TEE writes them after U-Boot too). The shared pool and the modem and qbl regions are mapped in U-Boot (the pool cacheable, the modem's as device memory).
- Files the TEE asks for are served only from what is lent with `mind_tee ta`; every other open is answered "no such file", and nothing is written anywhere.
- `tools/jr510_uboot/uboot-session.sh`: U-Boot commands through U-Boot's own fastboot, each one's console kept, `--stage FILE` to its buffer; the touch-screen session (100005-MOB-0043) uses it too.
- `tools/jr510_uboot/pilpack.py`: packs `modem.mdt`, `modem.sig` and the segments into one file to stage. The TAs and the pack are the phone's proprietary files: they stay in `~/.local/share/mind-bench/poco/rom-fw/` on LEG9.

## Runs on the phone (2026-12-13)

- **mob42-tee1:** SMCCC 1.1, PSCI 1.1; the state and reason calls read 0; boot stage 1 returns 284, then 283 after one resume. Soter's log (ISEE350_C3QP_P11_20220407) shows its services starting and "all services load done".
- **mob42-tee2:** queues, services, pool and the TEE's own load answered at once. The TEE asked for `/mnt/vendor/persist/LOG.ini` (answered "no such file"), then, for the session, for `/vendor/thh/ta/4c4a23f2….ta`: open, lseek to the end and back, read 19185 bytes, close; "ta verify success"; session opened. Its register read returned 3: "Failed to open sec imgldr driver" (driver 0x1998).
- **mob42-tee3:** with the driver TA `c0177b3e…` loaded first (26841 bytes read the same way), `TZCMD_OP_REG` reads: modem RMB +0x0C = 0x1F (PM ready), +0x04 = 0x1 (PBL success); msadp +0x0C = 0x1F.
- **mob42-mem2:** the AP writes and reads back 0x80000000 and 0x881F0000.
- **mob42-pil1, pil2:** the phone restarted during `mind_tee pil` (in pil2 during the copy, before the TA was called) and came back to the stock fastboot by itself; nothing reached LEG9.
- **mob42-ab:** the copy alone, with no TEE booted, restarts the phone.
- **mob42-segs:** segment by segment: the metadata and segments 2–16 (0x80000000–0x809B1000) copy; the phone restarts at once on segment 17 (0x809C0000, 14 MiB).
- **mob42-probe809c:** even a read of 0x809BFFF0 restarts it; 0x80000000 and 0x80940000 read and write. Part of the modem region is protected now. Linux's first boot writes these addresses, so the window is likely left by run pil1's `TZCMD_AUTH_BOOT` (the TA locks the image it authenticates) and kept across warm resets, which keep DDR. A cold power cycle is asked of the maintainer to tell.
- **mob42-cold1, cold2** (after `fastboot oem poweroff`; with the charger in, the phone switches itself on again): 0x809BFFF0 and 0x809C0000 read; with the TEE booted and the TAs open, the copy restarted the phone; with the copy first and no TEE, it restarted the phone too, at segment 17. So 0x809C0000 takes reads but not U-Boot's writes. It already holds segment 17's bytes, most likely from run pil1, RAM having survived the charger-held cycle. Linux's first boot writes there, so what differs is not known yet. Next: a breadcrumb at each 4 KiB of the copy in `cm4_dump_mem` (0xA2600000), which no boot overwrites, and `mind_tee rewrite ADDR` (one word written back unchanged), to find the faulting address.
- **mob42-crumb, mob42-qbl1** (U-Boot `d7e6e5ed…`, 17:55 and 18:00 UTC): one-word writes at 0x809B0FF0, 0x809BFFF0, 0x809C0000, 0x80C8B000, 0x80DFF000, 0x80E3A598 and 0x80E57000 all take; segment 17 alone restarts the phone, and its breadcrumb is step 1 (the file copy) at 0x80C8A000, the last 4 KiB of its file part (0x2CA439 bytes; 0x80C8A400 reads back the file's bytes). **There is no protected window.** The zero fill after the file part starts at 0x80C8A439 and `dev_zero` wrote it 32 bits at a time: an unaligned access to memory mapped as Device-nGnRnE, which faults, and U-Boot's exception restarts the phone. Segment 17 is the first segment whose file size is not a multiple of 4. The read reset of mob42-probe809c is not reproduced and is not explained. Fix: `dev_copy` and `dev_zero` write bytes up to a 4-byte boundary first (U-Boot `b9c93d86…`, the boot image). The RMB registers before the load: +0x0 0x88000000 (qbl's region), +0x4 1, +0x8 0, +0xC 0x1F, +0x10 0, +0x1C 0.
- **mob42-rpmb1:** the read-only RPMB service (`mind_rpmb.c`, under the maintainer's rules of 2026-12-13) on: PARTITION_CONFIG 0x00, RPMB 16 MiB; the write counter read (4138, result 0) and 37 block reads, each with PARTITION_CONFIG restored and read back; the TEE logged "rpmb key programmed", "rpmb key matched": it accepts the eMMC's signed answers through our path. No write was asked.
- **mob42-pil4** (run `20261213T180126Z-mob42-pil4`, 18:04–18:05 UTC; U-Boot `b9c93d8692554f7d…`, `u-boot.bin` `523ae8913398e208…`, staged `stage-tas-modem.bin` 46,440,448 bytes `f8c793bd685c25b3…`): **modem authenticated and started.**
  - `mind_tee pil b0010000 load`: metadata (12,152 bytes to 0x881F0000) and all 29 loadable segments (segments 2–30 into 0x80000000+0x6900000) copied and zero-filled in 5.5 s with no reset.
  - `mind_tee boot` (282 ms), `mind_tee rpmb-ro on`, `mind_tee init` (40 ms), `mind_tee load c0177b3e…` (161 ms, ret 0, RPMB counter 4138, blocks 0 and 444), `mind_tee open` (536 ms, ret 0, origin 4, session 2573720, RPMB blocks 1793–1826).
  - `mind_tee pil b0010000 auth`: RMB before `+0x4 = 0x1`, `+0xc = 0x1f`, `+0x1c = 0x0`; `TZCMD_AUTH_BOOT` read RPMB block 12702 and returned `ret 00000000 origin 4` in 1,595 ms (6 rounds). Soter's log (`ta_imgld`): `check header of image.`, `check image integrity.`, `verify image signature.`, `Succeed to verify image signature.`, `anti-rollback check.`, `succeed to do anti-rollback check.`.
  - `RMB_MBA_STATUS` changed from `0x1f` (0 ms) to `0x3f` (bit 5 set) at 209 ms (`modem authenticated and started: RMB_MBA_STATUS 0000003f, RMB_PBL_STATUS 00000001 after 216 ms`); follow-up `mind_tee reg 0 c` read `0x3f` and `mind_tee reg 0 1c` read `0x0`.
  - `mind_wcn smem` immediately after auth showed the modem had booted and populated SMEM v12: `part 0000-0001` (apps–modem, `0x153000+0x7c000`) grew from empty (`0x20`) to `0x5208` with items `605(0x20)`, `478(0x20)`, `480(0x4000)`, `435(0x158)`, `611(0x1000)`; `part 0001-0002` (modem–host 2, `0x133000+0x20000`) grew from `0x20` to `0x41c8` with `478(0x20)`, `479(0x4000)`, `437(0x158)`; `part fffe-fffe` (global) grew from `0x1f0` to `0xbf90`, adding `404(0x2000)`, `79(0x9c40)`, `78(0x8)`, `417(0x8)`, `421(0x100)`.
  - The phone returned cleanly to the stock fastboot.

RPMB writes remain disabled (`mind_rpmb.c` is read-only); no write was requested during TA load, verifier open, or modem authentication.

Evidence for this phone and its stock firmware only (MC-12.1); a successful run on one boot image is not a proof for other images or configurations (MC-12.2).

## What MIND will need (asked of KRN when the U-Boot path works end to end)

- A kernel path for a ring-3 driver to make exactly these SMCs: fast 0xB4000002, 0xB4000007, 0xB4000009, 0xB400000A, 0xB400000C; standard 0x35000000, 0x35000002, 0x35000007; on the boot CPU (Soter is bound to MPIDR 0x81000400).
- Grants: the 2 MiB `mind-tee` region and the 4 MiB pool at 0x94E00000 as DMA memory; the modem region (0x80000000, 128 MiB) and the qbl region for the loader.

## Acceptance criteria

- [x] Soter booted from U-Boot; its log read.
- [x] The client API, the REE services and a TA loaded from the REE's files.
- [x] The verifier TA reads a modem register.
- [x] The modem authenticated and started (RMB_MBA_STATUS bit 5).
- [ ] The KRN request with the exact call set.

## Related

- [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md): the Wi-Fi plan, W3.
- [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md): the log a warm reset keeps.
