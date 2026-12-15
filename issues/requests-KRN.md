# Requests for the kernel track (KRN), not numbered yet

**Owner:** kernel track · **Status:** open (9 requests waiting: USB hardware report retention, Ryzen desktop generation, TPM2 start method 2 and mcopy on a terminal (MOB, 2026-12-14), A733 SDIO in init for DRV-0141 (MOB, 2026-12-13), `msgd` as a `FLOW_ONLY` boot service, COM's, 2026-12-12, for 950-COM-0017; the screenshot while a desk is lent, APP's, 2026-12-10; the PS/2 key press and the ASTRA branch's Realtek staging note, 2026-10-23; the front task held for the compositor's comparison of its whole screen (APP's, 2026-12-13, for 000-APP-0188) became [000-KRN-0381](000-KRN-0381-the-compositors-comparison-a-word-at-a-time.md) (2026-12-13); the A733 v300 mapping for 205-PRT-0023 (MOB, 2026-12-13) became [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md), with the contained read [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md) (2026-12-13); `msg` in the network QEMU gate groups (COM's, 2026-12-11, for 950-COM-0003) became [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done), with the other clients' and the agents' suites, in a group of their own (2026-12-12); the A733's R_TWI2 for the HYM8563 clock (MOB's, 2026-12-12) became [205-KRN-0360](205-KRN-0360-a733s-r-twi2-in-init.md), delegated to MOB (2026-12-12); the proxy as a boot service and `timed` in the proxy-only mode (the maintainer's through EFF, 2026-12-12, for 104000) became [104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md) (2026-12-12); DEV's ELF `PT_TLS`, threads with a wait on a word, mappings and a package's helpers (2026-12-11), with APP's step 2 and part 2 of programs larger than 8 MiB (2026-11-27, whose step 1 became [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md)), became [650-KRN-0354](650-KRN-0354-elf-tls-and-the-thread-pointer.md), [650-KRN-0355](650-KRN-0355-threads-in-one-address-space-and-a-wait-on-a-word.md), [262-KRN-0356](262-KRN-0356-large-images-shared-and-in-pieces.md), [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md) and [264-KRN-0358](264-KRN-0358-a-packages-own-helper-programs.md) (2026-12-12); the Effector services' private state on the A733's Live boot (MOB's, 2026-12-12) became [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done) (2026-12-12); aarch64's SHA2 in `cpu_features` (STO's, 2026-12-11, for 310-STO-0059) became [310-KRN-0351](310-KRN-0351-sha2-in-cpu-features.md) (2026-12-11); the pointer put back on a screen (APP's, 2026-12-10) became [177-KRN-0347](../issues-done/177-KRN-0347-the-pointer-put-back-on-a-screen.done) (2026-12-10); the screen's mode chosen by the user (APP's, 2026-11-30, for `KRN` and `PRT`) became [100004-KRN-0324](100004-KRN-0324-the-screens-mode-chosen-by-the-user.md) (2026-12-02); the shell's owner client of `effector_gw` (APP's, 2026-11-14) became [801-KRN-0246](../issues-done/801-KRN-0246-the-shells-owner-client-of-the-effector-gateway.done); the `tools` suite in an aarch64 group (APP's, 2026-11-13) became [000-KRN-0240](../issues-done/000-KRN-0240-the-tools-suite-in-an-aarch64-group.done); a calendar clock for `blockstore` (STO's, 2026-11-13) became [312-KRN-0239](../issues-done/312-KRN-0239-a-calendar-clock-for-blockstore.done); the copy's partition on a real machine (STO's) became [307-KRN-0236](307-KRN-0236-the-copys-partition-on-a-real-machine.md), `init` starting the clipboard service (APP's) [000-KRN-0235](../issues-done/000-KRN-0235-init-starts-the-clipboard-service.done), and a program's own directory in the store (STO's) [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md) (2026-11-12); APP's scope and memory for `tts`'s neural voice became [252-KRN-0230](../issues-done/252-KRN-0230-tts-reads-the-neural-voice.done) (2026-11-10); APP's wiping of `secret-line`'s binding buffer became [000-KRN-0226](../issues-done/000-KRN-0226-an-idl-clients-call-buffer-wiped-before-it-is-freed.done) (2026-11-09); STO's store client for the updater, 2026-11-08, became [351-KRN-0218](../issues-done/351-KRN-0218-the-updaters-store-client.done); STO's second store disk for the block store's copy became [309-KRN-0209](../issues-done/309-KRN-0209-a-second-store-disk-for-the-block-stores-copy.done) (2026-11-04); STO's store volumes after a restart of `storefs` became [311-KRN-0207](../issues-done/311-KRN-0207-mind-fs-opens-a-volumes-root-again-after-its-service-restarts.done) (2026-11-04); STO's client that may recover the volume key became [308-KRN-0204](../issues-done/308-KRN-0204-a-store-client-that-may-recover-the-volume-key.done), with [308-KRN-0205](../issues-done/308-KRN-0205-the-boot-waits-for-keystores-passphrase.done) and STO's [308-NET-0055](../issues-done/308-NET-0055-keystores-passphrase-without-a-tpm.done) (2026-11-04); `storefs`'s start, its files clients and a `conflict` error (STO, 2026-10-30) became [311-KRN-0189](../issues-done/311-KRN-0189-a-conflict-error-in-vfs-wit.done) and [311-KRN-0190](../issues-done/311-KRN-0190-storefs-at-boot-and-its-clients.done); the block store's volume key kept by `keystore` and its endpoint with the badge right (STO, 2026-10-29) became [308-KRN-0183](../issues-done/308-KRN-0183-a-secrets-client-for-blockstore.done) and [308-KRN-0184](../issues-done/308-KRN-0184-blockstore-badges-its-own-clients.done); memory and CPUs for large models, for 262, became [262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done) to [262-KRN-0164](../issues-done/262-KRN-0164-stacks-larger-than-64-kib.done) (0160, 0162 to 0164 done); the applications from the booted slot became [351-KRN-0151](351-KRN-0151-applications-from-the-booted-slot.md); the across field in absolute pointer events became [211-KRN-0150](../issues-done/211-KRN-0150-an-across-field-in-absolute-pointer-events.done) and a key code for PrintScreen [000-KRN-0149](../issues-done/000-KRN-0149-a-key-code-for-print-screen.done); the loader's helper on a disk with boot slots became [109-KRN-0133](../issues-done/109-KRN-0133-helpers-from-the-booted-slot.done), the loader's memory request above its quota [000-KRN-0134](../issues-done/000-KRN-0134-a-memory-request-above-the-loaders-quota.done); the safe start's prepared plans became [000-KRN-0131](000-KRN-0131-a-safe-start-prepares-what-it-leaves-out.md); the CPU-budget wording of the threat model became [000-KRN-0130](../issues-done/000-KRN-0130-the-threat-model-states-the-cpu-budgets.done); the SSH service became [351-KRN-0115](../issues-done/351-KRN-0115-the-ssh-service-in-the-boot-services.done), the shell's client of the updater [351-KRN-0116](351-KRN-0116-the-shells-client-of-the-updater.md), the updater's loader client [109-KRN-0117](109-KRN-0117-a-loader-client-that-only-starts-helpers.md), the shell's audio levels [000-KRN-0118](000-KRN-0118-the-shells-audio-client-may-change-the-levels.md), the Effector agent's boot images and grants [750-KRN-0119](../issues-done/750-KRN-0119-boot-images-and-grants-for-effector.done), its writable scopes [750-KRN-0120](../issues-done/750-KRN-0120-writable-scopes-for-a-service.done) and its lifecycle client [750-KRN-0121](../issues-done/750-KRN-0121-a-lifecycle-client-for-named-services.done), the RTL8852BE's platform power policy [213-KRN-0122](213-KRN-0122-platform-power-policy-for-the-wlan-device.md) and its radio endpoint [213-KRN-0123](213-KRN-0123-the-rtl8852be-radio-endpoint.md); the aarch64 boot check's wait for the block store's `READY` was done in [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done); the Wi-Fi station in the boot services, `keystore`'s client for it and the station's configuration slot became [550-KRN-0097](../issues-done/550-KRN-0097-the-wifi-station-in-the-boot-services.done), the read-only card client and the badged TLS client [000-KRN-0109](../issues-done/000-KRN-0109-the-shells-clients-may-badge-for-programs.done); a launch session holding every launch slot became [000-KRN-0101](../issues-done/000-KRN-0101-a-launch-session-holds-every-launch-slot.done), `init` saying whether it confirmed a trial boot [000-KRN-0102](../issues-done/000-KRN-0102-init-says-how-the-boot-went.done), the tools stopping when their console is gone [176-KRN-0103](../issues-done/176-KRN-0103-the-tools-stop-when-their-console-is-gone.done); a drive that comes back checked to hold the same volumes became [000-KRN-0079](../issues-done/000-KRN-0079-a-returning-drive-is-checked-to-be-the-same-medium.done), the BCM4331's core stopped before its bus mastering became [550-KRN-0082](../issues-done/550-KRN-0082-the-bcm4331-core-stopped-before-its-bus-mastering.done), the badge right became [000-KRN-0073](../issues-done/000-KRN-0073-a-badge-set-only-with-the-right-to-set-it.done), the IDL fuzzer in CI became [000-KRN-0069](../issues-done/000-KRN-0069-the-idl-fuzzer-in-ci.done), bus mastering off at boot [550-KRN-0070](../issues-done/550-KRN-0070-bus-mastering-off-until-a-driver-has-the-device.done), blockstore's quota [251-KRN-0071](../issues-done/251-KRN-0071-a-memory-quota-for-blockstore.done), the FAT free count [251-KRN-0072](../issues-done/251-KRN-0072-free-clusters-counted-a-fat-sector-at-a-time.done); QEMU's vvfat crash in the aarch64 boot suite is [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done))

The kernel track numbers its own tasks (`NNN-KRN-MMMM`), so requests from other tracks wait here. The kernel track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

MOB's A733 GMAC210 resources (2026-12-11, for 205-DRV-0140; written on MOB's branch) became [205-KRN-0352](../issues-done/205-KRN-0352-a733s-gmac-in-init.done), delegated to MOB (2026-12-12).

MOB's A733 USB platform grants and storage service binding (2026-12-10) became [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) and [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md) (2026-12-10).

MOB's A733 platform resources (2026-12-09) became [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md), the device tree in the kernel, and [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), the NPU's resources (2026-12-09).

DRV's H5 display restart that could not recover its scan-out (2026-12-08) became [100004-KRN-0332](100004-KRN-0332-init-reads-the-boot-screens-address-under-its-own-observe.md) (2026-12-09).

EFF's heartbeat worker on one CPU (2026-12-08) became [801-KRN-0333](../issues-done/801-KRN-0333-two-workers-on-one-cpu.done) (2026-12-09).

APP's `tts` workers by its line of `data/memory.conf` (2026-12-09) became [178-KRN-0337](../issues-done/178-KRN-0337-tts-workers-by-its-line.done) (2026-12-09).

DRV's H5 compositor snapshot diagnostics (2026-12-07) became [100004-KRN-0334](100004-KRN-0334-the-compositors-minute-of-copies.md) (2026-12-09).

The request on `bcm_wifi`'s DMA region and interrupt became [550-KRN-0091](550-KRN-0091-bcm-wifi-dma-and-its-interrupt.md) (2026-10-12). NRL's request for its host checks in CI became [900-KRN-0174](900-KRN-0174-nrl-checks-in-ci.md) (2026-10-28).

STO's `block.wit` 2.2, what a flush is on a drive (for 307-STO-0055), became [307-KRN-0311](../issues-done/307-KRN-0311-block-wit-2-2-what-a-flush-is-on-a-drive.done) (2026-11-30), made by STO at its offer.

APP's reading client of the updater lent to a program (for 100003-APP-0151) became [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) (2026-11-28).

NET's station endpoint with the badge right (for 550-NET-0058) became [550-KRN-0213](../issues-done/550-KRN-0213-the-stations-endpoint-may-badge-its-reading-client.done) (2026-11-05).

The store's own partition (STO, for 307) became [307-KRN-0177](../issues-done/307-KRN-0177-the-stores-own-partition-classified-and-granted.done), and the model service `nnd` (APP, for 262-APP-0112) [262-KRN-0178](262-KRN-0178-nnd-as-a-boot-service.md) with the wait on a shared word [262-KRN-0179](262-KRN-0179-a-wait-on-a-shared-word.md) (2026-10-28).

## A PS/2 key press lost once on its way to `wm` (x86, after 000-KRN-0083)

**Recorded by:** the tools track (`APP`), 2026-10-11, from its local gate (the branch at bd4bc48 merged with `main` at f7e7a8a).

### Problem

The QEMU `wm` suite (x86, 4 CPUs) failed once in "x86: keys, shell, tools":

- It typed `reboot` and Enter into the shell's window with QEMU's `sendkey`, a key every 80 ms.
- `wm` logs a state line for each key press it reads (`mind::input::read_input`), and logged 6 for the 7 presses.
- So one press did not reach `wm`. The shell never asked `RESTART THE MACHINE? (Y/N)`.

The same build passed the whole suite when it ran again. Nothing in the tools track's change touches the path from `ps2_kbd` to `wm`. `main` had just brought the 1 ms tick (000-KRN-0083).

### Plan (a proposal; the kernel track decides)

- Look at where a press can be dropped between `ps2_kbd` and a listener, for example a full queue or a press and its release in one read.
- If it can, count the drops where the log shows them.

### Acceptance criteria

The `wm` suite types its lines with no press lost in repeated runs, or a drop is logged where it happens.

### Progress (the kernel track, 2026-10-14)

No cause found yet. What was ruled out, and what is left:

- **QEMU's PS/2 queue.** QEMU 8.2.2 keeps at most 16 bytes of keyboard data and drops what comes beyond them (`ps2_queue` in `hw/input/ps2.c`). With the translated scan code set a key is one byte down and one up, so `reboot` and Enter are 14 bytes: they fit even if the driver read nothing meanwhile.
- **The interrupt.** IRQ 1 goes through the 8259 PIC. The kernel masks the line until `ps2_kbd` acks it, and a masked 8259 still latches an edge (QEMU's `pic_set_irq` too), so a byte that arrives between the driver's last read and its ack still interrupts once the line is unmasked.
- **`ps2_kbd` and the decoder** read every byte while the controller has one, and only Pause's six bytes are skipped.
- **Where the kernel can drop a key** on its way to the task in front:
  - a full ring of 64 events (`INPUT_QUEUE`) gives up its oldest;
  - a change of focus empties both tasks' rings (`focus`).

  Neither fits one press in seven while `wm` keeps the focus.
- **Asked of the tools track if it fails again:** the run's serial log and `wm`'s state lines around the lost key, and whether `wm` logs one line for each event it reads or one for each read. If it can read two presses in one call, "6 lines for 7 presses" may be two presses in one line, and the press that went missing may be the Enter the shell needed.

## Realtek staging integration assigned to the ASTRA auditor

The maintainer's 2026-10-15 network assignment is tracked in
[213-KRN-0114](213-KRN-0114-realtek-driver-startup.md). ASTRA imports the kernel
owner's original ABI 10/WLAN startup commits, then adds checked non-mastering
BAR/start control, Realtek boot grants and the ABI 11 transition. This is the
bounded integration dependency of DRV-0031/0032, not ownership of the remaining
kernel backlog. No change is sent to the kernel owner's branch. Physical
MacBook/Ryzen evidence and the deferred ARM gate remain open.

## The screenshot while a desk is lent (for 177-APP-0094)

**Asked by:** the tools track (APP), 2026-12-10 · **For:** [177-APP-0094](177-APP-0094-wm-over-several-monitors.md), on [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md)'s `display.wit` 1.7 · **Constitution:** MC-7.1, MC-12.4

**Problem.** `capture` copies the front task's own screen. Since 177-APP-0094's second part, `wm` with a lent desk (`desk = auto` on two screens or more, `desk = always` on one) draws into the desk alone. So the shell's `screenshot` and PrintScreen show `wm`'s own screen as it was when the desk was lent, not what the screens show. See `serve` in `compositor/src/main.rs` and the hardware observations below.

**Asked:** while the task in front lends a desk, `capture` gives what the first screen shows: the first screen's rectangle of the lent desk, at the first screen's mode, as today's answer is. The whole desk in one picture would need its size in the answer, so a new call and a minor version. The kernel track chooses; APP's `screenshot` follows either.

**Hardware observation from MOB (2026-12-13).** Ryzen release 202612130732, confirmed slot B, DP-2 2560×1600 and HDMI-A-2 1366×768. At 15.980 s the compositor accepted a 3926×1600 desk from wm PID 50, generation 2. Over a minute after startup the 1280×800 Effector capture was entirely black. The owner confirmed the aquarium was visible and moving on the displays. Check the first-screen crop against the live desk, including a return to single-screen operation. See [000-APP-0178](../issues-done/000-APP-0178-wm-starts-by-itself-after-a-restart.done) for the automatic start.

**Reproduced on the Ryzen, MOB 2026-12-14.** [Boot 152](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-152-and-the-first-ping) had a 3926×1600 lent desk. The PNG accepted by Effector was RGB zero across all 1280×800 pixels. Please cover capture before and after returning the desk and after a change of front task. Check the first screen offset, padded stride, marks and the last frame actually handed over.

**Review requested, MOB 2026-12-14.** [Boot 153](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-153-and-the-three-trial-changes) with `d2f9c24e8` on `codex/213-MOB-ryzen-trial-1214` returned 999,990 non-black pixels at the same resolution. This uses the first screen of the composed desk, retaining the existing capture interface. Please review the trial for 177-KRN-0274.

## Start native `msgd` as a `FLOW_ONLY` boot service in `init` (from `COM`, 2026-12-12, for `950-COM-0017`)

**Asked by:** the communication clients track (`COM`, `agy/950-COM-0016-e2ee-files-and-native-msgd`), 2026-12-12 · **For:** [950-COM-0017](950-COM-0017-native-msgd-service-on-mind-core.md) ([950](950-our-own-micro-messenger.md) §4) · **Constitution:** MC-3.1, MC-3.4, MC-11.3, MC-11.4, MC-11.6

**Problem.** `msgd.elf` (`msgd/`, `950-COM-0017`) is MIND Core's native `mmp/2` E2EE micro-messenger server for a MIND machine with a public address, built on the same pattern as `httpd` (`110-NET-0070`) and `unred` ([104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md)). When launched from `msh` without `init`'s boot-service grants, `SLOT_TLS` carries `BADGE_TLS_NO_DEVICE`, so `tls::listen` is rightly refused (`--test-plain-tcp <port>` exists only for isolated QEMU harnesses).

**Asked (same `FLOW_ONLY` rule as `104000-KRN-0359`):**
1. Add `msgd` to `init`'s `FLOW_ONLY` boot services so `init` starts `msgd.elf` once all three hold (and logs `[INIT] msgd NOT STARTED: ...` once otherwise):
   - `msgd.elf` is present on the boot volume;
   - `data/msgd/config.json` exists;
   - `netpolicy` grants `msgd` a listening port (for example `listen msgd tcp 443`).
2. Lend `msgd` minimal boot-service authority:
   - a read-only scope of `data/msgd/` in `SLOT_VFS`;
   - its private state directory (`conversations/` and `blobs/`) in `SLOT_OWN` following [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done);
   - its `netpolicy` flow grant in `SLOT_NETWORK`;
   - `SLOT_PARSE`;
   - a server-role client of `tls` in `SLOT_TLS` (without `BADGE_TLS_NO_DEVICE`, as `httpd` has it, so `keystore` signs TLS 1.3 server handshakes without `msgd` holding the device private key).

## A733 SDIO in init for DRV-0141 (MOB, 2026-12-13)

**For:** [205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md) and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Roadmap:** D, H / 205 · **Constitution:** MC-1.5, MC-3.1, MC-12.1

Please number or delegate to MOB the init side of the AIC8800D80 transport.
Grant only the separate SDC1 page at 0x04021000, with SPI 162 only after
its wakeupgen path is supported. The initial PIO probe can poll. Do not
offer a block endpoint. Preserve SDC0 at 0x04020000 and SDC2 at 0x04022000.
Keep power, pins and CCU with init. Require a validated 1.8 V supply and
SDIO pin state before any transaction. Wi-Fi and Bluetooth share BLDO5
and CLDO1. The GPIO parent is R_PIO at 0x07025000, whose bank 1
is [PM](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sun60iw2-r.c#L152).
PM1 controls Wi-Fi, PM0 is host wake, PM2 is Bluetooth reset. The live
Linux GPIO numbers were 385, 384 and 386 respectively.
No rail cycling while Bluetooth is active. On refusal leave the console,
SD and Ethernet working. MOB supplies the binding and controller model.

For the already numbered [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md),
please review [the proposed accelerator boundary](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md#proposed-split-for-review-2026-12-13),
especially isolation assumptions and quarantine after an unconfirmed DMA stop.

## POCO C40 DesignWare I2C5 grant and orientation event sink for `jr510_accel` (MOB, 2026-12-13)

**For:** [100005-MOB-0046](100005-MOB-0046-poco-c40-i2c5-accel-and-rotation.md) and the 2026-12-13 17:02 UTC screen-rotation request · **Roadmap:** H / 100005 · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.4

The U-Boot hardware probe on the POCO C40 (run `20261213T181952Z-accel-probe`) confirmed that path B (AP-direct DesignWare I2C5 at `0x34100000`, no proprietary `sshub.bin`) works: `IC_COMP_TYPE = 0x44570140` (`v2.02a`), clocks already open (`TOP_CRG+0x120 = 0x25`, `CM4_SYSCTRL+0x00C = 0x0002fcfd`), `0x3303c000` unloaded, and Silan SC7A20 answered at `0x18` (`WHO_AM_I = 0x11`).

**Asked of KRN (or delegated to MOB for the JR510 `init` binding):**
1. **Exact-tuple node binding in `common/jr510_nodes.rs` and `init`:** lend only the single 4 KiB page `reg = <0 0x34100000 0 0x1000>`, `compatible = "snps,designware-i2c"`, `status = "okay"` to `jr510_accel.elf` in `SLOT_DEV0` (no IRQ, no DMA, no CRG/pinctrl/mailbox pages, preserving the eMMC `0x34458000` never-lent rule; MC-3.1). Add `jr510_accel` to the boot-image list.
2. **Orientation event sink in `display.wit` (next minor/major version per MC-12.4) alongside compositor software rotation (from the 17:02 UTC message):** allow a badged orientation source (`jr510_accel`) to report orientation updates (`0 / 90 / 180 / 270`) to the compositor, while keeping manual override + rotation-lock authority with the shell/Power-key menu and reporting the active orientation back to clients (`wm`, `nvt_ts`).

## POCO C40 (JR510) `wcn_wifi` boot image, MMIO/DMA regions and IRQs in init (MOB, 2026-12-13)

**For:** [100005-MOB-0045](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/5deae1a24/issues/100005-MOB-0045-jr510-wlan-stack.md) and `100005-MOB-0041` (W4–W8) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.2

Please number (and optionally delegate to MOB, following [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md)) init's grants and boot-image wiring for `wcn_wifi` (`wcn_wifi/Cargo.toml`, `qcom_ipc/`) on the POCO C40 (`jlq,jr510` / `xiaomi,frost`) only, bound to the exact tuple of its stock DTB nodes:

1. **Boot image:** add `wcn_wifi:wcn_wifi:wcn_wifi.elf` to the build (`02_build.sh`) and init's configurable boot images, started only on the JR510 tuple with argument `qcom,icnss`. The kernel deliberately returns a zero base for MMIO and DMA in CAP_INFO. Please bind exact ranges in init and pass the kernel's read-only PLATFORM_NODES object in slot 36 (CAP_READ only). The driver will check the table, slot types and lengths before touching registers. It can check the MSA physical address separately for DMA. No change to CAP_INFO or physical-address disclosure is requested.
   - Use the minimized MIND tree. Each required node below has one range, its exact page window. Use `syscon` for the TCSR page, `mind,jr510-wlan-msa` for the reserved WLAN window and `qcom,smem` for the SMEM window. APCS covers only the page at 0x3450e000 containing IPC at +0x2fc. The vendor mailbox reg starts at 0x3450e2fc and crosses into a second page. Never lend that whole span. Refuse a second owner or any page alias. Confirm modem authentication at handoff before starting W4. The returning EFI test on 2026-12-15 deferred all nine RPM votes by five seconds after the application and received 28 beacons, with no preceding AP transport. ExitBootServices and MIND are still unverified.
2. **Mandatory regions for W4–W6 bringup:**
   - `SLOT_VFS` (3): read-only VFS scope for `data/firmware/qcom/jr510/` (only `wlanmdsp.mbn` and `bdwlan.bin` on frost V13.0.17.0.RGFRUXM);
   - slot 16 (`SLOT_RPM_RAM`): MMIO `0x245F_0000` + `0x7000` (`qcom,rpm-msg-ram`);
   - slot 17 (`SLOT_SMEM`): MMIO `0x8830_0000` + `0x20_0000` (`qcom,smem`, no-map);
   - slot 18 (`SLOT_TCSR`): MMIO `0x24D1_0000` + `0x1000` (`tcsr-mutex`, lock 3 at `+0x0C`);
   - slot 19 (`SLOT_APCS`): MMIO `0x3450_E000` + `0x1000` (`jlq,jr510-apcs-global`, IPC word at `+0x2FC`);
   - slot 20 (`SLOT_MSA`): DMA or MMIO `0x8870_0000` + `0x20_0000` (`wlan_msa`, no-map).
3. **Interrupts (optional polling works initially, IRQs avoid busy wait):**
   - slot 21 (`SLOT_IRQ_RPM`): GIC SPI 153 (edge, `rpm-glink`);
   - slot 22 (`SLOT_IRQ_GLINK`): GIC SPI 117 (edge, `mpss` GLINK);
   - slot 23 (`SLOT_IRQ_SMP2P`): GIC SPI 119 (edge, `mpss` SMP2P).
4. **W7/W8 grants (WMI READY with matching DMS address twice in U-Boot on 2026-12-15):**
   - `SLOT_MEM` (5): one private contiguous 324 KiB (81 pages) DMA grant, page aligned below 4 GiB for the opt-in `passive24` JR510 test. The first 64 KiB alone is sufficient only through WMI READY. The next page holds the HTT allocation index and 128 64-bit addresses. The final 256 KiB hold 128 separate 2048-byte buffers, 127 submitted. Require uncached mapping on this non-coherent path and a grant lifetime through modem reset. Keep it separate from WLAN MSA, the other modem carve-outs, firmware and all remote storage. Do not reuse a bootloader diagnostic pool or relend any submitted buffers after failure before reset.
   - 2026-12-15, U-Boot probe cbf4f98c7, same POCO firmware. CE4/CE1 negotiated HTT 3.109. With no RX ring, four-channel passive dwell completed with zero management frames. With the ring, two runs counted 36 and 28 beacon frames over WMI. These are frame counts, not distinct networks. No association or MIND grant has been observed. The production station must retain channel selection. Please confirm the test grant and the single-owner handoff before the first MIND run.
   - `SLOT_DEV0` (2): MMIO `0x2C80_0000` + `0x80_0000` (`qcom,icnss` Copy Engines);
   - slots 24..35 (`SLOT_IRQ_CE_FIRST`): GIC SPI 160..171 (level, 12 CE lines);
   - `SLOT_SERVICE` (1): `idl/wlanfm.wit` endpoint badged to `wlan` alone (MC-2.3).

No ABI change. Note: if telephony (`100005-MOB-0047`) shares SMEM/GLINK/QRTR with `wcn_wifi` later, a single `qcom_ipc` owner or proxy service will own slots 16..23; for initial W4–W6 bringup, lending them to `wcn_wifi` alone lets us test on the phone cleanly. The MIND driver has yet to run on this phone (MC-12.1).

## `mcopy` hangs forever on `/dev/tty` when copying to an existing Unix file in `qemu_smoke.py` (MOB, 2026-12-14)

**For:** CI / `tests/qemu_smoke.py` · **Roadmap:** A, II · **Constitution:** MC-12.1

**Problem.** During `scripts/ci_local.sh --only host,aarch64` (group `aarch64: network, TLS and Effector`, run on LEG9 2026-12-13/14), `mcopy` hung for 6 h 53 m waiting on `/dev/tty` (fd 4 -> `/dev/tty`, state `S+`, `wchan=wait_woken`) at `tests/qemu_smoke.py:20910`:

```python
out = Path(temp) / "RANDOM.out"
subprocess.run(["mcopy", "-o", "-i", part, "::MIND/RANDOM", str(out)], env=MTOOLS_ENV, check=True, capture_output=True)
```

In GNU `mtools`, `-o` overwrites MS-DOS targets, whereas copying **out** of a FAT image to an already-existing Unix host file still prompts via `open("/dev/tty", O_RDWR)` (ignoring redirected `stdin`) unless the destination is removed first or `-D o` / `-D O` is passed. Because `held()` is called more than once with the same `RANDOM.out` (and polling loops at lines 5658 and 5764 also reuse `copied`), any CI run with a controlling terminal (`/dev/tty` open, e.g., local PTY or agent shell) hangs indefinitely instead of overwriting or failing fast.

**Asked:**
1. Unlink host destination files before `mcopy` (or pass `-D o` / use `mtype` for reading a single file out of FAT) in `tests/qemu_smoke.py` (`held()` at line 20910, and the loops at lines 5658 and 5764).
2. Run `mtools` helpers (`mcopy`, `mmd`, `mdel`, `mtype`) in `tests/` and `scripts/` with `stdin=subprocess.DEVNULL`, `start_new_session=True` (so `/dev/tty` cannot be opened), and a bounded `timeout=` so an unexpected prompt always fails fast instead of stalling a gate.

## Ryzen TPM2 start method 2 (MOB, 2026-12-14)

For [213](213-amd-ryzen-pc.md) and [351-DRV-0015](351-DRV-0015-tpm-driver.md), MC-12.1, MC-12.3. [Boot 149](../issues-audit/2026-12-14-ryzen-hardware-audit.md#disks-and-tpm) reports TPM2 revision 4, start method 2. Linux binds tpm_crb. MIND reports no TPM because [registers](../kernel/src/tpm2.rs) returns None for method 2.

Please distinguish an unsupported start method from an absent TPM. Coordinate the ACPI start path with DRV before enabling this device. Avoid treating method 2 as plain CRB. Cover the table in host tests, preserve refusal for unknown or malformed tables and verify a read-only manufacturer query on supported hardware. No clear, provisioning or writes to TPM state on the borrowed PC.

## Ryzen desktop generation (MOB, 2026-12-14)

Follow-up for [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md) and [213](213-amd-ryzen-pc.md), MC-12.1 and MC-12.3. [Boot 151](../issues-audit/2026-12-14-ryzen-hardware-audit.md#firmware-display-replug) reproduced the maintainer's report. USB-C returned and HDMI stayed lit, but the desktop kept its old dimensions throughout an 11.7 s disconnection. The maintainer requested a later fix.

Coordinate the presence contract with DRV. Keep the firmware framebuffer under its existing ownership. Exclude a missing primary from the visible desktop, select the remaining screen, change the layout generation and invalidate the old lease. Restore placement on a real return. Cover no-screen and failed-retrain cases. Version any interface change.

## Hardware report retention on USB (MOB, 2026-12-14)

Follow-up to [174-KRN-0038](../issues-done/174-KRN-0038-hardware-report.done), MC-12.1 and MC-12.3. [After boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#usb-log-baseline-before-reuse) the log volume held 50 boot logs but 118 hardware reports, 68 older than the retention window. `init/src/hardware.rs::this_boot` finds the maximum boot number across pages, yet remembers only the first 16 hardware report numbers for removal. VFS lists in FAT directory order. Recent entries in those slots can hide expired ones indefinitely. Removal errors are ignored. The actual slot order and past removal results on this disk were not recorded.

Please cover a FAT fixture with recent reports first and expired ones on later pages. Reclaim expired reports across pages without skipping entries after deletion or removing current and unrelated files. Handle partial listing and failed removal explicitly. Keep the lookup of the current boot number reliable even if cleanup fails.

## POCO C40 modem RAM and Wi-Fi handoff (MOB, 2026-12-14)

**For** 100005-MOB-0041, 100005-MOB-0045 and 100005-MOB-0047 on the POCO C40 only (roadmap H / 100005, MC-3.1, MC-12.1, MC-12.3). The three tasks are on the MOB branches at the time of writing.

Please number the kernel part of the RAM handoff alongside the WCN init grants. In the 2026-12-13 U-Boot trace the modem opened two remote-storage clients and requested a 3 MiB shared buffer. It read sectors and requested writes, including an entire 3 MiB image. The test served private RAM copies and discarded changes on reset. This shows the requests occurred, without establishing which ones are essential for Wi-Fi.

- Require a single owner of the modem's SMEM, GLINK and QRTR state. Keep the telephony and radio clients from independently reinitializing the same FIFOs. Agree the ownership transition with MOB before starting either client against a running U-Boot transport.
- The stock `qcom,rmtfs_sharedmem@0` describes a size of 3 MiB and client 1 with guard memory. It gives no fixed nonzero physical address. Reserve or allocate a bounded, guarded, modem-visible buffer. Reject aliases with kernel memory, firmware, WLAN MSA and unrelated devices. Neither address zero nor the U-Boot scratch address is a permanent DMA grant.
- Expose only a private RAM snapshot to the storage owner. Keep it out of logs, images, generic VFS shares and the EFI allocator. Do not give the service an eMMC write capability. Refuse a missing or mismatched layout. Keep the factory image read-only. Discard scratch changes at shutdown and clear RAM before reuse.
- Verify the handoff first using synthetic data. Check a missing snapshot, an out-of-range descriptor, a second owner, an overlapping grant and a reboot with no persistent changes. Report the handoff separately from CE completion, association and Effector connectivity.

The optional 5 MiB memshare client is distinct. No allocation for that service was observed in the saved W6 exchange. Leave it ungranted pending evidence.

### JR510 grant details from the POCO C40 USB runs (2026-12-15)

On the V13.0.17.0.RGFRUXM handset the same Live ISO after verified modem start reached MIND with 10 device nodes (formerly 4), no shared pages and uncached DMA. U-Boot now passes the six windows and `mind,modem-authenticated-v1` on `qcom,icnss` only for the opt-in staged boot. Verify the board, tuple and marker before launch. It records verifier success, not modem liveness. Keep the RPM and GLINK links unused in U-Boot. The [MOB results](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/4473f236a/issues/100005-MOB-0041-poco-c40-own-wifi.md#verified-modem-before-one-live-boot-and-isolated-storage-tests-2026-12-15) distinguish the MIND boot from radio tests in U-Boot.

- For the passive diagnostic pass `qcom,icnss passive24` only with the six nodes and the private CE pool above, the scoped firmware endpoint and the two grants below. These slots are private to the child. No general shell or command endpoint is needed.
- In addition to the private modem copy, allow 994 private 4 KiB pages for the [verified WLAN cache](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/91e9dc7ce/wcn_wifi/src/firmware.rs) (4,067,916 bytes before rounding). Slot 3 must resolve both names under `data/firmware/qcom/jr510/` read-only. They are provisioned separately on the written volume. For USB Live an equivalent scoped endpoint is needed. Keep the cache private and distinct from the input snapshot, CE pool and transfer window. Test missing files, either digest mismatch and insufficient page quota before W4.
- Slot 37 supplies exactly 6 MiB of read-only memory, two consecutive 3 MiB copies of this device's modem_fs1 and modem_fs2. Slot 38 supplies a separate contiguous 3 MiB noncoherent DMA region with one guard page at each end. Keep the transfer, guards and CE pool within ordinary RAM at or above 0xa2e00000 and below 4 GiB, clear of the retained log at 0xe0000000..0xe0400000. Validate disjointness from all reservations and the snapshot in the kernel. Keep live DMA quarantined until reset and clear volatile contents before reuse.
- The [driver](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/b782f4bee/wcn_wifi/src/modem_ram.rs) allocates its own private 6 MiB writable copy. Reserve sufficient page quota. No writable input snapshot or eMMC grants. The probe with just those two copies and no service 34 received 28 beacons. Without service 14 no WLFW arrived in 35 s. With blank storage the modem failed to supply a valid WLAN address.

The separate passive Live run mob57-w7-live01 (abe575cf1) confirmed WMI READY with DMS MATCH at 7.978 s and survey completion at 9.284 s (9 BSS, 8 compatible). The firmware advertised WMI management TX and peer confirmation. Please review the [station path](100005-MOB-0057-poco-station.md) with a distinct opt-in station profile, explicit wlanfm grants and fresh local entropy. Passive profiles must remain unable to request association. No active radio or persistent boot evidence from this run.

## POCO C40 Soter boot path review (MOB, 2026-12-14)

**For** 100005-MOB-0042 and 100005-MOB-0041, roadmap H / 100005, MC-3.1, MC-12.1, MC-12.4. The U-Boot probe is on the MOB branch. Please number a KRN review of the minimum handoff for this specific JR510 firmware. Prefer a working authenticated modem handoff across EFI if it survives, with no new SMC facility. The survival test is open.

If MIND must initialize Soter itself, the observed boot-CPU call set in `tools/jr510_uboot/files/board/jlq/jr510/mind_tee.c` is

- fast calls `0xB4000002` (queues), `0xB4000007` (stage 1), `0xB4000009` (return reason), `0xB400000A` (state) and `0xB400000C` (notify)
- standard calls `0x35000000` (resume), `0x35000002` (serve queues) and `0x35000007` (image loaded).

Please assess a typed, capability-bound service on the boot CPU only. Verify the actual boot affinity. The prior phone run recorded MPIDR 0x81000400. Reject any other owner, board or operation and validate each buffer against reserved ranges. The original probe uses the 2 MiB mind-tee area, the 4 MiB shared pool at 0x94E00000, and stage-specific loader access to the reserved modem and qbl regions. Retain all vendor authentication checks. No arbitrary SMC forwarding, general secure-memory grant, persistent RPMB writes or eMMC writes are requested. KRN owns any required ABI proposal, transition and refusal tests. MOB will verify the handoff and ordered initialization on the phone.

## POCO C40 autonomous boot entropy (MOB, 2026-12-15)

For 100005-MOB-0048 and 100005-MOB-0049, roadmap H / 100005, MC-11.9 and MC-12.1. Please include JR510 source qualification under [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md) or number a separate item. The target is an unattended boot without a USB bench.

- On V13.0.17.0.RGFRUXM with the JR510 Live ISO, build 16725f308ee2 and boot image 170534d5…, the kernel refused SYSCALL_RANDOM. Effector failed twice before generating its identity. The original bootloader tree lacked a chosen rng-seed in a separate size-only query. The Arm TRNG VERSION call via SMC on boot image 410ba05f… returned 0xffffffff. This rules out that interface on this path, not an SoC-specific source.
- Please review a suitable board source or the loader's existing renewable MIND/RANDOM on a future writable boot medium with UPD. The current U-Boot cannot write that medium. A static seed, a clock, a MAC address or a saved agent ID alone cannot provide boot entropy for TLS.
- Acceptance should include two autonomous boots with the source identified, refusal on unavailable or non-renewable input, no exported seed, and an agent that can start on each boot. A host-supplied seed during a trusted staged USB run is separate bench evidence.
