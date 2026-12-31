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
tools/jr510_uboot/build.sh --out /tmp/jr510        # needs git, aarch64-linux-gnu-gcc, U-Boot's host tools' dependencies
```

It fetches U-Boot v2026.10 into `~/.cache/mind/jr510-uboot` (never into this repository) and applies `mind.patch`. It copies `files/` over the tree, builds `jr510_frost_defconfig` and checks `u-boot.bin` against the recorded SHA-256. Then `tools/jr510_probe/build.py --uboot` wraps it as `uboot-jr510.img`.

| File | What it is |
|---|---|
| `mind.patch` | The target `TARGET_JR510` and the SD glue's place in U-Boot's Kconfig and Makefiles |
| `files/board/jlq/jr510/jr510.c` | Memory and reserved ranges from the bootloader's tree, the MMU map, the marks, the OS tree's fixups; the commands `mind_info`, `mind_sd`, `mind_countdown`, `mind_fastboot`, `mind_log` |
| `files/board/jlq/jr510/mind_entry.S` | U-Boot's first instructions: x0 kept, mark 0 painted |
| `files/board/jlq/jr510/mind.env` | The boot script: the keys, the microSD, MIND's loader, back to fastboot |
| `files/drivers/mmc/jlq_sdhci.c` | The microSD host: the card clock from top_crg, the gates and reset in hblk, the supplies PM6125 L22 and L5, the PHY's delay line |
| `files/arch/arm/dts/jr510-frost.dts` | U-Boot's tree: the framebuffer, PSCI, the CPUs, the timer, the GIC, the SPMI arbiter and PM6125, the microSD host; the UART (disabled); ssi1 with the touch panel and the GPIO block (disabled until `mind_touch`) |
| `files/configs/jr510_frost_defconfig` | EFI loader, FAT, MMC read-only, video console, SPMI, PMIC keys; no environment on a disk, no network, no watchdog |
| `mind.patch` (also) | fastboot's `upload` (`fb_command.c`, `f_fastboot.c`), for `fastboot get_staged`; `disk/part_iso.c`: an El Torito entry's count of 1 reaches the end of the medium, as EDK2 reads it |
| `files/board/jlq/jr510/mind_touch.c` | The touch panel's bus for MIND's `nvt_ts` (100005-MOB-0043): ssi1's clocks and pins opened and read back, then ssi1 and the GPIO block `okay` in the OS's tree with ssi1's clock; `mind_touch id` reads the chip's trim ID |
| `files/board/jlq/jr510/mind_usb.c` | The DWC2's PHY, the charger's 5 V boost and its state, the node bound to the host or the gadget driver, the devices counted, a variant run's core settings (`mind_dwc2_knobs`); the gadget's deadline |
| `ramvol.py` | MIND's boot volume as `vendor_boot_a`: the stock header and DTB, the volume as its ramdisk (100005-MOB-0029) |
| `run-on-phone.sh` | One run on the phone with no hands: the volume built, written, the phone restarted, fastboot awaited; `--log` brings MIND's log back (100005-MOB-0031) |
| `qemu_check.py` | Runs `u-boot.bin` in QEMU `virt` at EL2 and saves its screen as a PNG; `--ramdisk FILE@ADDR` as the bootloader passes vendor_boot's |

## Run

With the phone in fastboot (Power + Volume Down from off, about 10 s), attached to WSL:

```sh
sudo fastboot flash boot_a /tmp/jr510/uboot-jr510.img && sudo fastboot reboot
```

The bottom row of the screen shows how far U-Boot got before its console: 0 first instruction (white), 1 C code (orange), 2 the bootloader's tree read (yellow), 3 memory set (lime), 4 relocated and driver model up (green), 5 reserved ranges kept (cyan), 6 the MMC layer up (blue). A red bar above them means U-Boot stopped on an error. Once the console is up it clears the screen and prints.

The script waits 5 s, probes the microSD host and looks for `/EFI/BOOT/BOOTAA64.EFI` on `mmc 0:1`. If it finds none, it shows its facts (`mind_info`), counts down 60 s and resets into fastboot. It writes the reboot reason 3 ("bootloader", as the stock kernel's `jlq-poweroff.c` does) to PM6125 0x6140, which the stock bootloader reads at start. Volume Down at any time does the same at once. If the reason still reads 3 when U-Boot starts, the bootloader did not act on it, and the automatic return stays off so that the phone does not loop.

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
- `--sd`: it powers and reads the microSD first, so MIND's SD driver finds the host as U-Boot left it;
- `--usbhost`: USB host mode for an OTG adapter (`mind_usb phy host`, the charger's 5 V boost, `usb start`, `usb tree`), shown for 20 s. The phone has one USB-C port: with the adapter in it, the PC's fastboot link is gone until the cable is back, so this needs hands. `run-on-phone.sh --usbhost --swap` writes the partitions without restarting the phone: the maintainer swaps the cable for the adapter and restarts it, and the script waits for the phone to come back to the stock fastboot. When U-Boot has set the DWC2 up for the host role, it marks the node `mind,usb-host` in MIND's tree, and only then does MIND's init lend it to `usb_host` (100005-MOB-0040);
- `--usbtest` (`usbhost=2`): `mind_usbtest` tries the core's host settings one after another in one adapter swap (100005-MOB-0044). Part A has the keyboard alone in the adapter; then the boost is off for 30 s while the hub takes its place; part B has the hub with its devices. Each variant sets the UTMI+ width, TOutCal, full speed only and HFIR (`mind_dwc2_*`, through a hook `mind.patch` adds to U-Boot's DWC2 host driver), then shows `usb tree`, the devices' count, the charger's state and the core's registers. Part B's best variant runs again before MIND, which inherits its width. The core is single-point (GHWCFG2 bit 5): it has no split transactions, so a high-speed hub's full- and low-speed devices are reached only with the port at full speed;
- `--gadget N`: its own fastboot over the DWC2 gadget (product `jr510`, with the stock fastboot's IDs since 100005-MOB-0031) for N s, ended early by `fastboot continue`. Its console is read with `fastboot oem console`, and `fastboot oem run:<command>` runs a U-Boot command. It writes no disk (`CONFIG_FASTBOOT_FLASH` off). With a `vendor_boot_a` written once with `--gadget N`, `run-on-phone.sh SOURCE --stage` writes nothing at all: it sends the volume to U-Boot's fastboot buffer at 0xB0000000 (`fastboot stage`), names it in `mind_next`, and U-Boot checks and boots it from RAM.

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
health check on the same idle boot. It can name the failed journal step
without copying the agent's status text. For example,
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
and an inactive USB link. A USB connection or other default card during
the trial invalidates the wireless result. Both modes check the route
before upload, at the trial heartbeat and at the end of the fresh ring.
Resume cannot reconstruct the original pre-upload check. The log does
not identify every individual packet. Missing evidence leaves the path
unverified, even after a successful installation. Never submit again
just to recover a missing observation.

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

### Preserve the POCO link transitions across log rollover (100005-MOB-0045)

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

For 100005-MOB-0045 each observation also counts new Effector link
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

The check runs the loader's selector against synthetic trees, the base
tree and the selected overlays. The optional DSP check reads the FAT
image and inspects ELF extents in memory. It writes no firmware. The
`mind_info` line describes the OEM tree only. See the
[hardware record](../../docs/boards/poco-c40-audio.md).
