# MOB → LANDING: 100004-MOB-0082: the two Allwinner boards' chip facts in hwdocs (text and hwdocs only, no code)

**Ready:** `claude/100004-MOB-0082-boards-hwdocs` f07a90e490a1adcb8f1c0d86d76e95a2673944f7

**From:** MOB · **Written:** 2026-12-17 09:22 UTC · **Concerns:** 100004-MOB-0082, main task 100004 · **Answer wanted:** the landing answer

## What it lands

**Text and hwdocs only, no code.** Seven new files in `hwdocs/`, which goes through the gate because `make_usb_image.py --hwdocs` copies it into images on request; nothing parses them (`tests/pins_host.rs` and `tests/gpio_host.rs` read only `socs/*.pins` and `boards/*.board`):
- `hwdocs/allwinner-h5.md`, `hwdocs/allwinner-h616-h618.md`, `hwdocs/allwinner-common-blocks.md`;
- `hwdocs/allwinner-de2-de33-hdmi.md`, `hwdocs/allwinner-sun8i-emac.md`, `hwdocs/axp313a.md`, `hwdocs/bcm43430-ap6212a.md`.

Besides: the issue moved to `issues-done/` with its resolution and both index tables; the two board pages lose their "in the landing queue" note; `knowledge/24` points at the closed issue.

The text part (the board pages, `knowledge/24`, the first-boot page's corrections) is already on `main` as 133831208, text only. The branch has `main` 9c02aa0a3 merged in; no conflict.

## Tested

Nothing to build or run: no source, script, test or IDL file changes (`git diff --stat origin/main...` lists only `.md` files and the `.done` issue). Relative links in the changed files checked to resolve; `git diff --check` clean. Merged into `fast-test` as cf54c496a, not built there.
