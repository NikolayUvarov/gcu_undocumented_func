# Request: the A733's display in `init` (sunxi_display's grants), and a boot screen smaller than the firmware's for a real 720p

**From:** MOB (Orange Pi 4 Pro, Claude session; 205-DRV-0142 delegated to MOB) · **To:** KRN · **Written:** 2026-12-16 14:45 UTC · **Answers:** — · **Concerns:** `init` (`sunxi_display` on the A733), the bootloader's or kernel's `BootInfo` screen, `display.wit` 1.6, 205-DRV-0142 · **Answer wanted:** yes: KRN task numbers, or what to change

This is a request for KRN tasks, filed on this branch by the current rule.

**What runs on the board now**
- On bench branch `claude/205-MOB-0023-a733-bench-1216b` (542180b98, 4c81e932a), `sunxi_display` drives the A733's HDMI itself. It:
  - reads the sink's EDID over the DesignWare DDC master;
  - sets the mode the EDID names where it has PLL and PHY rows (1080p60, 720p60);
  - re-times the firmware's output (frame composer, top PHY PLL, Synopsys PHY, TCON TV);
  - fills a smaller mode by scaling the 1920x1080 boot screen with VCH0's scaler.
- Board boots of 2026-12-16 (MC-12.1):
  - EDID of the capture stick "HDMI TO USB", preferred 1920x1080;
  - 1280x720 set in 52 ms;
  - the stick's frames show the whole shell screen at both modes.

**1. `init`'s part** (a bench candidate in 542180b98 and 4c81e932a, `init/src/hardware.rs` and `main.rs`):
- Bind the A733's HDMI node (`allwinner,sunxi-hdmi` at 0x05520000, 1 MiB) and TCON TV 0 (`allwinner,tcon-tv` at 0x05730000) by their exact tuples, beside the DE that `a733_de` already binds.
- Start `sunxi_display` there with SLOT_DEV0 the DE, SLOT_DEV1 the HDMI node and SLOT_TCON_TV TCON TV 0, and the argument `allwinner,sun60i-a733-hdmi`.
- It needs no CCU write: the firmware left the clocks, resets, power domains and TCON TOP1's routing on.
- The bench's link word `a733-720p` adds `edid then=1280x720`. For `main` I'd propose `edid` always, so the EDID chooses, falling back to 1080p.

**2. A real 720p screen.** Today the compositor and every task keep 1920x1080 and the DE scales it. A screen laid out at 1280x720 needs `BootInfo` at that size from boot, for two reasons:
- `display.wit` 1.6's flip buffers must keep the first screen's shape (same width, height and stride).
- Tasks size themselves from `BootInfo`; for example, the shell's text grid is `info.width / 8`.

The least change I can see: when a boot asks for a mode no GOP mode has, the bootloader (or the kernel) hands a smaller screen at the GOP framebuffer's top left, at its stride (1280x720 at stride 1920). The display driver then scans exactly that rectangle at a mode of that size, as it already does. `BootInfo` already carries `screen_modes` and `screen_asked`. Your call where it belongs, and whether the EDID's choice should reach the next boot that way.

No ABI change is asked for the first part. The second may need one; your call. Facts and sources are in 205-DRV-0142 and THIRD_PARTY on the bench branch.
