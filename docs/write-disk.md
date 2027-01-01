# Writing MIND Core to a disk and booting a PC

**Version:** 1.14 (2026-12-02): a board's card written again keeps its agent, device key and settings, and `--effector-allow` gives its Effector policy rules (100004-LNK-0057, section 5); 1.13 (2026-11-30): the time servers on a board's card with `--effector-from` (100004-LNK-0056, section 5); 1.12 (2026-11-30): a board's card joins Effector with `--effector-from` (100004-LNK-0055, section 5); 1.11 (2026-11-26): a board's card with `--board` (100004-MOB-0011, section 5); 1.10 (2026-11-21): a live boot writes nothing of its own, and the installer's service holds the other disks (352-KRN-0269, section 12); 1.9 (2026-11-21): the installer ISO, its first step (352-UPD-0047, section 12); 1.8 (2026-11-17): the switch on a GPT disk beside Linux's own partitions and on aarch64 (000-KRN-0257); 1.7 (2026-11-05): a `rm`, a `mv` and a `mkdir` reach the disk at once (000-KRN-0212); 1.6 (2026-11-05): `logs` reads the loader's mark (000-KRN-0211); 1.5 (2026-10-28): the store's partition, `MIND STORE` (307-STO-0020); 1.4 (2026-10-20): one boot of MIND Core from Linux (section 10) · **Issues:** [211](../issues/211-intel-pc-from-a-sata-ssd.md) (an Intel PC from a SATA SSD), [211-PRT-0001](../issues/211-PRT-0001-writer-for-an-internal-disk.md) (the writer), [211-PRT-0004](../issues/211-PRT-0004-first-run-on-an-intel-pc.md) (the first run), [211-PRT-0006](../issues/211-PRT-0006-log-partition-in-the-image.md) and [211-KRN-0019](../issues-done/211-KRN-0019-boot-logs-on-the-log-partition.done) (the log partition), [000-KRN-0124](../issues/000-KRN-0124-switching-between-linux-and-mind-core.md) (one boot from Linux) · **Russian version:** [write-disk_RU.md](write-disk_RU.md)

> **No physical x86 machine has run MIND Core as part of the evidence yet.** Everything below follows from the scripts and from QEMU, where the same image boots from USB, SATA (AHCI) and NVMe. The first real run is task [211-PRT-0004](../issues/211-PRT-0004-first-run-on-an-intel-pc.md); section 8 lists what is known to be risky on a real PC and what to send back.

## 1. What you need

- **A Linux machine** with Python 3, util-linux (`lsblk`, `findmnt`, `blockdev`) and `sudo`, plus the project's toolchain (`./01_prepare_env.sh`) and `qemu-img` (comes with QEMU) to build the image.
- **A disk whose contents may be lost**, of 1 GiB or more (the image is 568 MiB). Any of these:
  - a USB stick;
  - an SSD in a USB-SATA adapter or enclosure (for example a Samsung 860 PRO);
  - an SATA or NVMe disk inside the Linux machine, with `--internal` (section 4). It must not be the disk Linux runs from: the writer refuses that one in every case.
- **The PC to boot:** x86-64 with UEFI. Legacy BIOS boot is not supported.

## 2. Build the image

```bash
./04_make_usb_image.sh --force
```

It builds everything and writes `dist/mind-core-usb.img` (about 700 MiB). Its MBR has three partitions:

- **`MIND CORE`**, the boot volume: FAT16, marked as the EFI system partition. It holds `EFI/BOOT/BOOTX64.EFI`, the kernel, the services and the programs.
- **`MIND LOG`**, the log volume: 64 MiB of FAT16 with an ordinary type, which Windows, macOS and Linux mount by themselves. MIND Core writes the system log of each boot there as `BOOTNNNN.LOG` (section 9).
- **`MIND STORE`**, the block store's partition (307-STO-0020): 128 MiB of MBR type `0x7F`, which other systems do not mount. It holds an empty store: the store's superblock, then blank sectors. MIND Core does not use it yet: the store still runs on a RAM disk on a real machine until `init` gives it this partition ([307](../issues/307-the-stores-own-partition.md)).

The script checks every file it packed and the three partitions, and prints the image's SHA-256. `--force` replaces an older image; without it an existing image is kept.

With `--slots` the kernel, the services, the applications (351-UPD-0023) and the signed manifest go into slot A (`MIND/A/`), confirmed in `MIND/BOOT0`, so that the updater can fill slot B ([docs/update/updater.md](update/updater.md)). `--channel FILE` keeps a release's signed channel file in slot A, and then the updater knows the running version; its manifest must be this build's. `--update FILE` puts an `update.txt` at the root.

Optional: boot exactly this image in QEMU first, as a USB stick:

```bash
python3 tests/usb_image_smoke.py --qemu qemu-system-x86_64 --firmware OVMF.fd
```

## 3. Find the disk

```bash
./05_write_usb_linux.sh --list              # USB disks
./05_write_usb_linux.sh --list --internal   # also SATA and NVMe disks inside this machine
```

Each line shows the path, size, model, serial number and bus. A disk that holds Linux's own file systems is marked `SYSTEM DISK: REFUSED`. Use the stable `/dev/disk/by-id/…` name of the whole disk (`ls -l /dev/disk/by-id/`), not a partition such as `/dev/sdb1`.

## 4. Check without writing

```bash
./05_write_usb_linux.sh --device /dev/disk/by-id/usb-Samsung_SSD_860_PRO_…  --check
./05_write_usb_linux.sh --device /dev/disk/by-id/ata-Samsung_SSD_860_PRO_…  --internal --check
```

`--check` needs no root and writes nothing. It shows the image, its SHA-256, the disk, and every partition on it with its file system, label and mount point: everything that the write would destroy.

## 5. Write: the script asks before it writes

```bash
./05_write_usb_linux.sh --device /dev/disk/by-id/…            # a USB disk
./05_write_usb_linux.sh --device /dev/disk/by-id/… --internal # an internal SATA or NVMe disk
```

The script asks, in this order:

1. **`sudo` password.** If you did not start it as root, it runs itself again with `sudo`.
2. **The disk.** It prints `ALL DATA ON THIS DISK WILL BE LOST:` with the disk's model, serial number, size and bus, and every partition on it.
3. **Prompt `1/2`:** type the disk's serial number. If the disk reports none, type its model, or else its device name; the expected text is shown in brackets. This confirms that you picked this disk and not another.
4. **Prompt `2/2`:** type `ERASE /dev/sdX`, with the disk's own path as the prompt shows it.

Any other answer to either prompt stops the script, and nothing is written.

Then it:

- checks again that the disk is still the same one, and unmounts its file systems;
- opens it exclusively and writes the image, showing the progress;
- clears old GPT data at the end of the disk;
- reads the image back and compares its SHA-256.

`Done. SHA256 matches.` means the disk is ready. A cancelled or failed write can leave a partial image: run the writer again.

The writer refuses, whatever you answer:

- the disk Linux runs from: one holding `/`, `/boot`, `/boot/efi`, `/usr`, `/var` or `/home`;
- the disk holding the image or the repository;
- a disk used by LVM, RAID or encryption, or holding active swap;
- a read-only disk, a disk smaller than the image, or one with logical sectors other than 512 bytes. Some USB-SATA adapters report 4096-byte sectors; use another adapter or `--internal`.

The rest of a disk larger than the image stays unused.

On Windows, `05_write_usb_windows.ps1` writes USB disks only (README, "Write the image from Linux or Windows").

**From WSL on Windows, in one step:** `scripts/build_and_write.sh <disk number>`.
- It pulls `fast-test` (or builds `--commit <id>`), builds, and packs the image.
- It opens an elevated PowerShell running `05_write_usb_windows.ps1`, which asks before it writes (`ERASE <number>`).
- After the write it copies the proprietary files, the desktop pictures and an Intel Mac's `mac/startup-disk.sh` (section 6) onto the disk, and the test files its options ask for: `--link-dev`, `--keep-wifi`, `--wifi-ofdm` and others, listed in the script's header.
- **`--slots`** writes an image with boot slots and an `update.txt` that takes releases from `data/link/rel/`. After that one write, `scripts/link_update.py` updates the machine over the link (351-KRN-0141).
- **`--no-build`** writes again the image the last build of this clone left in `dist/`, to write a second disk or retry a failed write without building again (000-LNK-0051).
  - **Every step after the write is still done,** as after a build: the proprietary files, the pictures, the Mac's script, `link.conf` and the kept settings.
  - **It is refused before anything is written** unless `dist/.built-<arch>` names the very commit the clone is on (after `--commit`'s checkout) and the same `--slots`. The refusal says what `dist/` holds.
  - **Each build writes that file anew,** once its image is packed. A build that fails leaves none.
  - **With `--board`,** the card is made again from the last aarch64 build, so a card for the other board needs no build either.
  - **It does not go with `--image`.**
- **`--board <name>`** writes a board's microSD card in place of a PC's disk (100004-MOB-0011): `scripts/build_and_write.sh --board orangepi-zero3 <disk number>`.
  - **The names** are the entries of the catalog of devices, `scripts/boards.toml` (352-MOB-0010); `python3 scripts/board_image.py --list` lists them. Today: `orangepi-zero-plus2` (the Orange Pi Zero Plus 2 H5) and `orangepi-zero3` (the Orange Pi Zero 3).
  - **What it does:** the aarch64 build, its image, then the card, `dist/boards/mind-<name>.img`: the image's partitions moved past the board's firmware, with U-Boot and TF-A at 8 KiB, built by `scripts/board_uboot.sh` from the pinned sources. With `--image <file>`, the card is made from that aarch64 image instead of a build.
  - **The writer is the same,** with every check of the disk: a card in a USB card reader is a USB disk. A reader built into the PC that Windows does not call a USB disk is refused, as an internal disk is.
  - **`--link`** puts `link.conf` with `uart` at 115200: the link then takes the board's console UART, and the shell has no serial line there (100000-KRN-0221). Write the card for the first boot without `--link` or `--slots`, so the shell's prompt comes on the console. Another rate is refused.
  - **`--mmc-write`** adds the word `mmc-write` to the card's `link.conf`, so `init` lets `sunxi_mmc` write the card: `log:` keeps each boot's log, `put` over the link lands, and an update has somewhere to go (100004-LNK-0054). Without it, the card stays read-only (100004-KRN-0299). It implies `--link`, and it goes with `--board` alone.
  - **`--effector-from <id>`** makes the card join the Effector server as a new agent (100004-LNK-0055). `<id>` is a kept machine (`--list-machines`, below) whose agent the server knows. After the write:
    - that machine's `effector.conf` and owner's `policy`, from its `effector/data/`, go into the card's `data/effector/`. The configuration's `hostname` line becomes the card's own, `mind-<board>`, so the server does not show the board under the machine's name;
    - the `effector` lines of its network policy (its `netpolicy/changed.txt`, else `shipped.txt`) are added to the image's `netpolicy.txt` at the card's root: the agent's network grant;
    - six `timed` lines are added there too (100004-LNK-0056): two NTS servers and four plain NTP ones. A board has no battery and loses its clock at power-off, and TLS to the server needs one. The plain ones give the first time, since NTS-KE's certificate needs a clock (100004-NET-0104); anyone on the board's path can move that first time, which is accepted while the boards are tested (100004-MOB-0016);
    - `data/mode.conf` says `maintenance`, unless `--mode=` names `development` or `maintenance` itself;
    - each file is read back.

    The agent makes its own ID, `mind_` and 16 hex digits, at its first start. Nothing of the machine's identity goes on the card: no `agent_id`, nothing of its `system/effector` (the ID, the journal, a token), nothing of its `keystore/`; keystore makes the card's own device key.
  - **`--effector-from` is refused before anything is built:** without `--board`; with `--machine`, `--old-disk` or `--new-device-key`; for a machine with no `effector.conf` kept; for one whose `effector.conf` lacks `token none` (its server asks an agent token, which is that machine's agent's own and is never copied); for one whose policy has no `effector` line; and with a `--mode=` that holds neither `development` nor `maintenance`.
  - **`--effector-allow "<rule>"`** (repeatable) puts a rule of the owner's Effector policy ([effector/policy.md](effector/policy.md)) in the card's `data/effector/policy`, after `--effector-from` or the kept agent put that file there (100004-LNK-0057). A board has no screen, and the shell takes `effector policy allow` only at its own console, so these rules are given when the card is written:
    - **As `effector policy allow` does,** a rule takes the place of the rule with its key (for `service`, `package-key`, `collect` and `log`, the key and its name or root), or is added at the end. `update apply` thus replaces an `update check`, and never stands beside it as a second `update` line, which the gateway would refuse. A file with nothing in it starts with `effector-policy 1`.
    - **Each rule is checked before anything is built,** as the gateway parses it (`Policy::parse` in `libmind/src/effector/policy.rs`): a rule it would not parse is refused, saying why. So are a comment, the `effector-policy` line, anything but printable ASCII on one line, and two rules of one key.
    - **The whole new file is checked before it is written.** A file the gateway would refuse allows nothing, so it is never written: the card keeps its policy as it was, and the script names the line and why. The file is read back. The policy's other lines are never printed.
    - **It goes with `--board`,** and with `--effector-from`, `--keep-effector` or `--keep-settings`, which put the agent and its policy on the card.
  - **For releases through Effector,** write the card with `--slots`, `--mode=maintenance,remote-update` and `--effector-allow "update apply"`. The boards' updater refuses every release until they have a clock (100004-MOB-0016).
  - **Not seen on a board yet** (MC-12.1): the agent's `CONNECTED` line on the Zero 3 is the task's last criterion.
  - **A card written again keeps the board's own agent** (100004-LNK-0057). Without a `--keep` option, every write of the card makes a new agent, which the owner must activate on the server again, and a new device key. `--keep-settings`, `--keep-effector` and `--keep-wifi` work for a board's card as for a PC's disk (below):
    - **Before the write,** the old card is read in the card reader: the same card by default, or `--old-disk <n>`. Its machine's directory is named by the agent ID on it, and its `machine.txt` says `board <name>`.
    - **After the write,** the board's agent (`data/effector/`, `system/effector/`), its network policy, its device key (with `--keep-wifi`) and, with `--keep-settings`, its mode and the rest of its settings go back on the card, each read back.
    - **The network policy** goes with `--keep-effector` too, since the agent's `effector` line is there. The `effector` and `timed` lines that `--effector-from` put at the card's root count as the board's own, never as the image's: they stay, each once, beside what the owner changed with `netpolicy`.
    - **With `--effector-from` as well,** the card keeps its own agent when one is kept for it, and `--effector-from` is not used. Only a card with no agent of its own gets the new agent; a card seen to name no machine, such as a new card, then keeps nothing. So one command serves the first write of a board's card and every later one:

      ```bash
      ./build-and-write.sh --board orangepi-zero3 --slots --link-dev --mmc-write --keep-settings --effector-from <id> --effector-allow "update apply" <disk number>
      ```

    - **`data/mode.conf`:** the card's own, kept with `--keep-settings`, stays. A `--mode=` given now wins. With neither, `--effector-from` puts `maintenance`.
    - **Refused before the writer opens, with nothing written:**
      - a disk in the card reader without `EFI\BOOT\BOOTAA64.EFI` on its volume, such as a PC's disk put there by mistake;
      - a machine kept for another kind of disk: a PC's machine on a board's card (`--machine`), one board's machine on another board's card, and a board's on a PC's disk;
      - with `--effector-from`, a card that names no machine while a machine is kept as that board's. `--keep-settings --machine <id>` without `--effector-from` then puts that board's agent on the card, and `--effector-from` without a `--keep` option makes a new agent, as for a second board of the same model;
      - a card not seen at all (Enter, or no card in the reader), which never gets a new agent.
    - **A disk that Windows keeps offline** (every MIND disk has the same MBR signature, so Windows takes a second one offline), or a card reader with no card, is waited for and never taken for a new card.
    - **Not seen on a board yet** (MC-12.1): the Zero 3 written again, keeping its own agent (now `mind_1e8775b267ad2e3c`), is the task's open criterion.
  - **Refused with it:** `--wifitest`, `--wifi-ofdm` and `--wifijoin`, the MacBook's Wi-Fi tests. No proprietary files, desktop pictures or `mac/startup-disk.sh` are put on a card.
  - **No board has booted such a card yet:** the first boots are 100004-MOB-0002 and 0003, and their steps are in [boards/allwinner-first-boot.md](boards/allwinner-first-boot.md).
- **`--mode=maintenance`** puts `data/mode.conf` with that one line on the disk, so `init` starts in the maintenance mode and runs the Effector agent's services (750-KRN-0143). `--mode=development` and `--mode=development,maintenance` work the same way.
- **`link-console`** may stand beside them, with `--link-dev`: for example, `--mode=maintenance,link-console`. `init` then takes the link as the owner's console (800-KRN-0155, 800-LNK-0019). Without `dev` in `link.conf`, `init` leaves the word out, so the script refuses it without `--link-dev`. Only the disk's word turns it on or off: `mode` in the shell keeps it as it is.
- **`remote-update`** may stand beside `development` or `maintenance`, for example `--mode=development,remote-update` (751). It lets a developer's release sent through Effector be installed on the machine; the script refuses it without one of the two modes.
  - **`link-remote-update`,** beside `link-console`, lets the link's console turn `remote-update` on or off. Without `link-console` the script refuses it.
  - **In `init`** since 751-KRN-0185 (`init.wit` 1.11): `remote-update` counts only with a mode on and goes with the last mode turned off; `link-remote-update` counts only with the link's console. On a slot signed with the public test key, `init` warns while `remote-update` counts. Until EFF's 751-EFF-0023, nothing is installed through Effector yet.
- **`--keep-effector`** keeps the Effector agent across the write. Before the write, `data/effector/` (its configuration and the owner's policy) and `system/effector/` (its ID, journal and token) are saved from the old disk into the machine's `effector/` (below), mode 700 and 600. After the write they are put back and read back. With `--mode=maintenance` the agent then comes up as the same endpoint, with no step at the keyboard and no new activation on the server (800-LNK-0023). The files may hold the agent's token: never print or commit them.
  - **The network policy as changed** on the machine is kept with it too, as with `--keep-wifi`, since the agent's `effector` line is there (100004-LNK-0057).
  - **On a board's card,** `--effector-allow "<rule>"` puts the owner's Effector policy rules in the kept policy, as the board has no screen to type them at (above, under `--board`).
  - **Insert the old disk before the write,** with `--keep-wifi`, `--keep-effector` or `--keep-settings`: what it keeps is saved from it before the writer opens. If it is not there, the script asks for it and waits up to 10 minutes; Enter goes on without it, and what was saved before is put back.
  - **Shut the machine down or reboot it before you take its disk out.** MIND Core's file service keeps recent changes in a cache. A `rm`, a `mv` and a `mkdir` reach the disk when they are done, and a written file when it is closed (000-KRN-0212). A disk pulled from a running machine may still lack the last changes to a file open for writing, such as a log. Before that change, on 2026-10-24, the Effector agent's `effector.conf` was lost this way. `sync` in the shell flushes everything.
- **`--keep-settings`** keeps everything the owner set: `--keep-wifi` and `--keep-effector`, plus the rest of `data/` and `system/`. That covers the time zone (`data/clock.conf`), the desktop (`data/wm.conf` and its picture), `data/memory.conf`, `data/services.txt`, `data/mode.conf`, the installed apps and the owner's files. They are saved into the machine's `settings/` and put back first, so an option given now (`--mode=` and the others) still wins (800-LNK-0024). Not kept: what the script puts itself (`data/firmware`, `data/wallpapers`, the test flags) and `data/link`.
- **The disk's own marker** (800-LNK-0023). Every write leaves `data/bootdisk/medium.conf` on the disk, outside both slots, so an update does not touch it:

  ```text
  version 1
  id 0123456789abcdef0123456789abcdef
  label Transcend
  ```

  - **What it is for:** one disk may start several machines. The ID names the disk, not the machine, and gives no right to anything.
  - **A disk keeps its own,** with any options or none. One without a marker gets a new ID of 16 random bytes, and the name Windows gives the disk as its label. No `--keep` option carries a marker to another disk, and no image holds one.
  - **`--media-label=<text>`** names the disk: 1 to 80 bytes of UTF-8 with no control characters.
  - **`--new-media-id`** gives a new ID to a disk that has one: use it on one of two disks after a copy sector by sector, since both then have the same.
  - **The disk must be in before the writer opens.** If it is not, the script asks for it and waits up to 10 minutes. Enter goes on without it, and the disk then gets a new ID.
  - **A reader** takes a file of at most 512 bytes with each key once and no other (`scripts/boot_medium.py`, `parse`). Anything else is a disk without a marker.
- **Each machine's settings are kept apart** (801-LNK-0046), in `~/.config/mind/machines/<id>/`, mode 700: `keystore/`, `netpolicy/`, `effector/`, `settings/` and `machine.txt` (the ID, the host name, the agent's machine print, the date saved, the old disk's commit, and `board <name>` for a board's card or `board -` for a PC; no secret). A machine is put only on its own kind of disk.
  - **`<id>`** is the machine's Effector agent ID as the old disk records it (`system/effector/agent_id`, else `data/effector/agent_id`). Without an agent, it is `host-<name>`, from `data/machine/name` (the shell's `hostname`) or `effector.conf`'s `hostname`. The device key never names a machine: the disk holds no public part of it, only the secret seed.
  - **Before the write,** the old disk is read into its own machine's directory. The copy it replaces stays beside it as `.prev`. A disk that names no machine is not read.
  - **After the write,** the settings of the machine `--machine <id>` names, else of the old disk just read, go on the disk. With neither, the script stops before the writer opens, and nothing is written: it never takes the machine saved last.
  - **`--machine <id>`** with a disk that holds another machine: that disk is not read, and the other machine's kept files stay as they are.
  - **`--list-machines`** lists the kept machines: the ID, the host name, the date saved and the parts kept. It prints no secret, and fetches, builds and writes nothing.
  - **The one store of before** (`~/.config/mind/settings`, `effector`, `keystore`, `netpolicy`) is left untouched and unused, and the script says so. A machine has nothing kept until one of its disks has been read.
- **The device key** goes with `--keep-wifi`, in every form keystore keeps it: `device.key`, and `device.sealed` (sealed by a TPM) or `device.locked` (sealed under the owner's passphrase). A sealed key opens only on its own machine, so a TPM machine's key survives a rewrite of its own disk, and no other machine can use it.
  - **One device key on one machine.** `machine.txt` records the key's public label: `MIND` and 8 hex digits, as keystore logs it at each boot (`[KEYSTORE] DEVICE KEY READY: MIND …`). It is computed from `device.key` with `openssl`, the key passing through a pipe only. A sealed key's label is read from the old disk's newest `BOOTNNNN.LOG` on its `MIND LOG` volume.
  - **A machine whose kept key another kept machine holds too** stops the write before the writer opens, and the message names both machines. The key itself is never printed. If a sealed key's label is in no log, the script says that a shared key cannot be seen.
  - **`--new-device-key`** (with `--keep-wifi`) gives the machine written a new key. Its kept key and the Wi-Fi networks wrapped under it are moved aside into its `keystore/replaced-<date>/`, never removed, and not put on the disk. keystore then makes a new key there. Join the networks again by hand, or with `--wifijoin`.
- **A new disk for a machine,** `--old-disk <n>`: the old disk is read first, as disk `<n>`. Then the script asks you to take it out and insert the new one as the disk number given last. It waits until a device other than the old one is there, and only then opens the writer. Only the new disk may be in while it is written, since the steps after the write find its volume by its label. When each disk is alone in the PC, both usually get the same number:

  ```bash
  scripts/build_and_write.sh --slots --link-dev --keep-settings --old-disk 4 4
  ```

  If the new disk takes another number, stop with Ctrl+C and run again with `--machine <id>` and that number: the settings are kept already.
- `--list` shows the USB disks and their numbers.
- It builds the repository it lives in, also when it is started through a symbolic link from outside that repository.

## 6. Boot the PC

**Firmware settings** (in the setup screen, usually Del, F2 or F10 at power-on):

- boot mode **UEFI**; CSM or "Legacy" **off**;
- **Secure Boot off**: the bootloader is not signed yet (issue [350](../issues/350-signed-boot-images.md));
- SATA mode **AHCI**, not RAID, Intel RST or VMD;
- **network boot off**: PXE, "Network Stack" or "UEFI Network", HTTP boot. It is the firmware's own code and runs before our bootloader, outside what MIND Core guarantees; MIND Core never boots over the network ([351-KRN-0195](../issues-done/351-KRN-0195-no-firmware-network-boot-before-the-loader.done), [threat model](profile/threat-model.md));

**The disk:**

- either inside the PC on its first SATA port (`SATA0`/`SATA1` on the board);
- or still in its USB adapter on a rear USB port.

For the first test, disconnect the PC's other disks and USB sticks: the programs may be read from another disk's FAT volume (section 8).

**Start it** from the firmware's boot menu (often F8, F11 or F12) by choosing the disk's UEFI entry, or by putting it first in the boot order.

**An Intel Mac** (for example a MacBook Pro of 2012–13; run on a MacBook Pro since 2026-10-21, [211-PRT-0004](../issues/211-PRT-0004-first-run-on-an-intel-pc.md)):

- **Starting it.** Attach the disk by USB, hold Option (⌥) at power-on and choose its `EFI Boot` entry.
  - Macs before the T2 chip have nothing to change in the firmware.
  - A Mac with T2 (from 2018) needs, in Startup Security Utility, "No Security" and "Allow booting from external media".
- **Restarting into MIND Core.** The choice made with Option holds for that boot only. Any restart starts macOS again, `mindlink reboot` included: seen on the MacBook Pro on 2026-10-21.
  - **To make the disk the default startup disk,** once, in the Terminal of macOS Recovery, with the disk attached: mount its boot partition and run `mac/startup-disk.sh` from it. `build_and_write.sh` copies that script onto every disk it writes (800-LNK-0029). macOS itself refuses it (below).
    - macOS mounts only the log partition, `MIND LOG`. The boot partition is marked as the EFI system partition (type `0xEF`), which macOS leaves unmounted, so it is mounted by hand first.
    - `MIND LOG`'s disk is the stick: `disk2`, say, and the boot partition is its first, `disk2s1`.

    ```bash
    diskutil list                                                # the stick: the disk with MIND LOG, e.g. disk2
    mkdir -p /Volumes/MINDCORE
    mount -t msdos /dev/disk2s1 /Volumes/MINDCORE                # its boot partition
    sh /Volumes/MINDCORE/mac/startup-disk.sh
    ```

    - **The script** runs `bless --mount /Volumes/MINDCORE --setBoot --file /Volumes/MINDCORE/EFI/BOOT/BOOTX64.EFI --shortform`, checks with `bless --getBoot` that the firmware now starts that partition, and says so. It refuses a volume without `EFI/BOOT/BOOTX64.EFI`, and names Recovery when `bless` is refused.
      - It is tested against stand-ins of `bless` and `diskutil` (`tests/mac_startup_disk_test.py`). It has not run on a Mac yet (2026-10-28).
    - **A disk written before the script** (2026-10-28): the same by hand, after the `mount`:

      ```bash
      bless --mount /Volumes/MINDCORE --setBoot --file /Volumes/MINDCORE/EFI/BOOT/BOOTX64.EFI --shortform
      bless --getBoot                                            # the device the firmware starts now
      umount /Volumes/MINDCORE
      ```

    `bless` records the disk in the firmware's settings (NVRAM). The Mac should then start it at every power-on and restart while it is attached, and macOS when it is not.
  - **Where it works: macOS Recovery.** Hold Command-R at power-on, then Utilities, Terminal. It runs as root, so no `sudo`. The disk numbers there may differ: find the stick with `diskutil list`.
    - **On the MacBook Pro on 2026-10-21 it worked from Recovery.**
    - After it, `mindlink reboot` came back into MIND Core in about 9 s, with no key pressed, and the Wi-Fi joined again.
  - **From macOS itself it is refused.** With the partition mounted, `bless` answered `Could not set boot device property: 0xe00002e2`. That is `kIOReturnNotPermitted`, from macOS's System Integrity Protection (from 10.11), and `bless --getBoot` still named macOS's volume.
  - **A rewrite may lose it.** On 2026-10-21 the Mac started macOS after the disk was written again; on 2026-10-22 it started the disk. If it starts macOS, run the script again from Recovery. A disk written with `--slots` (section 5) keeps the bootloader where it was, so the script is the same. Updates through the link do not rewrite the disk. Since 351-UPD-0010 they do not need to for a new loader either: each release brings its own into its slot, and the loader at `EFI/BOOT/` starts it ([slots.md](update/slots.md)). A stick written before that task boots every slot with its own old loader, so it is written once more.
  - **To make macOS the default again:** System Preferences (System Settings), Startup Disk, macOS's disk.
- **The internal disk.** It keeps its own EFI partition:
  - the bootloader reads only the disk it was started from ([211-KRN-0012](../issues-done/211-KRN-0012-boot-volume-identity.done));
  - `vfs_server` mounts only FAT volumes in an MBR partition table, so it skips the internal disk's GPT.
- **No COM1.** Two things show what happened instead:
  - the bootloader's progress and errors, in text ([211-KRN-0015](../issues-done/211-KRN-0015-boot-errors-on-a-mac-screen.done), [211-KRN-0016](../issues-done/211-KRN-0016-the-screens-gop-and-boot-progress.done));
  - the kernel's boot lines and stops ([211-KRN-0013](../issues-done/211-KRN-0013-fatal-messages-on-the-screen.done)).
- **The keyboard and trackpad.** They are USB devices inside the Mac. On Intel 7–9 series chipsets the kernel moves the USB ports from the EHCI controllers to the xHCI one before `usb_host` starts.

## 7. What a good boot looks like, and what to check

The bootloader loads the kernel and the services from the disk, the screen switches to MIND Core, and the shell's prompt `MIND>` appears. Then:

```
cpus                       # every core online
svc                        # services running; ahci (internal disk) or usb_storage (USB) among them
ls                         # the programs on the disk
run clock                  # a program (Esc ends it)
write data/hello first boot
sync
reboot
cat data/hello             # after the reboot: the file survived
ls log:                    # the log partition: a BOOTNNNN.LOG for each boot
```

## 8. If it stops

| What you see | Likely cause | What to do |
|---|---|---|
| `BOOT ERROR: display: …` | The firmware gives no linear framebuffer (GOP) | Another video output, or the integrated graphics; report it |
| `BOOT ERROR: kernel.elf: …`, `BOOT ERROR: <name>.elf: …` or `BOOT ERROR: boot volume: …` | A file on the disk the bootloader started from is missing or damaged, or the firmware shows no file system on it. The bootloader reads only its own disk ([211-KRN-0012](../issues-done/211-KRN-0012-boot-volume-identity.done)) | Write the disk again (section 5) |
| The shell runs, but programs do not start or `ls` is empty; `logs` of `vfs_server` (its PID from `ps`) says `THE BOOT VOLUME (…) IS ON NO BLOCK DEVICE` | `vfs_server` mounts only the volume the bootloader was read from, and no driver shows that disk (for example a controller MIND Core has no driver for) ([211-KRN-0012](../issues-done/211-KRN-0012-boot-volume-identity.done)) | Attach the disk to another port or bus (USB on a rear port, the first SATA port) |
| Grey `MIND CORE KERNEL: …` lines, then white text on dark red: `KERNEL PANIC`, `KERNEL EXCEPTION` or `INIT EXITED` | The kernel stopped, and the red text says why ([211-KRN-0013](../issues-done/211-KRN-0013-fatal-messages-on-the-screen.done)). | Photograph the screen |
| The firmware's picture (a Mac's spinner) stays, and no `MIND CORE BOOT:` line appears | The firmware did not start the bootloader, or its console did not switch to text | Report it, with the boot menu entry you chose |
| `MIND CORE BOOT:` lines end at `STARTED; READING …` | The bootloader stopped while the firmware read the files from the disk | Another USB port or adapter; report it with a photo |
| `MIND CORE BOOT:` lines end at `… EXITING BOOT SERVICES`, and nothing from the kernel follows | The kernel stopped before it took the screen, or the GOP the bootloader chose (`USING GOP`) is not the screen's; the `GOP` lines list every one the firmware has ([211-KRN-0016](../issues-done/211-KRN-0016-the-screens-gop-and-boot-progress.done)) | Photograph the lines. A serial cable on COM1, if the board has one, shows the reason |
| The shell runs, but `ls` is empty or `[INIT] ahci NOT STARTED` | SATA is in RAID/RST/VMD mode, or the disk is not on the first SATA port ([211-DRV-0002](../issues/211-DRV-0002-ahci-every-port.md)) | AHCI mode; the first port |
| `MIND CORE KERNEL: NO TICK FROM THE PIT`, or everything waits forever (programs that sleep, time not moving) | No timer interrupt reaches the kernel. The line `MIND CORE KERNEL: TICK: …` says where the tick comes from: the LAPIC timer, or the PIT where the firmware lists no ACPI PM timer ([211-PRT-0003](../issues-done/211-PRT-0003-tick-without-the-pit.done)) | Photograph the lines and report it |
| The keyboard does nothing | Only PS/2 and USB keyboards on the first USB 3 (xHCI) controller work; on Intel 7–9 series chipsets the kernel first moves the USB ports there from EHCI | Another USB port (rear, on the chipset) or a PS/2 keyboard |

**Pauses for a photo of the screen.** The boot does not wait by default. To photograph the boot screens, put a number of seconds (at most 60) in `data/pause.txt` on the boot volume: from Windows on the written stick, or in MIND with `write data/pause.txt 5` and a restart. Then three screens stay that long:

- the firmware's lines (`A PAUSE OF 5 S: THE LINES ABOVE ARE THE FIRMWARE'S`);
- the bootloader's `MIND CORE BOOT:` lines (`A PAUSE OF 5 S FOR A PHOTO OF THESE LINES`);
- the kernel's grey lines, before the compositor takes the screen.

`0` or no file: no pause (211-KRN-0089). A boot that fails stops with its error on the screen anyway.

## 9. What to send back

For [211-PRT-0004](../issues/211-PRT-0004-first-run-on-an-intel-pc.md), whether it worked or not:

- the PC's board or model, the CPU, and the firmware version;
- the firmware settings you used (section 6);
- how the disk was attached: internal SATA port, or USB adapter;
- **the files of the `MIND LOG` partition.** Attach the disk to any computer and copy `BOOTNNNN.LOG` from it:
  - each file is one boot's system log. In the boot's first two minutes it is written every 2 seconds, so it reaches the last seconds before a hang there; after them, warnings and errors within 2 seconds and other lines within 30 seconds, and everything at `sync` and at a restart, so that the disk is not written all the time;
  - `HWNNNN.TXT` beside it is the same boot's hardware report (174-KRN-0038): the CPU, the firmware's memory map and ACPI tables, every PCI function, and the kernel's own lines (`MIND CORE KERNEL: …`), those the screen lost included;
  - the folder `ACPI` holds the firmware's ACPI tables as files (`DSDT.bin`, `FACP.bin`, …);
- a photo of the screen where it stopped, or the output of `cpus`, `svc`, `stat devices` and `physmap` if the shell came up;
- the serial output, if you had a COM1 cable.

The profile records the machine as a configuration of its own: what was run on it, with which firmware settings (MC-12.1).

## 10. One boot of MIND Core from Linux, and back

On a PC that runs Linux from its own disk, MIND Core can be started once from the stick without the firmware's boot menu ([000-KRN-0124](../issues/000-KRN-0124-switching-between-linux-and-mind-core.md)). Every restart after that boot comes back to Linux. On the Ryzen, which runs Ubuntu, a run looks like this:

```bash
./05_write_usb_linux.sh --device /dev/disk/by-id/…   # section 5
sudo scripts/boot_switch.py status                   # the boot entries, Linux's first, and the MIND Core disk
sudo scripts/boot_switch.py once --reboot            # the next boot starts the stick, once
# … the run in MIND Core; its reboot, a panic, the watchdog or a power cut brings Linux back …
sudo scripts/boot_switch.py logs ~/mind-runs         # the MIND LOG volume copied, read-only, and the loader's mark read
```

**How it works.** The firmware has two variables:
- **`BootNext`** names the entry the next boot starts, and the firmware deletes it as that boot begins;
- **`BootOrder`** names every boot after that.

`once` sets `BootNext` to the stick's entry. If the stick has no entry, `once` makes one first with `efibootmgr --create-only`, labelled `MIND Core`. Nothing in the image or the bootloader changes.

**Which disk** (000-KRN-0257). The script finds the volumes labelled `MIND CORE` and `MIND LOG`, at any partition numbers, on an MBR or a GPT disk:
- **its entry** is the `MIND CORE` partition's, `HD(n,MBR,<signature>,…)` or `HD(n,GPT,<PARTUUID>,…)`, read from the disk's own table;
- **the disk Linux runs from** may hold them, as Ubuntu's disk with MIND Core's partitions beside its own does. Only the two volumes must not be mounted; Linux's other partitions are left as they are, read nor written;
- **the loader** is `\EFI\BOOT\BOOTX64.EFI` on x86 and `\EFI\BOOT\BOOTAA64.EFI` on aarch64, by the machine Linux runs on.

**Fast Boot off.** With the firmware's Fast Boot on, the Ryzen 9 5900HX ignored `BootNext` to the stick and started Ubuntu (2026-11-03); with it off, the switch ran with nobody at the machine. `once` says so each time.

**`--reboot`** asks systemd to restart in 5 s (`systemd-run`), so the restart outlives the command that ran the script, an Effector exec among them.

**What the script refuses**, saying why:
- Linux's entry (`BootCurrent`) is not first in `BootOrder`: a restart would not come back. Put it first in the firmware's setup.
- Linux was not started by UEFI.
- No MIND Core disk is attached, or several are (name one with `--disk`), or a disk has two volumes of either label.
- The `MIND CORE` or the `MIND LOG` volume is mounted.
- A partition the firmware cannot name: an MBR's logical partition, an unused GPT entry; or a machine with no MIND Core loader.

The script never writes `BootOrder`.

**`logs`** copies the whole `MIND LOG` volume into a new directory, then says one of:
- MIND Core booted since `once`, which new `BOOTNNNN.LOG` files it wrote, and whether `autorun.msh` ended;
- it did not boot. The firmware may skip USB disks with Fast Boot on, or ignore `BootNext`; Secure Boot with Microsoft's keys refuses the bootloader (section 6).

**How far a boot without a log got.** A boot log is written only once the stick's storage is up in MIND Core (`usb_host`, `usb_storage`, `vfs_server`), so a boot that stops before that leaves none. The loader leaves a mark on the `MIND CORE` volume, `MIND/REACHED`, at three points of each boot ([docs/update/slots.md](update/slots.md), 000-KRN-0211). `once` records its boot count, and `logs` says which of these a boot without a new log was:
- **the mark is unchanged:** the loader did not start. The firmware skipped the stick, ignored `BootNext`, or stopped before it;
- **`STARTED`:** the loader stopped before it had read and checked the kernel and the services;
- **`READ`:** it stopped after that, before boot services ended: choosing the display, or starting the processors;
- **`HANDOVER`:** it handed over to the kernel. The boot stopped in the kernel, `init` or the services before the log's first write. The watchdog restarts a kernel whose tick stops, but not a service that waits.

A stick written before the mark has none, and `logs` says so.

**An unattended run.** Put an `autorun.msh` at the stick's root after writing it. The shell runs it once at start ([docs/msh.md](msh.md)), and it can end with `reboot`. For example, `check` writes its full log to `log:`:

```
#!msh
requires: files sysinfo log lifecycle
check
reboot
```

`diag/full.msh` copied as `autorun.msh`, with `reboot` added as its last line, does the full hardware run. A step that asks the user (the camera, the firmware's variables) waits for an answer, so leave such steps out of a run with no one at the machine.

**A freeze.**
- On an Intel PC whose chipset the kernel knows, the chipset's watchdog restarts the machine within 30 s, and that restart is a boot into Linux. The kernel knows ICH9 to the 7-series PCH (the TCO timer behind the LPC bridge) and the PCHs from Cannon Lake's on, the 300 series and later (behind the SMBus controller, [801-KRN-0258](../issues-done/801-KRN-0258-a-trial-that-hangs-before-init-needs-a-watchdog.done)); the board's strap and the firmware must also let it clear `NO_REBOOT`. The boot line says `WATCHDOG: INTEL TCO ...` when it is armed, else `WATCHDOG: NONE (...)` and why: on the MacBook Pro `NO_REBOOT` stays set, so a freeze there waits for the power button. On the N100 the TCO is armed but its first expiry goes to the firmware's SMI (the firmware locks `TCO_EN` on), so the kernel arms the PCH's over-clocking watchdog beside it ([801-KRN-0259](../issues-done/801-KRN-0259-the-pchs-over-clocking-watchdog.done)), whose expiry resets the machine with no SMI: its line is `WATCHDOG: THE PCH'S OVER-CLOCKING WATCHDOG AT 0x1854 ...`. On the DEXP (2026-11-19) it reset a trial stopped before init within 30 s, and the fallback slot booted.
- On the Ryzen the AMD FCH's watchdog does the same ([213-KRN-0125](../issues/213-KRN-0125-the-amd-fch-watchdog.md)). It is checked against a model of its registers only, so the first runs show whether it holds: the boot line says `WATCHDOG: AMD FCH, A RESET AFTER 30 S ...` when it is armed. If it says `WATCHDOG: NONE`, a freeze waits for the power button.

**Turning it off with no screen or keyboard.** On an x86 machine whose firmware names a fixed-feature power button, a short press shuts MIND Core down as `poweroff` does: the services stopped, the disks written, then off. The next boot is a normal one. Holding the button for 4 s still cuts the power past MIND Core ([000-KRN-0216](../issues/000-KRN-0216-the-power-button-shuts-down-cleanly.md)). Cut twice in a row while the radios, sound or speech were starting, the next boot is a safe start that leaves those out until 120 s past `READY`; cut once, or after they settled, it is a normal one ([000-KRN-0217](../issues/000-KRN-0217-a-safe-start-that-leaves-out-only-what-it-suspects.md)). The boot log says which applies: `[INIT] THE POWER BUTTON SHUTS THE MACHINE DOWN` or `[INIT] THE POWER BUTTON IS NOT READ: …` with the reason.

**Effector's machines.** On a machine Effector works on (the Ryzen is one), only the maintainer runs `once --reboot`, after checking that no operation is active ([docs/effector.md](effector.md)).

## 11. One boot of MIND Core from Windows, and back

The same switch from Windows 10 or 11, for a PC such as the DEXP N100 that runs Windows from its own disk ([800-LNK-0037](../issues/800-LNK-0037-boot-switch-from-windows.md)). In PowerShell as administrator:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\boot_switch.ps1 status      # the boot entries, Windows' first, and the MIND Core disk
powershell -ExecutionPolicy Bypass -File scripts\boot_switch.ps1 once -Reboot  # the next boot starts the stick, once
# ... the run in MIND Core; its reboot, a panic, the watchdog or a power cut brings Windows back ...
powershell -ExecutionPolicy Bypass -File scripts\boot_switch.ps1 logs C:\mind-runs   # the MIND LOG volume copied, and the loader's mark read
```

**What it does,** as section 10 describes, through the firmware's variables themselves:
- it reads and writes `Boot####` and `BootNext` with `Get/SetFirmwareEnvironmentVariableEx`, which needs an administrator (`SeSystemEnvironmentPrivilege`);
- it finds the stick's entry by its first partition (`HD(1,MBR,signature,start,size)`, the signature and partition read from the disk's MBR);
- if there is none, it makes one, `MIND Core` with `\EFI\BOOT\BOOTX64.EFI`, at the lowest free number from `Boot0000` to `Boot00FF`;
- `-Disk N` names the disk by its number in Windows' Disk Management when several hold MIND Core.

It refuses what `boot_switch.py` refuses, Windows standing for Linux. It never writes `BootOrder`. `-Reboot` asks Windows to restart in 5 s (`shutdown /r /t 5`). The state is kept in `%ProgramData%\mind-boot-switch.json`.

**Windows writes to the stick.** It mounts the stick's FAT volumes and may write to them: `System Volume Information`, and `$RECYCLE.BIN` when a file is deleted there. Such writes cut short by a hard reset damaged a stick's FAT once (2026-11-05). So:
- restart with `shutdown /r` or `-Reboot`, never with the power button, while Windows runs;
- delete nothing on the stick from Windows;
- `logs` leaves Windows' two folders out of its copy.

**Checked** against a modelled firmware and disks by `tests/boot_switch_ps1_test.ps1` (Windows PowerShell 5.1 or PowerShell 7: `powershell -ExecutionPolicy Bypass -File tests\boot_switch_ps1_test.ps1`). The firmware calls themselves are not yet run on a real machine.

## 12. The installer ISO (first step, QEMU only)

`scripts/make_iso.py` makes a hybrid ISO of the build ([352-UPD-0047](../issues/352-UPD-0047-an-installer-iso.md)):

```bash
python3 scripts/make_iso.py                 # dist/mind-core-x86_64.iso; --slots puts the build in slot A, as make_usb_image.py --slots
```

**What it holds:**
- an ISO 9660 volume whose El Torito catalog has one EFI entry, the boot volume: a FAT16 image with the same files as the USB image, under the same signed manifest;
- an MBR whose one entry, the EFI system partition, is that same image at 1 MiB.

Every date in it is the build's (`SOURCE_DATE_EPOCH` or the commit's), so the same build gives the same bytes. It needs `mkfs.fat` and mtools.

**What is shown, in QEMU only** (the `iso` suite; x86 with OVMF and an IDE CD-ROM, aarch64 with AAVMF and a SCSI CD-ROM), from a CD-ROM and from a USB disk:
- the loader reads the kernel and the services from the El Torito volume and checks them against the manifest;
- then it reads the whole volume into memory ([352-KRN-0268](../issues-done/352-KRN-0268-the-live-volume-in-memory.done)): `ramdisk#2` serves it read-only, and the system mounts it as its boot volume;
- programs run from it, and nothing is written to the medium;
- the system writes nothing of its own ([352-KRN-0269](../issues-done/352-KRN-0269-the-installer-service.done)): the block store runs on `ramdisk#1`, and there is no update zone;
- `vfs_server` holds every other disk whole for the installer, and names the live medium as refused.

**What does not work yet:**
- **the installer onto a disk** is [352-UPD-0048](../issues/352-UPD-0048-the-installer-onto-a-disk-of-this-machine.md). Its writer and service are made (352-KRN-0269) and shown on disk images on the host. The shell's `install` command, `APP`'s, is not made yet, so nothing installs from the live system so far;
- **a real machine** is not tried.

A stick is written with the ISO by `dd` or the USB writers, as with the `.img`. The firmware takes its El Torito entry on a disk too, so a stick runs from memory as a disc does.
