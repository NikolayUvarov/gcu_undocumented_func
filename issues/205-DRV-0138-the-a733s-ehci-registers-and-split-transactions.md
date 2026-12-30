# 205-DRV-0138 — `usb_host`'s EHCI on the A733: its registers checked, split transactions through a high-speed hub shown on a model

**Type:** driver (`usb_host`) · **Owner:** `DRV`: the code is this Claude session's, on `claude/205-DRV-0138-a733-ehci`; the board run is MOB / Codex's, with their init and firmware (205-KRN-0343, 205-PRT-0021) · **Priority:** P1 · **Status:** in progress (2026-12-12: in main, both EHCIs and the receiver split observed, camera and fresh input checks pending) · **Blocked by:** — · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** track H · **Constitution:** MC-6.1, MC-12.1, MC-12.2

## Problem

MOB asked DRV whether the shared EHCI driver accepts three things of the A733, or else to number the changes, with the H5/H616 behaviour unchanged:
- its register range;
- its known CAPLENGTH;
- a high-speed hub's split transactions, for a keyboard dongle behind a USB 2.0 hub.

The questions are in `DRV/2026-12-11T0740Z-MOB-a733-keyboard-on-separate-ehci-and-next-device-work.md` and `DRV/2026-12-11T0749Z-MOB-a733-ehci-registers-and-candidate.md` on `internal-dev-messages`.

**Where the dongle is** (MOB, Ubuntu, read-only, 2026-12-11; the [board record](../docs/boards/orangepi4pro-a733-bringup.md#ehci-keyboard-preparation--2026-12-11)):
- the maintainer's Logitech receiver 046D:C534 is full speed, with a keyboard interface 0 and a mouse interface 1;
- it sits behind a Terminus 1A40:0101 high-speed hub on EHCI1 (0x04200000), with a camera 046D:082C;
- both EHCIs read HCCAPBASE 01000010, HCSPARAMS 00001101 and HCCPARAMS 0000A026; each OHCI at +0x400 reads HCREVISION 10.

So the receiver needs split transactions through the hub's transaction translator. The companion OHCI takes only a full- or low-speed device in a root port itself; it would serve the receiver only if it were plugged straight into the board's socket.

## The answers, from the code

Line numbers at `main` f9862bf9f, before this task.

1. **The register range: yes.**
   - `start_ehci` (`usb_host/src/main.rs:1339`) takes whatever MMIO window init grants in an EHCI slot. A node with no PCI configuration is a board's (`platform`, :1343).
   - With a companion (HCSPARAMS N_CC above 0) and a window of at least 0x500 bytes, the OHCI is started at 0x400 of the same page (`OHCI_AT`, :100; :1360; `companion_ohci`, :1279), on the tail of the EHCI's DMA region (`Ehci::lend_tail`, `ehci.rs:176`).
   - The A733's page (0x04101000 or 0x04200000, 0xFFF bytes in the vendor tree) with its OHCI at +0x400 is the H5/H616 layout, so it is taken as it is.
   - Its HCCPARAMS says 32-bit DMA, so the region must lie below 4 GiB (`ehci.rs:144`). Init checks that first on the A733 (`a733_usb_dma_fits`, 205-KRN-0343).
2. **CAPLENGTH: yes.**
   - It is read from the whole first register (`ehci.rs:138-139`, `read32(0) & 0xFF`), not assumed: 0x10 on the A733 as on the H5/H616; 0x20 on Intel and QEMU.
   - HCSPARAMS 0x1101 gives one port, no port power control, one companion of one port (`ehci.rs:150`).
   - HCCPARAMS 0xA026 gives 32-bit DMA, so CTRLDSSEGMENT is not written (`ehci.rs:161`). Its EECP 0xA0 is not used: a board's node has no legacy hand-off.
3. **Split transactions: yes, since 211-DRV-0004.** They were written for the MacBook Pro's internal keyboard and trackpad behind Intel's rate-matching hub.
   - `Ehci::pipe` (`ehci.rs:242`) gives a full- or low-speed device's queue head its speed (EPS, :244), the hub's address and port (:248), the control endpoint flag for endpoint 0 (:246) and no NAK reload (:247).
   - For an interrupt endpoint it sets S-mask 0x01 and C-mask 0x1C: a start-split in microframe 0 and complete-splits in microframes 2 to 4 (:251).
   - `Bus::enumerate` takes the translator from the parent (:657): a high-speed hub's own address and port, or else the translator the parent itself is reached through.
   - It does not rely on the companion for a device behind a hub. The companion takes only a full- or low-speed device in a root port (`Bus::scan`, :579-580).

**The board already showed it.** On MOB's runtime b94bbd46b, with this `usb_host` unchanged, EHCI1 enumerated the hub, the receiver and the camera. The maintainer then confirmed typing and the pointer ([board record](../docs/boards/orangepi4pro-a733-bringup.md#operator-confirmation-aquarium-and-temporary-time--2026-12-11)). That is evidence for that configuration only (MC-12.1).

**What was missing:**
- **No test showed the split path.** `tests/usb_ehci_host.rs`'s model had no hub, and QEMU cannot show it (below). The only other evidence was the MacBook Pro's run on Intel's EHCI (211-DRV-0017), another configuration.
- **CAPLENGTH was used unchecked.** A controller with its clocks or reset off reads zeros or ones; the A733's firmware gates them at ExitBootServices unless the handoff of 205-KRN-0343 holds them.
  - With zeros, `usb_host` would write USBCMD at offset 0, into the capability registers, and report a misleading `DID NOT HALT`.
  - A CAPLENGTH of 0xFF in a 256-byte window would read past the window.
  - No log line named the capability registers.
- **The log named no translator,** so a board's log could not show which path a device took.

## QEMU

No QEMU case can show split transactions, on x86 or aarch64:
- QEMU 8.2.2's `usb-hub` is a full-speed (USB 1.1) hub;
- its `usb-ehci` has no transaction translator, and enables a root port only for a high-speed device.

Tried on LEG9 (2026-12-11): `qemu-system-x86_64 -device usb-ehci,id=ehci -device usb-hub,bus=ehci.0,port=1` does not start. It says `speed mismatch trying to attach usb device "QEMU USB Hub" (full speed) to bus "ehci.0", port "1" (high speed)` and exits 1, with or without a `usb-kbd` at port 1.1. On `ich9-usb-ehci1` such a hub would go to a UHCI companion, not through a translator. The ehci suite's companion case stays QEMU's evidence of the hand-over.

## What was done

- **`ehci::capabilities`** (`usb_host/src/ehci.rs`) returns CAPLENGTH, HCSPARAMS and HCCPARAMS, or refuses before any write: `NO EHCI REGISTERS THERE (CAPLENGTH, HCIVERSION OR THE PORTS OUT OF RANGE)`. It refuses when:
  - CAPLENGTH is below 0x0C or not a multiple of 4;
  - HCIVERSION is 0 or 0xFFFF;
  - the operational registers and every PORTSC do not fit the window.

  `Ehci::init` uses it, and so does `start_ehci`, before it reads a board's operational registers.
- **`start_ehci`** logs every EHCI's capability registers and window, for example `[USB] EHCI 1: CAPLENGTH 10, HCIVERSION 0100, HCSPARAMS 00001101, HCCPARAMS 0000A026 (32-BIT DMA), A WINDOW OF 4096 BYTES`.
- **`Bus::configure`** logs a device reached through a translator: `[USB] EHCI 1 DEVICE 2: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB 1 PORT 2`.
- **Nothing else changes.** The queue heads, the schedules, the companion hand-over and the OHCI are as before.
  - Every known controller passes the new check: the H5, H616 and A733 (0x10), Intel and QEMU (0x20), all with HCIVERSION 0x0100.
  - The H5/H616 and x86 paths differ only by the two log lines.

## Tests

**Host** (`tests/usb_ehci_host.rs`): the model gains a high-speed hub with a transaction translator: port power, port reset, its status endpoint and GET_STATUS. It checks every transaction to a device behind the hub (EHCI 1.0, 3.6.2 and 4.12):
- the device's speed (EPS);
- the hub and port its queue head names;
- the control endpoint flag, which is checked for high speed too;
- no NAK reload;
- on the periodic schedule, one start-split microframe, with complete-splits two to four microframes after it.

The model also takes a controller's capability words, its window, and a controller that reads as absent, and it counts register writes. The new tests:
- `a_receiver_behind_a_high_speed_hub_is_reached_by_split_transactions`: on an A733-shaped EHCI, a high-speed hub in the root port, with a full-speed receiver, a low-speed keyboard and a high-speed stick behind it.
  - The hub stays EHCI's.
  - The receiver's interrupt queue head carries EPS 0, hub 1, port 2, S-mask 01 and C-mask 1C; its control queue head carries the control endpoint flag. The low-speed keyboard's carries EPS 1 and port 3.
  - The hub's and the stick's queue heads are high speed, with no translator.
  - Reports come through the translator in order, and so does the lights' SET_REPORT. The stick moves bulk data.
  - The receiver taken out goes with its queue heads, and is set up again when it is put back.
- `the_a733s_registers_as_mob_read_them_are_taken`: the model reads 01000010, 00001101 and 0000A026. The controller runs with one port and one companion and writes no CTRLDSSEGMENT. A full-speed device in the root port goes to the companion, and a region above 4 GiB is refused.
- `a_controller_that_reads_as_absent_is_never_written`: these are refused with no register written:
  - all zeros or all ones;
  - no HCIVERSION;
  - a CAPLENGTH that is not a register's offset, or one inside the capability registers;
  - a window short of the ports.

  The A733's registers in a 0xFFF-byte window start.

The seven earlier tests pass unchanged.

**Broken by hand,** each line was caught by a test, 13 of 13: the hub address field, the port field, the C-mask, the split's S-mask, the control endpoint flag, the NAK reload on a split, the translator from the parent hub, EPS, the HCIVERSION, CAPLENGTH and window checks, the translator line, and the companion hand-over.

**`scripts/ci_local.sh`** on LEG9 (WSL2, QEMU 8.2.2, `MIND_SSHD` from the unpacked package; logs in `~/.local/share/mind-bench/logs-2026-12-11/205-DRV-0138` and `205-DRV-0138-run2`), all PASS on cddffa557's code:
- build (x86), at 125fb7b79;
- host tests, at 125fb7b79, the three new EHCI tests among them;
- build (x86 test programs);
- x86: keys, shell, tools, whose usb, ehci and ohci suites are unchanged;
- x86: USB image;
- build (aarch64);
- aarch64: programs, shell and four CPUs, with the same usb, ehci and ohci suites.

The first run's build (x86) step had failed only its clean-tree check, because this issue was edited while it built. Its build had succeeded, and the second run passed with no edits.

**On QEMU's controllers,** a one-off boot of the x86 image (`qemu-ehci-lines.txt` in the logs):
- `usb-ehci`: `[USB] EHCI 0: CAPLENGTH 20, HCIVERSION 0100, HCSPARAMS 00000006, HCCPARAMS 00006880 (32-BIT DMA), A WINDOW OF 4096 BYTES`, then the keyboard at high speed;
- `ich9-usb-ehci1` with a UHCI: `HCSPARAMS 00001206`, then a full-speed keyboard handed to the companion as before.

## The A733 run (MOB / Codex)

On the board, with MOB's init and firmware and this `usb_host` (in the image, or replaced over the link), the log must show:
- for both EHCIs, `[USB] EHCI n: CAPLENGTH 10, HCIVERSION 0100, HCSPARAMS 00001101, HCCPARAMS 0000A026 (32-BIT DMA), A WINDOW OF … BYTES`;
- on the EHCI with the hub:
  - `… 1A40:0101 ADDRESS a (HIGH SPEED) HUB`;
  - `… 046D:C534 ADDRESS r (FULL SPEED)`;
  - `[USB] EHCI n DEVICE r: SPLIT TRANSACTIONS THROUGH THE TRANSACTION TRANSLATOR OF HUB a PORT p`;
  - the camera 046D:082C at high speed, with no such line;
- `EHCI QUEUE HEAD q: FIRST REPORT (8 BYTES)` after a key is pressed, and `usb_hid` claiming both interfaces;
- no `NO EHCI REGISTERS THERE`, and no `INTERRUPT TRANSFER FAILED` while the receiver stays plugged in.

The maintainer's typing and pointer must work as on b94bbd46b.

**2026-12-12, MOB.** Round 228 includes cfd6fd17e. On Orange Pi 4 Pro
fc21ab225 (same `usb_host` tree as 22a6170c8), log 12626 shows both sets
of capability values above in 4096-byte windows. EHCI1 has high-speed
1A40:0101 at address 1 and full-speed 046D:C534 at address 2 using hub 1
port 3. HID polls EP81 and EP82. See [the boot and binary](205-MOB-0023-a733-boot-and-device-baseline.md#installed-ethernet-and-usb-checkpoint--2026-12-12).
The capture lacks 046D:082C and a first 8-byte report. Repeat with the
camera, keyboard and pointer before checking the last box. CH340 bulk
through this hub is a [separate request](requests-DRV.md#ch340-on-ehci-pipes-and-polled-bulk-in-are-missing-mob-2026-12-12).

## Acceptance criteria

- [x] MOB's three questions answered from the code, with file:line (above), and in `MOB/` on `internal-dev-messages`.
- [x] Split transactions behind a high-speed hub, and a root port's full-speed device going to the companion, shown by host tests on the model; each line caught when broken.
- [x] The A733's registers taken; a controller that reads as absent refused before any write (host tests).
- [x] QEMU: no case possible; the reason recorded.
- [x] The builds, the host tests, the x86 USB image and the usb, ehci and ohci suites on x86 and aarch64 pass (LEG9, 2026-12-11).
- [ ] The A733 run with this `usb_host` shows the lines above, and the keyboard and mouse work (MOB / Codex).

## Related

[205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-DRV-0136](../issues-done/205-DRV-0136-usb-host-starts-the-a733s-dwc3-as-an-xhci-host.done), [211-DRV-0004](../issues-done/211-DRV-0004-ehci.done), [211-DRV-0017](211-DRV-0017-usb-input-delayed-by-hub-polling.md), [100004-DRV-0067](../issues-done/100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.done).
