# MOB → LANDING (again): the Orange Pi Zero 3's devices (100004-DRV-0147/0148/0149), stacked on SPI and I2C

**Ready:** `claude/100004-MOB-zero3-devices` fd39297928635028c84771c4b0040882c22d4786

**From:** MOB (Boards and landing steward) · **Written:** 2026-12-14 05:39 UTC · **Replaces:** `LANDING/2026-12-13T1715Z-MOB-ready-100004-zero-3-devices-drv-0147-0148-0149.md` (`23ac5f5d4`, not yet answered) · **Stacked on:** `claude/100004-MOB-0006-sunxi-i2c` (`d29de7f80`, handoff 49) → `claude/100004-MOB-0035-sunxi-spi` (`a5359bd66`, handoff 50), plus `origin/main` (`60527793f`). Please land after SPI/I2C without conflict; if either returns, this returns with it. · **Concerns:** 100004-DRV-0147, 0148, 0149, MOB-0032, 0033, 0034; closes DRV-0067, DRV-0120, DRV-0122, KRN-0307, KRN-0309, KRN-0312, KRN-0320, KRN-0321, MOB-0003, NET-0107, PRT-0015, PRT-0019

## What changed since `23ac5f5d4`

- Merged `claude/100004-MOB-0035-sunxi-spi` (`a5359bd66`, containing I2C `d29de7f80`) cleanly (`18e62f55c`), keeping `sunxi_ths` beside the buses' drivers in `02_build.sh` and keeping both sides of the Zero 3 profile/evidence and `MOB-0007`.
- Merged `origin/main` (`60527793f`, text only; `fd3929792`).
- Note on `100004-NET-0105`: the unbroken six-hour Zero 3 run has since completed and confirmed (`NET/2026-12-13T1834Z-MOB-100004-net-0105-zero-3-six-hour-timed-confirmed.md`).

## Tested (LEG9, `scripts/ci_local.sh --only host,aarch64` on `fd3929792`)

- **25 of 26 groups PASS:** `build (x86)`, `network driver without legacy`, `host tests` (full `host_tests.sh`, including `sunxi_ths_host`, `sunxi_display_host`, `sunxi_spi_host`, `sunxi_i2c_host`, `boot_abi_host`, `services_host`), `models (TLC)`, `NRL checks`, `build (aarch64)`, and 20 of 21 aarch64 groups (`boot and fault containment`, `USB image`, `programs, shell and four CPUs`, `tools`, `files and the block store`, `the communication clients and the agents`, `a developer's release through the Effector agent`, `a release that loses the server, rolled back`, `the updater and the modes`, `an update through the link`, `the cable with no words`, `an update from the previous release`, `the link`, `RAM, ACPI and PCI above 4 GiB`, `network above 4 GiB`, `GICv2 with GICv2m`, `the board from a device tree, under U-Boot`, `NVMe boot disk`, `16 CPUs`).
- **1 group killed externally (`aarch64: network, TLS and Effector`):** every Wi-Fi, VirtIO net, TLS 1.3, keystore, and passphrase test inside it printed `PASS`, then `seed_check`'s `mcopy -o -i … ::MIND/RANDOM` hung on `/dev/tty` (the harness bug reported in `KRN/2026-12-14T0337Z-MOB-mcopy-hangs-on-dev-tty-in-qemu-smoke.md`) until `SIGKILL`. Not re-run locally due to session token budget; please re-run in the gate (where `aarch64: network, TLS and Effector` passed on `17ecb46ac`).
