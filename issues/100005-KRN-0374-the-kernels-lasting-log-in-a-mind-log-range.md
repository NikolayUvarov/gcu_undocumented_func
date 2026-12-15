# 100005-KRN-0374 — The kernel's lasting log in a range the device tree names `mind,log`

**Type:** kernel (aarch64), `klog` · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13), and KRN reviews it before its landing request · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0745Z-MOB-poco-c40-the-kernels-lasting-log-for-100005-mob-0031.md` on `internal-dev-messages`), for 100005-MOB-0031.

- The POCO C40 has no serial line.
- MOB's U-Boot brings a log back to LEG9 over USB after a run, with no hands. It reads the log from RAM that a warm reset keeps.
- For MIND's own lines to be in it, the kernel has to write them there.

## Plan

MOB's proposal, `claude/100005-MOB-0031-krn-log-ring-proposal` at dcc23d7f1, 120 lines:

1. **The range:** when the device tree has a `/reserved-memory` child with compatible `mind,log`, the kernel keeps a text ring there in the format **MIND-LOG 1**, little-endian.
   - The header, 64 bytes:
     - the magic `MIND-LOG`;
     - u32 version 1 and u32 header size 64;
     - u64 ring size;
     - u64 bytes ever written, and that count XOR the magic read as a u64;
     - 16 bytes of source (`kernel`);
     - u32 flags (1: closed before a restart) and u32 0.
   - The ring follows: byte i of all written is at `ring[i % size]`.
2. **What it holds:** the kernel's own lines (what `klog::keep` keeps) and every task's `SYSCALL_LOG` bytes. The first ones come from the 32 KiB ring as soon as the kernel's own map is up.
3. **Closed** just before PSCI SYSTEM_RESET and SYSTEM_OFF. "Not closed" then means a crash, a hang or a cut.
4. **Nothing changes** on a board whose tree names no such range.

## Conditions of the review (KRN, 2026-12-13)

1. **The range is checked** before the first write. Otherwise there is one line and no lasting log. It must:
   - be `no-map`;
   - be page-aligned;
   - be between 64 KiB and 16 MiB;
   - lie wholly outside the RAM the kernel allocates, the kernel's image and every node's registers.
2. **The mapping:** the range is mapped as device memory, or non-cacheable. The `dc cvac` of each line stays only where a board maps it as normal memory.
3. **The order of writes:**
   - the bytes;
   - then a barrier;
   - then the count and its check word.

   A reader after a crash then never sees a count ahead of its bytes.
4. **The cost:**
   - no allocation and no lock beyond `klog`'s own;
   - `SYSCALL_LOG`'s added work is one bounded copy;
   - the lines are counted against `kernel/size-budget.json`, and any raise is in its own commit with the count, as for 205-KRN-0340.
5. **Who can read it:** the profile of the POCO C40 says that every task's log stays in RAM across a warm reset, readable by whoever runs that U-Boot on the phone. This is physical access, as with a serial line.
6. **The format is checked on the host:** a test writes lines across the ring's end and reads them back with the reader's rules, the U-Boot side's.

## Acceptance criteria

- [x] Host tests:
  - the range's checks, each refusal with its line (`common/fdt.rs`);
  - the ring's format across its end, with the closed flag.
- [x] The QEMU suites unchanged on both architectures, and the kernel within its budget.
- [ ] On the POCO C40, recorded with the firmware and build IDs:
  - a run's kernel and task lines come back over USB;
  - closed after a restart from the shell;
  - not closed after a hang or a cut.

  MOB's run mob31-krn1 of 2026-12-13 is evidence for that bench build on that phone only (MC-12.1).

## Progress (2026-12-15, MOB, pending KRN review)

- On `72d23731d1a9ae3f3c06c62b8572cdcad302199e`, the 16 FDT and 3 log host tests passed. All 52 CI groups passed through Effector on x32, acc1, acc2, i9 and rz, including both builds, the kernel budget check and the x86 and AArch64 QEMU suites. This covers this branch only.
- POCO C40, V13.0.17.0.RGFRUXM, boot image SHA-256 prefix `170534d5`, combined bench `16725f308ee2` (kernel `72d23731d`, Live profile `ffb563e4d`), staged payload SHA-256 prefix `c691a536`, run `20261214T235139Z-mob48-log374`. After the shell requested a restart, USB returned 231 lines with both blocks closed, including 12,354 bytes from the kernel and tasks.
- A reset during a hang or power loss remains untested. The issue stays open.

## Related

- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): the same kind of delegation.
- 174-KRN-0038: `kernel/src/klog.rs`.
