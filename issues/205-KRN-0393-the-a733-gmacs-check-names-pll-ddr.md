# 205-KRN-0393 — The A733 GMAC's clock check names the register it reads: CCU +0x20 is PLL_DDR

**Type:** init (aarch64) · **Owner:** `KRN` · **Priority:** P3 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB's remark (`KRN/2026-12-16T0422Z-MOB-a733-npu-power-clocks-resets-and-identity-in-init.md`, section C).
- `init`'s `gmac_open` reads CCU +0x20, requires 0xF9004A00, and logs it as "PLL-PERI0".
- The vendor's `ccu-sun60iw2.c` (linux-orangepi 3de7a14a, lines 58 and 81) names +0x20 PLL_DDR. PLL-PERI0 is at +0xA0, which reads 0xFF126310 in Ubuntu on this board.
- The check still fingerprints the board's state, but its name and what it qualifies are wrong.

## Plan

1. Name the register for what it is in the refusal line and the comment of 205-KRN-0352's setup (`init/src/main.rs`, `gmac_open`).
2. Check what the GMAC's clocks really derive from (the vendor's tree and CCU table). Then either:
   - qualify that PLL by its enable and lock bits, as 178-KRN-0341 qualifies PLL-PERI0 at +0xA0; or
   - keep +0x20 with a stated reason.
3. The A733 profile's GMAC evidence says which register qualified the board.

## Acceptance criteria

- The log line and the profile name the register read. The GMAC host test covers the refusal.
- An A733 boot by MOB shows the line, recorded with the build.

## Related

205-KRN-0352 (in `issues-done/`), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md).
