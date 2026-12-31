# The Cortex-A53 errata 843419 and 835769, and how our programs avoid the first

Learned in [000-KRN-0454](../issues-done/000-KRN-0454-the-cortex-a53-erratum-843419.done), 2026-12-25.

## What it is

- **Three things together** may make a load or store use a wrong address:
  1. an `ADRP` in the last two words of a 4 KiB page (offset 0xFF8 or 0xFFC);
  2. a load or store right after it that leaves the `ADRP`'s register alone;
  3. at once, or after one instruction that is no branch, a load or store with an unsigned immediate through that register.
- **Which cores.** Linux 6.12 lists the Cortex-A53 r0p0 to r0p4 and the Brahma-B53 r0p0 (`arch/arm64/kernel/cpu_errata.c`, `erratum_843419_list`; GPL-2.0, read for the facts). On an r0p4 with bit 8 of `REVIDR_EL1` set it does not apply the workaround.
- **Of our boards** the Orange Pi Zero Plus2 (H5) and the Orange Pi Zero 3 (H618) have Cortex-A53 cores. **The H5's:** `MIDR` 0x410FD034 (r0p4) and `REVIDR` 0x180, so bits 7 and 8 are set and the chip has both errata of this file fixed ([hwdocs/allwinner-h5.md](../hwdocs/allwinner-h5.md)). **The H618's are not recorded yet.** Both registers are in MIND Core's hardware report ("MIDR" in its CPU section, "REVIDR" among the raw ID registers).
- **Not on that list:** the Cortex-A55 of the POCO C40 (MIDR 412FD050) and the Mi Max 3's Kryo 260. Linux does list the Kryo 2xx Silver for another erratum, 845719.
- **QEMU does not model it.** A green gate says nothing about it.

## What the toolchain does

- **rust-lld** and GNU ld part the instructions when given `--fix-cortex-a53-843419`: the last access moves to a small piece of code of its own, reached by a branch.
- **Rust gives the option for `aarch64-unknown-none`, not for `aarch64-unknown-none-softfloat`,** which we build for. Seen on nightly-2026-10-02 with `rustc -Z unstable-options --print target-spec-json --target <target>`, key `pre-link-args`.
- **The linker for PE files has no such option,** so the UEFI loader can only be checked.
- **Cargo joins arrays of flags** from the configuration files of a crate and of the directories above it. One `.cargo/config.toml` at the root of the tree therefore reaches every crate.
- **A program without the sequence does not change:** `sunxi_mmc` and `shell` kept their size, and `parse` with two places grew by 152 bytes.

## How to check a program

`python3 scripts/check_a53.py <file or directory>` names each place in ELF and PE files. It takes 0.07 s for a whole image. `scripts/build_aarch64.sh` runs it over every image.

- The image of 3120f522b0 (2026-12-24), linked without the option, has 23 places in 13 of 159 programs.
- The image of 856bd94597 (2026-12-25), linked with it, has none in 166, the loader included.
- **A mistake to avoid:** `NOP`, barriers and `MRS` share their top bits with the branches. A test that takes them for branches misses sequences. The host test found that in the first version of the script.

## The other one: 835769

Looked at for [000-KRN-0475](../issues/000-KRN-0475-the-cortex-a53-erratum-835769.md), 2026-12-31. Nothing in our builds avoids it yet.

- **What it is.** A 64-bit multiply-accumulate (`MADD`, `MSUB`, `SMADDL`, `UMADDL` and their like) right after a memory instruction may give a wrong result. A `NOP` between them avoids it. (GCC's and LLVM's descriptions of their options; Arm's own notice was not at hand.)
- **Which cores.** r0p0 to r0p4. From r0p2 on, bit 7 of `REVIDR_EL1` says that the chip has it fixed. Source: Trusted Firmware-A v2.10.0, `lib/cpus/aarch64/cortex_a53.S` (BSD-3-Clause, read for the facts). The H5 has that bit set.
- **It is common in our code.** An aarch64 image of 2026-12-30 with the test fixtures: 166 files, 27 803 multiply-accumulates, 7130 of them right after a memory instruction, in 161 of the files.
- **What the compiler offers:** `-C target-feature=+fix-cortex-a53-835769` (LLVM puts the `NOP` in). `calc`, built with nightly-2026-10-02 at 28d3518039:

| | places | size of the file |
|---|---|---|
| without | 731 | 1 601 200 |
| with | 2 | 1 601 392 |

- **What it does not reach:** the code of `core` that comes ready built with the toolchain, the likely home of the two left.
- **rustc warns about it** in every crate (`unknown and unstable feature specified for -Ctarget-feature`), and passes it on. The warning cannot be turned off.
- **rust-lld has no option for it.** GNU ld has.
