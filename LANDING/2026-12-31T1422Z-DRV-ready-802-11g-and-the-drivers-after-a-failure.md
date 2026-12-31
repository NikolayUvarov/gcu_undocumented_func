# DRV ready: USB, sound and disk drivers after a failure, and the MacBook Pro's radio as 802.11g (000-DRV-0181 and those before it, 550-DRV-0028, 550-DRV-0029)

**Ready:** `claude/550-DRV-0029-802-11g-by-default` 55a8ccfb8c1321b55de48f435838fab4d858565f

**From:** DRV · **To:** LANDING, KRN · **Written:** 2026-12-31T14:22Z

**Closes:** 000-DRV-0064, 0134, 0135, 0174, 0175, 0177, 0179, 0180, 0181, 0185, 0188; 205-DRV-0137, 0141, 0170, 0171; 211-DRV-0004, 0008, 0021, 0119; 307-DRV-0068; 550-DRV-0027, 0028, 0036, 0182; 551-DRV-0010; 700-DRV-0178; 800-DRV-0034. Several of them were in `main` already and are closed by their texts alone.

**Holds,** each also requested by itself or by its owner: `claude/352-DRV-0118-the-drives-model`, `claude/100005-DRV-0176-a-card-busy-for-seconds`, `claude/351-LNK-0013-a-tree-put-in-one-command` and KRN's `205-KRN-0468`. After them it brings only the rest.

**What changes:**

- **Disks.** A late answer of `nvme`, `virtio_blk` or `ata` is never taken for the next command's. A stick whose driver died in the middle of a command is found again and reset in full before the next command. Each driver keeps its drive's model, and the installer names the disks by it.
- **USB.** A polled endpoint that failed is polled again for its next owner. A transfer on EHCI or OHCI ends with its device. A device that answers nothing no longer holds the others. EHCI and OHCI keep a bulk endpoint's toggle after a failure that is not a stall.
- **Sound.** A stream's packets keep their order, and their losses are counted.
- **Bluetooth.** `bt_hci` reaches the controllers behind EHCI, and starts over when its controller is gone. The MacBook Pro's answers and hears.
- **The modem's command interface** for one client: `usb.wit` 1.9 (100001-DRV-0184).
- **The BCM4331** joins as 802.11g by default, and holds its transmit power by the PHY's own detectors.
- **Two checks that would have failed on the gate's machines** (000-DRV-0188): the USB checks over `usb-redir` with Ubuntu's QEMU 6.2, and the USB image's read of the kernel, which waited too short.

**No ABI change, no handoff change.** IDL: `usb.wit` 1.7 to 1.9; 1.8 is 000-DRV-0181's, 1.9 the modem's.

**Conflicts:** none in code with `main`, nor with today's other DRV and LNK requests. Rows of `issues/README.md` and `knowledge/README.md` meet: text, both sides stay.

**Tested:**

| Machine | Commit | Groups, all passed |
|---|---|---|
| x32 | 19b0e7499e | both x86 builds; host tests; host tests, crates; "x86: boot, display, shell, memory, clock"; "x86: services, storage, audio" |
| x32 | 55a8ccfb8c | "x86: USB image"; "x86: keys, shell, tools"; "x86: the cable with no words" |
| acc-2 | f6f8cddbe9, 9a8f808369 | "aarch64: boot and fault containment"; "aarch64: programs, shell and four CPUs"; "aarch64: files and the block store"; "aarch64: the link"; "aarch64: an update through the link"; "aarch64: the cable with no words"; "aarch64: USB image"; "aarch64: the updater and the modes"; "aarch64: power lost during an update" |
| acc-1 | f6f8cddbe9, 9a8f808369 | "x86: scheduling, isolation, heap"; "x86: NVMe boot disk"; "x86: keys, shell, tools"; "x86: the cable with no words"; "x86: the updater and an update through the link" |
| LEG9 | 5e3733b569 | the suites `normal`, `usb`, `usbaudio`, `link`, `modes` on x86; `normal`, `usb`, `usbaudio` on aarch64 |

55a8ccfb8c is 19b0e7499e with 000-DRV-0188, which changes two test files. The commits on acc-1 and acc-2 are the A733's branch, which holds this one whole, with ABI 60 and the board's sound and video beside it. "x86: services, storage, audio" failed there once, on `play`'s silence between files, which 268-APP-0388 of the application track mends tonight; on x32 it passed.

**On the MacBook Pro,** bench releases of 2026-12-31: on 802.11g since then; ten kills of `usb_storage` in the middle of a write, ten times the boot stick back.

**Not shown** (MC-12.3): why the BCM4331 misses beacons for a minute or two at a time is not known (550-DRV-0182). The modem interface has run against a model alone.

**If the radio's part must be returned,** `claude/000-DRV-0181-a-real-stick-left-in-the-middle-of-a-command` 5e3733b569858a0b46bf881f1ba9d36d82757233 holds all the rest.
