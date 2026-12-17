# A recorder's archive: the contract, the model and its limits

**Version:** 1 (2026-12-16) · **Track:** `STO`, task [307-STO-0062](../../issues-done/307-STO-0062-a-recorders-archive-in-the-store.done) of main task [307](../../issues/307-the-stores-own-partition.md) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-4.4, 4.5, 4.8, 4.11, 12.1, 12.3

A program that records streams, such as a camera's, and must read back after a restart what it committed, keeps them as this document says. It covers:
- where such an archive may live and how the program finds out what it has;
- the grants the program is started with;
- the model, `mind::archive` (`libmind/src/archive.rs`), and its example program, `blocks archive`;
- what was measured, on which configuration;
- what is not provided.

Everything here was built and tested as stated under **Evidence**. Nothing was run on a board: the A733's part is [307-STO-0063](../../issues/307-STO-0063-the-recorders-archive-on-the-a733.md), and no figure here is the A733's (MC-12.1).

## Where an archive may live

**In the block store, in a memory domain of its own with a limit** ([README.md](README.md), "Memory domains").
- **The limit is the archive's reserve.** It bounds what the domain's names retain together. The owner's quota and the updater's quarter of the medium hold beside it.
- **Not elsewhere:**
  - not `storefs`'s files: a flush stores the whole file again, and a file is at most 64 MiB ([README.md](README.md), "Files over the store");
  - not a raw disk: no program is granted one, and the store holds its own disk;
  - not `vfs_server`'s FAT files: they are the other path, and KRN's to describe for an archive.

**How the program finds out what it has**, through its client of the store:

| Call | What it says |
|---|---|
| `stat` | `durability`: `volatile` for the RAM disk the store uses when `init` gives it no disk (lost at a reset); `flushed` for a disk; `copied` with a copy on a second medium. Also the index's capacity and the blocks held, and the sectors used of the medium's. |
| `usage` | the owner's retained bytes and quota. |
| each `publish` and `commit` | the class the write reached, as `stat` names it. |

A domain's own client cannot read its domain's limit or usage (`domain-usage` is its owner's). The writer meets the limit as `quota` on a publication and makes room then (below).

## The grants

- **The program** asks for `REQUEST_BLOCKSTORE` and is started by its owner with `run -d <domain> <program>` (312-APP-0134). It then holds that domain's client alone. The volume's names and every other domain are out of its reach, and the volume does not see its archive.
- **The domain** is made by the owner, through a client of the volume, with a limit: `domain-create-limited(kib)`, the tool's `blocks domain new <KiB>`. The owner may also set it a term (312-STO-0050) and forget it, which destroys its key and with it the archive.
- **A reader** that must not write is started with a client of the domain that only gets: a program asking for `REQUEST_BLOCKSTORE_READ`, started by `run -d`, gets one (`domain-client-with`, 312-STO-0049).
- **Settings** go in the program's own FAT directory (`REQUEST_OWN`), and **keys** in its secrets (`keystore`), never in the archive. A program's own directory in the store is [311-KRN-0237](../../issues/311-KRN-0237-a-programs-own-directory-in-the-store.md), KRN's, still open.
- **No raw-disk grant** is needed or given.

## The model: `mind::archive`

### Names

A camera's archive lives under names `<prefix>/<camera>.<NN>`, its **slots**: 16 of them, `NN` in 2 digits.
- A prefix is at most 44 bytes of the names' characters and has no `/` at either end.
- A camera is 1 to 16 bytes of `a-z 0-9 - _`.
- A camera uses at most one slot more than the generations it keeps. So the store's 256 names (`blockstore/src/main.rs` `NAMES`) hold, for example, 15 cameras keeping 15 generations each.

### Generations and segments

A slot holds one **generation**: a directory object ([README.md](README.md), "Directories as objects") of up to 200 segments.
- **One entry per segment,** named by its number in 16 digits, so that the entries sort in recording order. A segment's entry is either:
  - **begun:** a file, the segment's info;
  - **committed:** a directory of two files, `data` (the segment's bytes, an object built as they came, [README.md](README.md), "Objects") and `info`.
- **A last entry `generation`,** a file of three lines: `MIND-GENERATION 1`, `camera <c>` and `generation <g>`.

**A segment's info** is text, read strictly: anything not exactly as written here is refused.

```
MIND-SEGMENT 1
camera <c>
segment <n>
start <monotonic ns>
calendar <seconds since 1970> none|chip|network
end <monotonic ns>
bytes <n>
sha256 <64 lower-case hex digits>
```

A begun segment's info stops after `calendar`.
- **Numbers** start at 1 and go up across a camera's generations; none is reused, even for a segment dropped.
- **The calendar time is data, never a key** (MC-4.5). A correction of the clock, backwards or forwards, renames nothing and orders nothing.
- **The clock** names where the calendar time came from: `none` (no clock), `chip` (the RTC) or `network` (set from the network).

### Writing

A writer (`Writer::open`) reads the camera's newest generation and goes on numbering after it. If that generation ends with a begun segment, `Opened::incomplete` names it.

Each segment is written in three steps:
1. **`begin`.** The segment's entry is added, as begun, to the current generation, or to a new one once the current holds its share of segments.
2. **`write`, any number of times.** Bytes go into the segment's object as they come, each 16 KiB chunk stored once.
3. **`commit`.** The object is finished, the info is completed with the end, size and SHA-256, and the entry becomes committed.

**Each `begin` and each `commit` is one commit of the store** (304, MC-4.10).
- **What it does.** It publishes the generation's new directory in the lowest free slot and removes the slot it was in, both or neither.
- **Why it moves the generation.** The store keeps 4 versions of a name, and a quota counts every root a kept version retains. A generation republished under one name would cost up to four times its size. Moved, each generation is one name with one version, and what a removed generation held is freed at the next collection.
- **A new generation** is published in the same commit as its predecessor's name republished as it is. Of two writers of one camera, only one begins it; the other is told `Conflict`. A writer whose generation another moved is told `Conflict` too. One writer a camera is the contract.

**When a commit returns,** the segment is committed at the class it names: `flushed` on a disk, the medium's flush done before the names were written (MC-4.4).

**Rotation and room:**
- **Kept generations.** When a new generation would make more than the kept number (2 to 15), the oldest is removed. A quota stops counting it at once; its blocks stay on the medium until the next collection.
- **The reserve.** Before each `begin`, if the room the store reports (`usage` and `stat`) is below the writer's reserve, a collection runs. Then, while the room stays below, the oldest generation is removed and a collection runs again.
- **A limit met on publishing.** A publication refused by a limit, the owner's quota or the domain's limit that the writer cannot read, removes the oldest generation and tries again (`quota`). One refused for the medium's room first runs a collection, then removes the oldest and collects (`full`).
- **When no generation but the current is left,** the segment is dropped: it stays begun, never committed, and the writer is told `Full` or `Quota`.
- **Collections only for room.** A collection walks every root the store retains, and the store answers no other call until it ends: it answers one call at a time. So the writer runs one only when it needs room, and the store runs its own when a put finds none. Before this rule, a collection at each rotation made the commits of three writers wait up to 2.6 s on x86 under TCG (Measured).

**Interrupted:**
- **The segment in progress** at a reset, a cut or a refusal stays begun. A reader is told `NotCommitted` for it (`find`) and counts it begun (`check`).
- **Its blocks** are retained only by their lease: 60 s from their write, or from the mount after a reset. The next collection after that frees them.
- **A segment whose commit returned** is whole after a reset at any point after (Evidence, host).

### Reading

- **`generations`** lists a camera's generations, oldest first.
- **`segments`** goes through a generation's segments in order.
- **`read`** reads a committed segment's bytes in order: every block is checked against its CID, and its size and SHA-256 against its info (`Mismatch` otherwise).
- **`find`** finds a segment by number.
- **`check`** reads every committed segment of a camera, and checks that the numbers go up across the generations.

**A reader beside a writer.** A reader may run while the camera's writer writes:
- a generation its writer moved while it was being read is read again where it went;
- one the writer removed is counted (`Checked::removed`);
- after 8 such moves in one read, a block missing is reported as the archive's (`Missing`).

**Refused as not of the archive** (`Format`):
- a name under a camera's that is not a slot;
- a generation without its `generation` file, or of another camera, or two of one number;
- an entry that is not a segment's;
- an info not as above.

### Memory

A writer's memory is fixed, whatever a segment's length:
- its `Writer`, 376 bytes;
- a `dag::Builder`, 125 296 bytes;
- two buffers of 16 KiB;
- the piece of the stream it writes, at most 16 KiB.

A reader needs four buffers of 16 KiB. The sizes are as built for x86_64 on the host. A segment is never held whole.

## The example: `blocks archive`

`blocks archive` (`blocks/src/archive.rs`) is the example program. It is run as a recorder is, by `run -d`, or through `blocks -d <domain>`.

| Command | What it does |
|---|---|
| `record <prefix> <camera> <kbit/s> <segment s> <total s> [segments a generation] [generations] [reserve KiB]` | Writes a synthetic stream at the rate given, in segments of the length given, paced by the monotonic clock in steps of 100 ms. Defaults: 60 segments a generation, 8 generations, a reserve of two segments. |
| `bench <prefix> <camera> <segment KiB> <segments> [segments a generation] [generations]` | Writes segments of the size given as fast as the store takes them. |
| `list <prefix> <camera>` | Prints each generation and each segment, with its size, length, calendar time, clock, full SHA-256 and data's CID, or `BEGUN AND NOT COMMITTED`. |
| `check <prefix> <camera>` | Reads every committed segment. |
| `find <prefix> <camera> <n>` | Reads segment `n`. |

What `record` and `bench` print:
- `OPENED`, with the segment it starts at and any segment left begun;
- `COMMITTED` for each segment: its generation, bytes, the first 16 hex digits of its SHA-256, the commit's time and its class;
- `RECORDED` at the end: the throughput sustained, the 100 ms steps in which more than two steps' bytes were due at once (`TICKS BEHIND`), the slowest commit and the generations removed;
- every refusal, with the store's reason.

The stream is the one `blocks pattern` writes: byte `i` of a run is `(i × 31 + 7) mod 251`, so a test computes each segment's SHA-256 on its own.

## Evidence

**Host:** `tests/archive_host.rs`, 11 tests, on the store's own logic (`blockstore/src/store.rs`) over a simulated medium:
- `recorded_segments_read_back_after_a_mount`: segments of 0 bytes to 300 001 bytes, written in pieces, read back after a remount and compared by SHA-256; the segment in progress reported not committed; numbering going on after it;
- `infos_are_strict`;
- `generations_rotate_through_bounded_slots`: 120 segments through 4 names at most, and what is retained stays near what the kept generations hold;
- `room_is_made_by_removing_old_generations_and_a_full_store_drops_the_segment`: low space met by rotation, which then goes on; a segment that meets a full store dropped and reported begun;
- `a_medium_stopped_at_each_write_leaves_committed_segments_whole`: the medium stopped at each of a recording's writes, whole or torn at its first sector, then mounted. Every segment whose commit returned reads back whole; the one in progress is begun or absent; a collection after the lease frees its orphans; a writer goes on;
- `calendar_times_are_data_and_order_nothing`: calendar times going back, without a clock and after a reboot, kept as written;
- `three_cameras_in_turn_a_reader_and_two_writers_of_one`: three writers in turn and a reader checking each camera between their pieces; a second writer of a camera, and of a new camera, told `Conflict`;
- `a_reader_follows_generations_its_writer_moves_or_removes`: a check during which the writer commits a segment and a collection runs, and one during which it records into a new generation and the oldest is removed;
- `a_domains_limit_is_the_room`, `a_domains_limit_unread_is_met_by_removing_generations`: a domain with a limit of 1 MiB, read by the writer or not, never past it;
- `shapes_not_of_the_archive_are_refused`.

**QEMU:** `archive_disk_check`, in the `store` suite (tests/qemu_smoke.py):
- a blank VirtIO disk of 64 MiB that the store owns, and a memory domain with a limit of 16 MiB;
- three writers started by `run -d` at once, 512 kbit/s each, segments of 2 s, 4 a generation, 3 generations kept, for 20, 24 and 28 s;
- a reader checking each camera while they write;
- after a reboot, every segment kept is listed with the SHA-256 the test computes for its bytes and read back whole;
- a fourth writer, cut by the reboot in its first segment, leaves it reported begun and not committed, and a writer opened again goes on after it;
- one writer unpaced, 16 segments of 128 KiB with 2 generations kept, then three unpaced at once: the throughput, and how long a begin and a commit take while others write;
- once the three unpaced writers have ended, each one's two newest generations are listed from the store with the SHA-256 the test computes and checked whole. A writer's figures are reported only if its log was read, as the kernel keeps the unread logs of only the last few ended programs (one until 205-KRN-0414, four since, 2026-12-17).

**QEMU:** `store_archive_ram_check`, in the same suite: the single unpaced writer's shape on the RAM disk, each commit reported `volatile`, and the segments kept read back whole.

The whole `store` suite passed on the tree of 75f0798e1: 40 checks on x86_64 and 45 on aarch64. `archive_disk_check` passed again, alone, on eb282ecc8, which changed only its single writer's shape.

On a gate's loaded machine (round r243d), one of the three unpaced writers ended before its log was read, and the check waited for that log until it failed. Since a3cb1248d the check verifies these writers from the store instead. On a3cb1248d it passed alone with the `wm` suite running beside it, on x86_64 and on aarch64. It passed again on x86_64 with one writer's log dropped on purpose. In that run a second writer's log was lost on its own, because it ended a moment before the third.

## Measured

**The configuration.** QEMU 8.2.2 under TCG (no KVM) in this session's container: 4 CPUs of an Intel Xeon at 2.10 GHz. The guest has 4 CPUs and 512 MiB. The store is on a VirtIO disk image of 64 MiB, in a domain with a limit of 16 MiB. The figures are QEMU's under TCG on that machine, not a board's (MC-12.1). They are not bounds either: runs of the same code differed by up to a fifth.

**The runs.** Each architecture ran the archive's code of 75f0798e1 three times:
- `archive_disk_check` alone on 75f0798e1;
- the whole `store` suite on 75f0798e1;
- `archive_disk_check` alone on eb282ecc8, whose single writer has the RAM disk's shape.

A row says how many of them it covers. The RAM disk's row comes from the suite's main machine, whose store also holds the other checks' names.

| What | x86_64 (`qemu64` with RDRAND) | aarch64 (`virt`, `max`) |
|---|---|---|
| Three writers paced at 512 kbit/s each, segments of 2 s; 3 runs | 478 to 500 kbit/s sustained each; at most 1 step behind; slowest begin 209 ms, slowest commit 250 ms | 497 to 502 kbit/s sustained each; no step behind; slowest begin 79 ms, slowest commit 81 ms |
| One writer unpaced, segments of 256 KiB, the test's earlier shape; 2 runs on 75f0798e1 | 8 444 and 7 086 kbit/s; slowest begin 197 ms, slowest commit 59 ms | 16 469 and 15 988 kbit/s; slowest begin 57 ms, slowest commit 51 ms |
| One writer unpaced, 16 segments of 128 KiB, 2 generations kept; 1 run on eb282ecc8 | 4 406 kbit/s; slowest begin 200 ms, slowest commit 88 ms | 9 258 kbit/s; slowest begin 66 ms, slowest commit 51 ms |
| The same on the RAM disk, each commit `volatile`; 1 run, in the suite | 15 491 kbit/s; slowest begin 28 ms, slowest commit 32 ms | 10 727 kbit/s; slowest begin 50 ms, slowest commit 44 ms |
| Three writers unpaced at once, segments of 128 KiB, 2 generations kept; 3 runs | 3 126 to 4 937 kbit/s each; slowest begin 595 ms, slowest commit 389 ms | 5 075 to 7 600 kbit/s each; slowest begin 190 ms, slowest commit 174 ms |
| The same, before the writer collected only for room (3e1085743); 1 run | 1 674, 980 and 1 199 kbit/s; commits up to 2 571 ms | not run |

**What bounds it.** Comparing the disk with the RAM disk, which flushes nothing, shows what the disk's path costs. CPU time under TCG bounds both, so this says nothing about a board's medium.
- **x86_64.** In the same shape it wrote 4 406 kbit/s to the disk and 15 491 to the RAM disk: the disk's path took about three quarters of the time.
- **aarch64.** It wrote 9 258 and 10 727 kbit/s: about a seventh.
- **Why they differ** was not measured. Nothing here separates the guests' VirtIO drivers from QEMU's emulation of the two machines.
- **How exact the fractions are.** Each rests on one run of each kind, and runs of the same code varied by up to a fifth.

## What is not provided

- **Free space through the interface.** `stat` gives the index's capacity and the sectors used, not the free sectors the store counts. A writer's room is the owner's quota left and the index's free slots.
- **A domain's limit, to its own client.** The writer meets it as `quota` and removes generations then.
- **One flush a segment.** Each 16 KiB chunk is flushed when it is stored; MC-4.4 asks only the flush before a root is published. A put without its own flush, made durable by the publication's, is a task of its own, once a measurement shows the flush bounds the throughput.
- **A fast mount of a large archive.** A mount reads the whole medium: under TCG, 35 s for 1 GiB and 292 s for 4 GiB ([README.md](README.md)). An index on the medium is [310](../../issues/310-the-index-on-the-medium.md).
- **Durability on the RAM disk.** Without a disk, the store is on a RAM disk: `volatile`, and nothing survives a reset.
- **Two writers of a camera.** The second is told `Conflict`; nothing merges them.
- **A trusted calendar time.** It is `rtc`'s, as the user or `timed` set it, and recorded as such with its source.
- **`storefs`'s append, measured.** The cost stated in the issue is from the code, not measured here.
- **The board.** Nothing here was run on the A733 ([307-STO-0063](../../issues/307-STO-0063-the-recorders-archive-on-the-a733.md)).
