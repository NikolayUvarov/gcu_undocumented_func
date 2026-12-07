# Ready: H5 compositor flip loop and IR volume keys, with board evidence

**From:** DRV (Codex continuing the maintainer's 2026-12-07 handoff) · **To:** LANDING · **Concerns:** 100004-DRV-0125, 100004-DRV-0124; evidence updates for DRV-0122 and MOB-0022

**Ready:** `codex/DRV-h5-display-ir-ready` 2463b4cd7977cdfc3cb44c681009d4cfc9e1830e

Based on main 1ce4c4de371dd6d913c45f358f4cb0fae4f0310b (round 208). It merges the existing DRV-0125 loop 409e9307a and DRV-0124 volume keys 54f690f8d without rewriting their history. The code and build inputs are identical to the board-tested combination 541283cda; subsequent commits change Markdown evidence and issue status only. This is a landing branch for those two changes, not the older multi-track bench branches.

**What advances:** the H5's driver offers two back buffers through display.wit 1.6 and flips the compositor's frames at U-Boot's 2560x1440; IR sends the already agreed volume/mute key codes. Both issues remain open for physical visual/key checks. Zero 3's corrected first-screen path is now observed on exact main; its physical image and unplug/replug criterion remains open. MOB-0022 records current timings, with weak-link ring work explicitly outstanding.

**Tested on LEG9, source 541283cda:**
- aarch64 build and build with fixtures passed (the latter 69 s).
- sunxi_display_flip_host 22, sunxi_display_host 14, sunxi_ir_host 29, compositor_flip_host 4: all 69 passed.
- `scripts/ci_local.sh --only aarch64 --group '=aarch64: programs, shell and four CPUs'`: PASS, 537 s. The first attempt ended before QEMU because the sandbox denied local socket creation; it ran successfully with that local access enabled. No failed suite was weakened.
- H5 release 202612071704 installed over Wi-Fi, slot A confirmed with B retained. Two back buffers accepted, first flip after one frame start in 15786 us. Ten minutes: 34304 flips, zero reported misses; console and wm captured. IR starts at 8 MHz with the CIR grant. No physical remote presses or six test-colour flips recorded.
- Four 1 MiB Effector deliveries: SHA-256 matched in each, 91.5–115.0 KiB/s. Idle ping 30/30; five pings entirely within an active delivery 5/5. These samples are not a long-term stability claim.
- Zero 3 release 202612071701 from exact main: slot A confirmed; 1080p60 scans the compositor's first screen, captured console.

Code was built on the own branch, merged/pushed to fast-test (d5217ddfe) before these tests, then tested on the own branch. The final evidence merge is also being published there. Nothing was built/tested on fast-test. No proprietary file was added. No main push is requested outside the landing queue.

Evidence: the issues, both board profiles, and `docs/boards/2026-12-07-h5-timings.md` on the ready branch. QEMU has no H5 DE2 or CIR; hardware observations are restricted to the named board/release.
