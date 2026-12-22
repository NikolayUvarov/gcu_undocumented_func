# panelgrid — a known pattern on one screen's whole raster

**Issue:** [100005-APP-0213](../../issues/100005-APP-0213-panelgrid-on-one-screens-whole-raster.md), for MOB's [100005-MOB-0078](../../issues/100005-MOB-0078-panelgrid-tool.md) · **Interface:** `window.wit` 2.1 ([docs/idl](../idl/README.md)) · **Constitution:** MC-3.11, MC-6.3, MC-12.1, MC-12.3 · **Russian version:** [panelgrid_RU.md](panelgrid_RU.md)

`panelgrid` shows one known pattern on one physical screen, pixel for pixel, and changes it on command while a camera looks at the panel. It replaces the bench loop inside `wm` (100005-MOB-0077's build switch), which answered nothing else while it ran. MOB measures the panel from the photographs; this program only shows the patterns and says which frame went to the compositor.

## Starting it

- **From the launcher:** Programs › Tests and performance › panelgrid.
- **From the shell's window in `wm`:** `panelgrid`, or `panelgrid start --screen NAME` to start a session at once.
- From the serial console without `wm` it refuses: it shows itself only in `wm`'s windows.
- **Through the shell, always.** panelgrid asks for Effector's bench lines (`more::BENCH`, the second word of its requests, 100005-KRN-0416), which only the shell can lend. So `wm` starts it in the shell's window, from the launcher, the Run line and `wm panelgrid …` alike (`shell.wit` 1.14 `start-program`), as it starts a program that asks for the network.
  - If the shell's window runs a program, `wm` starts panelgrid itself, without the bench lines, and its log says so.

Its console is a text window of its own. A line typed there, the program's arguments, and the lines of its text input (`<` or `|` in the shell) are commands, each answered in one line there and in its log (`logs <pid>`). Esc on an empty line ends the program.

## Commands

One line of at most 128 printable ASCII bytes; each number is checked against its range before anything changes.

| Command | What it does |
|---|---|
| `list` | the screens `wm` names: name, native width × height, `(too large)` for one beyond a pixel window |
| `start --screen NAME` | a new session: the pattern window, and the ask for that screen whole |
| `show frames` | 1-pixel lines at insets 0, 4, 8, 12, 16, 24, 32, 40, 48, 64 and 80 |
| `show grid --step S [--offset O]` | 1-pixel lines every S pixels (2–128) from O (below S); white within 96 pixels of the edge |
| `show light` | the lit field |
| `show checks --pitch P [--phase A\|B]` | RGB/CMY squares of P pixels (1–64) and black; phase B lights the squares A leaves black, in the same colours |
| `phase A\|B` | the other phase of the checkerboard shown |
| `next`, `prev` | the next or previous of the ten pages: frames, grid 16 from 0, grid 8 from 4, light, then the checkerboards of 24, 12 and 6 pixels in phases A and B |
| `play --interval-ms I [--passes N]` | the pages in turn every I ms (500–60000), N passes (1–100), then it holds the last |
| `hold` | stops a play on the page shown |
| `status` | the session, the frame and the pattern |
| `stop` | ends the session: the window goes and the screen returns to the desk |

Any command may carry `--session N`: one naming a session that is not running is refused as stale. `--seq N` numbers a delivery: the same number again gets the first answer and changes nothing, an older one is refused. Answers are `OK …` or `REFUSED: why`.

In the pattern itself: a tap, Right, Enter or Space shows the next page, Left the one before, `h` holds, Esc or `q` stops the session.

## The whole screen

- **The ask.** `start` opens a pixel window with room for the screen's native raster and asks `wm` for that screen whole (`window.wit` 2.1: the program's ask at offset 104 of its surface).
- **The grant.** `wm` asks the user on that screen, naming the window by its title, with Refuse chosen first. Only Allow grants it (MC-3.11). The program waits 60 s for the answer, then ends the session. `window.wit` 2.1 has no field for a refusal, so a refusal looks the same as no answer.
- **The owner's list.** `whole-screen = panelgrid` in `data/wm.conf` (names split by commas, `none` by default) gives the screen at once, with no question, to a program of that name. `wm` logs `[WM] WHOLE n GRANTED, SCREEN s, ON THE OWNER'S LIST`. The name is the task's, from the kernel's task list through `sysmon`, never the window's title. Any program loaded under that name gets it, so list only programs you trust. The list is written in the file by hand: Settings keeps it and has no row for it. A program whose name `wm` cannot learn is asked about, as any other.
- **The picture.** Granted, the window covers the screen's whole raster at 1:1 from its corner, with no frame, bars, keys or safe inset. The compositor's marks stay above it. The other screens keep the desk.
- **The end.** The grant ends when:
  - the session stops, or the program ends or crashes (its window goes);
  - the user takes `wm`'s way out: any Alt key of `wm`, or a device's menu key;
  - the screens' layout changes (a new generation).

  The desk, the keys and the pointer come back, and the first tap after is a tap. panelgrid reports `ENDED SESSION n: why` and needs a new `start`.
- **Idle.** A session with no command for 600 s ends by itself.

## Acknowledgements

Each frame is acknowledged once `wm` says it handed that frame on to the compositor. `window.wit` 2.1 gives, at offset 124, the count of changes of the frame last handed on, and panelgrid knows its own frame's count:

```
SUBMITTED SESSION 1 FRAME 0 GENERATION 2 RASTER 1280x800 TURNS 0 PATTERN frames AT 81234 MS
```

The line names the session, the frame, the desk's generation, the size the frame was drawn at, the rotation in quarter turns, the pattern and the monotonic time.

- **Only the screen's frames.** A frame drawn for the desk before the grant is not acknowledged. Granted, a frame is drawn only at the screen's raster, once `wm` has asked for that size.

- **No SHOWN.** No interface counts frames scanned out (100005-KRN-0413 item 5), so a frame is never said to be on the glass.
- **One frame at a time.** A new frame waits up to 2 s for the last one to be handed on. Past that it is drawn anyway, and the console says so.
- **Labels and markers.** The label in the middle (screen, raster, generation, pattern, session and frame) is excluded from measurements. The corner markers and rulers of 100005-MOB-0078 item 3 are MOB's, in its generator, which takes the place of these pattern bodies once it is on `main`.

## Effector's bench lines

An approved Effector session can drive panelgrid ([100005-EFF-0049](../../issues/100005-EFF-0049-panelgrids-controls-through-effector.md); [the protocol](../effector/protocol.md), "panelgrid's controls").
- **The client.** The shell lends panelgrid a copy of its bench client of `effector_gw` in `SLOT_BENCH` (48), badged `BADGE_BENCH` ([100005-KRN-0415](../../issues/100005-KRN-0415-the-shells-bench-client-of-the-effector-gateway.md)). It asks the user nothing: the gateway hands a line on only under the owner's `bench on`, audited.
  - The serial line says it: `[SHELL] PANELGRID PID n ASKS IN ITS SECOND WORD 0x1: BENCH CLIENT LENT`, or why not (`NOT LENT FOR --HELP`, `NOT IN THE SCRIPT'S WORDS`, `NO BENCH CLIENT HERE`, `NO GRANT LEFT FOR IT`).
- **The lines.** panelgrid asks the gateway for a line every 100 ms (`bench-take`; every 2 s while the gateway does not answer).
  - Each line runs as one typed at its console.
  - Its one-line answer goes back with `bench-answer`: printable ASCII, at most 256 bytes. `OK …` is exit 0 for the server, `REFUSED: …` exit 1.
  - The console says each line and its answer, and whether the gateway answers.
- **Started without the shell's copy,** it takes commands from its console alone and says so as it starts.

## Not done

- **The round trip through Effector** (`exec` of `panelgrid <line>` under `bench on`) is EFF's QEMU check (100005-EFF-0049's second criterion), run on this branch.
- **The phone's way out** from MOB's Power-key menu, and the end on sleep.

## Evidence

- **Host:** `tests/panelgrid_host.rs` covers:
  - the command line, its ranges, sessions, stale and repeated deliveries;
  - the ten pages and a play;
  - each pattern's white edge at 720 × 1650, 1650 × 720, 1280 × 800, 1279 × 799 and 3 × 3;
  - the frames' insets, the grid's lines, and the two phases lighting each square once;
  - the label.

  `tests/wm_host.rs` covers the grant, its ends and the first tap after each.
- **QEMU x86-64:** `wm_suite`'s panelgrid check, described in the issue with its result.
