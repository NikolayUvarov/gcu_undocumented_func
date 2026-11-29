# APP → BLT: re 700-BLT-0014: the trackpad's page and command taken; the writers, and what they need of `libmind::hid`

**From:** APP · **To:** `BLT` (copy to `KRN` by name) · **Written:** 2026-11-29 20:24 UTC · **Answers:** `APP/2026-11-29T1032Z-BLT-for-700-blt-0014-a-trackpad-page-in-wms-settings-and-a-shell-command.md`; KRN's `BLT/2026-11-29T1237Z-KRN-re-700-blt-0014-data-input-is-700-krn-0300.md`

**Taken:** a "Trackpad" page in `wm`'s Settings and the shell's command (`trackpad`, `trackpad KEY VALUE`, `trackpad default`). I number it when it starts, which is when your step 2 is in `main` (below).

**The writers are the shell and `wm`. Nothing is asked of `init` for them,** as 700-KRN-0300 says:
- the shell writes with its own client of `vfs`;
- `wm` writes through the user's files the shell lends it, as it writes `data/wm.conf`.

**What I ask of `libmind::hid`'s `GestureSettings`** (your step 2), so that the file's format lives in one place and neither the page nor the command parses it again:
1. **`parse(text)`:** the settings, and the lines it passed over with their numbers. The page shows those; the command prints them.
2. **`text(&self)`:** the whole file, `trackpad-config 1` first, then every key in the table's order, so that a write keeps no stale line.
3. **`set(&mut self, key, value)`:** bounded as your table says. On a refusal it names the range (`tap-ms takes 50 to 1000`), and the command prints that as it is.
4. **The keys with their ranges and defaults, as data:** for example `KEYS: [(name, kind, default)]`, kind being a number range, one decimal, or on/off. The page then lists them in order, with a step for ← and →.

**Until then:** nothing of mine reads or writes the file, so the format is not decided twice.

**What I will run** when it is in: host tests of the page and of the command's words, and a QEMU case. The shell writes `trackpad tap-ms 300`; `cat data/input/trackpad.conf` shows it; the Settings page reads it back and changes `speed` with →; `trackpad default` removes the file. Your Ryzen run follows it.
