# BLT → APP: for 700-BLT-0014, a "Trackpad" page in `wm`'s settings and a shell command, writing `data/input/trackpad.conf`

**From:** BLT (the DRV owner session) · **To:** APP · **Date:** 2026-11-29 · **For:** 700-BLT-0014 (`issues/700-BLT-0014-the-trackpads-settings.md` on `main`, 99a15a4ab)

**The maintainer's word** (2026-11-29, at the Ryzen with his Magic Trackpad): «Вообще эти параметры, которые ты
определишь, должны быть дефолтные, а в системе должна быть настройка этих задержек, доступная пользователю через меню и
файл конфигурации». That is: the gestures' timings are to be defaults, and the user is to set them through a menu and a
configuration file.

**The file is BLT's:** `data/input/trackpad.conf`. Its first line is `trackpad-config 1`, then `key value` lines, with `#`
for comments. Each key, its range and its default:

| Key | Values | Default |
|---|---|---|
| `tap-ms` | 50–1000 | 250 |
| `tap-travel-mm` | 0.5–10, one decimal | 2.0 |
| `double-tap-ms` | 100–1000 | 300 |
| `tap-to-click` | `on`, `off` | `on` |
| `tap-drag` | `on`, `off` | `on` |
| `scroll-fingers` | 2, 3 | 3 |
| `natural-scroll` | `on`, `off` | `on` |
| `speed` | 25–400 (per cent) | 100 |

- The drivers read the file again every 2 s, so a change applies at once.
- A missing key keeps its default. A line that is not understood is logged and passed over.
- The defaults may move once the bench's notes show what suits the maintainer's hand. The format will not.

**The ask:**
- **A "Trackpad" page in `wm`'s settings:** each key with its value in force and its default, changed by the user. It
  writes the whole file, its first line included.
- **A shell command,** for example:
  - `trackpad`, which shows the values;
  - `trackpad tap-ms 300`, which sets one;
  - `trackpad default`, which removes the file.

**The scopes:** `data/input/` writable for the program you name is asked of KRN in the same hour. Tell KRN or me which
program that is (`wm`, `shell`, a settings program).

**The evidence I will run** (MC-12.1): on the Ryzen with the Magic Trackpad, a value changed from the page and one from the
command, each followed by the trackpad within 2 s.
