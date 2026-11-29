# 100004-LNK-0052 — effector485 notices a board's reboot and sends nothing through U-Boot's countdown

**Type:** tool (`tools/mindlink/src/bin/effector485`) · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1

## Problem

On 2026-11-29 MOB ran effector485 from `main` 58a6d0355 (API 1.2) on both Orange Pi boards over their UART0 at 115200 ([100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md)'s progress). A board's console UART carries the firmware's lines and U-Boot's countdown before `link` answers, so the daemon's frames there are typed into U-Boot.

1. **A reboot is not noticed with the default 8 tries.** On the H618, the line stayed `online=true mode=link` for the whole 150 s watch, and the daemon's log names no restart. Reading `worker.rs`, the keep-alive poll is retried through the firmware's stage, and the new `link` answers one of those tries. This reading was not observed directly.
   - **Then U-Boot's prompt cannot be reached:** the countdown falls while the line is still in `link` mode, so typed input does not reach it.
   - **The polls are not held back:** hellos are held back while the line prints, but these retried polls are not. Nothing keeps their frames out of U-Boot's countdown or the loader's `ESC OR S WITHIN 1 S` window.

   With `--tries 1` the line went to console mode at +5.5 s, and `stop` reached U-Boot's prompt on the H5.
2. **The console is late.** The boot's bytes were stamped as they came, but `GET /api/v1/console` showed them all at once about 13.6 s later, after the countdown had ended.
3. **Stale bytes at start.** On the H5 the console began with 990 bytes of kernel lines from about an hour before, held by the adapter or Windows' driver.

## Plan

1. **A restart is noticed by what the line carries, not by a lost answer alone.** A poll's answer whose uptime is lower than the last one marks a restart, and so does console text where a frame was due. Then the line goes to console mode until `link` says hello.
2. **No frame is sent while the line prints text** that is not a frame: keep-alive polls and their retries are held back as hellos are. A board's firmware never sees our bytes, unless the operator types.
3. **The console is served as it comes:** each chunk is readable once it is stamped.
4. **The receive buffer is cleared when the port opens,** and what was dropped is said once in the log.
5. **Tests:** a host case against a stand-in board that restarts, prints a countdown, then answers. Then each board, from a reboot on command to `link` again with nothing sent in the countdown.

## Acceptance criteria

- [x] Host case: a restart seen by the uptime and by console text, the polls held back while text comes, the console readable at once, stale bytes dropped at open.
- [x] On the H5 and the H618 (MC-12.1), with the default tries:
  - a reboot on command is noticed;
  - U-Boot's countdown runs out untouched, and the board boots MIND by itself;
  - with the operator's `stop`, the prompt is reached.

## Progress (2026-11-29)

**Plan steps 2 to 5 made** on `claude/100004-LNK-0052-effector485-through-firmware`, and the text half of step 1. The uptime half came later the same day, below.

**What changed in effector485** (`tools/mindlink/src/bin/effector485/`):
- **Text, not noise** (`console.rs`): a run of bytes that is no frame counts as printing when it holds two characters or line ends, and does not begin as a frame does (its version after COBS's first byte). A damaged frame, or a byte of noise on RS-485, still costs a try again, as before, and holds nothing back.
- **A restart noticed by the line** (`worker.rs`):
  - on a cable of one, text while the machine answers takes it as gone at once: `online` false, `console` mode, and the hellos held while the line prints (800-LNK-0043);
  - a `reboot`'s answer does the same, with no hello for 2 s, while the old `link` may still answer.
- **No frame while the line prints:**
  - no POLL while the line printed within the last 3 s;
  - a request is not sent again once text came where its answer was due (`bus.rs`, at the frame's write). The exchange ends, and the machine is taken as gone;
  - no frame once the line is typed on, checked at each frame's write too. Before, a hello already on its way when the first key was taken still went: the stale drop below made that window wide enough for `a_line_without_link_as_a_console` to catch it.
- **The console as it comes** (`bus.rs`): the drain no longer waits for the line's turn while an exchange holds it. That exchange's reads feed the console: a line once it has paused for 50 ms, a frame's bytes at their zero.
- **Stale bytes at open:** what the port gives at once, until 100 ms of quiet or for 1 s at most, is dropped, said once in the log (`<n> bytes the port held from before it opened were dropped`), and counts as printing.
- **`mindlink serve --banner`** now writes its text before its first answer, as a board's boot lines come, since text after an answer now means a restart. `the_console_the_version_and_a_supervised_daemon` waits for the machine to answer after it.
- [effector485.md](../docs/link/effector485.md) and its Russian version, and [mindlink.md](../docs/link/mindlink.md)'s `--banner`, say so. The API stays 1.2: no field changed.

**Host tests** (LEG9's WSL2, 2026-11-29):
- **`a_board_that_restarts`:** a stand-in board on a pseudo-terminal, whose `link` answers HELLO, POLL and REBOOT, and whose restart prints its kernel's lines, the SPL's, U-Boot's 2 s countdown (a prompt when `stop` is typed in it, until `boot`) and the loader's 1 s window. With a try of 3 s:
  - a `reboot`: offline at its answer, the countdown shown within 0.5 s of its coming, nothing sent into the firmware, and found again by itself, the hello at least 2.9 s after the boot's last line;
  - its own restart: offline within 1 s of its kernel's lines, nothing sent, found again;
  - silent until the next frame (a POLL), then the SPL's line while the answer is due: shown within 1 s, and the POLL not sent again. With the old drain the line came 2.7 s late, at the try's end: the case tells the two apart;
  - `stop` typed in the countdown: the prompt, then `boot`; the board got only `stopboot\r`.
- **`bytes_held_from_before_the_port_opened`:** a TCP line whose other end sends 860 bytes as it accepts. They are not in the console, the log says `860 bytes … were dropped` once, and the first hello comes 3 s after.
- **A unit test** in `console.rs` tells a console's line from a damaged frame and noise, and shows a line once it pauses.
- **`cargo test` in `tools/mindlink`:** all pass, the effector485 tests twice in a row; `tools/mindlink/build.sh` builds Linux and Windows with no warnings.
- **`scripts/host_tests.sh`** in full, after `./02_build.sh`, with OpenSSH's server from an unpacked package (`MIND_SSHD`): passed.
- **The x86 QEMU suite `link`,** as `mindlink` changed: passed.

**On the boards, with the default tries** (MC-12.1):
- **The configuration:**
  - **the host:** LEG9, Windows 11, `effector485.exe` started from WSL2, its state on `\\wsl.localhost\…`;
  - **the binary:** from this branch's tree, `tools/mindlink/build.sh` (`x86_64-pc-windows-gnu`), "effector485 0.1.0", API 1.2, SHA-256 `91b54c5eec143c67…`;
  - **the daemons:** `effector485 daemon COM16 --baud 115200 --listen 127.0.0.1:8486` and `… COM3 … 127.0.0.1:8487`: no `--tries` and no `--timeout`, so 8 tries of 562 ms first;
  - **the boards and cards** as in [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md): the H5 on COM16 and the H618 on COM3 (FTDI), cards from `fast-test` 79e8ff7ac, read-only, `link.conf` `baud=115200 run dev uart`; U-Boot 2026.10 with `bootdelay=2` and the keyed `stop`.
- **A plain `reboot`.** Times after the watch began (`GET /api/v1/endpoints` and `/api/v1/console` every 50 ms); the console's `time_ms` gives when each line came:

  | | H5 | H618 |
  |---|---|---|
  | the reboot's answer: `online` false, `console`, `the other end restarts, as asked` | +2.10 s | +2.81 s (the first try's answer came late; the second's) |
  | the kernel's `ASKED TO RESTART THE MACHINE` | +3.12 s | +3.94 s |
  | the SPL's line; U-Boot's banner | +3.79 s; +4.67 s | +4.59 s; +5.48 s |
  | `Autoboot in 2 s: type stop …` came; shown after | +8.64 s; 0.02 s | +6.05 s; 0.04 s |
  | the countdown ran out (`Scanning mmc 0:1...`) | +10.64 s | +8.15 s |
  | the loader's `ESC OR S WITHIN 1 S` | +11.74 s | +8.15 s |
  | the boot's last line (`usb_serial NOT STARTED`) | +14.45 s | +10.68 s |
  | the first frame since the reboot's answer: a hello | +17.34 s, 2.89 s after | +13.66 s, 2.98 s after |
  | found again | +17.40 s | +13.66 s |

  - **Nothing was sent** from the reboot's answer to that hello, by `sent_bytes`. So U-Boot's countdown and the loader's window ran out untouched.
  - **Each booted MIND Core by itself:** the log says `NO data/services.txt: EVERY BOOT SERVICE STARTS`, and `shell line=time` answered `UPTIME MS=55300` (H5) and `62300` (H618).
  - **Before**, with `main` 58a6d0355 (100004-MOB-0004), the H618's line stayed `link` through its reboot, and its console came 13.6 s late. Every line here was shown within 0.05 s of coming.
- **`stop` typed at the countdown** (`POST /api/v1/console/input`, `pace_ms` 20), then `boot`:

  | | H5 | H618 |
  |---|---|---|
  | offline at the reboot's answer | +2.26 s | +2.24 s |
  | the countdown came | +8.79 s | +5.39 s |
  | `stop` typed; U-Boot's `=> ` | +8.83 s; +9.13 s | +5.40 s; +5.75 s |
  | `boot\r` typed; `Scanning mmc 0:1...` | +9.15 s; +9.75 s | +5.77 s; +6.37 s |
  | the boot's last line | +13.29 s | +8.89 s |
  | found again, 60 s after the last key | +69.49 s | +66.18 s |

  The daemon sent 9 bytes from the answer to the hello, `stop` and `boot\r`, and no frame.
- **The H618's `printenv`** at its prompt, in a third run: 61 lines, among them `bootdelay=2` and `serial#=33802000dc0af26f`, ending in `Environment size: 3903/65532 bytes`; then `boot` to MIND Core, found 60 s after the last key. With the H5's run in 100004-MOB-0004, 800-LNK-0043's board criterion has now been seen on both boards.
- **Kept** in this session's scratchpad on LEG9 (`bench/`): the watches, each operation's output, the daemons' logs, and the binary.

**Not done, or not shown** (MC-12.3):
- **Stale bytes on a board.** The H5 was rebooted with no port open (`mindlink reboot`, then 35 s), and the daemon then opened to an empty line: Windows' driver kept nothing this time. The drop is shown on the host alone.
- **A restart not on command, on a board.** The shell's `reboot` from the link is asked on a screen the boards lack, and a reset needs the maintainer's hands. The host case shows it.
- **Found on the H618, not this task's:** before its first reboot here, after about 52 min of uptime, its `link` answered hellos later than a 562 ms try, and `mindlink sh time` took 12 s (2.08 s through the daemon). After the reboot it answered at once, `shell line=time` in 0.58 s. Not looked into: for `MOB` or `KRN`.

## Progress (2026-11-29, later): the uptime

**The maintainer's decision** (2026-11-29, «это пока сделай», through the owner's session): make the protocol part left open above as an addition within versions 1 and 2, following the protocol's own additions of 2026-10-20 and 2026-10-30, so that old masters with new slaves and new masters with old slaves both keep working.

**First, whether an old master takes a POLL answer that is not empty:**
- **By the code:** every effector485 since 800-LNK-0020 (077eaac09) reads POLL's answer into 16 bytes and leaves it, and `Master::call` takes any answer that fits. mindlink sends no POLL. Nothing else in the repository is a master.
- **By runs, on LEG9:** a stand-in slave in Python (this session's `bench/newslave.py`) answers POLL with 8 bytes of uptime and refuses each change with code 10 (100004-LNK-0053). Against it:
  - the bench's `effector485.exe` of 2026-10-31 (API 1.0, SHA-256 `b25cdc3fec800d71…`), as a daemon on a TCP loopback: online through 8 POLLs, `hello` completed, `mkdir` failed `refused: refused (code 10)`, still online after;
  - `main` 358aa4ee7's effector485, built from an archive of it: the same, through 6 POLLs;
  - the bench's `mindlink.exe` of 2026-10-31 and `main`'s mindlink: `hello` and `ls` answered, `mkdir` and `rm` `refused (code 10)`, and the next `hello` answered.

  So POLL was extended, with no new request.

**What changed:**
- **The protocol** ([protocol.md](../docs/link/protocol.md) and its Russian version): the additions of 2026-11-29. POLL's answer may be `uptime_ms u64`, the milliseconds since the slave's machine started. A master takes an empty answer as not told, and the first 8 bytes of a longer one; an uptime lower than the last one the same slave gave means it restarted. The frame, its version and the hello are unchanged.
- **`linkproto`:** `Client::poll` gives the uptime or None, and `Files::uptime_ms`, None by default, fills `FileService`'s POLL answer.
- **`link`** gives the kernel's clock, `mind::time::uptime_ms`. **`mindlink serve`** gives its host's: Linux's `/proc/uptime`, Windows' `GetTickCount64`.
- **effector485:** a POLL whose uptime is lower than the last since the machine's hello takes the machine as gone, as text does, with `the other end restarted: its uptime went back from <a> ms to <b> ms`. It says hello again once the line is quiet. An empty answer judges nothing.
- [effector485.md](../docs/link/effector485.md) and [mindlink.md](../docs/link/mindlink.md), with their Russian versions, say so.

**Tested** (LEG9's WSL2):
- **`linkproto`'s `poll_and_the_uptime`:**
  - a slave with no uptime answers empty, and `poll` gives None;
  - one with an uptime gives it;
  - a master from before, a POLL read into 16 bytes, gets 8;
  - the same over a line that loses and repeats writes.
- **effector485's `a_restart_told_by_the_uptime`:**
  - the stand-in board restarts with no line and answers at once: the daemon says `its uptime went back` once and finds boot 2, and the later POLLs from the new clock are no restart;
  - with POLL's answer empty, as from a slave from before, the same restart is not judged, and the machine stays online as boot 1.
- **mindlink's `serve_gives_its_uptime_in_poll`:** within 5 s of `/proc/uptime`, and not going back.
- **`cargo test` in `linkproto` and `tools/mindlink`:** all pass.
- **With both additions** (100004-LNK-0053's READ_ONLY too): `./02_build.sh`, then all of `scripts/host_tests.sh` with `MIND_SSHD`, passed; so did the x86 QEMU suite `link`, whose `link` now answers POLL with its uptime.
- **The boards with the new master,** whose cards hold the `link` from before (SHA-256 `3022afc4a9b555f3…`, the default tries):
  - each answered about 20 POLLs empty, and no restart was judged;
  - a `reboot` on each, the two at once: offline at its answer (+2.31 s on the H5, +2.26 s on the H618), nothing sent until the hello after the boot, and online again at +17.61 s and +13.13 s. This is a new master with old slaves.

**Not shown** (MC-12.3):
- **A board's restart told by its uptime:** it waits for a card with this `link`. On the read-only cards a new `link` cannot reach the boards, and writing a card is the maintainer's.
- **The Ryzen, the MacBook and the DEXP:** they run the `link` from before and answer POLL empty, and the bench's effector485 there is the one from before. Both pairings were checked against stand-ins and the boards here, not on those machines.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [800-LNK-0043](800-LNK-0043-effector485-a-line-without-link.md), [100004-LNK-0053](100004-LNK-0053-a-missing-name-answers-not-found.md).
