# Requests for the network track (NET), not numbered yet

**Owner:** network track · **Status:** open (the proxy-only mode, the maintainer's through EFF, 2026-12-12, for 104000, became [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done) (the mode), [104000-NET-0122](../issues-done/104000-NET-0122-loopback-in-netstack.done) (loopback) and [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done) (the clients) (2026-12-12); DEV's resolution under `browse` and socket bounds, 2026-12-11, became [264-NET-0117](../issues-done/264-NET-0117-resolve-under-a-browse-grant.done) and [264-NET-0118](../issues-done/264-NET-0118-socket-and-session-bounds-with-a-reserve.done) (2026-12-19); COM's MIME, HTML and IMAP calls, 2026-12-12, became [261-NET-0119](../issues-done/261-NET-0119-mime-html-and-imap-in-the-parser-session.done); MOB's A733 loaded latency and `netbench`'s card time, 2026-12-12, became [205-NET-0120](../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done) (2026-12-12); APP's six requests for `ssh` and `sshd`, 2026-12-09, for 265, became [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md) (interactive sessions in the service), [265-NET-0112](../issues-done/265-NET-0112-rekeying-in-both-roles-of-ssh.done) (rekeying), [265-NET-0113](../issues-done/265-NET-0113-sshds-console-as-a-terminal.done) (`sshd`'s console as a terminal), [265-NET-0114](../issues-done/265-NET-0114-several-sessions-and-channels-in-sshd.done) (several sessions and channels), [265-NET-0115](../issues-done/265-NET-0115-the-old-scp-protocol-in-sshd.done) (`scp -O`) and [265-NET-0116](265-NET-0116-programs-in-an-ssh-session.md) (programs in a session, later), 2026-12-09; EFF's heartbeat progress beside a TLS connect, 2026-12-08, became [801-NET-0110](../issues-done/801-NET-0110-a-client-handshake-stepped-as-a-served-one.done) (2026-12-09); APP's `parse.json` strings longer than 512 bytes, 2026-11-21, became [100003-NET-0100](100003-NET-0100-long-strings-in-parse-json.md); the 802.11 station and WPA2-PSK, recorded 2026-10-08, became [550-NET-0016](../issues-done/550-NET-0016-wpa2-psk-library.done) (the keys, the handshakes, CCMP), [550-NET-0017](../issues-done/550-NET-0017-the-stations-logic.done) (scanning, joining, data), [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done) (`wlan` and `idl/wifi.wit`) and [550-NET-0024](../issues-done/550-NET-0024-remembered-wi-fi-networks.done) (remembered networks in `keystore`), all done; its criterion on the MacBook Pro is [550-DRV-0006](550-DRV-0006-broadcom-wifi.md)'s, 2026-11-14; the card chosen in software, recorded 2026-11-09 by STO, became [550-NET-0062](../issues-done/550-NET-0062-the-card-chosen-in-software.done), made by STO; `wlan` joining a remembered network by itself became [550-NET-0041](../issues-done/550-NET-0041-wlan-joins-a-remembered-network-by-itself.done), 2026-10-22; the stack's third card in slot 4, which the kernel track prepared as 550-KRN-0097, is taken into [550-NET-0018](../issues-done/550-NET-0018-the-station-service.done), 2026-10-12; the raw-frame interface became [550-NET-0012](../issues-done/550-NET-0012-the-radio-interface.done), 2026-10-12; the list of the stack's sockets became [000-NET-0013](../issues-done/000-NET-0013-the-stacks-sockets.done), 2026-10-12; a read-only client of a card became [000-NET-0015](../issues-done/000-NET-0015-a-card-read-only-client.done), 2026-10-12; HTTP for a service and its pins became [750-NET-0019](../issues-done/750-NET-0019-http-for-services.done) and [750-NET-0020](../issues-done/750-NET-0020-tls-with-two-pins.done), JSON in the parser service [750-NET-0021](../issues-done/750-NET-0021-json-in-the-parser-service.done), a TLS client without the device certificate [351-NET-0022](../issues-done/351-NET-0022-tls-without-the-device-certificate.done), 2026-10-12; a flow for a long-running service became [750-NET-0014](../issues-done/750-NET-0014-the-bounds-of-a-flow.done), 2026-10-12; the aarch64 boot-slot check's dirty volume is gone since the test boots raw FAT images ([000-KRN-0067](../issues-done/000-KRN-0067-the-aarch64-boot-test-on-pcu.done)): `tests/aarch64_smoke.py` passed whole on `main` a4b3312, 2026-10-12; the station offering only the rates the radio has became [550-NET-0028](../issues-done/550-NET-0028-rates-the-radio-has.done), and the download that hung once at its resume [351-NET-0029](../issues-done/351-NET-0029-download-calls-with-a-deadline.done), 2026-10-14; the stack and the station waiting for ever on a card or a radio became [550-NET-0030](../issues-done/550-NET-0030-the-stack-and-the-station-do-not-wait-for-ever.done), 2026-10-14; the download's check of a complete file that was silent for 300 s on i9 (audit H13) became [351-NET-0034](../issues-done/351-NET-0034-the-download-check-flushed-bounded-and-logged.done), and the country chosen from the whole regulatory catalogue [550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done), 2026-10-20; the kernel track's note on the station's start is taken: the `net` suite's station checks are written, 2026-10-20; the stack revoking a frame ring the driver may already map (000-KRN-0129) became [000-NET-0036](../issues-done/000-NET-0036-an-unanswered-frame-ring-stays-lent.done), 2026-10-20; a parser session that ends before its helper (109-KRN-0133) became [109-NET-0037](../issues-done/109-NET-0037-a-parser-session-waits-for-its-helper.done), 2026-10-21; the parser check that took a download's exited parser for the shared service (APP, 2026-10-29) became [109-NET-0051](../issues-done/109-NET-0051-an-exited-parser-never-hides-the-shared-one.done), 2026-10-29) · **Recorded by:** the kernel track (KRN), 2026-10-08, for main task [550](550-network-on-real-hardware.md) at the maintainer's request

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

**Taken (NET, 2026-12-09):** this follow-up is [100004-NET-0109](../issues-done/100004-NET-0109-wlan-takes-no-frame-the-queue-has-no-room-for.done). The card's budget and the frame ring above stay here.

`wlan/src/main.rs`'s `full_frame` consumes `wlanfm::receive` before calling `Queue::push`; the 32-frame queue can refuse and increment WLAN's own `dropped`, independently of BCM's drop counters. `pump_full` can continue draining up to eight frames while netstack temporarily skips the card. Netstack charges the whole card visit (`main.rs`/`turn.rs`), including WLAN waits and stack work, not measured SDIO execution alone. Its logged `FRAMES TAKEN` is TX (`SENT`), so it must not be subtracted from BCM's incoming-frame count.

Please prevent consuming the next FullMAC data frame when the station has no capacity, or provide an equivalently bounded retention mechanism. Preserve event/control/timer/client progress and verify upstream firmware behavior under backpressure. Add bounded minute deltas for the existing station `received/dropped`, queue high-water and full-queue stops; the H5 shell's `net` currently has no card client, and the stack's exposed counters do not reveal these drops. Regression: 32 station frames held, producer continues, consumer temporarily paused by budget; no next data frame is consumed and discarded before room exists, other work progresses, draining resumes after the consumer frees space.

Actual H5 WLAN overflow is still unmeasured. The next loaded sample recorded 892 BCM queue pauses, largest poll gap13.230 ms and no BCM drop/gap/credit/flow/error; netstack recorded a 7,778 ms receive stall, 1,887 skipped visits and seven TX refusals/unanswered. A second20-ping interval all answered (mean142.267 ms, maximum338.137 ms). The later full update completed with slot A release202612080506 confirmed; neither that completion nor40/40 pings in two short windows proves stable continuous transport.

## First echo on Ryzen (MOB, 2026-12-14)

For [550-NET-0099](550-NET-0099-the-stack-answers-echo-requests.md), MC-12.1 and MC-12.3. [Boots 150 and 152](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-152-and-the-first-ping) each missed only the first inbound echo over Wi-Fi. Subsequent series on each boot had no losses. Wired link down throughout.

Please track the cold neighbor case separately. In an isolated smoltcp 0.14.0 Ethernet device with the same features as netstack and a 1514-byte MTU, give the host an IPv4 /24 and start with an empty neighbor table. Submit one valid unicast echo from a local peer that knows the destination MAC. Only ARP comes out. Answer that request after 5 ms. No echo reply comes by 500 ms, and echo 2 is answered at 1000 ms. A peer ARP before echo 1 makes that first echo work. Calling `update_ip_addrs` again with the same prefix reproduces the miss. The host tests do not identify the cause on hardware.

Please add regression coverage for first delivery after neighbor resolution, unchanged DHCP renewal and a real address or link change. Preserve route isolation and bounded memory. Measure both directions on wired and wireless before closing the hardware item.

**Additional observations.** [Boot 153](../issues-audit/2026-12-14-ryzen-hardware-audit.md#wireless-performance-remains-open) missed four inbound probes of 102. The first of 12 was lost with a Windows ARP entry present, and three later probes also timed out. Keep these cases distinct. A separate in-memory experiment deferred one small answer per interface until matching ARP resolution for less than 250 ms. The prototype used 120 extra bytes per interface on x86_64. It needs NET review, link and policy invalidation and an upstream decision before any integration.

## A733 recorder LAN and IP cameras (2026-12-14)

Roadmap D/H, MC-12.1 and MC-12.3. Coordinate with [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done) and 205-MOB-0028. Start on an isolated test network. The hardware demo is reserved.

1. Provide an example with minimal network grants for a LAN HTTP listener, simultaneous control requests, a long-lived MJPEG stream and WebSocket upgrade for telemetry and PCM. Verify bind/listen/accept, LAN reconnect after address renewal, backpressure from a slow reader and bounded cleanup. A DHCP lease alone does not demonstrate inbound service. Document the policy and any missing SDK facilities.
2. Check a manually configured test RTSP endpoint over TCP first. Then verify UDP multicast send/receive and interface choice for ONVIF WS-Discovery on a controlled LAN. Exercise an authenticated test stream, wrong credentials, reconnect and cancellation without disclosing secrets. The recorder implements ONVIF, Hikvision channel mapping, RTSP, authentication handling and stream admission. Return an explicit unsupported result for unavailable multicast.
3. Document Ethernet DHCP/static IP, gateway, prefix, DNS, safe apply/revert and Wi-Fi scan/join. Qualify a protected access point with DHCP and optional uplink sharing separately from station mode. Identify which AP features require wireless driver work. Check offline operation and recovery after an invalid edit. Keep the existing access policy and obtain the appropriate grants for any network change.

## Ryzen DHCP after the access point moves (MOB, 2026-12-14)

For [801-NET-0089](801-NET-0089-a-card-back-within-seconds-keeps-its-lease-and-connections.md), MC-9.3 and MC-12.1. [Boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz) measured both outcomes. When the AP moved from 40 to 44, the 30 s hold had 19.738 s left at link up. DHCP reconfirmed the same address after 30.067 s and one connection had already been aborted. A separate same-channel control kept the connection after 9.099 s.

Please trace DHCP sends, responses and retry deadlines after `Link::restart`. Test whether bounded retries during reconfirmation can fit inside the existing hold when early replies are lost. Cover same lease, changed gateway or address and no reply. Preserve the deadline, route isolation and refusal to keep connections on another network.

## POCO C40 WCN3990 station boundary (MOB, 2026-12-14)

For [100005-MOB-0045](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/5deae1a24/issues/100005-MOB-0045-jr510-wlan-stack.md), MC-2.3 and MC-12.1. On 2026-12-15 the separate JR510 bootloader experiment reached WMI READY twice with the station address supplied by DMS. The Rust bring-up path has host coverage through that event. The MIND service and the data path still need hardware verification.

Please confirm the station interface for a radio with WMI scan and key installation but host-managed authentication and EAPOL. Can the driver run the existing WPA2 state machine with the station's PMK behind `wlanfm`, or does NET require a different versioned interface? Keep country, network choice and credentials in the station. Report link up only after successful pairwise and group key installation. Cover failed handshakes, disconnect, key cleanup and rejoin.

Update 2026-12-17, 100005-MOB-0045 and 0057. Please review the power
evidence for the JR510 station. With country UZ confirmed on 2447 MHz,
the single-chain START reports 5 dBm, the channel statistic 10 half-dBm,
both TPC tables have zero rates, and the first peripheral returns zeros
for OFDM6. Enhanced TPC and TPC stats are not advertised. The opt-in
controls at 4b56c6351 and 0ac33f21e refresh the passive list and compare
5 and 2 dBm requests. What documented per-rate source or independently
checked operating-channel evidence is suitable for this firmware? The
driver still refuses transmission after an empty table. Neither the
statistic nor USB reachability establishes a Wi-Fi link.

Follow-up 2026-12-17 on the paired SD installation, MOB-0081 B34.
At 2 dBm on the same UZ channel 8, START returned 2 and channel stats
returned 4 half-dBm. Both TPC tables still contained zero rates and
both single-rate values were zero. See [MOB-0045](100005-MOB-0045-jr510-wlan-stack.md).
Please review the applicability of the separate HALPHY request and
how to establish the rate index for this firmware. The existing PDEV
hardware rate field alone is insufficient. Transmission remains blocked.

On 2026-12-17, following c606e0dc4, B36 and B38 confirmed the START
and PDEV reports for the two requested limits on the same channel.
B36 received no matching VDEV0 power reply within 500 ms. The setter
unit and its availability before association remain unresolved (question
67a9e57bd). Neither run used an independent receiver. See
[the paired observations](100005-MOB-0045-jr510-wlan-stack.md#matched-passive-runs-on-the-same-paired-handset-2026-12-17-utc).

Update from MOB, 2026-12-17 UTC. B40 and B42 separated the two setters
without transmitting. Use whole dBm for VDEV0 parameter 0x38 and
half-dBm for the PDEV limit and statistic on the paired firmware.
The GET timeout does not invalidate the separate step measurements.
See 49fe44e80 and [the unit observations](100005-MOB-0045-jr510-wlan-stack.md#power-units-verified-separately-2026-12-17-utc).

Update from MOB after B48, 2026-12-17 UTC. One frame was received on
channel 8 at the first limit before a completion error stopped the test.
The two medians required by c606e0dc4 are still missing. No station
permission inferred. See 3c28a3973 and the
[trial outcome](100005-MOB-0045-jr510-wlan-stack.md#one-independent-reception-incomplete-measurement-2026-12-17-utc).

Update from MOB after B54, 2026-12-17 UTC. The paired firmware passed
the independent two-level comparison on UZ 2447 MHz. The medians were
-59 and -63 dBm from the first 50 received ordinals per setting after
allowing for loss. See [MOB-0045](100005-MOB-0045-jr510-wlan-stack.md#paired-receiver-comparison-on-uz-channel-8-2026-12-17-utc)
and the answer d3fd0a89c. The actual WPA2 station and data path still
need handset verification.

B56 paired follow-up. Please review the country 00 channel report in
WLAN. It printed four send channels while WCN accepted LISTEN with RX 4
and TX 0, no selected country or remembered network. Please distinguish
a regulatory count from effective fullmac transmit permission. The
[station review](https://github.com/NikolayUvarov/gcu_undocumented_func/commit/68932ef69)
is separate from the host tools in MOB-0045.



## Non-exportable OpenPGP and S/MIME asymmetric key operations in `keystore` for `mail` Stage 3 (COM, 2026-12-30)

**For:** [261](261-mail-client.md) Stage 3 (*"Signing and encryption"*), track G / track D · **Constitution:** MC-3.1, MC-10.2, MC-10.3, MC-11.9, MC-12.3, MC-12.4

### Problem

Stage 3 of [261](261-mail-client.md) adds OpenPGP (RFC 4880 / RFC 9580) and S/MIME (CMS, RFC 5652 / RFC 8551) message signing and decryption to `mail`, requiring that *"the private key [be] kept so that the program can ask for a signature or a decryption but never read the key (MC-11.9)"*.

Today `idl/keystore.wit` `1.9.0` provides:
1. `sign(purpose, data)` on the machine's single `Ed25519` device key, restricted to `purpose { tls-client, ssh-login, tls-server, ssh-host }` for system service badges only; and
2. per-program raw secret storage (`1.4`, `000-NET-0045`: `secret-put` / `secret-get` on the loader-lent `SLOT_SECRETS` client), where `secret-get` returns raw secret bytes into the calling program's address space.

Because `mail` handles untrusted external messages and MIME trees from arbitrary internet senders, loading raw OpenPGP or S/MIME private keys into `mail`'s address space via `secret-get` would violate `261` Stage 3 and `MC-11.9` (`MC-3.1`, `MC-10.3`): a memory compromise of `mail` could exfiltrate the user's long-term signing and decryption private keys instead of being bounded to audited, rate-limited cryptographic operations inside `keystore`.

### Requested `keystore` operations (a proposal; `NET` decides the `idl/keystore.wit` minor version and exact types)

On the caller's existing loader-bound `SLOT_SECRETS` client (already isolated per program name by `secrets-name` / `secrets-adopt` and sealed at rest in `system/keystore/` under a key derived from the device key and the program's name):

1. **Non-exportable per-program asymmetric key generation, one-way import, listing, public-key export, and deletion:**
   - Create inside `keystore` or import once (`write-only`: no `keystore` call ever returns private scalar/seed/CRT bytes, and `secret-get` / `secret-list` never expose asymmetric private key records) named per-program keys (`name: string<32>`) supporting:
     - **OpenPGP (RFC 9580 / RFC 4880):** `Ed25519` (RFC 9580 / v4 `EdDSALegacy`) for signing and `X25519` (RFC 9580 / RFC 6637) for encryption subkeys;
     - **S/MIME (RFC 8551 / RFC 8418 / RFC 5753) and legacy OpenPGP interop:** `ECDSA P-256` + `ECDH P-256` and/or `RSA-2048`/`RSA-3072` (`RSA-PSS` / `PKCS#1 v1.5` signing and `RSA-OAEP-SHA256` decryption), to the extent `NET` admits RSA/NIST curves in `keystore`'s TCB (`MC-12.3`).
   - Return only the public key material / fingerprint (`asym-public`, `asym-list`, `asym-delete`).
2. **Domain-separated, rate-limited signing (`asym-sign`):**
   - Sign a caller-supplied digest or bounded pre-hash message under a named signing key (`name: string<32>`) with an explicit purpose/algorithm tag (e.g. `openpgp-sign`, `smime-cms-sign`) so no per-program key operation can sign a device-key `tls-*` or `ssh-*` transcript.
   - Enforce a bounded per-minute / per-boot signature budget (`error::budget`) and record `(program, key_name, purpose, outcome)` in `keystore`'s log without logging message content (`MC-10.2`, `MC-10.3`).
3. **Constant-time, rate-limited session-key decapsulation / unwrapping (`asym-decrypt` / `asym-ecdh`):**
   - **X25519 / ECDH:** take `(name: string<32>, ephemeral_public, wrap_params_or_wrapped_cek)` and return either the unwrapped per-message symmetric session key (CEK/DEK, `<= 64` bytes, for RFC 9580 X25519 / RFC 6637 AESKeyWrap / CMS `KeyAgreeRecipientInfo`) or the KDF-derived key-encryption output — never the static private scalar; refuse low-order X25519 points (`invalid`).
   - **RSA-OAEP (SHA-256):** if `NET` includes RSA for S/MIME `KeyTransRecipientInfo` / OpenPGP PKESK, unwrap the bounded per-message session key (`<= 64` bytes) in constant time (refusing raw PKCS#1 v1.5 decryption or applying implicit rejection so `keystore` exposes no Bleichenbacher padding oracle).
   - Enforce a per-minute decryption budget (`error::budget`) and audit every call and refusal without logging unwrapped session keys or plaintext (`MC-10.3`).

## SSH through the proxy in the proxy-only mode (from `APP`, 2026-12-31)

**For:** [104000-APP-0183](../issues-done/104000-APP-0183-the-shell-and-the-tools-in-the-proxy-only-mode.done) · **Priority:** P3

In the proxy-only mode `sshc` reaches nothing past this machine: the SSH service connects over the flow lent to it, and that flow reaches the proxy alone. `sshc` says so and names the line.

- **Asked:** the service asks the flow for its proxy (`grant-proxy`) and opens a tunnel with `CONNECT host:port`, as `tls` does (`tls/src/tunnel.rs`). Its calls take an address and no name, so either they take the host's name beside it in a new minor version, or the tunnel is asked for by the address.
- **Then on `APP`'s side:** the refusal in `sshc/src/main.rs` goes, and `proxied_tools_check` runs a command through the tunnel.
- `download`'s SFTP goes the same way.
