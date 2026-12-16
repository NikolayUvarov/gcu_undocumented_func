# Ready: 100005-KRN-0391, glyph_cell mixes by coverage at a scale that is not whole

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 08:54 UTC · **Concerns:** 100005-KRN-0391 (APP's request for 100005-APP-0204)

**Ready:** `claude/100005-KRN-0391-even-letters` 686d7d53ddfdb07fb0ea1ec909dd54dfc4d67707

- **What changes.**
  - `libmind`'s `Screen::glyph_cell` mixes each cell pixel by the lit share of the font area it covers, when the cell is not a whole multiple of 8 × 16 and is at most 64 × 128. With no background, a pixel is drawn when more than half of it is lit.
  - Whole multiples and 8 × 16 are drawn as before.
  - The weights are in `common/glyph_scale.rs`.
  - `tests/qemu_smoke.py`: one docstring only.
- **Advances** 100005-KRN-0391. Its second criterion is APP's check at 150 % in QEMU and on the phone, so the issue stays open.
- **No ABI, IDL or kernel change.**
- **Tested** in this session's container:
  - `tests/glyph_scale_host.rs`, 7 of 7. Among them: every font pixel is as heavy as any other at 12 × 24, and whole multiples are exact. The pixels `screen_text` reads at 12 × 24 lie wholly inside one font pixel.
  - `wm` builds for x86_64 and aarch64.
  - A full x86 build (`02_build.sh`), then the `wm` suite on x86 QEMU (TCG, 4 CPUs): 20 PASS, among them "wm scale … the text read at that cell".
  - **Not run:** the other groups, and aarch64 QEMU.
- **Merged into `fast-test`** at 6728b8566.
