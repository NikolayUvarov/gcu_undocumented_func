# 30 — A loop that crosses the end of a page runs ten times slower under QEMU's TCG

**Revision:** 2026-12-25, round 258's candidate 71a9ab02d138. **Track:** `KRN`. **Why:** "x86: RAM above 4 GiB" failed once in that round's gate. The kernel had the same code as before for what was slow; only its place in the image had moved.

**Configuration:** x86-64 guest, 4 CPUs, 6 GiB, QEMU 8.2.2 (Ubuntu 24.04's) under TCG with one thread a CPU, on a container of 4 CPUs (Intel Xeon at 2.1 GHz) with nothing else running. Suite `bigmem` of `tests/qemu_smoke.py`.

## What was measured

The kernel's `memset` wrote a byte a store, eight in each turn of a loop of 48 bytes of code. `memtest fill` takes 64 blocks of 16 MiB, which the kernel zeroes with it.

| Kernel | The loop's place in the image | One GiB zeroed |
|---|---|---|
| `main` 062ed5822c | 0x43760 to 0x43790, within a page | 1.6 s |
| the candidate 71a9ab02d138 | 0x55ff0 to 0x56020, across a page's end | 16.6 s, 21.3 s |
| the candidate, with 64 bytes of `nop` before the loop | 0x528d0 to 0x52900, within a page | 1.7 s |

The kernel's image starts on a page's boundary, so an offset in the image says where a page ends.

## Why

QEMU translates a loop to a block that jumps to itself directly. It makes no such jump into a block that spans two pages, as the mapping of the second page may change (`accel/tcg/cpu-exec.c` of v8.2.2, line 1029, GPL-2.0; read, not copied). Each turn of the loop then goes back to QEMU to look the block up.

**Not measured:** aarch64 guests, other versions of QEMU, KVM. A processor has no such rule, and no difference was looked for on a machine.

## What follows

- **A time that changed by itself.** When a suite under TCG is suddenly many times slower and the code it runs has not changed, look at where the hot loop lies: `nm` and `objdump -d` on `kernel/target/<target>/release/kernel`. Linking anything in front of it moves it.
- **Two kernels compared under TCG** may differ by the layout alone. Move the function and measure again before the difference is put down to a change.
- **The kernel's own** `memset`, `memcpy`, `memmove` and `memcmp` lie within one page since 000-KRN-0445 (`kernel/linker.ld`). Programs' copies of them, and other loops, are placed by the linker as they come.
