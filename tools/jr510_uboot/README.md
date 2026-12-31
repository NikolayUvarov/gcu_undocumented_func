# U-Boot for the POCO C40, from boot_a (100005-MOB-0027)

The phone's bootloader (JLQ's EDK2 UEFI) starts only Android boot images, and it refuses `fastboot boot`. `uboot-jr510.img` is a header-v3 boot image whose gzip'd "kernel" is mainline U-Boot. Written to `boot_a`, it is started at EL2 at 0xC0080000 with the bootloader's device tree in x0, after the stock TF-A. U-Boot then:

- keeps DRAM, clocks, the PMIC and the display as the bootloader left them;
- takes the memory and the reserved ranges from the tree in x0. The no-map ranges are left out of its MMU map. Every range is kept out of its allocator and out of the EFI memory map, and is passed on in the OS's tree;
- draws its console on the Mali-D32's layer 0 at 0xA0000000 (720x1650, XRGB8888) as a `simple-framebuffer`, which also gives EFI a GOP;
- reads the keys and writes the reboot reason through the PM6125 PMIC over SPMI;
- reads the microSD card (sd0, 0x34456000) with a small glue for its Synopsys host. It never drives the eMMC host and cannot write any card (`CONFIG_MMC_WRITE` off);
- starts `/EFI/BOOT/BOOTAA64.EFI` from MIND's volume in `vendor_boot_a` (below), else from the card's first partition. If there is neither, it goes back to fastboot by itself.

## Build

```sh
tools/jr510_uboot/build.sh --out /tmp/jr510        # needs git, rustc (edition 2021), aarch64-linux-gnu-gcc, U-Boot's host tools' dependencies
```

It fetches U-Boot v2026.10 into `~/.cache/mind/jr510-uboot` (never into this repository) and applies `mind.patch`. It copies `files/` over the tree, builds `jr510_frost_defconfig` and checks `u-boot.bin` against the recorded SHA-256. Then `tools/jr510_probe/build.py --uboot` wraps it as `uboot-jr510.img`.

| File | What it is |
|---|---|
| `mind.patch` | The target `TARGET_JR510` and the SD glue's place in U-Boot's Kconfig and Makefiles |
| `files/board/jlq/jr510/jr510.c` | Memory and reserved ranges from the bootloader's tree, the MMU map, the marks, the OS tree's fixups; the commands `mind_info`, `mind_sd`, `mind_countdown`, `mind_fastboot`, `mind_log` |
| `files/board/jlq/jr510/mind_entry.S` | U-Boot's first instructions: x0 kept, mark 0 painted |
| `files/board/jlq/jr510/mind.env` | The boot script: the keys, the microSD, MIND's loader, back to fastboot |
| `files/drivers/mmc/jlq_sdhci.c` | The microSD host: the card clock from top_crg, the gates and reset in hblk, the supplies PM6125 L22 and L5, the PHY's delay line |
| `files/arch/arm/dts/jr510-frost.dts` | U-Boot's tree: the framebuffer, PSCI, the CPUs, the timer, the GIC, the SPMI arbiter and PM6125, the microSD host; the UART (disabled); on Live, `live-touch.dtsi` adds ssi1, touch and GPIO (disabled until `mind_touch`) |
| `files/configs/jr510_frost_defconfig` | EFI loader, FAT, MMC read-only, video console, SPMI, PMIC keys; no environment on a disk, no network, no watchdog |
| `mind.patch` (also) | fastboot's `upload` (`fb_command.c`, `f_fastboot.c`), for `fastboot get_staged`; `disk/part_iso.c`: an El Torito entry's count of 1 reaches the end of the medium, as EDK2 reads it |
| `files/board/jlq/jr510/mind_touch_live.c` | The Live touch panel's bus for MIND's `nvt_ts` (100005-MOB-0043): ssi1's clocks and pins opened and read back, then ssi1 and the GPIO block `okay` in the OS's tree with ssi1's clock; `mind_touch id` reads the chip's trim ID |
| `files/board/jlq/jr510/mind_usb.c` | The DWC2's PHY, the charger's 5 V boost and its state, the node bound to the host or the gadget driver, the devices counted, a variant run's core settings (`mind_dwc2_knobs`); the gadget's deadline |
| `files/board/jlq/jr510/mind_wcn.c` | `mind_wcn`, run at every start: reads SMEM (its version, partitions and items, socinfo) and the RPM's glink-rpm table, what the boot chain leaves for the Wi-Fi; writes nothing (100005-MOB-0041) |
| `smem_fixture.py` | A made-up SMEM (version 12) and a tree that reserves it, for `mind_wcn` in QEMU: `qemu_check.py u-boot.bin --dtb DIR/smem.dtb --load DIR/smem.bin@0x88300000` |
| `ramvol.py` | MIND's boot volume as `vendor_boot_a`: the stock header and DTB, the volume as its ramdisk (100005-MOB-0029) |
| `run-on-phone.sh` | One run on the phone with no hands: the volume built, written, the phone restarted, fastboot awaited; `--log` brings MIND's log back (100005-MOB-0031) |
| `qemu_check.py` | Runs `u-boot.bin` in QEMU `virt` at EL2 and saves its screen as a PNG; `--ramdisk FILE@ADDR` as the bootloader passes vendor_boot's; `--load FILE@ADDR` puts a file in RAM |

## Optional WLFW configuration probe (100005-MOB-0041)

The default SMEM diagnostic reads the handoff. Only the manual probe starts the modem services. After the existing W6 steps with the matching local firmware and RAM-only EFS, `mind_wcn serve` stops at firmware readiness. The separate `mind_wcn cfg b3000000 3dab74 b3500000 b3400000 66d8` uses that same layout and continues through WLAN_CFG and WLAN_MODE. It waits for CAL_REPORT success and FW_READY in either order. A matching WLAN_MODE ACK only confirms the configuration exchange. The cfg command leaves both host rings untouched.

For the phone bench only, replace `cfg` with `htc` in that same command. After WLAN_MODE succeeds it checks the two firmware rings in the WLAN MSA and refuses an unexpected head, length or live host ring. It reserves 64 KiB at 0xb7000000, immediately beyond the fastboot buffer, in LMB and EFI. It posts one receive buffer to CE2, waits for HTC READY, then uses CE0 to connect WMI and HTT and finish HTC setup. Each transfer polls the read index for at most one second. After setup, accept up to four SERVICE_AVAILABLE bitmaps before checking the SERVICE_READY header and fixed fields. This step does not grant memory or send WMI_INIT. No network is joined. Return to stock fastboot via `mind_fastboot` after this command, even on failure. The DMA pool stays reserved until reset. Do not chain into an OS from this diagnostic.

The separate `wmi` variant also checks the one-chain JR510 firmware ABI, zero requested memory chunks and CE3 state before sending one WMI_INIT. It polls a bounded number of CE2 frames for WMI READY, checks status and a unicast address, and never prints the address. No vdev, scan, association or data traffic is requested. Use the same reset procedure.

The separate `passive24` experiment requires the same staged files as `station`. After WMI READY agrees with DMS, the probe requires HTT 3.109 via CE4 and CE1. It reserves 324 KiB in total through reset for CE and the RX ring with 127 dedicated buffers, and counts completions without printing frame contents. It uses the shared Rust encoders to load four passive channels (1, 6, 8, 11), create vdev 0 and request a passive scan. A single HTC credit gates each command. It counts beacons, frames with a valid BSSID and complete information elements, and up to 32 distinct BSSIDs. The excess counter counts frames that could not be indexed after the table filled. Multiple BSSIDs can advertise the same SSID. The probe requires dwell events on all four frequencies and a matching successful completion. This diagnostic does not join a network or export frame bytes, SSIDs or BSSIDs. Reset after the command. The driver in MIND needs its own grant and transport.

The opt-in `station` variant first asks modem DMS for the WLAN address after FW_READY. Only a single valid unicast value can be sent to the volatile WLFW service before WLAN_CFG. Require its acknowledgement and an exact address match at WMI READY. The address is never printed. This is a bring-up check only. It ends before scan and uses the same mandatory reset.

The build uses `wlfw_requests.rs` and MIND's Rust encoder for QMI and HTC control requests. The diagnostic supplies the live transaction numbers. Neither firmware nor EFS is part of the build. Check the generated layouts and response parser on a host after building with `--work "$work"` by running

```sh
cc -std=c11 -Wall -Wextra -Werror -I"$work/src/board/jlq/jr510" tools/jr510_uboot/wlfw_check.c -o "$work/wlfw_check"
"$work/wlfw_check"
```

## Run

With the phone in fastboot (Power + Volume Down from off, about 10 s), attached to WSL:

```sh
sudo fastboot flash boot_a /tmp/jr510/uboot-jr510.img && sudo fastboot reboot
```

The bottom row of the screen shows how far U-Boot got before its console: 0 first instruction (white), 1 C code (orange), 2 the bootloader's tree read (yellow), 3 memory set (lime), 4 relocated and driver model up (green), 5 reserved ranges kept (cyan), 6 the MMC layer up (blue). A red bar above them means U-Boot stopped on an error. Once the console is up it clears the screen and prints.

The script waits 5 s, probes the microSD host and looks for `/EFI/BOOT/BOOTAA64.EFI` on `mmc 0:1`. If it finds none, it shows its facts (`mind_info`), counts down 60 s and resets into fastboot. It writes the reboot reason 3 ("bootloader", as the stock kernel's `jlq-poweroff.c` does) to PM6125 0x6140, which the stock bootloader reads at start. Volume Down at any time does the same at once. If the reason still reads 3 when U-Boot starts, the bootloader did not act on it, and the automatic return stays off so that the phone does not loop.

## Live Effector diagnostics (100005-MOB-0048)

After an AArch64 build, from the same tree, with the phone already prepared for USB staging:

```sh
bash tools/jr510_uboot/run-on-phone.sh "$PWD" --stage --minutes 2 --log \
    --effector-config "$HOME/.config/mind/effector/data/effector.conf"
```

This option takes the [agent configuration](../../docs/effector/README.md) alone. It requires pinned HTTPS,
a unicast IPv4 endpoint and explicit `token none`. The host needs rustc to check the profile with the agent
and gateway parsers. Keep the resulting local images and logs private. Disk images, unpacked volumes, custom
autoruns and MBR boots are refused with this option.

The POCO test uses maintenance mode, `agent on` and one TCP grant to that endpoint for up to 365 days or
10 GB per boot. The timer still ends the run. The policy allows only the ring log and update checks. The exact `exec_v1` command
`update check` calls updater 2.2 discovery. This Live profile supplies no update.txt and reports `no-source`.
It does not borrow a channel from the operator's request (100005-MOB-0055).
No package download, activation or remote reboot is allowed. The services keep private state in RAM and
the agent can get a new identity at every boot. An actual heartbeat still requires a working network.
Without the option, the volume builder adds no agent settings.

Run `python3 -B tools/jr510_uboot/test_live_effector.py` for packaging tests. With an AArch64 build,
AAVMF, QEMU and OpenSSL installed, run `python3 -B tools/jr510_uboot/qemu_live_effector.py` from
the repository root. It creates an ephemeral loopback peer, checks a heartbeat and a ring-log ACK,
and checks both the missing owner source and refusal of a Live update. It uses no operator configuration or vendor boot image.

## A run with no hands (100005-MOB-0029)

The phone's bootloader loads `vendor_boot`'s ramdisk into RAM below 0xC6400000 and names it in `/chosen` (`linux,initrd-start/end`) of the tree it passes. `ramvol.py` makes a `vendor_boot` image whose ramdisk is MIND's boot volume, with the stock header and the stock DTB (from the stock `vendor_boot.img` on the maintainer's machine, SHA-256 checked, never committed). So U-Boot needs no eMMC driver: the bootloader has read the partition already.

- **The volume** is the build's files on FAT16 inside an ISO 9660 image with one El Torito entry, as `scripts/make_iso.py` makes it, with 2 MiB to spare (36.7 MB for `fa0c37725`; the stock ramdisk was 42.8 MB, and the bootloader has room for about 95 MiB). Its first 512 bytes are a text header in place of the MBR: `MIND-RAMVOL 1`, its size, the SHA-256 of the rest and the mode.
- **U-Boot** (`mind_ramvol`) finds the header in the ramdisk, checks the SHA-256 and keeps the range from its allocator. It maps the image with `blkmap`, reads partition 1 (the El Torito entry) and starts `BOOTAA64.EFI` from it. Volume Down still sends the phone to fastboot, for 3 s before. Without a valid volume it goes on to the microSD as before.
- **MIND** sees an El Torito boot: the loader reads the whole volume into memory (352-KRN-0268), and the system runs live from it, writing nothing of its own (352-KRN-0269; `[INIT] A LIVE BOOT` on the screen). `--mode mbr` keeps an MBR instead: U-Boot then sees a disk, and MIND looks for its volume on its own disks, which needs the SD host's driver.
- **The way back:** before `bootefi`, U-Boot writes the reboot reason "bootloader" (3) to PM6125 0x6140 (`mind_arm`), so the next reset of any kind lands in fastboot. `ramvol.py --minutes N` (default 10) puts an `autorun.msh` on the volume that restarts MIND after N minutes (`reboot -f`, PSCI SYSTEM_RESET). The bootloader clears the reason when it acts on it.

```sh
tools/jr510_uboot/run-on-phone.sh <tree with aarch64_root/ | volume directory | MIND .img> [--minutes N] [--autorun FILE] [--uboot uboot-jr510.img]
```

**What U-Boot does before MIND**, as words of the volume's header ask (`run-on-phone.sh` options):
- `--sd` powers and reads the microSD first. With `--stage` only the volume travels over USB. The wrapper explicitly probes the removable host and selects MMC 0 in JR510 U-Boot before sending the volume. A failed command aborts staging and requests stock fastboot. The [staged phone test](../../issues-done/100005-MOB-0059-poco-staged-sd.done) used the driver's default read-only mode and verified a sector-zero read. This option does not grant write access.
- `--usbhost`: USB host mode for an OTG adapter (`mind_usb phy host`, the charger's 5 V boost, `usb start`, `usb tree`), shown for 20 s. The phone has one USB-C port: with the adapter in it, the PC's fastboot link is gone until the cable is back, so this needs hands. `run-on-phone.sh --usbhost --swap` writes the partitions without restarting the phone: the maintainer swaps the cable for the adapter and restarts it, and the script waits for the phone to come back to the stock fastboot. When U-Boot has set the DWC2 up for the host role, it marks the node `mind,usb-host` in MIND's tree, and only then does MIND's init lend it to `usb_host` (100005-MOB-0040);
- `--usbtest` (`usbhost=2`): `mind_usbtest` tries the core's host settings one after another in one adapter swap (100005-MOB-0044). Part A has the keyboard alone in the adapter; then the boost is off for 30 s while the hub takes its place; part B has the hub with its devices. Each variant sets the UTMI+ width, TOutCal, full speed only and HFIR (`mind_dwc2_*`, through a hook `mind.patch` adds to U-Boot's DWC2 host driver), then shows `usb tree`, the devices' count, the charger's state and the core's registers. Part B's best variant runs again before MIND, which inherits its width. The core is single-point (GHWCFG2 bit 5): it has no split transactions, so a high-speed hub's full- and low-speed devices are reached only with the port at full speed;
- `--gadget N`: its own fastboot over the DWC2 gadget (product `jr510`, with the stock fastboot's IDs since 100005-MOB-0031) for N s, ended early by `fastboot continue`. Its console is read with `fastboot oem console`, and `fastboot oem run:<command>` runs a U-Boot command. It writes no disk (`CONFIG_FASTBOOT_FLASH` off). With a `vendor_boot_a` written once with `--gadget N`, `run-on-phone.sh SOURCE --stage` writes nothing at all: it sends the volume to U-Boot's fastboot buffer at 0xB0000000 (`fastboot stage`), names it in `mind_next`, and U-Boot checks and boots it from RAM.
- without `--usbhost` (every other boot): right before MIND, `mind_link_usb` sets the PHY up for the device role (`mind_usb phy gadget`, which leaves the core off the bus) and U-Boot marks the DWC2's node `mind,usb-gadget = <serial#>`. MIND's init then lends the controller to `usb_serial`, and the phone is a CDC-ACM serial device on the PC's cable, with the stock fastboot's IDs and its serial number: MIND Link's line (100005-DRV-0152). On WSL it is attached as the fastboot is, and shows as `/dev/ttyACM0`.

**The desktop and the touch panel (100005-MOB-0043).** `ramvol.py` puts `data/wm.conf` (`desktop = on`, `background = aquarium`) into the volume, so the shell starts `wm` once `autorun.msh` ends: with `--minutes 0` (no restart autorun) the phone comes up in `wm` with the aquarium; `--no-wm` leaves the file out, and a source with its own `data/wm.conf` keeps it. Before MIND, `mind_touch` opens ssi1's clocks and pins for `nvt_ts` (`mind_pre`, and before the card's `bootefi`). `--firmware` adds the panel's firmware from `proprietary/firmware/novatek/` (`scripts/firmware/nt36525b.py` puts it there from the stock `vendor_boot.img`), checked against its pins: that image holds Xiaomi's and Novatek's file and is for this phone alone, never published. Without it `nvt_ts` says the file is missing and touch stays off.

`mind_usb` (`files/board/jlq/jr510/mind_usb.c`) follows the stock kernel's `phy-jlq-dwc2.c`: PM6125 L15 at 3.3 V, the PHY's control and parameter words at 0x3450E2E0, the USB resets at top_crg 0x200 and the AHB clock gate, then the role's VBUS-valid override. The controller's node is disabled, and `mind_usb bind host|gadget` binds it to U-Boot's DWC2 host or gadget driver, which both match `snps,dwc2`. The boost is the charger's (SD7601 at I2C4 0x6b, or SGM4154x at 0x3b): R01 bit 5 on, 5.15 V and 1.2 A, read-modify-write only, through I2C4 driven by its registers. None of it is tried on the phone yet.

It holds `~/.local/share/mind-bench/poco/phone.lock`, attaches the phone to WSL only when it is its fastboot (`31ef:4ee0`, found by its IDs, or the busid in `MIND_POCO_BUSID`), checks `product frost`, `unlocked yes` and slot `a`, writes `vendor_boot_a` (and `boot_a` with `--uboot`), restarts the phone and waits for fastboot to come back. Exit 0: back in fastboot; 2: not back, hands needed. Each run is kept in `~/.local/share/mind-bench/poco/runs/`. It never writes another partition and never runs `set_active`.

## MIND's log back to LEG9 (100005-MOB-0031)

The phone has no serial line. Its stock tree reserves `ramoops` (0xE0000000, 4 MiB), which a warm reset keeps for Android's logs; MIND's log goes there as MIND-LOG 1, a text ring with a 64-byte header (`MIND-LOG`, version 1, the header's size, the ring's size, the bytes ever written, that count XOR the magic, the source, flags: 1 closed before a restart).

- **In the OS's tree** U-Boot splits the range: `/reserved-memory/mind-log@e0000000` (compatible `mind,log`, 3.75 MiB) for MIND's kernel, `uboot-log@e03c0000` (256 KiB) for its own block, both no-map.
- **`mind_log keep`**, just before `bootefi`, clears MIND's header (a run that writes nothing never shows an older run's lines) and writes U-Boot's block: its version, the volume's SHA-256, the reboot reason, its console as it stands. `mind_log show` runs at every start; `mind_log stage` puts both blocks' text (U-Boot's first) into the fastboot buffer; `mind_log clear` clears both headers.
- **`upload`** is added to U-Boot's fastboot (`mind.patch`): `fastboot get_staged FILE` reads `${fastboot_upload_size}` bytes from the buffer's start.
- **U-Boot's fastboot has the stock fastboot's USB IDs** (`31ef:4ee0`) and the phone's serial number (`androidboot.serialno` from the bootargs), so Windows sees the device it already shares with WSL; with its own IDs (`18d1:4ee0`) it was "Not shared" and needed an administrator's `usbipd bind`. `getvar product` (`jr510`, `frost`) tells the two apart.
- **The bulk OUT endpoint is 8** (`mind.patch`, `dwc2_udc_otg.c`): the JR510's DWC2 has 7 IN endpoints of 14 (GHWCFG4), and its stock fastboot reads on endpoint 8; on endpoint 2, U-Boot's default, every command failed at once.
- **`run-on-phone.sh SOURCE --log`** saves the earlier bytes in `previous-log.txt`. After the timed return it retrieves the retained log through U-Boot's fastboot. Only a structurally complete upload with a matching loader stamp that differs from the previous capture becomes `mind-log.txt`. The stamp covers the ISO payload, excluding its transfer header. Reusing the same volume gives the same digest. A match alone cannot identify a particular boot or show that the kernel ran. Check the kernel lines for the run's expected behavior.
- Other captures stay in `unverified-log.txt`. Read `log_status` in `run.json` for the result. Exit 3 means the requested log is missing or could not be attributed. Exit 2 means the return to fastboot failed. `--fetch-log` alone has no new volume to match. On a successful transfer it returns 0 and records `unbound_log`, without a `mind_log` result.
- MIND's own lines need its kernel to write the `mind,log` range (KRN's part, asked of it). Without it, the file holds U-Boot's block alone.
- `ramvol.py` refuses a custom autorun whose `reboot` lacks `requires: lifecycle`: the shell refuses the restart then, and the phone never comes back by itself (two runs of 2026-12-12/13 hung so).

**The way back to Android:** write the stock `boot.img` and `vendor_boot.img` of MIUI V13.0.17.0.RGFRUXM (MD5-checked from Xiaomi's CDN) to `boot_a` and `vendor_boot_a`. Nothing else is changed.

U-Boot is GPL-2.0: see THIRD_PARTY.md. Evidence holds per configuration (MC-12.1): a QEMU run says nothing about the phone's SPMI arbiter, SD host or bootloader.

## A single boot seed for a trusted USB Live session (100005-MOB-0049)

Use `run-on-phone.sh "$PWD" --stage --host-seed --log --minutes 1` with the matching JR510 U-Boot. The Linux bench generates 32 fresh bytes with Python's OS random source and transfers them via an anonymous memory file. The 72-byte packet is the eight bytes `MIND-R01`, the SHA-256 digest of the volume after the first sector, and those 32 bytes. Send it only over a trusted direct cable to the unlocked test phone. The bench, its privileged processes, the cable and U-Boot are trusted for this input. A party controlling the host or USB channel can know or replace the input. The digest binds the payload, without authenticating the sender.

U-Boot consumes the packet in `oem board:live-seed`, clears the transfer buffer and checks the digest against the next staged ISO. At the EFI device-tree fixup it supplies the bytes once as `/chosen/rng-seed` and wipes its pending copy. The existing MIND loader mixes this source and erases the property. No seed file is provisioned. A reboot needs a fresh transfer. The command does not supply entropy to an autonomous boot, provision credentials, make identity persistent or enable updates.

Host checks from this directory are `python3 -B test_live_seed.py` and `cc -Wall -Wextra -Werror live_seed_check.c -o /tmp/jr510-seed-check && /tmp/jr510-seed-check`. The firmware version query `oem board:trng-version` prints only the Arm TRNG service version result.

## POCO C40 WLAN firmware (100005-MOB-0045)

Use a local copy of Xiaomi's frost MIUI V13.0.17.0.RGFRUXM fastboot distribution and `mtype` from mtools.
Run from the repository root.

```sh
python3 scripts/firmware/jr510.py fetch /path/to/images/NON-HLOS.bin
python3 scripts/firmware/jr510.py check
```

The helper verifies the partition and both extracted files by size and SHA-256. Only the personal store
`proprietary/firmware/qcom/jr510/` gets the DSP and board data. Keep that store out of Git and all images.
On a written, mounted MIND boot volume, `scripts/proprietary.sh copy MOUNTPOINT` installs the personal store
under `data/firmware/`. This step copies the whole store. It is separate from USB Live staging.

The driver requires a scoped firmware endpoint for a survey. It checks the two files before starting W4 and
serves the 527 DSP blocks from one private copy. WLFW receives the board data only on the observed CAP tuple.
The helper neither starts MIND nor grants the driver hardware access. It never reads modem storage from a phone.

### MIND service diagnostics after WMI READY

The `wcn_wifi` service accepts one optional survey argument from init. These are service arguments, independent of U-Boot probe commands.
`MIND_POCO_WCN_STATION=1` is reserved for the AArch64 station build (100005-MOB-0065). Set it only with the matched driver and private input. A scan diagnostic takes priority and has no station endpoint. The station integration is under test. Ordinary builds keep the passive path.

For the station trial with a USB fallback, build with both `MIND_POCO_WCN_STATION=1` and `MIND_POCO_USB_NET=1`.
Unset `MIND_POCO_SCAN_BENCH` and `MIND_POCO_RATE_PROBE`.
Run `python3 tools/jr510_uboot/verify_touch_slot.py --require-usb VOLUME FULL_COMMIT`.
The check expects ABI 57 and the handoff 62 table of 73 images. Rebuild the EFI loader, kernel and all 67 required arm64 services together. A handoff 56 or 59 slot is refused.
It checks the selected source, signed files and build markers. Confirm the actual service and link on the phone separately.
A FullMAC boot without a saved country starts under `00`. At the Uzbekistan test site use `wifi country UZ`,
then `wifi country` and `wifi channels UZ`. Check the applied country and radio answer again after restart.
Do not copy another device's keys into the slot. Verify the cable route and Wi-Fi route separately before reporting remote access.

For a panel control on an enrolled SD slot, unset both `MIND_POCO_WCN_STATION` and `MIND_POCO_SCAN_BENCH`, set `MIND_POCO_USB_NET=1` and verify the signed release with `verify_touch_slot.py --panel-only`. The paired loader and image table stay the same. The default passive survey is restricted to Live. On the enrolled boot check that init clears the private input, no W4 runs, the physical display remains visible and Effector returns via USB. This control is specific to the enrolled handset.

For an enrolled A/B handset with a reviewed paired profile, `MIND_POCO_SCAN_BENCH=sd-power8` without a panel stop selects a single UZ channel 8 query. Check the first shell frame in the six seconds before W4, then compare physical output after W8. Only a confirmed vdev STOP enters modem-only service. No second radio launch or association follows, even on an empty power reply. Check for a modem error or exit before drawing conclusions from a dark panel. With DSI granted, compare the early and late `DSI POWER` samples with the external camera. The samples do not measure light. Compare `WAIT_MS` with the immediate release 14 measurement. The probe sleeps for 120 ms after the START reply and before the TPC request. Leave `MIND_POCO_WCN_STATION` unset and use `MIND_POCO_USB_NET=1` for results and recovery. Verify the signed release with `verify_touch_slot.py --sd-power`. Both slots must clear the reserved input. This path has no station endpoint and refuses Live.

To isolate loss of the physical display use the private B trial with
`MIND_POCO_SCAN_BENCH=sd-power8`, `MIND_POCO_USB_NET=1` and exactly one
of these `MIND_POCO_RATE_PROBE` values. Leave station, UZ comparison and
unit binding unset. The diagnostic stops before radio startup.

| Selector | Last required event |
|---|---|
| `panel-rpm-only` | Nine RPM acknowledgements |
| `panel-before-qrtr` | GLINK IPCRTR open on both ends, before receive intents |
| `panel-qrtr-hello` | Local HELLO sent and modem HELLO received, before service announcements |
| `panel-first-request` | First recognized modem request, no service reply |
| `panel-one-locator` | One locator reply handed to GLINK, before any file or storage service |
| `panel-after-locator` | Classify the next modem destination after one locator reply, without a second data reply |
| `panel-storage-pause` | After one locator reply, read the first storage request ID and sleep 4 s without dispatch, file access or a second data reply |
| `panel-storage-open` | After one locator reply, accept a single validated modem OPEN against the RAM snapshot and stop after its reply leaves GLINK TX. No allocation, file I/O or WLAN request |
| `panel-after-open` | Classify the first data request after the OPEN reply. No subsequent dispatch, data reply, allocation or I/O |
| `panel-before-io` | Keep locator and RAM storage metadata active. Stop before the first storage I/O envelope reaches the responder |
| `panel-one-io` | Stop after submitting one successful RAM I/O reply and draining local GLINK TX |
| `panel-two-io`, `panel-three-io`, `panel-four-io`, `panel-five-io` | Stop at the specified number of verified RAM transfers before file dispatch |
| `panel-before-tftp` | Keep locator and RAM storage active. Stop at the first TFTP request header before dispatch or acknowledgement |
| `panel-before-wlfw` | WLFW server discovered before its first request |

For `panel-before-io`, require `PANEL FIRST IO, NO DISPATCH` with
zero I/O and TFTP submissions. An earlier file request is inconclusive.
The stop uses the QMI envelope only, without decoding the I/O vectors.

For `panel-one-io`, require `PANEL ONE IO SENT`, one successful I/O
submission, no file replies, errors or clipping, and the WCN exit.
RAM WRITE=true means the modem provided data to the disposable
snapshot. False means the RAM service copied data to the shared
window. A drained local queue cannot establish delivery. An earlier
file request, a busy transmitter at dispatch or another data packet
before submission is inconclusive.

For two to five transfers, require `PANEL IO SENT=N`, exactly N
successful I/O submissions in the summary, no file replies, errors
or clipping, and WCN exit. The decimal RAM write mask uses bit 0
for the first request and bit N−1 for the last. Set means write
to the disposable snapshot. The same rejection rules apply to
every transfer. Only one storage reply may be pending at a time.

For `panel-before-tftp`, require `PANEL FIRST TFTP, NO DISPATCH`.
The flags report pending replies and GLINK transmit state. Reject a
malformed request or earlier WLFW discovery as inconclusive. The
request header alone does not establish that a file exists.

Each profile from `panel-before-io` through `panel-before-wlfw` prints a final `PANEL SERVICE TX` line on modem
loop exit. Count only local service replies submitted to GLINK. The
line can also appear after an error. Require the separate stop marker. `runs` retains the first 32 changes of class, including the
initial class. Totals count individual replies, including repeated
blocks. L is locator. O, C, I and A are storage open, close, I/O and
allocation. F, D and R are TFTP option, data and acknowledgement
replies. E covers service errors. `partial=true` signals an unclassified
packet, truncated sequence or saturated count. No packet contents or
peer identifiers are logged. The local queue cannot show delivery.

Check the exact stop marker, physical screen and USB recovery separately.
Do not count a timeout, a missing marker or a rejected profile as
evidence for a boundary. Use a fresh boot for each run. The modem must
reset before reuse. See the [paired POCO record](../../docs/boards/poco-c40-wifi.md).

`passive24` runs one survey. `passive24-repeat` requests three on one station. `passive24-tune=N` requests a single passive survey followed by
a firmware station start and stop on channel N. N must be 1, 6, 8 or 11 and a result must have been heard there in this run.
With `passive24-rx`, after the first scan, inspect at most 16 CE1 messages if the firmware advertises full RX reorder.
This diagnostic accepts only the 64-bit, non-offloaded in-order indication format. It neither recycles buffers nor
delivers frames. An empty queue or missing capability leaves data reception unverified.
With `passive24-peer`, select one heard WPA2-CCMP candidate after a single scan. The driver asks firmware to create and delete
a local peer on idle vdev zero. It checks one or two distinct HTT IDs for the same address and requires each ID to be removed
exactly once. The [phone check](../../issues-done/100005-MOB-0058-poco-peer.done) observed two. No channel start or station
join is requested in this mode. Other survey modes do not send peer commands.

Use a separate diagnostic boot with the matching init and loader. The normal launch does not select extended modes.
Channel tests request disabled hardware ACK. No survey mode sends probe, key, association or data commands.
After any transport failure restart from stock fastboot.

## One verified modem start before a Live ISO (100005-MOB-0041)

Add `--modem-handoff FILE` to `run-on-phone.sh "$PWD" --stage --host-seed --log --minutes 1`. Use the matching boot image. The file is the bench's 46,440,448-byte two-TA and modem pack from V13.0.17.0.RGFRUXM. It stays on the owner's machine. The host and the board check its SHA-256. Transfer it separately, outside the ISO. This mode does not deliver WLAN firmware, EFS, calibration data or credentials to MIND.

The board operation `oem board:live-modem` runs once, with the previous bootloader's memory reservations, before the Live seed. It uses read-only RPMB, verifies the modem through Soter, requires MBA status 0x3f and erases the transfer buffer. No active WCN probe may have taken the first transport session. The EFI fixup requires the matching staged ISO and adds the six JR510 windows for this boot. `mind,modem-authenticated-v1` records verifier success only. It is not a liveness check. The default boot adds no WCN windows. After a failure restart from stock fastboot.

After building, run `bash tools/jr510_uboot/check-wcn-handoff.sh "$work"` on the host. It reads the actual compiled board tree, exercises refusal paths and passes the resulting tree to MIND's Rust parser and driver checks.

For an independent U-Boot passive probe, the EFS argument of `mind_wcn passive24` accepts `none` (neither service), `mem` (MEMSHARE only), `blank` (zeroed RMTFS only), or `snapshot` (private RAM copy at the usual offset, RMTFS only). Use the verified WLAN pack and a fresh reset per experiment. The snapshot variant requires a locally checked private pack of exactly 0x3b00000 bytes for this handset. Append only the two 3 MiB images in fs1, fs2 order at offset 0x3500000. The diagnostic checks the storage request layout, peer, open clients and every sector range before handling a request. Keep the pack out of the repository and system images. Never start MIND after a probe in the same boot.

### JR510 driver bench only (100005-MOB-0045)

On this branch only, set `MIND_W7_BENCH=1` for build.sh to link the driver’s Rust W7 code into the physical phone probe. The pinned nightly needs rust-src and the AArch64 bare-metal target. The separate object reserves U-Boot’s x18, including in core. The build inspects the object and checks the resulting image hash. Leave this variable unset for the ordinary build.

Use the same one-shot `passive24` USB diagnostic with the private snapshot, read-only RPMB and no association. Use `mind_wcn rpm-rust` instead of `rpm-vote` for the nine active W4 requests. Run once after a fresh reset. Continue only on a zero result. C owns W5 and W6. Rust uses the reserved 324 KiB pool for the HTC, WMI and HTT exchanges and reports only aggregate counts and error codes. The board adapter handles U-Boot cache operations. Reset immediately after the probe. This exercises neither init’s grants nor the MIND process and cannot establish network readiness.

For the W5/W6 comparison on the same bench, do not run the C modem service. After the W4 check and verified modem start use `mind_wcn modem-rust` once with the same 59 MiB private snapshot staging layout. This runs the service loop taken from `wcn_wifi/src/main.rs` by `bench-loop.py`. The adapter replaces OS access, timing and log calls, ends on scan completion or failure and imposes a separate deadline. The cache, scratch copy, transfer window and copy engines are disjoint. This probe uses only the two RAM modem volumes, verifies both WLAN firmware hashes, prints no WLAN address, SSID, BSSID or modem data, then requires a reset. The driver has no authorization to join or transmit client traffic in this mode.

### One passive radio survey in Live MIND (100005-KRN-0383)

With handoff 52 and matching U-Boot, add `--wcn-input DIR` to the timed `--modem-handoff` invocation above. Keep the PC cable and the trusted bench. In a temporary private directory in RAM supply the paired phone's exact `modem_fs1` then `modem_fs2` snapshots concatenated as `modem-pair.bin` (two 3 MiB volumes, file mode 0600), plus the two verified WLAN files named above. Never put this directory in a checkout or on a boot volume. Remove the temporary directory after the run. The bench is responsible for pairing the volumes to this handset.

A second USB transfer stages 10 MiB without touching the Live image. The first 6 MiB are modem state. The final 4 MiB are the DSP, the board file and zero padding. The driver checks both digests before writing registers. Without private input there is no radio startup. After a failure reset to stock fastboot. A successful scan does not establish a connection.

### Bounded rescan bench (100005-MOB-0050)

On the integration bench branch only, build with `MIND_POCO_SCAN_BENCH=1 ARCH=aarch64 bash 02_build.sh --poco-bench` for three passive surveys per verified Live start. The ordinary build requests one. The extra requests reuse the same virtual station and DMA grant. Capture the live service log over MIND Link after 20 seconds. Do not use this bench as a landing candidate.

## POCO USB Ethernet bench (100005-MOB-0060)

Build the agent branch with `MIND_POCO_USB_NET=1 ARCH=aarch64 ./02_build.sh --poco-bench`.
Use the private volume directory `code_handoff/poco-bench/` as SOURCE.
On the JR510 device handoff this dedicates the ACM to net.wit instead of the Link
service for the entire boot. Omit the variable to restore Link. Use a staged Live
boot with a pinned token-none endpoint. No phone flash or host forwarding rules
are needed. Use a single phone per process.

On the Linux bench, install the development headers for libslirp 4.7 and zlib.
Build `cc -std=c11 -O2 tools/jr510_uboot/usb-net.c $(pkg-config --cflags --libs slirp zlib) -o /tmp/poco-net`.
After checking the port, USB identity 31ef:4ee0 and product MIND Core link,
run `/tmp/poco-net /dev/ttyACM0` as the unprivileged user with access to that port.
The process ends on detach. Never run it on the normal serial Link image.

Version 1 wraps one Ethernet frame (14–1514 bytes) between 7e flags with byte 01
before the frame and little-endian IEEE CRC-32 over both after it. Escape 7e and
7d with 7d followed by the byte XOR 20. Discard malformed records until a new flag.
The host admits the bench MAC 02:4d:43:50:4f:01, DHCP, gateway ARP and TCP from
10.0.2.15 to 37.140.216.52 port 443. DNS and host loopback forwarding are disabled.
The handset checks TLS and the agent policy. This test measures wired transport only.
The POCO has no usable RTC at this stage. With all three options `--stage --host-seed
--effector-config FILE` the generated startup script initializes the volatile clock
from the trusted host UTC at build time. It lags by staging time. Use immediately,
never reuse this volume as a persistent clock source or as evidence of release freshness.

Run the Rust framing tests with `rustc --edition=2021 --test tests/poco_usb_net_host.rs -o /tmp/poco-frame && /tmp/poco-frame`.
Build the host filter test with the same compiler flags as the helper using
`tests/poco_usb_filter_host.c` as the source, then run the resulting executable.

## Removable trial bench (100005-MOB-0061)

The default loader remains read-only. `build.sh --sd-trial --out /path/to/private/trial`
selects the separate pinned FAT and MMC writer. Its build checks the compiled tree for
the single removable controller, without eMMC, fastboot flash or UMS. Use only with
a dedicated removable MIND test card on a trusted bench. Keep the stock Android B
slot and data partitions out of the test.

Use `sd_releases.py OUT ENDPOINT BASE CANDIDATE` with two clean ARM64 USB network
build directories from [the private POCO bench](../../docs/boards/poco-c40-bench.md).
Keep their markers, clear the build options and use only the built-in test keys.
It creates an image, loader, signed test releases 1 and 2 and
a catalog containing only the key file, channel and timestamp. No media is written.
The test keys are public development fixtures. The owner selects installation with
`--allow-install` when creating a disposable card for the specific trial.
The card normally permits only update checks. Use `--allow-reboot` only
when the owner wants standalone Effector restarts on that test card.
This choice is independent of `--allow-install`. An installation restarts
into its trial without granting a separate restart command.

On an existing card, check `effector policy show` at the handset. The local
owner can enter `effector policy allow reboot on` and confirm with Y.
Remove that rule with `effector policy deny reboot on`. The next heartbeat
reports the change. A missing `reboot_allowed` field has the same effect
as false. The USB network relay carries Effector traffic and supplies no
owner console. Slot updates leave the policy on the data volume alone.

On the paired POCO C40 with the key menu from `02faa709c`, the owner can
also change this single rule with the side keys (100005-MOB-0062).

1. Hold Power for two seconds and release. Starting at `wm`, press
   Volume Down three times for `Allow Effector reboot`, or four times
   for `Deny Effector reboot`. Check the label before selecting.
2. Tap Power. Check for `ALLOW REMOTE REBOOTS?` or `DENY REMOTE REBOOTS?`.
   Hold Power for two seconds and release to confirm. Either volume key
   cancels confirmation. The menu times out after 30 seconds of inactivity.
3. Check the gateway's reply and the next Effector heartbeat. Saving a
   rule does not itself restart the phone. If the gateway did not reload,
   the stored change takes effect when it next reads the policy.

These entries require an existing valid policy with the agent enabled.
The local menu calls the same policy editor as the console. It does not
alter the update allowance or grant a remote caller the right to confirm.

The generated script restarts in 20
minutes, so do not start an installation near that deadline.
Use `--check-catalog OUT/catalog` with the staged Live USB command for a discovery
test. The owner provides the catalog locally. Only the command and report travel
via Effector in this test.

The trial handoff uses a 76-byte SD session record (magic MIND-S01, root loader
SHA-256, 32 fresh random bytes and a big-endian UTC second). The host supplies
time and entropy anew before each boot, including after a trial reset. These
inputs never go in the image. U-Boot checks the root loader, arms the return
to fastboot and publishes UTC only for this boot's USB device. The MIND loader
still verifies the boot manifest. This is a tethered bench, without autonomous
wireless startup or a battery-backed clock.

With the phone attached in stock fastboot A, run `run-on-phone.sh . --card-inspect`
to check the first 64 sectors. The wrapper uses the bench lock and checks both
fastboot products. It reads the MBR and FAT16 label and returns to stock fastboot.
This does not establish the absence of user files. For a prepared trial loader
and already provisioned card, `run-on-phone.sh . --card-boot OUT/root.efi` sends
the one-time session. Neither option flashes or provisions a disk. On the card
boot MIND and its loader can write to the removable disk.

For a known dedicated MIND test volume, `--card-snapshot BEFORE` saves the MBR
prefix and the first partition only. The rest of this private file is sparse
padding, never a whole-disk backup. Compare with the expected factory FAT, check
the filesystem, preserve local files and verify the candidate independently.
`--card-compare IMG` reads the full first partition without changing it.
On the separate write-enabled loader only, `--card-provision BEFORE AFTER SHA256`
checks the full candidate digest, layout and existing FAT against the snapshot.
It writes differing FAT blocks in reverse order, reads back every write, rescans
and compares the partition. It never writes the MBR, log or store. This bench
operation is not atomic. Keep the snapshot until after final confirmation and
do not disconnect power. The update being tested uses the signed server bundle
and the inactive slot, not a second provisioning operation.

For the USB network build add `--card-relay /absolute/path/to/poco-net`
to the monitored `--card-boot` command. The wrapper reads the JR510 serial
in U-Boot, uses an unprivileged relay with dialout access and matches the
ACM product, USB IDs and that serial on every attempt. It waits at most
120 seconds for the first port and 15 seconds for a replacement, with at
most five relay starts per session. Inspect each run's private relay.log.
A restart drops the TCP session. The agent decides whether it can resume
the operation. This option never queues updates or repeats commands.

On the dedicated card, `--card-stay` with `--card-boot` removes only the exact
generated 20-minute timer and rechecks the root after a rescan. An absent or
different autorun is refused. Use this once after verifying a successful timed
run. Future boots omit the option. Use a long-running host relay if the session
should outlast the wrapper's supervision budget. Reset still requires a fresh
trusted host handoff.

For an already attached session outside the timed wrapper, the unprivileged
operator with access to the port can run `python3 -IB sd_relay.py /path/to/poco-net 0`
with the verified handset serial on standard input. Zero keeps only the present
session alive. A missing port still ends supervision after the reconnect grace
period. A second supervisor must not compete for the same port.

The local catalog built by sd_releases.py is a fixed discovery fixture for
release 2. It does not track server uploads. Once a later bundle is installed,
the older timestamp must be rejected. Check the completed update operation,
the current slot and the new agent log. Supply fresh signed metadata when
testing discovery again. Never lower the timestamp floor.

## Enrolled microSD boot on the POCO C40 (100005-MOB-0063)

This explicit profile is for the dedicated 100005-MOB-0061 test card and the
matching MIND init. The stock loader still starts Android slot A. The MIND
slots on the removable card have their own trial records and signed EFI
loaders. The optional profile keeps the existing U-Boot and SD trial builds
separate. It requires the 161280-byte root loader with SHA-256
`1b6b801ad3287f7e6c30a715c63994aca954dafa8b0cbb3a984495e5be74cad6`.
Changing this root requires a reviewed profile change.

1. Check both MIND slots, the recovery path and an existing `system/` on the
   dedicated card. Both slots need the matching init for unattended restarts.
   An older fallback can boot but requests fastboot on its next software
   restart. If the generated timer remains, remove it once with the earlier
   wired `--card-boot` and `--card-stay` procedure before changing U-Boot.
   Keep the bench `vendor_boot_a` with its diagnostic gadget
   window and the previous checked `boot_a` image for recovery.
2. Build with `build.sh --sd-autoboot ROOT.EFI --work WORK --out OUT` in
   this directory. Verify the pinned binary before using the separate image
   in `boot_a` on the authorized test handset. The enrollment wrapper
   changes only the card. It starts in stock fastboot with this U-Boot
   already installed. Do not reboot first. The wrapper starts the phone
   and waits for the product to change from `frost` to `jr510`.
3. On a trusted isolated USB connection use
   `run-on-phone.sh . --card-enroll ROOT.EFI`. On the first start a matching
   card without the private directory opens the diagnostic window. The host
   sends `MIND-A01`, the 32-byte root hash, 32 fresh OS random bytes and
   Unix UTC as BE32 in a single 76-byte packet via an anonymous file.
   U-Boot checks the root, creates `/system/bootrng`, writes a private
   80-byte record named `seed` and checks its readback. The command returns
   to stock fastboot. Repeated enrollment, a malformed record or incomplete
   setup require operator recovery. Keep an enrolled card private. Never
   clone it or restore a snapshot of the seed.
4. Only after the wrapper succeeds and returns to `frost`, use a plain
   `fastboot reboot` with no further host handoff. Release Power promptly.
   Volume Down in the first three seconds requests
   stock fastboot. Holding Power at the end of the countdown selects
   diagnostics. Without a button, U-Boot checks the board, partition and
   loader, rotates the seed with separately labelled SHA-256 outputs and
   reads back the next record before using this boot's output. A failure
   refuses the start. A successful independent start leaves the fastboot
   reason untouched. The checked EFI tree carries an empty
   `/chosen/mind,sd-autoboot`, the single-use `rng-seed`, and optionally
   `mind,pmic-utc` (BE32). Only a matching init can restart independently.
   A USB network build still needs the relay for network access.

Check for `MIND SD: loader pinned, seed renewed, PMIC UTC ready` and
`[RTC] VOLATILE CLOCK FROM JR510 PMIC AT SD BOOT`. If U-Boot reports UTC
unavailable, a local boot can still work. Check the clock independently
before testing updates. Request a normal MIND restart and check that the
next boot reaches its expected A/B slot without a host command. Test USB
networking separately using the standalone relay above. If the restart
outlasts the relay's 15-second reconnect window and the supervisor exits,
restart just that supervisor with the verified serial. Never repeat
enrollment to recover a network connection.

The PM6125 clock is sampled read-only. The counter path follows the
[PM6125 device tree](https://github.com/torvalds/linux/blob/master/arch/arm64/boot/dts/qcom/pm6125.dtsi#L128-L133)
and [PM8941 RTC register map](https://github.com/torvalds/linux/blob/master/drivers/rtc/rtc-pm8xxx.c#L503-L511).
The record carries a PMIC reading and its corresponding host UTC.
Subsequent starts advance UTC by the elapsed seconds. A read error leaves
the previous calibration intact and passes no UTC. A disabled, stopped,
regressing or overflowing counter invalidates calibration. Check the result
against an independent clock on hardware. This estimate includes transfer
and boot delays. The record checksum detects damage. It cannot authenticate
a modified card or prevent physical rollback. A successful readback does
not establish durability through power loss.

Host checks require Python, a C compiler with OpenSSL development headers
and Rust. Run `python3 -B -m unittest discover -s tools/jr510_uboot` from
the repository root. Hardware enrollment, two restarts, recovery and trial
fallback remain separate acceptance checks.

Use `bash tools/jr510_uboot/check-sd-autoboot.sh WORK` on the enrolled
build's work directory to exercise the generated board DTB and MIND's
device parser. A local start needs the removable SD host and at least
one 512-byte slot record. The EFI loader validates the records and slots.
USB PHY readiness and a valid serial number enable the gadget independently
of cable presence. A failed PHY setup leaves USB disabled for this boot.
The U-Boot error path requests stock fastboot if the PMIC allows that
return. A fatal stop inside EFI after both slots fail, or a hard hang,
can still require Power and Volume Down.

## Enrolled SD with BOE touch (100005-MOB-0066)

This profile keeps the enrolled loader, rotating seed, USB link and A/B boot of
MOB-0063. It needs a matching slot with the JR510 SSI1, GPIO and Novatek init
support. It has no WCN handoff. The build and image contain no panel firmware.

1. Use `build.sh --sd-touch ROOT.EFI --work WORK --out OUT` with separate
   directories and the same pinned EFI. The checked U-Boot SHA-256 is
   `2b9f1dd84f51537f708afb2b3bb697c02d242e6121b659f6f127b5e1fc16cdc7`.
2. Prepare both files using `scripts/firmware/nt36525b.py` on the owner's
   host. Keep them in the private store. The BOE panel uses the LV file.
   Both must be 118784 bytes each and match the two release digests.
3. With stock fastboot on the designated enrolled phone and the matching
   image already in boot_a, leave the phone in stock fastboot. Run
   `tools/jr510_uboot/run-on-phone.sh . --card-touch "$PWD/proprietary/firmware/novatek"`.
   This command checks the source and USB identity before restarting. The
   missing files open a 90-second window on JR510. The host stages the pair
   in RAM and requests `oem board:touch-files` followed by `fastboot continue`.
   This operation creates missing files under `/data/firmware/novatek/` on
   the existing card and checks both by reading them back. It has no shell,
   upload or general write command. It never reads the card into the host.
4. With both verified files present, subsequent starts skip the USB window.
   Keep using the usual relay for the wired MIND link if needed. Missing or
   damaged firmware leaves touch disabled and still permits ordinary SD boot.
   The writer refuses a conflicting existing file. Correct it separately on
   the owner's private card. Do not re-enroll. Volume Down during the first
   three seconds or Power at the end selects stock fastboot in this profile.

Run `python3 -B tools/jr510_uboot/test_sd_touch.py` to check the installer
and simulated USB sessions. The model does not exercise physical I/O or
confirm which panel is attached.

## Owner-bound WCN input on enrolled microSD (100005-MOB-0064)

Use this experimental build only with a reviewed MIND slot which can
consume and clear KRN-0383's private 10 MiB window. The profile prepares
inputs. It does not configure a station, connect to a network or enroll
a card. The ordinary SD boot and the release file installer are separate
builds. Never put EFS, an internal storage dump, a serial number or Wi-Fi
credentials on the card or into an OS image.

The owner supplies a trusted local SHA256SUMS for the paired phone's GPT
and modem volumes. Only the lines for the 8704-byte primary GPT snapshot
and the two 3145728-byte modem partitions are used. The helper does not
open any modem data. Feed the matching serial from a verified private
source on stdin. Use mode 0600 for inputs and 0700 for directories,
outside every checkout. Use fresh output and build directories. For
example, with the owner-only variables already set, run

```sh
umask 077
python3 -IB tools/jr510_uboot/radio_pin.py pin "$SUMS" "$BINDING" < "$SERIAL_FILE"
tools/jr510_uboot/build.sh --sd-wcn "$ROOT_EFI" --radio-pin "$BINDING" --work "$WORK" --out "$PRIVATE_OUTPUT"
```

Only the unbound template digest is printed. The personalized output
contains derived commitments, which can help identify the phone. Keep
both output files and the pin private. A commitment cannot authenticate
a modified bootloader, a substituted backup or its owner.

The three release artifacts under `/data/firmware/qcom/jr510/` on the
written test card come from Xiaomi frost V13.0.17.0.RGFRUXM. Use the
same two-TA and modem pack as `--modem-handoff`, named `modem.pil`, plus
the two files from `scripts/firmware/jr510.py`. Install these separately,
never in the image. A missing or changed input leaves radio unavailable.
The sequence checks the enrolled loader, rotates and verifies the seed,
then checks all three release digests before considering the eMMC pair.
The handset serial and primary GPT must match before either private
partition is read. PIO uses the already configured eMMC host, leaves
the SD controller and pinmux alone, and restores the argument, block,
transfer and interrupt-enable registers. It acknowledges interrupts.
A transfer error can reset the host command and data lines. Bootloader
diagnostic USB commands and the general internal reader are absent.

The separate Soter authentication stage still uses its read-only RPMB
service, including temporary partition access changes, a read request
frame and restoration. It does not authorize a storage or key write.
A failed modem start requires reset. The USB link remains optional.
Volume Down within three seconds or Power at the end selects stock
fastboot. No physical readiness, persistence or network claim follows
from the synthetic tests.

Run `python3 -B tools/jr510_uboot/test_sd_radio.py` with a C compiler,
OpenSSL, zlib and sanitizers. Use `check-sd-autoboot.sh WORK` and
`check-wcn-handoff.sh WORK` for the compiled DTB tests.

## Release file installer on the touch SD (100005-MOB-0067)

This separate build is for the owner of the already personalized test
card after BOE touch installation. It omits the WCN, TEE and eMMC modules.
The only new operation accepts three fixed Xiaomi frost V13.0.17.0
release files. It sends no user data or internal partition.

Prepare the owner's `proprietary/firmware/qcom/jr510/` directory before
the session. Keep the existing `--modem-handoff` file there under the
name `modem.pil` (46440448 bytes). Place `wlanmdsp.mbn` (4041588 bytes)
and `bdwlan.bin` (26328 bytes) there using `scripts/firmware/jr510.py`.
The helper and phone check all three release hashes. Keep the files
outside version control and outside every image.

Build with `tools/jr510_uboot/build.sh --sd-radio-install ROOT.EFI --work WORK --out OUT`.
With that image already installed on the selected test phone's boot_a,
leave the phone in stock fastboot and run the following from the owner's host

```sh
tools/jr510_uboot/run-on-phone.sh . --card-radio-files "$PWD/proprietary/firmware/qcom/jr510"
```

The wrapper takes the shared lock, verifies the only USB serial, checks
the product and restarts the phone. U-Boot offers a 180-second window
only if verified touch files and the enrolled SD are present and a
release file is missing. The dedicated 50520064-byte packet uses zero
padding to 8192-byte cluster boundaries. `oem board:radio-files` accepts
it once. Before creating any directory or file, U-Boot compares the
FAT16 copies, checks geometry, space and the enrolled record, and checks
existing files by digest. It requires 6167 free clusters for a complete
set plus 16 for directory growth and headroom. It writes only missing
files under `/data/firmware/qcom/jr510/` and verifies the result from the
card before acknowledging the operation. `fastboot continue` starts the
ordinary enrolled touch profile. When all three files already exist
the transfer is skipped. This skip does not validate their digests.

A short transfer, insufficient space, conflicting existing files or a
changed enrollment refuses installation. FAT writes are not transactional.
Do not remove power or the card mid-transfer. A partial existing file
requires separate local correction. A successful transfer establishes
neither radio operation nor power-loss durability. Manual recovery is
unchanged from the touch profile.

## POCO C40 paired boot with the BOE backlight (100005-MOB-0070)

On the enrolled BOE handset only, use `--sd-wcn-touch-dsi ROOT.EFI --radio-pin FILE` with fresh, private `--work` and `--out` directories. Follow the owner-bound WCN steps above. Both SD slots must handle private input cleanup. The activation path requires the panel files and the 80 MHz SSI1 setup. The extra DSI node starts disabled. U-Boot checks its register range and the stock command configuration, then sends FF 10, FB 01 and 51 04 00 to restore half brightness. It changes no display timings. A stalled FIFO leaves the node disabled and does not prevent local or USB boot. A malformed board tree refuses the handoff.

Run `bash tools/jr510_uboot/check-sd-autoboot.sh WORK` on this build. Check the camera separately from the shell log. Check a short press outside the menu (dark), a two-second hold (lit, menu), a tap (wm), then exit and reopen. Record brightness, touch and the USB relay independently. A drained FIFO alone says nothing about emitted light. Keep the verified touch-only loader available for recovery through stock FASTBOOT.

## POCO C40 paired boot with the SC7A20 (100005-MOB-0046)

For the same enrolled handset and both cleanup-capable slots, select
`--sd-wcn-touch-dsi-accel ROOT.EFI --radio-pin FILE` with fresh private
`--work` and `--out` directories. Keep the radio profile's paired inputs
private. The verified touch bus is a prerequisite. U-Boot checks the hub
load window, opens I2C5 with the measured 66,666,667 Hz input, checks the
clock and pin registers, verifies the controller and reads only WHO_AM_I
from address 0x18. A missing sensor or timeout leaves the bus disabled.
The sensor does not have to answer for the phone to boot. The driver
configures measurement mode.

The presentation profile uses the board-specific compatible
`jlq,jr510-i2c5` on `/i2c@34100000` for init to recognize the prepared
bus. The node has one 4 KiB range, no interrupt and the input clock.
The driver argument remains `snps,designware-i2c`. No extra page is lent
for clocks or pins. Run `check-sd-autoboot.sh WORK` to exercise the tree,
the I2C5 probe and its failure paths. Check physical auto-rotation separately.
### Touch typing on the POCO presentation bench (100005-MOB-0071)

The opt-in presentation build shows **KBD** near the bottom right. Tap it to type in the focused window. On an empty desktop it also opens Run. Tap **Hide** to dismiss the keyboard without submitting, then **KBD** to continue. Use **RU** or **EN** to change languages, **123** for digits and symbols, **Top** or **Base** to move the panel, and Enter to confirm. In the programs menu, ↑ and ↓ select a row, → enters a group and ← returns. The four direction keys also work in a focused program. Shift applies to one letter. On the symbol page it switches symbol sets.

The touch-test Cargo feature on wm enables the same controls for the virtual display fixture only. Release images omit this feature. APP owns the general touch mode and automatic field activation. No keyboard is offered before wm starts.

## External power on the paired BOE and SC7A20 phone (100005-MOB-0072)

The `--sd-wcn-touch-dsi-accel` boot image reads the PM6125 Gen2 events before starting a card session. A cable start after PS_HOLD or long Power opens a battery screen. The paired profile alone uses the tested panel registers. A normal restart with USB (PON 41 hex), recovery request or unknown startup proceeds through the existing path. See the [measurements and limits](../../hwdocs/pm6125-frost.md).

The battery symbol shows the gauge's percent. A question mark means no reading. The bolt reports external power. No setting on the charger or battery pack is changed. The panel blanks after eight seconds. Tap Power for another reading, or hold it for two seconds and release to boot. An already held key must be released first. Volume Down requests stock fastboot. When unplugged for 600 ms, the loader checks for released keys, verifies the PS_HOLD action and requests SYSTEM_OFF. On failure the phone stays in the indicator loop with manual startup available. The timer's event stream wakes WFE while waiting. The loader does not enter system suspend.

Use the paired build and recovery procedure above. Test with `python3 -m unittest discover -s tools/jr510_uboot` and `bash tools/jr510_uboot/check-sd-autoboot.sh WORK`. The model checks the observed starts, key timing, PS_HOLD errors, cable bounce, the gauge reads and pixel bounds. Check the actual display, input, power loss, recovery and gauge on the handset separately.

## Automatic OTG at boot on the enrolled POCO C40 (100005-MOB-0074)

Only the paired BOE and SC7A20 profile has this experimental choice. The
role stays fixed for the session. The usual PC cable boot selects the
Ethernet gadget. Battery-only charging and Volume Down recovery come first.

With the phone off, connect a passive OTG adapter and a keyboard or mouse.
Start the phone normally. No volume key is needed. The loader samples
GPIO61 for 200 ms and checks the PMIC cable state, SD7601AD2 identity,
power status and faults. A changing ID prevents a role grant. It only
marks the host after verifying the PHY and boost. A refused request leaves
USB unavailable for that boot. Look for the role in the MIND SD line.

Keep the adapter in the phone during the test. Change devices on its
downstream side. Test the direct keyboard and mouse separately, then both
on an unpowered hub. Check typing, simultaneous motion and clicks, unplug,
and a fresh attach. Record the hub and device speeds. Avoid a hub that
feeds the phone. Shut down on battery and remove the adapter before
returning to the PC cable. Runtime source shutdown on role change and
resuming the gadget without a reboot are still open. Do not perform a
pending agent update in host mode.

Run `python3 -B test_sd_paired.py` for the power model and
`check-sd-autoboot.sh WORK` for the compiled tree and MIND parser.
A passing host model cannot establish electrical behaviour on the phone.

## Updating an enrolled POCO through Effector (100005-MOB-0081)

Use this path for a phone that already has the paired SD loader, a confirmed
MIND A/B slot, a working Effector connection and the owner's maintenance,
remote-update, log ring and update apply permissions. The command operates
only on the enrolled MIND endpoint. Neither entering FASTBOOT nor writing
boot_a is part of a slot update. Initial enrollment and replacing U-Boot
are separate procedures.

Prepare the signed stable ARM64 ZIP with `scripts/release.py bundle` from
the phone build, keeping USB networking in init. First check that exact
build with its slot verifier and trial/fallback tests. A Wi-Fi build also
needs the phone's existing private radio provisioning. Never send that
provisioning or an agent configuration in the ZIP. The test root keys are
public and suitable only for the development bench.

Run this from the checkout. Set VERSION, BUNDLE, POCO_AGENT, ACTIVE_SLOT
(A or B) and API_KEY_FILE (your private 0600 file outside the worktree).
The default action checks the bundle locally. Only --apply requests an upgrade.
Keep the signed `timestamps/stable` from the preceding release in the
publication tree alongside its key chain before running `release.publish`.
An empty tree restarts the counter at 1, even with a new release number.
When the updater's boot log reports a saved stable counter, the client
rejects a lower one before sending the ZIP and again on the route recheck.
The saved USB receipt can supply that boot line. A missing line leaves
the handset to enforce its own counter. Offline checks have no phone log.

Before uploading it compares the ZIP size with Effector's available_bytes.
An unavailable counter or insufficient space stops the update before upload.
The server may still refuse a concurrent write with HTTP 507. Inspect storage
before retrying. This tool never deletes artifacts. Resuming a submitted
operation needs no free space check and never uploads the bundle again.

```sh
tool=tools/jr510_uboot/effector_update.py
python3 -B "$tool" "$BUNDLE" --version "$VERSION"
python3 -B "$tool" "$BUNDLE" --version "$VERSION" --agent "$POCO_AGENT" \
  --key "$API_KEY_FILE" --from-slot "$ACTIVE_SLOT" --apply
```

To check an enrolled phone before building the next release, omit the ZIP.
Supply the proposed version, the current slot and a path. The command
requests a fresh ring through Effector, without uploading a bundle or
submitting an update. It does not reserve a route or check future storage.

```sh
python3 -B "$tool" --preflight --via usb --version "$VERSION" \
  --agent "$POCO_AGENT" --key "$API_KEY_FILE" --from-slot "$ACTIVE_SLOT"
```

With either explicit path, the tool checks the boot, route and source slot
again after upload, even if every heartbeat arrived. A lost lease, disabled
card or changed link invalidates earlier route evidence. A new selection
must follow the recovery. A refusal after upload leaves the artifact on
the server. No update request follows that refusal.

If the source ring fails with `io` or `journal`, the tool requests one
health check on the same idle boot. The same check runs once after a
matching `update_agent` failure with either code when this client saw
the job queued on that boot. A resumed job has no such context. The
tool keeps the original failure and never resends the update. For
`RECOVERY/WriteNew/Io`, check the card and preserve both journal files
before trying to change slots.

The tool names the failed step without copying the agent's status
text. For example,
`REWRITE/OpenNew/NotFound` and `REWRITE/OpenNew/Io` differ in the
reported error. `RECOVERY/Journal(Conflict)` means that the previous
history did not match. Preserve both histories and inspect locally.
A diagnostic is never permission to resume an upload. Even a healthy answer leaves
the failed check unresolved. The tool never restarts the phone to recover.

After a verified upload with `--via wifi`, an idle handset can miss a
heartbeat. The tool allows 75 seconds for a readiness check, polling at
three-second intervals. After a delay it rechecks the route and confirmed
slot from a fresh journal on the same boot. A busy agent, active operation,
changed boot or invalid journal stops submission. This never repeats the
upload or the update request.

For a wired trial keep the paired USB Ethernet relay supervised across
disconnect and USB enumeration. On WSL reattach the selected port after
the reboot and verify the MIND product and the enrolled serial before
opening the new tty. The verified cable path still needs the PC's connection
to the Effector server. For a wireless run first check that the same agent
answers with the cable unplugged. The server's HTTPS label alone cannot
identify the handset interface.

The old agent can miss heartbeats while writing the inactive slot. Track
the operation until its reply after reboot. If the operator client stops,
use the same arguments, including the original slot, with
`--resume OPERATION_ID` in place of `--apply`. If necessary recover
the ID from the server's operation list. Resume reads the existing result
and requests a fresh ring log. It cannot install a second time. A missing
boot record leaves verification incomplete. Inspect the journal before
considering another update. The trial heartbeat deadline on the enrolled
bench is 600 seconds.

After `--apply` or `--resume` confirms a trial, keep the ID printed as
`Confirmed boot ring operation` in the private bench log. It refers to
the collection after the reboot. The update operation ID printed by
`Following` is used only to resume tracking that update.

If the initial slot messages have rolled out of the live ring during a long
USB session, add `--boot-ring OPERATION_ID` to `--apply --via usb` or
`--preflight --via usb`. Give the
completed Effector ring collection from the same confirmed trial boot.
The tool checks both artifacts against their server receipts, matches the
persistent boot ID to the endpoint, and requires the preceding version,
confirmation and fallback. A fresh USB link-up and card 0 selection must
both appear in the current ring. No previous route is carried forward.
A changed boot ID, a conflicting slot record or a missing artifact stops
the operation. Wi-Fi and post-update confirmation still require live evidence.

### Keep the cable connected across a POCO update

On a Linux host with libslirp 4.7 and zlib development files, run this
once in a private directory. Use an unprivileged account that can open
the phone's ACM port. The serial file contains the paired USB serial on
one line. Keep it outside the checkout.

```sh
src=tools/jr510_uboot
cc -std=c11 -O2 "$src/usb-net.c" $(pkg-config --cflags --libs slirp zlib) -o "$PRIVATE/poco-net"
python3 -B "$src/sd_relay.py" "$PRIVATE/poco-net" 0 < "$PRIVATE/serial"
```

On WSL, add `--wsl-busid "$BUSID"` to the Python command for the
previously shared USB port. The helper uses `usbipd.exe state` and
requests attachment only for the specified port and Windows device ID
including the serial. It never shares a port or detaches another client.
Before starting the relay it checks the exact Linux serial and the MIND
product name as well as the vendor and product IDs. FASTBOOT may have
the same numeric IDs. It is never used for the Ethernet relay.

Leave this process in the foreground while running the updater in
another terminal. The relay forwards DHCP, gateway ARP and HTTPS to the
bench server's fixed address. TLS terminates on the phone. No API key
is needed by the relay. A zero duration keeps the current session alive.
After disconnect the supervisor waits up to 120 seconds for a matching
phone (145 with WSL reattachment). Five consecutive failed or short
runs stop retries. A relay exiting successfully after at least 60 seconds
resets this counter. That threshold measures local process lifetime only.
The requested session deadline and device identity checks still apply.
After a long absence restart it, then resume the existing server
operation if still pending. Only one relay should own the port.

For a Windows-owned COM port under WSL use the same unprivileged
binary with the following supervisor. Set `BUS` to the physical
bus ID reported for the paired phone by `usbipd.exe state`.

```sh
python3 -IB "$src/windows_relay.py" "$PRIVATE/poco-net" "$BUS" < "$PRIVATE/serial"
```

Keep `windows_acm.ps1` beside the Python entry point. Windows must
own the device. The script checks the enrolled serial, bus, USB
VID/PID and the Windows port. It does not bind a device or request
elevation. The filter's `--local-stream` argument is internal to
this supervisor and requires a connected Unix stream on stdin.
A timeout cannot establish a new connection. Three consecutive
unavailable inventories end the active bridge. A confirmed loss
ends it immediately and a different identity stops the supervisor.
Five short sessions or 120 seconds without a match stop retries.

### Check which path carried the trial

Add `--via usb` or `--via wifi` to the updater command and keep the same
option when resuming. Without the option the command verifies the
installation only. Selecting a path checks observations. It does not
change the interface or choose a network. In normal use leave the
USB relay connected.

For an isolated wireless trial prepare the station and its saved network
on the handset first. Check that the same endpoint answers without the
cable, then leave the relay detached through confirmation. The Wi-Fi
check rejects a panel-only or passive package. It requires the station's
peer and key confirmations, a DHCP lease with a gateway, default card 2
and an inactive USB link. If the station reports a stop, loss, required
reset or new authentication, require fresh key and DHCP evidence even
when netstack still selects card 2. A USB connection or other default card during
the trial invalidates the wireless result. Both modes check the route
before upload, at the trial heartbeat and at the end of the fresh ring.
Resume cannot reconstruct the original pre-upload check. The log does
not identify every individual packet. Missing evidence leaves the path
unverified, even after a successful installation. Never submit again
just to recover a missing observation.

On a JR510 boot with no USB reset or link transition, the gadget may
emit no link event. Keep the original ring through at least the first
minute. The operator also understands the [B149 startup chain](../../docs/boards/poco-c40-station.md#b149-with-usb-unplugged-2026-12-29).
It requires a verified launch, matching service starts and process IDs,
the USB-off handoff, ACM startup and card 0 ready. Each completed minute
must show sends with the link down and zero taken, refused or unanswered
frames on card 0. Missing evidence, a service restart or a conflicting
route invalidates this observation. The normal station checks still apply.
The boot chain cannot establish physical cable removal on its own.

### Independent POCO receiver record

Use `python3 -B tools/jr510_uboot/poco_power.py RECORD --firmware BUILD --board UNIT`
to check an offline observation from one board and firmware build. The
tool has no radio access. It cannot validate the source of readings,
authorise sending, install a record, or open the driver's transmit path.
Use only with explicit owner approval for the separate physical trial.

Keep the private JSON record outside the repository. Use these fields.

| Key | Value |
| --- | --- |
| date | Measurement day as YYYY-MM-DD |
| firmware, board, receiver | Local labels, no user or radio addresses |
| distance_cm | Positive integer, fixed placement for the whole measurement |
| country, mhz | UZ and 2447 |
| samples | Object keyed by the strings 5 and 2 for the two dBm caps |

Each entry in samples contains `pdev_half_dbm`, `vdev_dbm`,
`start_dbm`, `stats_half_dbm` and `rssi_dbm`. Use observed values.
Use whole dBm for the VDEV setter and START, half dBm for the PDEV setter
and statistic. The old `vdev_half_dbm` record is refused. Take new readings
using the actual command units. Both series must track their exact caps. The RSSI
array contains one integer dBm value per distinct test frame, 50 per
cap. Never pad an incomplete series. Use the same receiver and fixed
antenna geometry throughout. Record no packet payloads or addresses.
A drop of 1.5 through 4.5 dB in the median at the lower cap returns 0,
an out-of-tolerance difference 1 and invalid input 2. An RSSI difference
does not establish the absolute radiated power.

### Preserve the POCO link transitions across log rollover (100005-MOB-0065)

With the USB relay active, run a bounded foreground observation on one boot.

```sh
python3 -B tools/jr510_uboot/poco_link.py "$PRIVATE_DIR/links.jsonl" \
  --agent "$POCO_AGENT" --key "$API_KEY_FILE" --count 4 --interval 900
```

The enrolled agent must be ready and idle. This submits normal ring
collections to Effector, so the server receives each full ring. Only the
hash, covered milliseconds, overlap, gap flag and a fixed vocabulary of
events and counts are saved locally. A gap means the earliest missing
event cannot be dated. Records from two different boots must stay separate.
The observer neither alters USB priority nor sends an update. It cannot
establish the path of a given TCP session or authorize a trial.

The observer keeps the combined send count when replaying A122 or B123
evidence. With 100005-NET-0132 it records taken, refused, unanswered and
link-down sends separately. A card2-minute row covers the last minute.
A card2-lease-ended row covers the lifetime of the lease and includes
the elapsed seconds and link state. It omits the address. Do not add
overlapping counts or infer whether the server revoked the lease.

For 100005-MOB-0065 each observation also counts new Effector link
failures by direction in `effector_failures`. An `effector-failure`
event retains only its time, direction and a known cause. This covers
all routes. Compare with the default route events separately. Add
counts only over continuous coverage. A gap leaves the totals unknown.
The `wcn-minute` rows report radio outcomes and the `card2-tcp-repeat`
rows report repeated TCP segments and the sum of idle milliseconds.
The producers have independent minute boundaries. A radio frame with
no observed ACK cannot establish packet loss at the peer.


## POCO C40 USB ID on the development host

Use [poco_otg.py](poco_otg.py) with Python 3, `fdtget` and `fdtoverlay`
from device-tree-compiler. Use the comma-separated overlay indices alone,
without any other boot arguments. The example replays the 12 December
probe on the owner's RGFRUXM images.

```sh
python3 -B tools/jr510_uboot/poco_otg.py board "$ROM/images" 6,14,17
python3 -B tools/jr510_uboot/poco_otg.py monitor "$PRIVATE_DIR/passive.txt"
python3 -B tools/jr510_uboot/poco_otg.py observer "$PRIVATE_DIR/ring.log" --boot "$BOOT_ID"
```

The board check verifies both image hashes and applies all three overlays
in a temporary directory. It reports how the stock PHY and charger manager
refer to the ID input. No check switches the port or supplies power.
For the monitor input and limits see [the board note](../../docs/boards/poco-c40-usb-id.md).

## POCO C40 speaker description

After building U-Boot on Linux, run the offline check with the owner's
local ROM, the indices from that phone's boot log, a host C compiler
and mtools. Use the same `--work` directory as build.sh. Omit `--dsp`
to inspect only the route. The bench selection on 12 December was 6,14,17.

```sh
python3 -B tools/jr510_uboot/speaker_check.py "$IMAGES" 6,14,17 --dsp "$IMAGES/dsp.bin"
```

The check runs the host selector against synthetic trees, the base
tree and the selected overlays. The optional DSP check reads the FAT
image and inspects ELF extents in memory. It writes no firmware.
No bootloader change or USB session is needed. See the
[hardware record](../../docs/boards/poco-c40-audio.md).
