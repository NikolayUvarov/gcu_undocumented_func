# 100004-MOB-0004 — Effector to the boards over their UART0, from Windows, Linux and MIND Core hosts

**Type:** integration (a board, the link, Effector) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-11-29) · **Blocked by:** [100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done), [100004-MOB-0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done); `LNK`: [100000-LNK-0038](100000-LNK-0038-link-over-the-boards-console-uart.md) (the channel's case), [800-LNK-0041](800-LNK-0041-usb-serial-cp210x-pl2303-and-several-converters.md), [800-LNK-0042](800-LNK-0042-mind-core-as-the-master-of-a-serial-line.md), [800-LNK-0043](../issues-done/800-LNK-0043-effector485-a-line-without-link.done); `EFF`: the Effector project's task 108 ([100000-EFF-0026](100000-EFF-0026-serial-ports-through-effector.md)) and MIND Core's `effector` as a serial host (100004's message to `EFF`) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-6.1, MC-7.1, MC-7.4, MC-7.5, MC-12.1

## Problem

**The maintainer (2026-11-10):**
- the boards are plugged into the DEXP, the Ryzen or the MacBook over USB;
- they are reached while those machines run Windows or Linux, and while they run MIND Core;
- Effector works with MIND Core over RS-485 and RS-232 as with Windows and Linux, as the line's master and as its slave.

**What exists:**
- `effector485` on Windows and Linux, the master of a MIND Link line;
- `link` on MIND Core, the slave, over a USB converter (`usb_serial`) or the board's UART (`uart_serial`);
- `link.conf`'s word `uart` (100000-KRN-0221).

**What does not exist yet:**
- the Effector agent's serial module on Windows and Linux;
- a master on MIND Core;
- a raw console in effector485 for U-Boot's prompt;
- the board's UART through the kernel's channel, on a real board.

## Plan

1. **The board's side:** `uart` in the card's `link.conf`.
   - `uart_serial` drives UART0 through the kernel's console channel (chip 5), since the page holds other UARTs ([100000-KRN-0222](100000-KRN-0222-the-kernels-console-as-a-byte-channel.md)).
   - The boot's lines come before `link` answers, as console text.
2. **A Windows or Linux host:**
   - `effector485 daemon` on the adapter's port: `hello`, `log`, `put`, `get`, `run`, `shell`, `reboot`;
   - U-Boot's prompt through its console ([800-LNK-0043](../issues-done/800-LNK-0043-effector485-a-line-without-link.done)).
3. **Through the Effector server:** the same operations from an agent session on another machine, once the Effector agent's serial module exists (the Effector project's task 108, [100000-EFF-0026](100000-EFF-0026-serial-ports-through-effector.md)).
4. **A MIND Core host** (the MacBook, the Ryzen, the DEXP when they run MIND Core):
   - the adapter on `usb_serial` ([800-LNK-0041](800-LNK-0041-usb-serial-cp210x-pl2303-and-several-converters.md));
   - `serialhost` as the master ([800-LNK-0042](800-LNK-0042-mind-core-as-the-master-of-a-serial-line.md));
   - the host itself still the slave of its own RS-485 line to Windows;
   - then through MIND Core's `effector`.
5. **Updates:** a release put over the link, taken up by the updater, as on the MacBook ([800-LNK-0040](800-LNK-0040-the-updater-looks-once-a-minute.md)). This needs a disk: [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md).

## Acceptance criteria

- **On each board,** from a Windows or Linux host: `hello`, `log`, `put` and `get` of 64 KiB compared, `run`, `shell` and `reboot` through effector485 at 115200.
- **The same from a MIND Core host,** through `serialhost`.
- **Through the Effector server,** from another machine: at least `hello` and `log`, on a host of each kind that has the module.
- **Each run's configuration recorded:** the board, the adapter, the host's system, the speed (MC-12.1).

## Progress (2026-11-29)

**Plan step 2, the first criterion's run from a Windows host.** Shown: `hello`, `log`, `shell`, `run` and `reboot` on each board, and U-Boot's prompt on the H5. Not shown: `put` and `get` of 64 KiB compared, since the cards are read-only to MIND Core. The first criterion therefore stays open.

**The configuration** (MC-12.1):
- **The host:** LEG9, Windows 11, with `effector485.exe` started from WSL2. Its state directory was on `\\wsl.localhost\…`.
- **effector485:** built from `main` 58a6d0355 (`cargo build --release --target x86_64-pc-windows-gnu`, "effector485 0.1.0", API 1.2, SHA-256 `e225632e58c45a50…`).
  - The bench's own `effector485.exe` (2026-10-31) is API 1.0. It has no console, no raw input and no hello hold (800-LNK-0039, 800-LNK-0043), so it was not used.
- **The boards:**
  - **H5:** Orange Pi Zero Plus 2 (H5, 512 MiB, Rev1.0), on COM16 through an FTDI adapter (A50285BI, 3.3 V).
  - **H618:** Orange Pi Zero 3 (H618, 2 GiB), on COM3 through an FTDI adapter.
- **The cards:** both written on 2026-11-29 from `fast-test` 79e8ff7ac with `--link-dev`. `link.conf` is `baud=115200 run dev uart`, with no `mmc-write`.
- **The firmware:** U-Boot 2026.10 from `scripts/board_uboot.sh`, with `bootdelay=2` and the keyed `stop`.
- **The speed:** 115200 bit/s, with `link` on the console UART (``[INIT] usb_serial NOT STARTED: LINK.CONF SAYS `uart` ``).
- **The daemons:**
  - `effector485 daemon COM16 --baud 115200 --listen 127.0.0.1:8486` and `… COM3 --baud 115200 --listen 127.0.0.1:8487` for the operations;
  - the H5's again with `--tries 1` for its two reboots (below).

**Results** (each `submit … --wait`, the time is the whole command's):

| Operation | H5 (COM16) | H618 (COM3) |
|---|---|---|
| `hello` | `MIND Core link, protocol 1, payload up to 1024`, 0.55 s | the same, 0.55 s |
| `log from=0` | 55,012 bytes in 7.10 s | about 59.8 KB in 7.27 s; the daemon: `received 62.3 KiB (8.1 KiB/s); the line 74% busy` |
| `shell line=cpus` | 4 CPUs `ONLINE=true`, 0.53 s | 4 CPUs `ONLINE=true`, 0.53 s |
| `shell line=free` | `MEMORY: 315 MIB, 40 MIB IN USE, 274 MIB FREE` | `MEMORY: 1883 MIB, 40 MIB IN USE, 1842 MIB FREE` |
| `shell line=time` | `UPTIME MS=5456320`, 0.52 s | `UPTIME MS=6037610`, 0.53 s |
| `run name=netcheck` | completed, exit code 0, no output: `RUN 257556485: STARTED netcheck AS PID 27`, `ENDED … EXIT 0, 0 BYTES OF OUTPUT` (`NETPOLICY REFUSED netcheck: NO POLICY`) | the same: run 150077444, PID 27, exit 0 |
| `list` | `failed: refused: the other end's storage failed (code 3)`; the board: `REFUSED CHANNEL 2 KIND 23: CODE 3` (LIST_DIR) | the same |
| `put` of 64 KiB (random, SHA-256 `fb6e32aa…`) | `refused: … storage failed (code 3)`; the board: STAT (17), then PUT_OPEN (10), each `CODE 3` | the same |
| `get` of it, `stat` of it | each `refused: … (code 3)`; the board: GET_OPEN (13), STAT (17) `CODE 3`; no file written here, nothing to compare | the same |
| `reboot` | completed, 1.22 s and 0.93 s (two runs, below) | completed, 0.55 s |
| after it: `hello`, `shell line=time` | completed; `UPTIME MS=79930` and `95370`; a normal start (`NO data/services.txt: EVERY BOOT SERVICE STARTS`) | completed, 1.52 s and 2.50 s; `UPTIME MS=186580`; a normal start |

**The file refusals:**
- **Where they come from:** each board's log says `[VFS] MOUNTED FAT16 FROM MMC AT LBA 8192 (READ-ONLY DEVICE)` and `[INIT] link: NO FILES IN data/link (NotFound)`. `link` has no `data/link/` to list, read or write.
- **What would show `put` and `get`:** a card whose `link.conf` has `mmc-write`, or the MMC driver's writes ([100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md)).
- **For `LNK`, as seen:** a GET_OPEN and a STAT of a missing name answer IO (3) here. The protocol says NOT_FOUND (1) when there is no such file.

**U-Boot's prompt through effector485** (800-LNK-0043's console mode), on the H5, with the daemon at `--tries 1`. The times are after the watch began; `reboot` was submitted at about +2 s.
- **The line went to `console` mode:**
  - the SPL's line came at +4.6 s;
  - at +5.5 s: `online=false`, `mode=console`, `hello_held=printing`.
- **The countdown was stopped:**
  - `Autoboot in 2 s: type stop for the U-Boot prompt` at +9.32 s;
  - `stop` was written by `POST /api/v1/console/input` (`pace_ms` 20), answered `written: true, mode: console`;
  - `hello_held=typed`, and U-Boot's `=> ` at +9.75 s.
- **`printenv` was read:** 57 lines, among them `bootdelay=2` and `serial#=8280000141e44211`, ending in `Environment size: 4089/65532 bytes`.
- **`boot` continued to MIND Core,** typed at +10.73 s:
  - U-Boot answered `Scanning mmc 0:1...` and `Booting: Label: mmc 0 …`;
  - MIND Core's loader followed at +12.2 s, and its kernel and `init` lines came in the same console;
  - the daemon found the board at +71.2 s, 60 s after the last key, as documented.

  The H5's side of 800-LNK-0043's criterion was thus met in this configuration. It is LNK's to record there.
- **A plain `reboot`, no typing** (the same daemon):
  - `online=false` at +5.1 s, then `hello_held=printing` from +5.3 s;
  - the hold lasted through the countdown (+9.2 s) and the loader's `ESC OR S WITHIN 1 S` (+12.2 s), so no hello was sent there;
  - found again at +17.9 s, a normal start, the daemon's hello at the board's 3.46 s;
  - the daemon's log: `no answer from the other end`, `the line prints: no hello until it has been quiet for 3000 ms`, `the line is quiet: hello again`.

**Found with the default `--tries` (8), for `LNK` to decide** (the H618's `reboot`, cable of one):
- **The machine never went offline:**
  - the line stayed `online=true`, `mode=link` from the reboot to the end of the 150 s watch, and the daemon's log names no restart;
  - by the code (`worker.rs`, the keep-warm POLL 2 s after the reboot's answer, `c.master.call` with 8 tries, waits doubling to 4 s), the POLL kept being tried through the firmware's stage, and the new `link` answered one of the tries.
- **What this means:**
  - U-Boot's 2 s countdown fell while the line was in `link` mode: input to the console then goes by channel 1, so U-Boot's prompt cannot be reached with the default tries;
  - the POLL's tries, unlike the hellos, are not held while the line prints. This start was not a safe one, but nothing kept those frames out of the countdown or the loader's window.
- **The console was late:**
  - the boot's bytes were stamped in the ring as they came (`pieces`, 16:44:40.8 to 16:44:53.7, Windows' clock);
  - `GET /api/v1/console` showed them all at once only when that POLL returned, about 13.6 s after the SPL's line;
  - a session reading the console saw the countdown only after it had ended.
- **Stale bytes at the start:** the H5's console began with 990 bytes of kernel lines of minutes 37 and 38 while the board was in minute 90. These were bytes the adapter or Windows' driver held from before the port was opened.

**Kept** in `~/.local/share/mind-bench/logs-2026-11-29/` on LEG9: each operation's output (`op-*.txt`), the watches (`watch-*.txt`), the daemons' logs, and the helpers `e485op.sh`, `e485watch.py` and `e485stop.sh`. The binary is in `~/.local/share/mind-bench/bin/effector485-58a6d0355.exe`.

**Not done** (MC-12.3):
- `put` and `get` of 64 KiB compared, on either board;
- U-Boot's prompt on the H618;
- the steps through `serialhost` and through the Effector server.

## `put` and `get` on the Zero 3 (2026-11-29, evening)

- **The card:** written by the maintainer from `fast-test` d764b730f with `--board orangepi-zero3 --link-dev --mmc-write` (100004-LNK-0054). Its `link.conf` is `baud=115200 run dev uart mmc-write`.
- **The connection:** the Zero 3 on COM3, an FTDI at 115200, `mindlink` on LEG9 (Windows 11).
- **`mindlink put`** of a 64 KiB random file as `test64k.bin`: 65536 bytes in 7.0 s (9.3 KB/s), SHA-256 81af4dc645c26e7c….
- **`stat`** gave the same; `get` took 7.2 s (9.1 KB/s), and the bytes were identical (`cmp`).
- **After a reboot** the file was still there, with the same SHA-256.
- **Through effector485 itself:** this is not run yet. `mindlink` is the same protocol's master, so the criterion's `put`/`get` through effector485 is left for the next run, with the H5 once its card has `mmc-write`.

## Plan step 5 tried on the H5 (2026-11-29, night)

A card with `--slots --mmc-write` from `fast-test` 493fb43a9; a release over the cable with `link_update.py COM16 --arch aarch64`.
- **Delivered:** 112 files in 3277 s at 115200.
- **Refused:** the updater said `KEY FILE VERSION 1 EXPIRED` and `CHECK: REFUSED: Expired`. The board has no clock, and the updater takes no clock as expired, on purpose.
- **What it needs** is in [100004-MOB-0016](100004-MOB-0016-the-boards-clock-so-their-updates-apply.md). Until then a release reaches the card but is not applied.

## Related

[docs/remote-serial.md](../docs/remote-serial.md), [docs/link/effector485.md](../docs/link/effector485.md), [800-LNK-0039](../issues-done/800-LNK-0039-effector485-as-the-effector-agents-engine.done), [100000](100000-a-phone-the-pinephone-first.md).
