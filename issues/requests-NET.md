# Requests for the network track (NET), not numbered yet

**Owner:** network track · **Status:** open (A733 load and accounting below, APP's six requests for `ssh` and `sshd`, 2026-12-09, for 265, became [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md) (interactive sessions in the service), [265-NET-0112](../issues-done/265-NET-0112-rekeying-in-both-roles-of-ssh.done) (rekeying), [265-NET-0113](265-NET-0113-sshds-console-as-a-terminal.md) (`sshd`'s console as a terminal), [265-NET-0114](265-NET-0114-several-sessions-and-channels-in-sshd.md) (several sessions and channels), [265-NET-0115](265-NET-0115-the-old-scp-protocol-in-sshd.md) (`scp -O`) and [265-NET-0116](265-NET-0116-programs-in-an-ssh-session.md) (programs in a session, later), 2026-12-09; EFF's heartbeat progress beside a TLS connect, 2026-12-08, became [801-NET-0110](../issues-done/801-NET-0110-a-client-handshake-stepped-as-a-served-one.done) (2026-12-09); APP's `parse.json` strings longer than 512 bytes, 2026-11-21, became [100003-NET-0100](100003-NET-0100-long-strings-in-parse-json.md); the 802.11 station and WPA2-PSK, recorded 2026-10-08, became [550-NET-0016](../issues-done/550-NET-0016-wpa2-psk-library.done) (the keys, the handshakes, CCMP), [550-NET-0017](../issues-done/550-NET-0017-the-stations-logic.done) (scanning, joining, data), [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done) (`wlan` and `idl/wifi.wit`) and [550-NET-0024](../issues-done/550-NET-0024-remembered-wi-fi-networks.done) (remembered networks in `keystore`), all done; its criterion on the MacBook Pro is [550-DRV-0006](550-DRV-0006-broadcom-wifi.md)'s, 2026-11-14; the card chosen in software, recorded 2026-11-09 by STO, became [550-NET-0062](../issues-done/550-NET-0062-the-card-chosen-in-software.done), made by STO; `wlan` joining a remembered network by itself became [550-NET-0041](../issues-done/550-NET-0041-wlan-joins-a-remembered-network-by-itself.done), 2026-10-22; the stack's third card in slot 4, which the kernel track prepared as 550-KRN-0097, is taken into [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done), 2026-10-12; the raw-frame interface became [550-NET-0012](../issues-done/550-NET-0012-the-radio-interface.done), 2026-10-12; the list of the stack's sockets became [000-NET-0013](../issues-done/000-NET-0013-the-stacks-sockets.done), 2026-10-12; a read-only client of a card became [000-NET-0015](../issues-done/000-NET-0015-a-card-read-only-client.done), 2026-10-12; HTTP for a service and its pins became [750-NET-0019](../issues-done/750-NET-0019-http-for-services.done) and [750-NET-0020](../issues-done/750-NET-0020-tls-with-two-pins.done), JSON in the parser service [750-NET-0021](../issues-done/750-NET-0021-json-in-the-parser-service.done), a TLS client without the device certificate [351-NET-0022](../issues-done/351-NET-0022-tls-without-the-device-certificate.done), 2026-10-12; a flow for a long-running service became [750-NET-0014](../issues-done/750-NET-0014-the-bounds-of-a-flow.done), 2026-10-12; the aarch64 boot-slot check's dirty volume is gone since the test boots raw FAT images ([000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done)): `tests/aarch64_smoke.py` passed whole on `main` a4b3312, 2026-10-12; the station offering only the rates the radio has became [550-NET-0028](../issues-done/550-NET-0028-rates-the-radio-has.done), and the download that hung once at its resume [351-NET-0029](../issues-done/351-NET-0029-download-calls-with-a-deadline.done), 2026-10-14; the stack and the station waiting for ever on a card or a radio became [550-NET-0030](../issues-done/550-NET-0030-the-stack-and-the-station-do-not-wait-for-ever.done), 2026-10-14; the download's check of a complete file that was silent for 300 s on i9 (audit H13) became [351-NET-0034](../issues-done/351-NET-0034-the-download-check-flushed-bounded-and-logged.done), and the country chosen from the whole regulatory catalogue [550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done), 2026-10-20; the kernel track's note on the station's start is taken: the `net` suite's station checks are written, 2026-10-20; the stack revoking a frame ring the driver may already map (000-KRN-0129) became [000-NET-0036](../issues-done/000-NET-0036-an-unanswered-frame-ring-stays-lent.done), 2026-10-20; a parser session that ends before its helper (109-KRN-0133) became [109-NET-0037](../issues-done/109-NET-0037-a-parser-session-waits-for-its-helper.done), 2026-10-21; the parser check that took a download's exited parser for the shared service (APP, 2026-10-29) became [109-NET-0051](../issues-done/109-NET-0051-an-exited-parser-never-hides-the-shared-one.done), 2026-10-29) · **Recorded by:** the kernel track (KRN), 2026-10-08, for main task [550](550-network-on-real-hardware.md) at the maintainer's request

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

## Name resolution under `browse` grants, per-package network-process grants, and socket/TLS session capacity for browsing (from `DEV`, 2026-12-11, for `650` and `264`)

**Asked by:** the on-target development track (`DEV`, `agy/DEV-target`), 2026-12-11 · **For:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`, Ladybird's `RequestServer`) and [650](650-building-on-the-target.md) (`650-DEV-0001` `mgit`, `650-DEV-0002` `getaddrinfo`/sockets in `ports/posix/`, in `LANDING/`) · **Constitution:** MC-3.1, MC-3.8, MC-10.3, MC-11.6, MC-12.4

**What is already in `main`:**
- [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done) added `browse <program> public tcp <ports> [<seconds> [<bytes>]]` (`socket.wit` 2.7, auditing each new public host) and run-time `socket::ask` / `asked` (`socket.wit` 2.8).
- [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md) already tracks `exec` channels in `ssh.wit` 1.1, which `mgit`'s later SSH transport (`650` stage 1) will use for `git-upload-pack`.

**Problem & what `264` and `650-DEV-0002` still need from `NET`:**
1. **`socket::resolve` under a `browse` grant without granting raw UDP:**
   - In `netpolicy/src/main.rs` (`policy_for`) and `netstack/src/main.rs` (`socket::Request::Resolve`), a `browse <program> public tcp 80,443` line adds only `Rule { address: 0, port, protocol: Protocol::Tcp }`, while `socket::resolve` checks `policy.allows(grant, Protocol::Udp, dns, 53, now)`. Without a separate `<program> dns` line (which also permits raw `UdpOpen`/`UdpSend` to `dns:53`), `socket::resolve` returns `Error::Denied` on a `browse` grant.
   - **Asked:** allow a grant carrying a `browse` rule to call `socket::resolve` through the stack's configured resolver (while still refusing raw `UdpOpen`/`UdpSend` unless UDP was explicitly granted), and ensure `netpolicy` can bind a `browse` grant specifically to an installed package's network helper (`data/apps/ladybird/`'s `RequestServer` alone, never `WebContent` or `ImageDecoder`, MC-3.1, MC-11.6).
2. **Concurrent TCP socket and TLS session bounds for a browser's network helper:**
   - `netstack/src/main.rs` currently caps `SOCKETS = 32` across **all** system clients combined, and `tls/src/main.rs` caps `SESSIONS = 16` in all. Loading a web page in `264`'s `RequestServer` opens multiple parallel HTTPS connections across several origins and would exhaust `SESSIONS = 16` or starve system services (`timed`, `effector`, `sshd`) in `SOCKETS = 32`.
   - **Asked:** raise `SOCKETS` and `SESSIONS` (with a per-grant or non-service cap so one browsing program cannot take the last slots reserved for boot services, MC-5.2, MC-11.6).

## Bounded MIME, HTML and IMAP response helper operations in `idl/parse.wit` (from `COM`, 2026-12-12, for `261-COM-0005` and `255`)

**Asked by:** the communication clients track (`COM`, `agy/261-COM-0004-mail-and-tgtxt`), 2026-12-12 · **For:** [261](261-mail-client.md) (`261-COM-0005`, `mail`) and [255](255-text-web-browser.md) (`www`) · **Constitution:** MC-11.3, MC-11.11, MC-12.4

`tgtxt` (`253-COM-0007`) and `msg` (`950-COM-0003`) parse untrusted HTTP heads and JSON payloads in an isolated `mind::parse::Session` helper (`SLOT_PARSE`, `MC-11.11`). For `mail` (`261-COM-0005`), `libmind::{mime,html,mail}` currently run in-process after volatile-zeroing secret buffers. Adding bounded MIME, HTML reduction and IMAP response calls to a new minor version of `idl/parse.wit` (implemented in `parse/` over `libmind::{mime,html,mail}`) will move `mail`'s and `www`'s untrusted body parsing into an authority-free parser session as well (`MC-11.11`).

## A733 loaded latency and netbench accounting (MOB, 2026-12-12)

**For:** [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md)
and 205-MOB-0023 · **Roadmap:** D, H · **Constitution:** MC-12.1, MC-12.3.

Please number a NET follow-up for the gap in service under sustained TCP.
On Orange Pi 4 Pro, run netbench with a LAN peer for 16 MiB each way and
500 UDP echoes. In parallel send 360 unfragmented 1472-byte ICMP echoes
at 100 ms intervals. Collect the per-minute card line, the kick timeouts,
the peer's packet timings and both task runtime deltas. Compare with
shorter transfers. No external server or owner credentials are needed.

With GMAC fc21ab225 (diagnostic) both runs took all 360 echoes, with maxima
of 1430 and 1614 ms. Multiple consecutive replies arrived together during
the upload. The controller recorded no FIFO overflow or CRC error, and no
RX descriptor starvation was observed. The minute containing the two runs
had 26109 card visits passed over, zero frames refused or unanswered, and
several kick timeouts with 1 ms left. The pause still needs attribution.
In netstack/src/main.rs the time charged between turn.next and turn.finish
includes interface processing alongside card IPC. Please distinguish those
costs and check progress of small flows in a loaded window without raising
the 2000 ms per 5 s bound or weakening fairness, deadlines or fault isolation.

The normal fc21ab225 driver after reboot saw 1243 and 1664 ms maxima with
16 MiB, compared to 15.5 ms for 4 MiB. Repeat at 16 MiB with the peer
requesting SO_RCVBUF 32768 and pacing its reads in 16 KiB steps to
1.5 MiB/s. The group stalls disappeared in both paced runs (one isolated
post-transfer gap at the sender, see 205-DRV-0140). This is a control
experiment, not a request to impose a global rate limit.

Separately, netbench/src/main.rs cpu() only counts virtio_net names. It prints
zero driver time on this board even though the GMAC task ran for 1633 ms
across one measurement interval. Please report the applicable card task(s)
or state explicitly when unavailable. Preserve the QEMU cases and cover a
non-VirtIO card and multiple instances.
