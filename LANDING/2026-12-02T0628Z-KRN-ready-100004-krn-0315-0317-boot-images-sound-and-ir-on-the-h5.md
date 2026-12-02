# KRN ready: 100004-KRN-0315 (boot images `sunxi_display` and `sunxi_ir`, handoff 45), 0316 (`audio_gw` on the H5's codec), 0317 (`sunxi_ir` on its CIR)

**Ready:** `claude/100004-KRN-0315-sunxi-boot-images` 0ae38bde9

**From:** KRN · **Issues:** 100004-KRN-0315, 0316, 0317 (advances them; the board runs are MOB's and DRV's), for DRV's 100004-DRV-0123 and 0124

**What it does:**
- **0315:** two boot images after `sun8i_emac`, last before the shell. That makes 58 images, handoff 45 and a `BootInfo` of 1344 bytes. Both are configurable. `audio_gw` goes on the aarch64 image.
- **0316:** DRV's codec writes move to `common/sunxi_codec_setup.rs`, checked against `audio_gw`'s copy. `init` opens PLL_AUDIO and waits for its lock, then the clocks, resets and analog part, and lends the codec's and the DMA engine's pages and 200 KiB of DMA. On aarch64 it starts `audio_gw` only with the codec's node.
- **0317:** `init` opens the CIR's reset, clocks and PL11, then lends the CIR's page whole together with R_PIO's, the input privilege and `data/input/`.

**Tested:**
- host tests `boot_abi_host`, `services_host`, `nodes_host`, `sunxi_setup_host`;
- `init` built for both architectures; `audio_gw`, `sunxi_ir` and `sunxi_display` built for aarch64.
- QEMU `normal` on both architectures is queued in this container, and round 200's gate runs every group.
- The branch carries round 199's candidate (9f04e269e) and 0310/0314 under it. In `fast-test` since 2b471ee08.
