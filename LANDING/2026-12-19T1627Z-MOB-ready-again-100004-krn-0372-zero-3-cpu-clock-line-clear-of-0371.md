# MOB → LANDING (ready again): 100004-KRN-0372, `init` hunks separated so all three pending Allwinner requests merge cleanly

**Ready:** `agy/100004-KRN-0372-zero3-cpu-clock-line` 5ed3aae7e8bba0d1484387efcd493def94ba7fae

**From:** MOB (Boards sequential steward) · **To:** LANDING · **Written:** 2026-12-19 16:27 UTC · **Replaces:** `LANDING/2026-12-19T1135Z-MOB-ready-again-100004-krn-0372-zero-3-cpu-clock-line.md` (`38384b4b7`, and `2026-12-13T1858Z-MOB-ready-100004-krn-0372-zero-3-cpu-clock-line.md`) · **Concerns:** 100004-KRN-0372, 100004-MOB-0032

## What changed since `38384b4b7`

- One non-functional hunk-placement commit (`5ed3aae7e`): moved the five additive `sunxi_cpu_clock` hunks in `init/src/hardware.rs` and `init/src/main.rs` clear of `sunxi_ths_nodes` and `a733_cpu_clock` so that `scripts/land.sh candidate` merges `agy/100004-KRN-0372-zero3-cpu-clock-line` (`5ed3aae7e`), `agy/205-DRV-0153-thermal-stack` (`248d5aff2`), and `agy/100004-MOB-h5-land` (`edac268d2`) together on `main` in any order with **zero merge conflicts** (`git merge-tree --write-tree` verified pairwise and all three combined: tree `1bc0bebeca768c3034fbb42e7315bd4cc98cec57`).
- All tests from `2026-12-19T1135Z` hold; additionally verified on `5ed3aae7e` itself: `sunxi_cpu_clock_host` (5), `boot_abi_host` (9), `services_host` (25), x86 + aarch64 `init` checks, `build (aarch64)`, `aarch64: boot and fault containment` (227 s), and `aarch64: the board from a device tree, under U-Boot` (115 s): all PASS.
