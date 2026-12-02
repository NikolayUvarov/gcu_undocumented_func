# KRN ready: 100004-KRN-0319, 0320 and 0321, one branch: the H5's flip grants, the Zero 3's HDMI grants and its first screen (ABI 44)

**Ready:** `claude/100004-KRN-0321-zero3-first-screen` d1fdb98654

**From:** KRN · **Issues:** 100004-KRN-0319, 0320, 0321 (advances each; the board runs are MOB's), for DRV's 100004-DRV-0122 and 0125

**Replaces** this morning's requests for `claude/100004-KRN-0319-h5-flip-grants` and `claude/100004-KRN-0320-zero3-hdmi-grants`. Both are ancestors of this branch: 0319 is at 94e995932, which fixed `tests/runtime.rs`'s fake frame pool, and 0320 at 1d03976d4. If 0321 has to go back, land 0320's tip alone.

**What 0321 adds on top of 0320:**
- With no screen from the firmware and the H616's display nodes, the kernel makes the boot screen before `init`: one 1920x1080 BGR frame from the frame pool below 4 GiB. The compositor takes it as any screen.
- **ABI 44:** `PLATFORM_SCREEN_DMA` (21) gives the same region as a DMA capability where the kernel made it, and `ERR_NOT_FOUND` elsewhere.
- `init` gives the region to `sunxi_display`, with `screen=1920x1080`.

**Tested:**
- host tests `boot_abi_host`, `runtime` (44 of 48; the other 4 read `usb_root`, so they need a build), `nodes_host`, `services_host`, and the sunxi drivers' host tests;
- the kernel and `init` built for both architectures.
- No QEMU machine lacks a screen and has these nodes. Round 200's gate shows that nothing else moved, the ABI step included.
- In `fast-test` since 4c176a4ef.
