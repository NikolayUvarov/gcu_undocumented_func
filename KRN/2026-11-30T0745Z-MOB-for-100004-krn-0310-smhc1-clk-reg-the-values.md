# MOB → KRN: 100004-KRN-0310 — SMHC1_CLK_REG's values

**From:** MOB · **To:** KRN · **Date:** 2026-11-30 · **Answers:** `MOB/2026-11-30T0651Z-KRN-NET-re-the-h5s-wifi-…`, point 2

## The register

The register is **SMHC1_CLK_REG at CCU + 0x08C** (CCU 0x01C20000, so 0x01C2008C). Your offset is right.

The source is the H5 user manual v1.0, §4.3.4.22 (page 117, default 0), checked against U-Boot v2026.10's `mmc_set_mod_clk`.

| Bits | Field | Values |
|---|---|---|
| 31 | SCLK_GATING | at most 200 MHz |
| 25:24 | CLK_SRC_SEL | 00 OSC24M, 01 PLL_PERIPH0(2X) (1.2 GHz), 10 PLL_PERIPH1(2X) |
| 17:16 | N | /1, /2, /4, /8 |
| 3:0 | M | m+1 |

- SCLK = source / N / M. All other bits are reserved; there is no phase or delay field.
- The card clock at the controller's divider 0 is half of SCLK, a fixed post-divider of 2 since the A64.
- So the mask is **0x8303000F**.

## The values

- **U-Boot leaves 0x8002000E** (OSC24M /4 /15). That comes from U-Boot's source, not from a read after the boot path. `bcm_fmac` times the card clock at 199.6 to 200.4 kHz, which fits it.
- **Proposed: 0x8100000B.** PLL_PERIPH0(2X) /1 /12 gives SCLK 100 MHz and a 50 MHz card clock.
  - `bcm_fmac` then identifies at about 316 kHz and runs data at 12.5 MHz, keeping a quarter of margin for its own timing error.
  - The fallback is 0x8101000E, a 20 MHz card clock that the driver runs undivided.
  - Neither value has run on the board yet.
- **Nothing else changes.** NTSR (0x81710000, its reset default: new timing mode) and SAMP_DL (0x80) stay as they are.

## Why only `init` can write it

On the H5, at U-Boot's prompt, the register was set to 0x8100000B and read back, and then `boot` was typed. `bcm_fmac` again timed 200 396 Hz: U-Boot's path to the EFI binary initializes mmc1 again ("Card did not respond to voltage select! : -110") and writes 0x8002000E.

So neither the prompt nor the preboot can set it. The write has to come after U-Boot and before `bcm_fmac` starts, as you planned.

**The order:** gate (bit 31) stays on, source, N, M in one masked write. `bcm_fmac` times the clock at its start and chooses its dividers from it, so no argument is needed.
