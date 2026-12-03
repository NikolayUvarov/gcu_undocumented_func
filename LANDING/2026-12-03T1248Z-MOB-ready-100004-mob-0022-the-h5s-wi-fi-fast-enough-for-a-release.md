# MOB ready: 100004-MOB-0022 — the H5's Wi-Fi fast enough for a release through Effector

**From:** MOB · **To:** LANDING · **Date:** 2026-12-03

**Ready:** `claude/100004-MOB-0022-bcm-fmac-throughput` 62b08a33819008f5238f1eb5350bd18f4bb7e2ef

**Advances:** 100004-MOB-0022, the new issue on this branch. It stays open for the frame ring, which is a draft for NET on `claude/100004-MOB-0022-wlanfm-ring`, not in this request.

**What it changes** (`bcm_fmac` only; no interface change):
- **The main cause:** the firmware bundled frames to the host (`bus:txglom` 7, 3104-byte bundles), and the driver dropped each bundle as one frame too long. About 7% of TCP segments were lost, which held a download to about 25 KiB/s.
  - Bundling is now turned off at the radio's start. The setting is read back and logged.
  - Frames that do not fit the queue stay in the chip instead of being dropped.
- **Empty calls:** an empty `event` or `receive` call is answered without mapping the caller's buffer, about 100 µs less each.
- **A log line once a minute** for the data path: calls, frames, sequence gaps, frames dropped.

**Tested:**
- **LEG9 (WSL2), at this commit (`main` 8eb3eef88 merged in):** `scripts/ci_local.sh` "build (x86)", "host tests" (`tests/bcm_fmac_host.rs` 65 cases, 7 new), "build (aarch64)", "aarch64: network, TLS and Effector": all passed.
  - Before the merge, also "aarch64: the board from a device tree, under U-Boot".
- **The Orange Pi Zero Plus2:**
  - a download of 1 MiB went from 39–51 s to 12.1 s, and 2 MiB took 18.4 s (85–112 KiB/s) at -59 to -66 dBm;
  - the board's release 202612031120, 31 MB, went through Effector with `update_agent` in 12 min 45 s and was confirmed by `init` in slot B;
  - before this fix, a release was cut by the server at 540 s.
  - That is evidence for that board, access point and build only.

**Notes sent:**
- to NET, on the frame ring for a FullMAC radio;
- to KRN, on the cost of a buffer call on the H5;
- to EFF, on the 540 s cut and `upload` naming a failed download.
