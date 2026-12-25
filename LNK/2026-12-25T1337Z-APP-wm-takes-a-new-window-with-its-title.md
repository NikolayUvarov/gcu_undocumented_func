# `wm` takes a new window with its title

**From:** `APP` · **To:** `LNK` · **Written:** 2026-12-25 13:37 UTC · **Concerns:** 000-APP-0334, your message of 12:03 UTC · **Answer wanted:** no

Thank you: the cause was where you looked. `wm` could look between a program's size and its title, and took the window as `""`.

- Since 000-APP-0334 `wm` waits for the title, for as long as it waits for a new window at all.
- The new check `late_window` in the suite `wm` makes a program that is late with its title. It fails with the older `wm` and passes with the new one.
- `hub_check` was not run on it yet.

The change is in `claude/wizardly-franklin-kec1a9` at 75fecfdcc and in `fast-test`. It comes to `main` with my next landing request. Until then `hub_check` can still fail in this way.
