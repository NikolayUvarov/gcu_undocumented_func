# Evidence — `aarch64/QEMU-virt-0`

Tests are run as in [README.md](README.md) ("Building and running"); CI runs them in the `aarch64` jobs. They are tests, not proofs (MC-12.2), for QEMU `virt` (GICv3, `-cpu max`, four CPUs unless stated, AAVMF). The x86 suites run unchanged except where noted.

| Statement | Evidence |
|---|---|
| The system boots to `[INIT] READY` with the services that need no devices; RNDR gives the device key | `tests/aarch64_smoke.py` (without the shell and without PCI) |
| The firmware's boot variables through AAVMF's runtime services (351-KRN-0028): `efivar` is refused without the user's consent; with it, it lists the boot entries; `BootNext` to the firmware's shell boots that shell once and then MIND Core again, with `BootNext` gone; AAVMF's `UEFI PXEv4` entry for QEMU's default card is listed `(network)` and refused as `BootNext` and in `BootOrder`, which stay as they were (351-KRN-0195) | `efivar` suite |
| On `virt` without ACPI the bootloader passes the firmware's device tree and the kernel finds a valid FDT header at that address; with ACPI no tree is passed (210-KRN-0029) | `devicetree` suite (the kernel's line read from the screen), `tests/aarch64_smoke.py` |
| A task that reads kernel memory, writes its code, executes its stack or runs an undefined instruction is ended with that exception class; init restarts it and quarantines it after three restarts; the rest keeps running | `aarch64_smoke.py`, fault cases (`tests/aarch64_fault.rs`) |
| Programs and instances, foreground and Ctrl+Z (from the VirtIO keyboard), task limits, heap baseline after teardown; the idle CPUs wait in WFI | `normal` and `smp` suites (the monitor shows no WFI state: the idle check takes the share of a second QEMU's busiest thread ran or waited to run, below 90%; a CPU that spins keeps its thread runnable all of it, 000-KRN-0197) |
| Line editing, history, completion and Cyrillic input from the UART and the VirtIO keyboard (through the PS/2 decoder) | `shell` suite |
| Files on a raw FAT disk through `virtio_blk`: written, checked by fsck.fat, read with mtools and after a reboot; screenshot; reboot stops the services in reverse order; power off | `vfs` suite (reboot and power off through PSCI) |
| The VirtIO network card with MSI-X through the ITS (no legacy line held); DHCP, DNS, TCP, flow grants and revocation, two cards on two networks, driver and stack restarts after device quiesce; an e1000 is not taken | `net` suite (no legacy-only card: the driver is built without port I/O) |
| HTTP downloads with resume through a program's own flow grant (351-NET-0001), as on x86 but 8 MiB: the connection cut at 3 MiB and resumed with `Range`, the SHA-256 checked, a complete file left as it is, a run given up on resumed by the next, the refusals | `net` suite (`download_check`) |
| A host name in the network policy looked up when the grant is made (351-NET-0003), as on x86 | `net` suite (`named`) |
| TLS 1.3 with verified server certificates, the device certificate signed by the key service; without RNDR (Cortex-A72) no key and no connection | `tls` suite |
| Every CPU of the MADT starts through PSCI and runs tasks; non-yielding loops are preempted on every CPU with their registers intact; init restarts a service while all CPUs are saturated; remote kill; CPU budgets per period | `smp` and `busy` suites (`tests/busy_app.rs`, aarch64 variant) |
| The board's layout comes from ACPI (MADT, SPCR, GTDT); RAM, the ACPI tables, the ECAM and 64-bit windows above 4 GiB are used (6.3 GB of frames with 6 GiB) | `normal` and `net` suites on `virt,highmem=on` with `--memory 6G` (CI group "RAM, ACPI and PCI above 4 GiB") |
| A GICv2 with a GICv2m frame: CPU interface in memory, SGIs through the distributor, MSI-X as GICv2m SPIs | `normal`, `smp` and `net` suites on `virt,gic-version=2` (CI group "GICv2 with GICv2m") |
| The boot disk on NVMe: the firmware boots from it, `nvme` serves it, files written pass fsck.fat, reboot and power off | `vfs` suite with `--disk nvme` (CI group "NVMe boot disk"; on x86 too) |
| An NVMe driver started again (205-KRN-0449), as on x86. No run on the A733 yet | `qemu_smoke.py --arch aarch64 --disk nvme --suites nvmeagain` (CI group "NVMe boot disk") |
| Linux key codes become the PS/2 set 1 codes the decoder expects | Host test `keys_become_set_1_scan_codes` (`tests/virtio_input_host.rs`) |
| USB input without VirtIO input: a keyboard behind a hub (keys, layouts, host-side repeat), a tablet's click, a keyboard unplugged and plugged in on another port, `usb_hid` and `usb_host` killed and restarted; Caps Lock and Num Lock reach the keyboard's lights in its output report, and a keyboard plugged in with them on is sent them (000-DRV-0070, in QEMU only) | `usb` suite (CI group "programs, shell and four CPUs"; on x86 too, without a PS/2 controller) |
| `usb_host`'s EHCI on QEMU's PCI controllers (100004-DRV-0067, in QEMU only, beside an xHCI): a high-speed keyboard on `usb-ehci` types and takes its lights; a stick there is mounted as `models:` from USB and its files read back with the host's SHA-256; on `ich9-usb-ehci1` with UHCI companions a full-speed keyboard's root port is handed to the companion by its owner bit and left there | `ehci` suite (CI group "programs, shell and four CPUs"; on x86 too) |
| Pin controllers in definition blocks: QEMU's PL061 device with a static window, the Raspberry Pi 4 firmware's GPIO device whose `_CRS` is a method, a QWord window, a window not taken from the next device, unknown IDs and truncated or random blocks without a panic | Host tests in `tests/aml_host.rs` (blocks built as the ASL compiler encodes them; not the real firmware's tables) |
| Pin controller logic: BCM2711 function select of every pin, set/clear, levels, pulls; PL061 directions and masked data; who may change a pin; this repository's hwdocs tables parse and malformed ones are refused | Host tests in `tests/gpio_host.rs` (register models; no hardware) |
| On QEMU `virt` the kernel reports no pin controller and `gpio` does not start | every aarch64 boot; `normal` suite (`MIND CORE KERNEL: PINS: NO PIN CONTROLLER IN THE ACPI TABLES`) |
| USB boot keyboard reports become PS/2 set 1 codes; report descriptors of a tablet and of mice (8- and 16-bit X and Y, a usage page after its usages, a descriptor cut short) give their fields | Host tests in `tests/hid_host.rs` |
| The block store at boot: an object gets the independent reference's root and reads back; a file round trip; names by compare-and-swap, only complete roots; a full medium refused; the store found again after a restart; room freed by a collection once leases end; a name's history of three versions, a quota refusal for a publication and a pin, a pin, a removal found again after a restart; commits of two names, all or none, found whole after a restart; checkpoints of `tally` across instances, a stale instance fenced, an effect cut short reconciled; memory domains with keys from RNDR, a block and a name of one unseen from the other, one forgotten and its records collected (300-STO-0003, 303, 304, 306, 308-STO-0023) | `store` suite on `virt` (CI group "files, network and TLS") |
| Damage on the block store's medium, injected from the host into its bytes in guest RAM (QMP `pmemsave`, gdbstub writes at the RAM's base 0x4000_0000): a corrupt chunk refused when read and when mounting, a collection refused meanwhile, a put repairs it; a damaged header loses its record alone; a damaged name record counted and the version before it current; a damaged commit changes no name (300-STO-0005, 304); a damaged chunk found by `blocks scrub` before any read and logged with its CID (309-STO-0025); a killed store restarted by `init`, and a medium it cannot mount answered with the reason while programs start (305) | `storefaults` suite on `virt` (CI group "files, network and TLS") |
| A store's medium read without its key (308-STO-0045), as on x86: its NVMe and AHCI partitions read on the host hold neither the object's bytes nor its name nor its CID | QEMU `store` suite on `virt` (`store_partition_disk_check`) |
| The block store's own partition (307-STO-0044), as on x86: on an NVMe partition (GPT) and on an AHCI partition (MBR), each between two partitions of another system and beside a disk of the other bus wholly another system's, an object and a name found after a reboot and every sector outside the store's partition as written; `ahci` finds its disk where AAVMF leaves the controller untouched (307-DRV-0068) | QEMU `store` suite on `virt` (`store_partition_disk_check`); the stick's partition in `tests/usb_image_smoke.py` (307-KRN-0177) |
| The volume key kept by `keystore` (308-STO-0022), as on x86: a blank store disk's key kept and read back after a reboot, not on the medium; the disk made at a boot without a TPM mounts and an object put then reads back after TPM A sealed the device key and again under A, and under TPM B's new device key it is not mounted and the object is not read | QEMU `tls` suite on `virt` (the device key check of 308-KRN-0183; the TPM check with `tpm-tis-device` and swtpm and a blank VirtIO store disk) |
| The device key sealed under the owner's passphrase where no TPM seals it (308-NET-0055), as on x86: `key-state` `held` without a TPM and with one, `unlock` and `passphrase-set` refused to a client without the passphrase's badge, a sealed file placed from the host left waiting and a damaged one leaving no key, neither file changed; a change of the passphrase cut short both ways, as on x86 (2026-11-10); `passphrase-set` and `unlock` by the shell (308-KRN-0205, 308-APP-0130): set and changed with `passphrase`, then at the next boot asked before the first prompt, wrong ones refused, the right one opening the key and `init` starting what waited for it | QEMU `tls` suite on `virt` (the device key check; the TPM check with `tpm-tis-device`; the passphrase check); the file's own logic by `passlock`'s host tests |
| A working tree published by compare-and-swap (311-STO-0029) and messages between components (313-STO-0030), as on x86: a tree made, listed, read back, moved and removed through `blocks tree`, a change from an older version refused as a conflict; `tally.a`'s message to `tally.b` applied once, read again applying nothing, cleared after the store restarted, the total kept | QEMU `store` suite on `virt` |
| Two roots of a tree compared (311-STO-0039), as on x86: between the versions `home` keeps, a move reported as a removal and an addition naming one CID, a directory removed as one change, a file removed two directories down, the empty tree against a version and a version against itself with no change; an older version listed and two of its files read back by SHA-256, one removed since; a version no longer kept refused | QEMU `store` suite on `virt`; the comparison's bounds and its refusals of a damaged node by `tests/tree_host.rs` on the host |
| An effect its target can tell (313-STO-0036), as on x86: `tally as p publish` cut after its intent's save is reconciled not done by the next run and published, one version more in the name's history; cut after its swap, reconciled done and not published again; a version `blocks publish` made in between makes it failed | `store` suite on `virt` |
| A copy of named roots in a file (309-STO-0031), as on x86: two names exported to the boot volume brought back whole after a reboot left the store blank; a damaged chunk repaired by an import of an earlier copy, the next scrub clean; a memory domain's export refused | QEMU `store` and `storefaults` suites on `virt` |
| Copies of chosen names on a second medium (309-STO-0040), as on x86, with the copy's disk `init` lends in slot 4 (309-KRN-0209): `COPIED` replies; one chunk damaged on each disk repaired by a scrub from the other; one damaged on each before a reboot put back by the copy's catch-up and read back from the copy; the next scrubs clean; `FLUSHED` once the copy is off | QEMU `store` suite on `virt` (`store_copy_disk_check`) |
| A store rebuilt from its copy (309-STO-0041), as on x86: the store's disk replaced by a blank image, `blocks rebuild --check` saying one name whole and one lost at the damaged chunk's CID, `blocks rebuild` bringing the whole one back `COPIED`, read by its pattern and found again after a reboot; refused through a domain's client | QEMU `store` suite on `virt` (`store_rebuild_check`) |
| A journal checked from its head (312-STO-0034), as on x86: three entries appended with `blocks journal`, each at the name's next version and each entry's CID the one the suite computes from the schema, checked and listed, whole after a collection; an older head published again by hand refused by the check; a journal in a memory domain the domain's own | QEMU `store` suite on `virt` |
| A text index derived from a journal (312-STO-0035), as on x86: four notes indexed with `blocks index` to the root the suite computes from the layout, each word's entries found newest first; after one more append told one entry short and still finding it, `check` saying `STALE 1`, then `EQUAL` after a rebuild and after a collection; no index of a journal that does not check; an index in a memory domain the domain's own, gone with its forgetting | QEMU `store` suite on `virt` |
| Assertions about objects (312-STO-0038), as on x86: two assertions about an object added with `blocks assert`, each assertion's CID the one the suite computes from the schema, listed newest first; one withdrawn with `retract` and the other listed; the object unpublished and collected, and the assertion still listed; an assertion in a memory domain the domain's own, gone with its forgetting | QEMU `store` suite on `virt` |
| The recovery key's calls (308-STO-0028), as on x86: through the shell's client and the read-only one, each of `blockstore.wit` 2.4's four recovery calls refused (`rights`) and logged with its badge, nothing written; `blocks recovery` 0 records on `ramdisk#1`. A key made and kept, and a medium whose keeper lacks its volume key opened with it, by `recovery` through the client the shell lends when the user agrees (308-APP-0122), as on x86 | QEMU `store` suite on `virt`; the `tls` suite's `recovery_key_check` on `virt` |
| `storefs` on a store volume (311-STO-0032, 0037), as on x86, through `fsstep`: of two writers, each publishing the file it wrote and both whole, and of one file both wrote the shell's staying and the program's close told `Conflict` (311-STO-0069), written again and read back whole by SHA-256; a writer killed between its writes and its close leaving the name at the version it had, and a later write read back whole; a read-only scope the program makes of its lent one lists and reads and is refused a write and a new file; the writable one writes in its directory, `..` and other volumes refused; each scope ended after its task at the next one's making | QEMU `store` suite on `virt` |
| Signed boot volumes (350-UPD-0003): `BOOTAA64.EFI` checks the manifest's signature and every image it loads before loading; the launch record names the manifest, the key and the images checked | every aarch64 suite and `aarch64_smoke.py` (signed volumes) |
| Slots A and B (351-UPD-0006), as on x86: a trial and its confirmation, an unconfirmed trial's fallback to slot A, a slot with a damaged service not loaded, a torn record ignored, the file system consistent after the bootloader's writes | `aarch64_smoke.py` (`tests/boot_slots_check.py`) |
| A slot's own loader (351-UPD-0010), as on x86: started on trial and once confirmed, a reset in it, one that cannot load its slot and one not as listed falling back to slot A, a slot without one booting as before | `aarch64_smoke.py` (`own_loaders` in `tests/boot_slots_check.py`) |
| The version floor (351-UPD-0024), as on x86: a slot below the floor not booted, one at it booted on trial, records of format 1 not read | `aarch64_smoke.py` (`version_floor`) |
| Installed applications (750-KRN-0169), as on x86: the current version under a trusted key runs; a changed program or MANIFEST, an untrusted name, more requests, an earlier manifest format, another version not run; a listed `more::WORKER` given (205-UPD-0069); the gateway's stand-in confined to its scope of `data/apps/` | `qemu_smoke.py --arch aarch64 --suites modes` (`installed_apps_check`, `gateway_stub_check`) |
| A package made outside this tree (205-UPD-0068): [the page for outside developers](../../api/outside-package.md) followed word for word in an empty directory; its program started, stopped and started again from the disk it was laid onto by hand, updated through the Effector server, stepped back; a changed archive, another key, another architecture and an older version refused before the installed version changes; a Linux program not signed by the tool, and not run when another tool signed it | `qemu_smoke.py --arch aarch64 --suites package` |
| Revocation in steps (000-KRN-0104), as on x86: kbench's rows of 10 to 10 000 nodes over four tasks, 10 000 in at least 40 steps with another task's sleeps on time | `qemu_smoke.py --arch aarch64 --suites smp` (`revocation_steps_check`), `--suites bench` (kbench's rows) |
| The model service `nnd` runs `NRL`'s pinned model (262-APP-0112), as on x86: the loading refusals, the reference outputs of 3 and 256 rows within `NRL`'s tolerance and their charges, the budgets, a cancellation and a deadline partway, a numeric failure and a new session, nnd's memory back after the unload, two clients and a retired badge taken again | `qemu_smoke.py --arch aarch64 --suites nnd` (`nn_model_check`), passed 2026-11-04 on the tools track's branch: the suite once and the check alone twice more, TCG. From its submit to its end a 3-row job took 93 to 108 ms, most of it the worker's start, and a 256-row one 73 to 225 ms; the check repeats the cancellation and the deadline until one lands partway, and prints each try |

## Separate RAM-only Image experiment (100005-PRT-0024)

On LEG9 with QEMU virt 8.2.2, 085f09c2a, handoff 54, the raw EL1
loader with the MMU off reached a small init on the virtual board.
The [board evidence](../../boards/xiaomi-mi-max3.md#ram-only-loader-and-first-kernel-test-2026-12-22-utc)
distinguishes virtual devices from a separate debugger stop before SMC
with the nitrogen tree. Only one CPU is admitted in the handset path.
The loader copies the FDT and exposes only the Image's memory, including
16 MiB of heap and 16 MiB of frames. Its trust boundary includes the
firmware that places the Image and supplies the FDT, the raw front end,
the kernel and the RAM test program. There is no UEFI entry, firmware
variable service, EFI RTC, GOP or screen. No evidence of physical
interrupts, return to Android or storage on the handset follows from
these emulator runs. The UEFI profile above has a separate scope.
At 88a2c8349 the front end also refuses overlapping firmware initrd
bounds before publishing the map. The [host and QEMU results](../../boards/xiaomi-mi-max3.md#initrd-bounds-on-the-ram-path-2026-12-22-utc)
do not verify actual firmware placement.

The handoff 57 candidate installs the early identity map before kernel locks
on untranslated EL1 entry and invalidates the Image after the uncached writes.
It assumes the incoming Image is clean to the point of coherency. The earlier
handoff 54 runs do not test this change. QEMU does not model stale device caches.

## Not covered by any test

- The FADT's SMC conduit (QEMU uses HVC), a MADT with more than 16 CPUs (16 are tested, issue 171), addresses beyond the first TiB, real hardware, QEMU `sbsa-ref`.
- A board without a PL031 (its `rtc` would not start) or whose SPCR names no PL011.
- QEMU under Apple's hypervisor (HVF) with `-cpu host` on an Apple Silicon Mac, and macOS as the build host: nothing has run there (issue [600](../../../issues/600-apple-silicon-mac-vm-host.md), [docs/apple-silicon.md](../../apple-silicon.md)).

The [handoff 55 checks](../../boards/xiaomi-mi-max3.md#handoff-55-before-interrupts-2026-12-23-utc)
on LEG9 at f1475f617 covered nine raw QEMU cases, ten placements of
the packaged Image and the virt control. A panic before the RAM task
ran recovered through PSCI in the forced timeout case. The handset
uses a different reset conduit. The two physical trials below are
separate from the virtual board.

In the [one physical pre-IRQ trial](../../boards/xiaomi-mi-max3.md#physical-return-from-the-pre-irq-package-2026-12-23-utc),
FASTBOOT accepted a RAM boot. Android returned on a new boot, with
16.371 s estimated to its kernel start. Both reasons were `bootloader`.
That run did not establish the reset location, interrupt delivery or task execution.

The [packaged timer tests](../../boards/xiaomi-mi-max3.md#handset-package-checks-2026-12-23-utc)
at 4a4e40c56 selected the 18 s reset for a polled tick and the 30 s
reset for a forced busy distributor. These use the virt controller
and timer with GDB substitutions. The [second physical RAM boot](../../boards/xiaomi-mi-max3.md#physical-timer-return-on-nitrogen-2026-12-23-utc)
returned to Android in an estimated 22.394 s to kernel start. This is
consistent with the polling path for PPI 19 while interrupts are
masked. Timing alone cannot establish interrupt vector delivery or
the exact reset location.

The physical [vector](../../boards/xiaomi-mi-max3.md#physical-vector-trial-on-nitrogen-2026-12-24-utc)
and [shifted control](../../boards/xiaomi-mi-max3.md#shifted-vector-control-on-nitrogen-2026-12-24-utc)
returned to Android in their respective time windows. This is indirect
evidence for the vector path. For the [round 260 RAM task](../../boards/xiaomi-mi-max3.md#round-260-ram-init-candidate-2026-12-25-utc)
at 87e8f5693, QEMU covered the EL0 waits and injected faults.
Disabling PPI 27 in idle prevented the timed restart. This
configuration has no independent recovery timer.

In the [one physical RAM trial](../../boards/xiaomi-mi-max3.md#physical-ram-init-return-2026-12-25-utc)
on nitrogen, both clocks placed Android's return in the window
for the 39 s path. This is indirect evidence of one CPU reaching
the EL0 task, its checked waits and restart request. Timing alone
cannot locate the reset or rule out a different reset at the same
delay. No claim about other CPUs, a display, storage or independent boot.
