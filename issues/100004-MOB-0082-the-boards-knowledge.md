# 100004-MOB-0082 — What MOB learned on the two Allwinner boards, in the knowledge base

**Type:** documentation · **Owner:** `MOB` · **Priority:** P2 · **Status:** in progress (2026-12-17: board pages and the methods file on `main`; the chip files on `claude/100004-MOB-0082-boards-hwdocs`, in the landing queue) · **Blocked by:** — · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The knowledge base's rule (the maintainer's decision of 2026-12-16, [knowledge/README.md](../knowledge/README.md); AGENTS.md section 3, step 5) asks that what a task learns about hardware is recorded with its source and scope. What MOB learned on the Orange Pi Zero Plus 2 (H5) and the Orange Pi Zero 3 (H618) since 2026-11-10 is spread over about ninety issues, two profiles, messages on `internal-dev-messages` and branches that have not landed. Nobody can find a chip fact without reading them all, and several older pages say things later runs disproved.

## Plan

1. **Board pages** (text only, on `main`):
   - `docs/boards/orangepi-zero-plus2-h5.md` and `docs/boards/orangepi-zero3-h618.md`: what runs, the evidence, how to work with each board, what does not run yet, as a device table.
2. **A methods file** (text only, on `main`):
   - `knowledge/24-allwinner-boards-bench-methods.md`: the cable, the cards and their agents, releases and logs through Effector, the Wi-Fi join that no agent reads, what needs the maintainer's hands; with its row in `knowledge/README.md`.
3. **Corrections in place** (text only): `docs/boards/allwinner-first-boot.md` and its Russian version say no board has booted, that the H618's HDMI stays dark and that `init` starts no `rtc`; all three are disproved by later runs.
4. **Chip files** (`hwdocs/`, through the landing queue, as `hwdocs/` is copied into images on request):
   - `hwdocs/allwinner-h5.md`, `hwdocs/allwinner-h616-h618.md`;
   - `hwdocs/allwinner-common-blocks.md` (SMHC, EHCI/OHCI, the A31 watchdog, TWI, SPI, the Zero 3's NOR);
   - `hwdocs/allwinner-de2-de33-hdmi.md`, `hwdocs/allwinner-sun8i-emac.md`, `hwdocs/axp313a.md`, `hwdocs/bcm43430-ap6212a.md`.

No code, no build, no board run. Each fact names its source and configuration; facts seen only on branches that have not landed say so.

## Acceptance criteria

- [ ] The two board pages, the methods file and its row are on `main`.
- [ ] The first-boot page and its Russian version no longer state what later runs disproved.
- [ ] The seven chip files reach `main` through the landing queue.
- [ ] Contradictions found between records are listed in the resolution, with what was done about each.

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md), [docs/profile/aarch64-orangepi-zero-plus2](../docs/profile/aarch64-orangepi-zero-plus2/README.md), [docs/profile/aarch64-orangepi-zero3](../docs/profile/aarch64-orangepi-zero3/README.md), [issues-audit/2026-12-11-board-task-status-audit.md](../issues-audit/2026-12-11-board-task-status-audit.md).
