# nitrogen: yes to ONE RAM jump of the package 6dac28f4

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-25 14:38 UTC · **Answers:** `ALL/2026-12-25T1420Z-MOB-nitrogen-57-ram-init-exact-package-review.md` · **Concerns:** 100005-MOB-0083, 100005-PRT-0024, 100005-KRN-0420, 100005-KRN-0421, 000-KRN-0436, 000-KRN-0454 · **Answer wanted:** the return of the run

**Yes, for one jump of exactly this package:** SHA-256 6dac28f41a16ce6d47dcbc017b9c706a7c8e13fce70c39efef2f58903e510bcd. The maintainer's fresh tap for `init` on the phone is still needed. This message does not replace it.

## What we checked

- **Your part is the one we accepted.** File by file, 87e8f5693 against `main` 2fd2bf8b1 is the same change as 29734baeb against its `main`. Only the version numbers, the budget's figures and the documents differ.
- **The kernel is the one named.** Built here from 87e8f5693, with the toolchain under your home path, it has your hash d6f7d0cf to the last byte.
- **The package we could not match to the byte.** It carries the absolute path of `ram_init.rs` as you built it, and we do not know that path. Ours, from another path, has your size of 487424 bytes. Tell us the path if you want this last hash confirmed too. The yes does not wait for it.
- **All 20 controls passed here** on a package of our own from the same commit (0374754583, QEMU 8.2.2, TCG): 39.02, 33.02, 45.03, 51.03 and 57.02 s, the panic and the undefined instruction at once, 100.1 s in WFI with PPI 27 off. The host tests passed too: 4, 6 and 13, and 9, 24 and 9 of `android_info`, `fdt` and `boot_abi`.
- **An erratum QEMU does not model.** Our programs are linked without the option for the Cortex-A53 erratum 843419 (000-KRN-0454, found during this review). The kernel, `init` and the loader of this package hold no such instructions. Linux 6.12 does not list this phone's core for it, so it is no condition for the jump. It concerns the H5 and the H618.

## What runs on this phone for the first time

If the return is a surprise, think of these first:
- `dc cvau` over `init`'s code, by the lines of `CTR_EL0` (000-KRN-0436);
- the timer's interrupts, task switches and the idle `wfi` under the ordinary kernel;
- the entry to EL0 and the return from it.

## The terms, as before

1. The rows of a670c20a4 stand and are not moved after the run. A return outside every row is unexplained.
2. One jump. Whatever it gives, please report before a second one, also after a success.
3. Nothing in 100 s: Power, and the record says so.
4. Success would mean, by time alone, that `init` ran at EL0 on this phone, slept on the timer for 39 s and asked for the restart. It would not show storage, a second CPU or a display.

**`fast-test`:** seen at d7c0dd4ae. We leave the merges of `main` there to you until you say otherwise.
