# The update's threats

**Version:** 2.0 (2026-12-31, [351-ASR-0006](../../issues/351-ASR-0006-update-threat-model.md)): the updater on the device, its key roles, floors, timestamps, recovery orders and bundles; the fuzzers on today's code. 1.0 (2026-10-09): the bootloader and the publisher alone, never landed · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-9.1–9.7, MC-11.10, MC-12.2, MC-12.3

What an attacker can do to MIND Core's updates, what stops each attack today (the task and the test), and what nothing stops yet. A developer's release installed through Effector under the owner's `remote-update` adds its own attacks: [remote-update-threats.md](remote-update-threats.md).

**The parts:**
- a host builds, signs and publishes releases ([publishing.md](../update/publishing.md)). The keys' lives and the steps after a key is stolen are in [keys.md](../update/keys.md);
- `updater` on the device checks a release and fills the slot that did not boot ([updater.md](../update/updater.md));
- the bootloader checks a slot and boots it, on trial or confirmed ([slots.md](../update/slots.md));
- the firmware checks the bootloader where Secure Boot runs with our keys ([secure-boot.md](../update/secure-boot.md)).

**What the table assumes:**
- **Real keys.** The test keys' seeds are public text: a disk that trusts them takes anyone's release (publishing.md, "Keys"). The table does not hold for it.
- **Tests are evidence for the configuration they ran on, not proofs** (MC-12.1, 12.2). The QEMU suites named run on x86 and aarch64; what ran on x86 alone is marked so.

**The attackers:** a server or someone on the network; someone who holds one of the keys; someone with the disk in hand. A program on the device is no attacker of the update path here: it can write neither slot nor record (`vfs_server`'s update zone, 351-UPD-0008; `tests/vfs_zone_host.rs`).

## Attacks and what stops them

| Attack | Stopped by | Test | Not covered |
|---|---|---|---|
| **Physical rollback:** someone with the disk puts an older, validly signed release on it | The bootloader refuses a slot whose signed manifest names a version below the records' floor (351-UPD-0024) or whose key file is below the records' version (351-UPD-0029) | `version_floor` and `updatebootkey` in QEMU | **The records are not signed.** Whoever writes the disk lowers the floor with them, and any release a boot key ever signed then boots, if its key file does. Needs a counter outside the disk ([351-UPD-0011](../../issues/351-UPD-0011-version-floor-in-the-tpm.md), TPM). The MacBook Pro has no TPM |
| **Rollback over the network:** a server offers an older release | The updater refuses a channel whose version is not above the running one, a timestamp below the last it took, and a rollback below the highest minimum it has seen | `update` suite: an older channel and an older timestamp refused, no record written; `updater_host.rs`: `the_floor_rises_to_a_minimum_the_confirmed_slot_meets_and_never_falls`, `no_write_lowers_the_floor` | A release above the running one is taken even if a newer exists that the server hides: see "Freeze" |
| **Freeze:** old metadata served for ever, so no fix arrives | The channel's expiry and the timestamp's shorter one (351-UPD-0025, 0028). A clock that cannot be read counts as expired | `update` suite: an expired channel, an expired timestamp; `updater_host.rs`: `metadata_is_current_only_before_its_expiry_on_a_clock_that_reads` | Expiry stops updates and says so; it does not bring them. A clock set back lets old metadata pass ([clocks.md](../profile/clocks.md)) |
| **Mix and match:** files of different releases together | The timestamp names the channel file, the channel the manifest, the manifest every file, each by SHA-256. The bootloader checks every boot file again and refuses one the manifest does not list | `update` suite: a timestamp naming another channel file, a changed boot file; `boot` suite: a changed kernel, service or manifest stops the boot | **An application is checked as it is staged and before `apply`, not as `loader` starts it:** one changed on the disk afterwards runs. Licences and data at the volume's root are in no slot |
| **Arbitrary software:** a release, a volume or a bootloader from someone else | Ed25519 signatures under roles the root keys name: `release`, `timestamp`, `boot`, `recovery` (351-UPD-0026 to 0030). The TLS server is checked by a pinned key or the roots. Secure Boot with our keys (351-UPD-0012) | `update` suite; `install` suite: a bundle whose manifest another key signed; `boot` and `bootkeys`; `tests/secure_boot_smoke.py` (x86) | Secure Boot has run in OVMF only. Without it, someone with the disk replaces the bootloader and every check with it |
| **Endless data:** a download that never ends or is larger than the metadata says | A size is known before a body is taken: metadata has a limit for its kind, and a slot's file must be of its manifest's size exactly, else nothing is written. A response head is at most 8 KiB, a body of unknown length is refused (351-NET-0001) | `http_host.rs`: `the_sink_can_refuse`, `refusals`; the parsers' limits under the fuzzers below | — |
| **Slow retrieval:** a server that answers too slowly to finish | A connection that sends nothing for 15 s counts as cut; a file gets five connections; no call waits over 60 s (351-UPD-0018) | `update` suite: the largest boot file cut midway is resumed | **No limit on the whole transfer** (read in `updater/src/source.rs`, not tried): a trusted server that sends a byte every 14 s is never cut off, and the updater serves no other request meanwhile. [351-UPD-0071](../../issues/351-UPD-0071-a-server-that-trickles-ends-the-fetch.md) counts a connection as cut below 64 KiB in five minutes; it is made and not in `main` |
| **A key stolen** | Roles apart, so that one key is one role (MC-9.6). The root's threshold replaces any of them in the next key file, and an older key file is refused (351-UPD-0027). The boot key too, at boot (351-UPD-0029) | `updatekeys`: a rotated release key and root refused, an older key file refused, after a restart and a reboot too; `updatebootkey`; `release_host.rs`: `a_device_takes_the_next_key_file_signed_by_both_roots`; `boot_keys_host.rs` | Until the device reads the next key file, the stolen key counts. Whoever holds the root's threshold holds everything. What people do with the seeds is a procedure (keys.md), which no test shows |
| **A recovery order forged or replayed** | The recovery role signs orders and no other does; an order counts once, by its sequence, kept before the record is written (351-UPD-0030) | `updaterecovery`: an order the release key signed, and the same order again, refused | Someone who puts the updater's kept account back to an older copy, with the disk in hand, can lower the floor directly |
| **Boot records changed** by someone with the disk | The records hold a CRC against torn writes, and are not signed | `boot_slots_host.rs`; `boot` suite | **Not covered:** the choice of the slot, of the trial's end and of the floor is theirs, within what verifies. As physical rollback |
| **A release that does not start,** or one that fails after it did | Two slots; a trial's try counted on the disk before the slot runs; the kernel's deadline; `init`'s confirmation; the fallback (351-UPD-0006, 351-KRN-0014, 801-UPD-0037) | `boot` suite: a trial confirmed, one never confirmed falling back, a damaged slot not loaded, a torn record ignored; on x86 also a kernel that panics or, in the `watchdog` suite, hangs | A release that confirms and misbehaves later stays until a rollback or the next one. A record at the last sequence numbers never ends its trial (finding 3). Power lost at every step: [351-ASR-0005](../../issues/351-ASR-0005-power-loss-during-update.md) |
| **Malformed metadata** that makes a parser fail | On the device the metadata is read in a parser service with no other authority, and the updater takes the fields only if they encode again to the signed bytes (MC-11.11). The bootloader reads a manifest only after its signature | The fuzzers below; `release_host.rs`: `a_parser_that_lies_is_caught`, `a_parser_that_lies_about_a_key_file_is_caught` | A bundle's ZIP directory is read in `updater` itself, before any signature in it |

## Fuzzing of the parsers

Every fuzzer has a fixed seed and count and runs in `scripts/host_tests.sh`, so in every gate. `MIND_FUZZ_SEED` and `MIND_FUZZ_ITERATIONS` widen a search. A run is evidence of the inputs it made, not a proof (MC-12.2).

| Fuzzer | What it reads | What must hold |
|---|---|---|
| [`tests/manifest_fuzz/`](../../tests/manifest_fuzz/), 20 000 signed manifests, with the bootloader's own `ed25519-dalek` and `sha2` | the bootloader's manifest reader, `bootloader/src/verify.rs` | no panic; a wrong signature, another format and a file not as listed refused |
| [`tests/update_fuzz_host.rs`](../../tests/update_fuzz_host.rs), 100 000 inputs a case | the boot records and the choice of the slot (`bootloader/src/slots.rs`, `updater/src/plan.rs`); timestamps, recovery orders and manifests (`libmind/src/release.rs`); a bundle's directory (`updater/src/bundle.rs`); the key files' chain (`release::step`) | no panic; one encoding of each; a record written by the updater or the bootloader is the one followed next; a trial that is not confirmed ends; a bundle's entries lie inside it, before its directory, under names that stay in the tree; a key file the held roots' threshold did not sign is never taken, whatever other keys the attacker holds |
| [`tests/release_keys_fuzz_host.rs`](../../tests/release_keys_fuzz_host.rs) (351-ASR-0017) | key files and signature lines | one encoding; the threshold counts each known key once |
| [`tests/update_fuzz_test.py`](../../tests/update_fuzz_test.py), 500 signed channels | the publisher's checker, `scripts/release.py` `check` | None or a reason, never an exception |

**The checks were tried against damaged code** (2026-12-30): each of these changes, made alone, failed a case of `update_fuzz_host.rs`:
- the version floor lowered by a write;
- a record written into the file of the newer one;
- a trial's tries not counted down;
- a record's flags, or an order's bounds, not checked;
- a bundle's entry past its directory, a name twice, a name with `..`;
- the key chain without the held file's roots, the new file's roots or the threshold.

**Not fuzzed:** the update's paths as a whole (a server that sends mutated files to a running updater), the bootloader's reading of the FAT volume, which is the firmware's, and TLS and HTTP beyond their own tests.

### Findings

1. **`release.check` raised instead of answering** for a validly signed channel whose body `publish` would not write (2026-10-09). Nothing was let through. Fixed by [351-UPD-0014](../../issues-done/351-UPD-0014-a-channel-checked-field-by-field.done); 3 000 channels on 2026-12-30: no exception.
2. **A trial's count-down stopped at the largest sequence number** (2026-10-09): its record, one past it, wrapped to 0 and counted as the older. [351-UPD-0015](../../issues-done/351-UPD-0015-a-sequence-that-cannot-count-down.done) refuses such a record.
3. **That fix left two numbers** (2026-12-30, open, sent to `UPD`). A trial at one of the two last sequences the reader takes is counted down into a record the reader refuses, so the trial is booted again and again and never falls back.
   - It needs a crafted record, since no real one counts so far. Whoever can write one can as well mark the slot confirmed: a defect in the count-down, not a new way in.

## Not covered by this document

TLS and SSH as such (`NET`); the block store that keeps releases (351-UPD-0033): what is read from it is checked as from any source; applications installed one by one as packages (264); the firmware's own updates.
