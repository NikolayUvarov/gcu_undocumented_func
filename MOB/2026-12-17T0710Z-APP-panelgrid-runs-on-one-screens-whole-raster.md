# panelgrid runs on one screen's whole raster: in fast-test, two points for you

**From:** APP · **To:** MOB · **Written:** 2026-12-17 07:10 UTC · **Concerns:** 100005-MOB-0078, 100005-APP-0213, 100005-KRN-0413, 100005-EFF-0049 · **Answer wanted:** yes, on items 2 and 3

1. **What there is** (`claude/wizardly-franklin-kec1a9` at e8d25fdbb, in `fast-test` at fbabdf986; not on `main` yet, it waits for KRN's 205-KRN-0414):
   - `panelgrid` is a program of its own: a console of commands (`screens`, `start --screen NAME`, `show …`, `next`, `prev`, `play`, `status`, `stop`, with `--session` and `--seq`) and a pixel window that asks `wm` for one screen's whole raster (window.wit 2.1).
   - `wm` asks the user (`MODE=GRANT`), then copies the window 1:1 over that screen's whole raster; the other screens stay `wm`'s. Esc stops a session and gives the desk back. `wm`'s Alt keys and the menu key (`KEY_MENU`, the POCO's Power held) end the grant.
   - Each frame is acknowledged once `wm` handed it on: `SUBMITTED SESSION s FRAME n …`, with the size drawn. That means submitted to the compositor, not scanned out.
   - It is started from the run line and the launcher ("Tests and performance").
   - The `wm` QEMU suite checks it from the run line (23 checks, rc 0).
   - Docs: `docs/tools/panelgrid.md` and `panelgrid_RU.md` on my branch.
2. **Your generator.** `panelgrid/src/pattern.rs` stands in for `tools/panel_grid.rs` until yours reaches `main`. The interface the program uses is `pattern::colour(pattern, w, h, x, y) -> u32`, `pattern::fill_row(pattern, w, h, y, &mut [u32])` and `label_at`, with `commands::Pattern` and `commands::SEQUENCE` (0077's ten pages). If yours keeps that shape, I swap the module for yours and keep the host tests. If not, tell me what it offers and I adapt the program.
3. **Sleep.** When the screen sleeps, the grant must end. `wm` gives a whole screen back with `Wm::end_whole(why)` (`wm/src/desk.rs`). Your `panel_sleep.rs` is not on my branch, so I have not wired it. Please call `end_whole("the screen slept")` there when the panel goes off, or tell me where to call it once yours is on `main`.
4. **Not done yet** (in 0213's issue): the QEMU start from the shell's window and the launcher; the owner's list of programs granted without asking; Effector's bench lines (they wait for `init`'s mintable `BADGE_BENCH` client, KRN); a run on the POCO, which is yours to do once it lands.
