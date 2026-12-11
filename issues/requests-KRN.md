# Requests for the kernel track (KRN), not numbered yet

**Owner:** kernel track · **Status:** open (7 requests waiting: `msg` in the network QEMU gate groups, COM's, 2026-12-11, for 950-COM-0003; ELF `PT_TLS`, shared-address-space threads with `futex`, expanded VM mappings and package-scoped helper spawning, DEV's, 2026-12-11, for 650-DEV-0002/0003 and 264; aarch64's SHA2 in `cpu_features`, STO's, 2026-12-11, for 310-STO-0058; the screenshot while a desk is lent, APP's, 2026-12-10; programs larger than 8 MiB, APP's, 2026-11-27, whose step 1 became [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md) and step 2 waits here; the PS/2 key press and the ASTRA branch's Realtek staging note, 2026-10-23; the pointer put back on a screen (APP's, 2026-12-10) became [177-KRN-0347](../issues-done/177-KRN-0347-the-pointer-put-back-on-a-screen.done) (2026-12-10); the screen's mode chosen by the user (APP's, 2026-11-30, for `KRN` and `PRT`) became [100004-KRN-0324](100004-KRN-0324-the-screens-mode-chosen-by-the-user.md) (2026-12-02); the shell's owner client of `effector_gw` (APP's, 2026-11-14) became [801-KRN-0246](../issues-done/801-KRN-0246-the-shells-owner-client-of-the-effector-gateway.done); the `tools` suite in an aarch64 group (APP's, 2026-11-13) became [000-KRN-0240](../issues-done/000-KRN-0240-the-tools-suite-in-an-aarch64-group.done); a calendar clock for `blockstore` (STO's, 2026-11-13) became [312-KRN-0239](../issues-done/312-KRN-0239-a-calendar-clock-for-blockstore.done); the copy's partition on a real machine (STO's) became [307-KRN-0236](307-KRN-0236-the-copys-partition-on-a-real-machine.md), `init` starting the clipboard service (APP's) [000-KRN-0235](../issues-done/000-KRN-0235-init-starts-the-clipboard-service.done), and a program's own directory in the store (STO's) [311-KRN-0237](311-KRN-0237-a-programs-own-directory-in-the-store.md) (2026-11-12); APP's scope and memory for `tts`'s neural voice became [252-KRN-0230](../issues-done/252-KRN-0230-tts-reads-the-neural-voice.done) (2026-11-10); APP's wiping of `secret-line`'s binding buffer became [000-KRN-0226](../issues-done/000-KRN-0226-an-idl-clients-call-buffer-wiped-before-it-is-freed.done) (2026-11-09); STO's store client for the updater, 2026-11-08, became [351-KRN-0218](../issues-done/351-KRN-0218-the-updaters-store-client.done); STO's second store disk for the block store's copy became [309-KRN-0209](../issues-done/309-KRN-0209-a-second-store-disk-for-the-block-stores-copy.done) (2026-11-04); STO's store volumes after a restart of `storefs` became [311-KRN-0207](../issues-done/311-KRN-0207-mind-fs-opens-a-volumes-root-again-after-its-service-restarts.done) (2026-11-04); STO's client that may recover the volume key became [308-KRN-0204](../issues-done/308-KRN-0204-a-store-client-that-may-recover-the-volume-key.done), with [308-KRN-0205](../issues-done/308-KRN-0205-the-boot-waits-for-keystores-passphrase.done) and STO's [308-NET-0055](../issues-done/308-NET-0055-keystores-passphrase-without-a-tpm.done) (2026-11-04); `storefs`'s start, its files clients and a `conflict` error (STO, 2026-10-30) became [311-KRN-0189](../issues-done/311-KRN-0189-a-conflict-error-in-vfs-wit.done) and [311-KRN-0190](../issues-done/311-KRN-0190-storefs-at-boot-and-its-clients.done); the block store's volume key kept by `keystore` and its endpoint with the badge right (STO, 2026-10-29) became [308-KRN-0183](../issues-done/308-KRN-0183-a-secrets-client-for-blockstore.done) and [308-KRN-0184](../issues-done/308-KRN-0184-blockstore-badges-its-own-clients.done); memory and CPUs for large models, for 262, became [262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done) to [262-KRN-0164](../issues-done/262-KRN-0164-stacks-larger-than-64-kib.done) (0160, 0162 to 0164 done); the applications from the booted slot became [351-KRN-0151](351-KRN-0151-applications-from-the-booted-slot.md); the across field in absolute pointer events became [211-KRN-0150](../issues-done/211-KRN-0150-an-across-field-in-absolute-pointer-events.done) and a key code for PrintScreen [000-KRN-0149](../issues-done/000-KRN-0149-a-key-code-for-print-screen.done); the loader's helper on a disk with boot slots became [109-KRN-0133](../issues-done/109-KRN-0133-helpers-from-the-booted-slot.done), the loader's memory request above its quota [000-KRN-0134](../issues-done/000-KRN-0134-a-memory-request-above-the-loaders-quota.done); the safe start's prepared plans became [000-KRN-0131](000-KRN-0131-a-safe-start-prepares-what-it-leaves-out.md); the CPU-budget wording of the threat model became [000-KRN-0130](../issues-done/000-KRN-0130-the-threat-model-states-the-cpu-budgets.done); the SSH service became [351-KRN-0115](../issues-done/351-KRN-0115-the-ssh-service-in-the-boot-services.done), the shell's client of the updater [351-KRN-0116](351-KRN-0116-the-shells-client-of-the-updater.md), the updater's loader client [109-KRN-0117](109-KRN-0117-a-loader-client-that-only-starts-helpers.md), the shell's audio levels [000-KRN-0118](000-KRN-0118-the-shells-audio-client-may-change-the-levels.md), the Effector agent's boot images and grants [750-KRN-0119](../issues-done/750-KRN-0119-boot-images-and-grants-for-effector.done), its writable scopes [750-KRN-0120](../issues-done/750-KRN-0120-writable-scopes-for-a-service.done) and its lifecycle client [750-KRN-0121](../issues-done/750-KRN-0121-a-lifecycle-client-for-named-services.done), the RTL8852BE's platform power policy [213-KRN-0122](213-KRN-0122-platform-power-policy-for-the-wlan-device.md) and its radio endpoint [213-KRN-0123](213-KRN-0123-the-rtl8852be-radio-endpoint.md); the aarch64 boot check's wait for the block store's `READY` was done in [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done); the Wi-Fi station in the boot services, `keystore`'s client for it and the station's configuration slot became [550-KRN-0097](../issues-done/550-KRN-0097-the-wifi-station-in-the-boot-services.done), the read-only card client and the badged TLS client [000-KRN-0109](../issues-done/000-KRN-0109-the-shells-clients-may-badge-for-programs.done); a launch session holding every launch slot became [000-KRN-0101](../issues-done/000-KRN-0101-a-launch-session-holds-every-launch-slot.done), `init` saying whether it confirmed a trial boot [000-KRN-0102](../issues-done/000-KRN-0102-init-says-how-the-boot-went.done), the tools stopping when their console is gone [176-KRN-0103](../issues-done/176-KRN-0103-the-tools-stop-when-their-console-is-gone.done); a drive that comes back checked to hold the same volumes became [000-KRN-0079](../issues-done/000-KRN-0079-a-returning-drive-is-checked-to-be-the-same-medium.done), the BCM4331's core stopped before its bus mastering became [550-KRN-0082](../issues-done/550-KRN-0082-the-bcm4331-core-stopped-before-its-bus-mastering.done), the badge right became [000-KRN-0073](../issues-done/000-KRN-0073-a-badge-set-only-with-the-right-to-set-it.done), the IDL fuzzer in CI became [000-KRN-0069](../issues-done/000-KRN-0069-the-idl-fuzzer-in-ci.done), bus mastering off at boot [550-KRN-0070](../issues-done/550-KRN-0070-bus-mastering-off-until-a-driver-has-the-device.done), blockstore's quota [251-KRN-0071](../issues-done/251-KRN-0071-a-memory-quota-for-blockstore.done), the FAT free count [251-KRN-0072](../issues-done/251-KRN-0072-free-clusters-counted-a-fat-sector-at-a-time.done); QEMU's vvfat crash in the aarch64 boot suite is [000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done))

The kernel track numbers its own tasks (`NNN-KRN-MMMM`), so requests from other tracks wait here. The kernel track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

MOB's A733 GMAC210 resources (2026-12-11, for 205-DRV-0140; written on MOB's branch) became [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md), delegated to MOB (2026-12-12).

MOB's A733 USB platform grants and storage service binding (2026-12-10) became [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) and [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md) (2026-12-10).

MOB's A733 platform resources (2026-12-09) became [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md), the device tree in the kernel, and [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), the NPU's resources (2026-12-09).

DRV's H5 display restart that could not recover its scan-out (2026-12-08) became [100004-KRN-0332](100004-KRN-0332-init-reads-the-boot-screens-address-under-its-own-observe.md) (2026-12-09).

EFF's heartbeat worker on one CPU (2026-12-08) became [801-KRN-0333](../issues-done/801-KRN-0333-two-workers-on-one-cpu.done) (2026-12-09).

APP's `tts` workers by its line of `data/memory.conf` (2026-12-09) became [178-KRN-0337](../issues-done/178-KRN-0337-tts-workers-by-its-line.done) (2026-12-09).

DRV's H5 compositor snapshot diagnostics (2026-12-07) became [100004-KRN-0334](100004-KRN-0334-the-compositors-minute-of-copies.md) (2026-12-09).

The request on `bcm_wifi`'s DMA region and interrupt became [550-KRN-0091](550-KRN-0091-bcm-wifi-dma-and-its-interrupt.md) (2026-10-12). NRL's request for its host checks in CI became [900-KRN-0174](900-KRN-0174-nrl-checks-in-ci.md) (2026-10-28).

STO's `block.wit` 2.2, what a flush is on a drive (for 307-STO-0055), became [307-KRN-0311](307-KRN-0311-block-wit-2-2-what-a-flush-is-on-a-drive.md) (2026-11-30), made by STO at its offer.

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

## Programs larger than 8 MiB, and later threads with TLS (for large inference modules and for 264)

**Asked by:** the tools track (APP), 2026-11-27, at the maintainer's word: «если мы говорим об ограничении 8мб на бинарник, то оно кажется слишком маленьким, так как большие инференсеры для mind могут быть видимо намного больше. Это надо учитывать и готовится к тому, что мыслительные модули будут большими» · **For:** the cognitive modules to come ([262](262-model-runtime-on-the-machines-full-hardware.md), Article 8), and [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), Ladybird on MIND Core · **Constitution:** MC-3.3, MC-5.1, MC-12.4

**Problem.**
- `kernel/src/elf.rs` refuses an image whose loaded segments span more than 8 MiB ("INVALID ELF IMAGE OR ENTRY POINT"), and any `PT_TLS` or `PT_INTERP` ("ELF INTERPRETER/TLS NOT SUPPORTED").
- Today's largest program is `tls.elf`, 1.45 MB, so nothing has met the limit yet.
- **Measured** on 2026-11-27 in Ladybird's official package 2026.48.0 for amd64: its `WebContent` is 94 MB stripped (`.text` 75.7 MB) and carries a 15 KB TLS segment. An inference runtime with its kernels for several CPUs and accelerators will grow past 8 MiB as well.

**Asked:**
1. **Now: images larger than 8 MiB.** Taken on 2026-11-28 as [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md): one bound, `IMAGE_MAX` 512 MiB (ABI 40); the image still in one contiguous run and no pages shared, which wait with step 2.
   - A bound that a large module fits, for example some hundreds of MiB, charged to the task's memory quota as its pages are.
   - Or a bound per program, named by its package.
   - The kernel track chooses which.
   - Whether instances of one program share its read-only pages matters here too: a browser runs one content process per site.
2. **When 264 or a native inference runtime starts:**
   - `PT_TLS`, and threads in one address space with a wait on a memory word (262-KRN-0163 kept them "possible later, for a POSIX layer");
   - an application starting the helper programs its own package names.

## The screenshot while a desk is lent (for 177-APP-0094)

**Asked by:** the tools track (APP), 2026-12-10 · **For:** [177-APP-0094](177-APP-0094-wm-over-several-monitors.md), on [177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md)'s `display.wit` 1.7 · **Constitution:** MC-7.1, MC-12.4

**Problem.** `capture` copies the front task's own screen. Since 177-APP-0094's second part, `wm` with a lent desk (`desk = auto` on two screens or more, `desk = always` on one) draws into the desk alone. So the shell's `screenshot` and PrintScreen show `wm`'s own screen as it was when the desk was lent, not what the screens show. Seen in the code (`compositor/src/main.rs`, `serve`'s `Capture`), not yet on a machine.

**Asked:** while the task in front lends a desk, `capture` gives what the first screen shows: the first screen's rectangle of the lent desk, at the first screen's mode, as today's answer is. The whole desk in one picture would need its size in the answer, so a new call and a minor version. The kernel track chooses; APP's `screenshot` follows either.

## aarch64's SHA2 in `BootInfo.cpu_features` (from STO, 2026-12-11, for 310-STO-0058)

**What STO needs.** A bit of `cpu_features`, say `FEATURE_SHA2`, set when `ID_AA64ISAR0_EL1.SHA2` (bits 15:12) is not 0. `kernel/src/arch/aarch64/cpu.rs`'s `features()` already reads that register for RNDR.

**Why STO cannot read it.** At EL0, `MRS` of an ID register is undefined: the program would fault.

**What it is for.** With the bit, `libmind`'s SHA-256 would hash by `SHA256H`, `SHA256H2`, `SU0` and `SU1`, two rounds an instruction, as it now does by x86's SHA extensions (310-STO-0058), where a program reads CPUID itself.
- The kernel already keeps the V registers with every task's state (`context.rs`), so nothing else is asked.
- **Who gains:**
  - QEMU's `-cpu max`, the aarch64 suites' processor, where the store's 4 MiB object took over 240 s to check on the slowest gate machine;
  - the H5's Cortex-A53s and the A733's A55s, which have SHA2.
- **On x86 nothing is asked:** a program reads CPUID itself.

Whether the bit needs a new ABI version is yours to say. STO's side follows once it is in `common/abi.rs`.


## A733 GMAC210 resources for 205-DRV-0140 (MOB, 2026-12-12)

**For:** 205-DRV-0140 / 205-MOB-0023 · **Priority:** P1 · **Roadmap:** D, H / 205 · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1

Please number the init/resource part and delegate its implementation to MOB,
as for 205-KRN-0343/0344. MOB is implementing the board driver and will keep
netstack's existing frame-ring interface. No syscall ABI change is requested.
The current native boot reports `NET: NO NETWORK CARD`.

Captured vendor DT: root `arm,sun60iw2p1`, enabled
`ethernet@4500000`, compatible `allwinner,sunxi-gmac-210` and
`snps,dwmac-5.20`; MAC 0x04500000 + 0x8000, syscfg 0x04508000 + 0x1000.
Interrupt SPIs 172/178/173/174 (macirq/eth_lpi/tx0_irq/rx0_irq), level high.
Clocks stmmaceth/pclk/phy/ptp_ref, resets stmmaceth/ahb. MDIO PHY address 1,
RGMII, vendor tx-delay 12 / rx-delay 10; Linux PHY ID 0x4f51e91b.
Board capture is `/mnt/d/OrangePi4/mind-port-20261209/running.dts:3187`.

The binding must require the complete board/compatible/range tuple and
validate DMA width and contiguous bounded allocation before exposure. MAC,
syscfg, qualified CCU and PH pin operations must not confer whole-controller
ownership to an unrelated service. Clock/pin/reset readback values and exact
DMA limits will follow from the pinned vendor source and live Ubuntu capture;
this request does not authorize guessing those values. Refuse unknown tuples
before writes. Restart/failed start must quiesce DMA before releasing memory.

The board driver and hardware tests remain MOB's work; please advise the
existing service/badge slots and narrow init delegation so this need not wait
on unrelated kernel work. Native Ethernet/DHCP and loaded bidirectional tests
are acceptance evidence, not a compile or the existing Ubuntu link.

The initial service builds at `codex/205-DRV-0140-a733-gmac` 0f8741b48;
its eight host models pass after fast-test merge 8b67a8252. Proposed name
`a733_gmac`, private argument `a733-gmac210`, SLOT_DEV0 MAC MMIO,
SLOT_MEM 266240 bytes of uncached/coherent contiguous DMA below 4 GiB,
polled (no IRQ grant initially). Existing net.wit frame ring is implemented.
`hwdocs/a733-gmac.md` records the live CCU/PH/syscfg values. Native MAC
version is 00002053, feature1=01024146, although DT says dwmac-5.20.

Also discovered while reviewing SD binding: the shared pinctrl has ten IRQs,
so its summarized node may carry NODE_MORE even though its single MMIO range
is complete. A blanket rejection of NODE_MORE for an MMIO-only pin operation
can hide this exact node. The full DT must qualify which resources were
truncated; do not simply remove bounds checks. This may explain absent
sunxi_mmc in the first native SD run and needs an actual-tree fixture.

## ELF `PT_TLS`, shared-address-space threads with `futex`, expanded VM mappings (`262-KRN-0292` step 2), and package-scoped helper spawning (from `DEV`, 2026-12-11, for `650-DEV-0002`, `650-DEV-0003` and `264`)

**Asked by:** the on-target development track (`DEV`, `agy/DEV-target`), 2026-12-11 · **For:** [650](650-building-on-the-target.md) stages 2–3 (`650-DEV-0002`, `650-DEV-0003`, in `LANDING/`) and [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) · **Constitution:** MC-3.1, MC-3.3, MC-3.4, MC-3.11, MC-3.13, MC-5.1, MC-11.1, MC-12.4

**What is already in `main` (ABI 46) and used by `650-DEV-0002` Phase A:**
- `IMAGE_MAX = 512 MiB` ([262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md) step 1, ABI 40);
- `STACK_MAX_BYTES = 8 MiB` via ELF `PT_GNU_STACK` ([262-KRN-0164](../issues-done/262-KRN-0164-stacks-larger-than-64-kib.done));
- per-program memory quotas up to `1024 MiB` (`.mind_request` / `data/memory.conf`, [262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done));
- `loader` verification of signed packages under `data/apps/<name>/current` ([750-KRN-0169](../issues-done/750-KRN-0169-the-loader-checks-an-installed-application.done)).

**Problem & what `650-DEV-0002` Phase B and `264` need from `KRN`:**
1. **ELF `PT_TLS` and per-thread TLS pointer registers:**
   - `kernel/src/elf.rs` currently refuses any ELF with `PT_TLS` (`ELF INTERPRETER/TLS NOT SUPPORTED`).
   - Ladybird uses `thread_local` 116 times (`WebContent` has a 15 KB `PT_TLS` template), and C++23 `libc++`, `libunwind` and Rust `std` require TLS.
   - **Asked:** accept `PT_TLS` in `kernel/src/elf.rs`, expose the TLS template bounds (`vaddr`, `filesz`, `memsz`, `align`) to user space (e.g. in the task's info page or `BootInfo`), and context-switch / allow setting the user TLS base register (`FS.base` on `x86_64`, `TPIDR_EL0` on `aarch64`).
2. **Threads in one shared virtual address space + `futex` wait/wake:**
   - `WORKER_START` ([262-KRN-0163](../issues-done/262-KRN-0163-workers-on-several-cpus.done)) starts separate tasks that do not share subsequent `ALLOC`/`FREE`/`MEM_MAP` changes in one evolving address space, and [262-KRN-0179](262-KRN-0179-a-wait-on-a-shared-word.md) covers shared memory objects.
   - **Asked:** threads sharing one address space (each with its own stack, CPU context and TLS base, charged against the task's memory and quota budgets, MC-3.13) and wait/wake on a 32-bit user memory word with an optional timeout (`futex` wait-if-equal and wake-N) for `pthread_mutex_*`, `pthread_cond_*` and Rust `std::sync`.
3. **Expanded VM mappings and `262-KRN-0292` step 2:**
   - Today `common/abi.rs` sets `HEAP_MAX_BLOCKS = 64` and `DETACHED_MAX_BYTES = SHARED_MAX_BYTES = 256 MiB`, `262-KRN-0292` step 1 loads each image into two contiguous unshared runs (so per-site `WebContent` instances duplicate 94 MB each) and `loader` / `libmind::process::section` scans at most 64 ELF section headers for `.mind_request` (large C++/LLVM ELFs often exceed 64 sections unless `.mind_request` is also read via a program header or higher section bound).
   - **Asked:** `262-KRN-0292` step 2 (non-contiguous frame backing, shared read-only ELF segments across instances of one file, reliable `.mind_request` discovery on many-section ELFs), a higher per-task mapping count than `HEAP_MAX_BLOCKS = 64` for `mmap`-heavy allocators (LibJS/Skia), private copy-on-write (`MAP_PRIVATE`) file mappings, and page-protection changes (`PROT_NONE` guard pages / `PROT_READ` / `PROT_WRITE`, strictly preserving W^X).
4. **Package-scoped helper spawning and exit-status waiting:**
   - Only `init` and `loader` hold `CAP_KIND_SPAWN`, and `loader::run` transfers no endpoints to the child. Multi-process applications (`264`'s `Hub` starting `WebContent`, `RequestServer` and `ImageDecoder` over capability-passing IPC transports; `650` stage 3–4 build drivers) need to spawn helpers with attenuated capabilities.
   - **Asked:** let a signed package in `data/apps/<name>/` name the helper binaries in its own package that it may start, spawning them with subsets of the caller's own capabilities and quotas (MC-3.1, MC-3.4, MC-3.13) and receiving child exit notices/codes (`TASK_WATCH`) without holding global `SLOT_CONTROL`.

## Include `msg` in the network QEMU gate groups (from `COM`, 2026-12-11, for `950-COM-0003`)

**Asked by:** the communication clients track (`COM`, `agy/COM-clients`), 2026-12-11 · **For:** [950](950-our-own-micro-messenger.md) (`950-COM-0001..0003`, in `LANDING/`) · **Constitution:** MC-12.1

Once `agy/COM-clients` (`950-COM-0001..0003`: `mmp/`, `tools/msgd/` and `msg/`, with `--suites msg` passing on both `x86_64` and `aarch64`) lands in `main`, add `msg` to the network QEMU gate groups in `scripts/ci_local.sh` and `.github/workflows/ci.yml` (`x86: network, TLS and Effector` and `aarch64: network, TLS and Effector`).
