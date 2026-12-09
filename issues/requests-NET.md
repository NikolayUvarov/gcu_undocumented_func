# Requests for the network track (NET), not numbered yet

**Owner:** network track · **Status:** open (EFF's heartbeat progress beside a TLS connect, 2026-12-08, became [801-NET-0110](801-NET-0110-a-client-handshake-stepped-as-a-served-one.md) (2026-12-09); APP's `parse.json` strings longer than 512 bytes, 2026-11-21, became [100003-NET-0100](100003-NET-0100-long-strings-in-parse-json.md); the 802.11 station and WPA2-PSK, recorded 2026-10-08, became [550-NET-0016](../issues-done/550-NET-0016-wpa2-psk-library.done) (the keys, the handshakes, CCMP), [550-NET-0017](../issues-done/550-NET-0017-the-stations-logic.done) (scanning, joining, data), [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done) (`wlan` and `idl/wifi.wit`) and [550-NET-0024](../issues-done/550-NET-0024-remembered-wi-fi-networks.done) (remembered networks in `keystore`), all done; its criterion on the MacBook Pro is [550-DRV-0006](550-DRV-0006-broadcom-wifi.md)'s, 2026-11-14; the card chosen in software, recorded 2026-11-09 by STO, became [550-NET-0062](../issues-done/550-NET-0062-the-card-chosen-in-software.done), made by STO; `wlan` joining a remembered network by itself became [550-NET-0041](../issues-done/550-NET-0041-wlan-joins-a-remembered-network-by-itself.done), 2026-10-22; the stack's third card in slot 4, which the kernel track prepared as 550-KRN-0097, is taken into [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done), 2026-10-12; the raw-frame interface became [550-NET-0012](../issues-done/550-NET-0012-the-radio-interface.done), 2026-10-12; the list of the stack's sockets became [000-NET-0013](../issues-done/000-NET-0013-the-stacks-sockets.done), 2026-10-12; a read-only client of a card became [000-NET-0015](../issues-done/000-NET-0015-a-card-read-only-client.done), 2026-10-12; HTTP for a service and its pins became [750-NET-0019](../issues-done/750-NET-0019-http-for-services.done) and [750-NET-0020](../issues-done/750-NET-0020-tls-with-two-pins.done), JSON in the parser service [750-NET-0021](../issues-done/750-NET-0021-json-in-the-parser-service.done), a TLS client without the device certificate [351-NET-0022](../issues-done/351-NET-0022-tls-without-the-device-certificate.done), 2026-10-12; a flow for a long-running service became [750-NET-0014](../issues-done/750-NET-0014-the-bounds-of-a-flow.done), 2026-10-12; the aarch64 boot-slot check's dirty volume is gone since the test boots raw FAT images ([000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done)): `tests/aarch64_smoke.py` passed whole on `main` a4b3312, 2026-10-12; the station offering only the rates the radio has became [550-NET-0028](../issues-done/550-NET-0028-rates-the-radio-has.done), and the download that hung once at its resume [351-NET-0029](../issues-done/351-NET-0029-download-calls-with-a-deadline.done), 2026-10-14; the stack and the station waiting for ever on a card or a radio became [550-NET-0030](../issues-done/550-NET-0030-the-stack-and-the-station-do-not-wait-for-ever.done), 2026-10-14; the download's check of a complete file that was silent for 300 s on i9 (audit H13) became [351-NET-0034](../issues-done/351-NET-0034-the-download-check-flushed-bounded-and-logged.done), and the country chosen from the whole regulatory catalogue [550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done), 2026-10-20; the kernel track's note on the station's start is taken: the `net` suite's station checks are written, 2026-10-20; the stack revoking a frame ring the driver may already map (000-KRN-0129) became [000-NET-0036](../issues-done/000-NET-0036-an-unanswered-frame-ring-stays-lent.done), 2026-10-20; a parser session that ends before its helper (109-KRN-0133) became [109-NET-0037](../issues-done/109-NET-0037-a-parser-session-waits-for-its-helper.done), 2026-10-21; the parser check that took a download's exited parser for the shared service (APP, 2026-10-29) became [109-NET-0051](../issues-done/109-NET-0051-an-exited-parser-never-hides-the-shared-one.done), 2026-10-29) · **Recorded by:** the kernel track (KRN), 2026-10-08, for main task [550](550-network-on-real-hardware.md) at the maintainer's request

The network track numbers its own tasks (`NNN-NET-MMMM`), so requests from other tracks wait here. The network track turns each into a task and removes it from this file, and the file goes when it is empty.

## Several network interfaces (550)

**Recorded by:** the kernel track (KRN), 2026-10-08, for main task [550](550-network-on-real-hardware.md) at the maintainer's request. **Progress:** a card's link going down and coming back is [550-NET-0023](../issues-done/550-NET-0023-a-cards-link-down-and-up.done); the station is the stack's third card, in slot 4 ([550-NET-0018](../issues-done/550-NET-0018-the-station-service.done), with `init`'s part as 550-KRN-0097); the default card's rule, the user's choice through the policy and each card's kind are [550-NET-0025](../issues-done/550-NET-0025-the-default-card.done) (2026-10-12). Left: the USB Ethernet driver's card (550-DRV-0005) and its QEMU check, and which card a flow may use in the broker's grants (105's remainder).

### Problem

Since issue 105, `netstack` has one interface per card, but its cards are `virtio_net` instances only: two card clients, in slots 2 and 3, given by `init`. Real machines bring other drivers that serve the same `idl/net.wit` 1.2:

- a USB Ethernet adapter ([550-DRV-0005](550-DRV-0005-usb-ethernet.md));
- Wi-Fi, through the 802.11 station (next request);
- a tg3-family card ([550-DRV-0007](550-DRV-0007-broadcom-ethernet.md)).

A USB adapter or a Wi-Fi link comes and goes while the system runs. The default route is the first interface with a gateway, whatever its kind, and which card a flow may use is not part of the broker's grants (105, "not done").

### Plan (a proposal; the network track decides)

- Any driver that serves `idl/net.wit` 1.2 is a card: `virtio_net`, the USB Ethernet driver, the station; more than two of them.
- A card whose driver answers `no-device`, or whose link is down, has no routes. When its link comes up, DHCP runs again.
- The default interface follows a stated rule (for example, a wired link that is up before Wi-Fi), and the user can override it. `ip` shows the default and the kind of each card.
- Flows on a card that went away fail with a reason; new ones go out through the new default.
- Which card a flow may use, in `netpolicy`'s grants (105's remainder), if the track takes it now.
- `init`'s part, starting the drivers and handing their endpoints to `netstack`, is a kernel task.

### Acceptance criteria

In QEMU with `virtio_net` and the USB Ethernet driver on `usb-net`, both cards get leases. Removing the USB device through QMP moves the default to the VirtIO card; adding it back gives it a lease again. `ip` shows each step.

## H5 no-ring receive draining under the card budget (MOB, 2026-12-08)

**For:** [100004-MOB-0022](100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md), track H. **Answer requested:** NET diagnosis/task for the station/card-poll boundary; do not remove the per-card fairness budget merely to make the run pass.

H5 confirmed release202612080419, source `51ea90c03`, no frame ring (`CARD 2: FRAME RING REFUSED (Invalid): A CALL A FRAME`). Its new bounded radio meter was sampled during operation `20261208051336.899681328_005877`, a real 33,035,568-byte update download on December8. The first sampled minute reported 4,586 frames in, 668 RX-queue pauses with up to eight frames held, zero queue drops/SDPCM gaps/oversize drops, zero final missing-credit/flow refusals, no poll errors, and a largest service-return-to-entry gap of 13,212 us. Empty replies: 7,234 receive and 6,869 event. Queue pauses are decisions to stop reading, not lost-frame counts.

Adjacent netstack windows report 311 then 1,212 visits skipped because the card had spent its 2,000 ms per 5 s budget; the latter has 1,074 frames taken and four refused/unanswered. During the still-running download, twenty gateway pings all answered, 12.209/88.832/269.527 ms minimum/mean/maximum. The prior build had lost8/20 during a long update; this short new interval does not establish sustained stability or a causal before/after comparison.

Please correlate wall-time charged to the card with `wlan`'s FullMAC pump/receive/event calls and its queued data, preserving other-card fairness. Decide whether bounded draining/readiness or the already-discussed frame-ring integration is the right fix, and specify weak-link validation. The radio meter does not identify scheduler delay, prove firmware has no hidden losses or establish the cause of the previous disassociation. MOB's bounded ring fix cannot help this no-ring path. Raw local evidence is in the private December8 bench archive; the public source and values above are sufficient to reproduce the measurement method without credentials.

### Source follow-up: the station queue can discard an already consumed frame

**Taken (NET, 2026-12-09):** this follow-up is [100004-NET-0109](100004-NET-0109-wlan-takes-no-frame-the-queue-has-no-room-for.md). The card's budget and the frame ring above stay here.

`wlan/src/main.rs`'s `full_frame` consumes `wlanfm::receive` before calling `Queue::push`; the 32-frame queue can refuse and increment WLAN's own `dropped`, independently of BCM's drop counters. `pump_full` can continue draining up to eight frames while netstack temporarily skips the card. Netstack charges the whole card visit (`main.rs`/`turn.rs`), including WLAN waits and stack work, not measured SDIO execution alone. Its logged `FRAMES TAKEN` is TX (`SENT`), so it must not be subtracted from BCM's incoming-frame count.

Please prevent consuming the next FullMAC data frame when the station has no capacity, or provide an equivalently bounded retention mechanism. Preserve event/control/timer/client progress and verify upstream firmware behavior under backpressure. Add bounded minute deltas for the existing station `received/dropped`, queue high-water and full-queue stops; the H5 shell's `net` currently has no card client, and the stack's exposed counters do not reveal these drops. Regression: 32 station frames held, producer continues, consumer temporarily paused by budget; no next data frame is consumed and discarded before room exists, other work progresses, draining resumes after the consumer frees space.

Actual H5 WLAN overflow is still unmeasured. The next loaded sample recorded 892 BCM queue pauses, largest poll gap13.230 ms and no BCM drop/gap/credit/flow/error; netstack recorded a 7,778 ms receive stall, 1,887 skipped visits and seven TX refusals/unanswered. A second20-ping interval all answered (mean142.267 ms, maximum338.137 ms). The later full update completed with slot A release202612080506 confirmed; neither that completion nor40/40 pings in two short windows proves stable continuous transport.

## Remote terminals: `ssh` and `sshd` (APP, 2026-12-09, for 265)

**Asked by** APP on 2026-12-09, for main task [265](265-remote-terminals.md), at the maintainer's word: «оформи необходимые доработки как ssh, так и sshd в виде задач». Six requests, in the order of need. The first blocks [265-APP-0169](265-APP-0169-an-interactive-ssh-client.md); the others are `sshd`'s and `ssh/`'s own. Each is a proposal: the network track decides the design and numbers each as its task.

### 1. Interactive sessions in the SSH service (`idl/ssh.wit` 1.1)

- **Problem.** The service (`ssh_service/`, `ssh.wit` 1.0) opens only the `sftp` subsystem and serves one request at a time. `sshc` (265-APP-0169) needs a console on another machine, and must know a new server's host key before anything is signed for it.
- **Plan (a proposal):**
  - `host-key(session, address, port, timeout-ms) -> bytes<32>`: the key exchange alone, then the SHA-256 of the server's ssh-ed25519 host key blob; no login, nothing signed. The client shows it and the user answers.
  - `terminal(session, address, port, user, pin, term, cols, rows, command, timeout-ms)`: the login as today, then a session channel with `pty-req` and `shell`, or `exec` when `command` is not empty.
  - `send(session, data)`; `receive(session, wait-ms) -> (data, closed, exit-status)`, with the wait bounded; `resize(session, cols, rows)` sends `window-change`; `signal(session, name)`.
  - The client role's flow control: `CHANNEL_WINDOW_ADJUST` as data are taken, a bounded buffer each way.
  - **Several sessions served at once,** so a console waiting on its server holds neither `download sftp://` nor another console. Per-client and total bounds (MC-5.1, MC-5.2).
  - Logged as today: each session, refusal and pin mismatch, with the channel's kind (console or `exec`) and its exit status; no data.
- **Acceptance (a proposal).** Host tests against OpenSSH's server: a console, `exec` with its status, `window-change` seen by `stty size`, a 1 MiB output through the window. QEMU (`net` suite) through `sshc` is 265-APP-0169's.

### 2. Rekeying in both roles of `ssh/`

- **Problem.** A peer's later KEXINIT ends the session (112-NET-0071, 351-NET-0026). OpenSSH asks for a rekey after about 1 GiB with `chacha20-poly1305`, so an `scp` of a larger file to or from `sshd` ends midway, and so does a long `download sftp://`.
- **Plan (a proposal):** answer a peer's KEXINIT with a new exchange, with OpenSSH's strict key exchange kept, and start one past a bound (1 GiB or 1 hour, as OpenSSH). The packet counters follow strict KEX's rules. Data sent during the exchange wait, bounded.
- **Acceptance (a proposal).** Host tests against OpenSSH's client and server with `-o RekeyLimit=1M`, both roles: 16 MiB each way, equal SHA-256. QEMU (`tls` suite): `scp` of 8 MiB into `data/` and back with `RekeyLimit=1M`.

### 3. `sshd`'s console as a terminal

- **Problem.** `ssh/src/server.rs` keeps only ASCII 0x20–0x7E of a console's input: Cyrillic is dropped, and arrows, Home, End and Del arrive as stray bytes. There is no history, and `window-change` is not answered.
- **Plan (a proposal):**
  - UTF-8 input, a bounded line of characters, not bytes;
  - the line editing the shell's own console has (056): ←/→, Home/End, Del, Ctrl+←/→ by word, ↑/↓ through the session's history (32 lines), Esc clearing the line;
  - `window-change` taken, for stage 3's programs.
  - The editor may be shared with the shell's console through `libmind`. The shell's side is APP's, asked back if needed.
- **Acceptance (a proposal).** Host tests with OpenSSH's client: a Cyrillic line reaches `Owner::command` whole, and history and editing keys give the expected lines. QEMU (`tls` suite): a directory with a Cyrillic name made over SFTP, then `ls` typed in a console with that name lists it.

### 4. Several sessions and channels at once in `sshd`

- **Problem.** `sshd` takes one session at a time, and one channel in it. A console and a file copy cannot run side by side, and OpenSSH's connection sharing (`ControlMaster`) opens a second channel, which is refused.
- **Plan (a proposal):** up to 4 sessions at once (one per key by default), and up to 4 channels in one. The limits of 112 (connections a minute, bytes written, files open) stay, counted per key and in all (MC-5.1, MC-5.2). Each channel is logged as now.
- **Acceptance (a proposal).** Host tests: two channels in one connection, a console and `sftp`. QEMU (`tls` suite): a console open while `scp` copies a file; a fifth session refused and logged.

### 5. The old SCP protocol in `sshd` (`scp -O`)

- **Problem.** OpenSSH 8.9, Ubuntu 22.04's (on `acc-1`, `acc-2` and `x32-128`), uses the old SCP protocol by default. `scp file mind@machine:` fails there without `-s`. This is 112's stage 2 "if asked for": the maintainer asks now.
- **Plan (a proposal):** `exec` of `scp -t PATH` and `scp -f PATH` for a key with the `files` right, within the same root as SFTP (`data/`, `data/ssh/` refused). Files only: no `-r` at first, no times kept unless `-p`. Bounded lines, and the same limits and log as SFTP.
- **Acceptance (a proposal).** Host tests with `scp -O` both ways and a path outside the root refused. QEMU (`tls` suite): `scp -O` into `data/` and back, equal SHA-256.

### 6. Later: programs, full-screen ones included, in an SSH session (265's stage 3)

- **Problem.** A session runs the shell's lines only. `top`, `fm` and `edit` draw through `mind::tui::Terminal` on the screen or in a `wm` window, and nothing carries them over a channel.
- **Plan (to be designed with APP and KRN once 1 to 4 are done):**
  - a VT100 output for `mind::tui::Terminal` and keys read from bytes (APP, with 265-APP-0167's tables);
  - a program's console carried by a session, with `window-change` as a resize (NET, with KRN's part for the program's console);
  - the shell's remote rule letting the programs the owner names run (APP).

  No program gets authority through a session that the remote rule (112-APP-0136) does not give.
- **Acceptance:** to be set with the design.
