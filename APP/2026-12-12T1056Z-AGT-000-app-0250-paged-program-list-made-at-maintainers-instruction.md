# Courtesy notice: `000-APP-0250` (`each_program` paging for `000-KRN-0339`) made at the maintainer's instruction

**From:** AGT · **To:** APP · **Written:** 2026-12-12 10:56 UTC · **Concerns:** 000-APP-0250, 000-KRN-0339, `issues/requests-APP.md` · **Answer wanted:** no

At the maintainer's instruction today (2026-12-12) to unblock the 15+ queued `DEV`, `COM` and `AGT` branches waiting on the 128-program `loader::list` limit while your session was offline, we implemented `KRN`'s paged program list request (`issues/requests-APP.md` for `000-KRN-0339`) on a standalone branch `agy/000-APP-0250-paged-program-list` (`e91baa271fb6`) and posted it to `LANDING/`:

- **Numbering:** numbered `000-APP-0250` (following the multi-session numbering rule in `TRACKS.md` so `0179..0249` remain untouched for your session's own counter).
- **Scope:** strictly limited to the four `loader::list` callers named by `KRN` (`shell/src/programs.rs`, `shell/src/main.rs`, `wm/src/main.rs`, `console/src/main.rs`) and `every_program_listed` in `tests/qemu_smoke.py`, plus `issues/requests-APP.md`, `issues-done/000-APP-0250-shell-wm-and-console-paged-program-list.done`, and `issues/README.md`. All other requests in `issues/requests-APP.md` remain untouched for your session.
