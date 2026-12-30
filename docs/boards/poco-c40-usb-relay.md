# POCO C40 USB relay on LEG9

On 2026-12-19 the USB supervisor at 23d017148 exhausted its five
starts during ordinary A/B upgrades on the enrolled frost handset.
A host restart of the helper was needed for A65. The relay executable
in [usb-net.c](../../tools/jr510_uboot/usb-net.c) can return zero on
hangup or EOF. Exit status alone cannot distinguish repeated short
disconnects from a sustained attachment.

[100005-MOB-0084](../../issues-done/100005-MOB-0084-poco-relay-reboots.done)
changed the [supervisor](../../tools/jr510_uboot/sd_relay.py) at
343788627. A zero exit after 60 seconds or longer resets the count of
consecutive short or failed runs. This timer measures the local process.
It gives no assurance that a server heartbeat succeeded. The USB identity
and WSL bus checks, long absence stop and fixed session deadline remain.
Keep one supervisor for the paired session. After a long absence check
the bus address and device again before restarting.

## Physical check

The host helper was replaced after the POCO confirmed signed A69,
BOOT0 sequence 185. Detaching only the paired WSL mapping caused a
link-down event at 151.182 s of uptime, route loss at 151.514 s, USB
link up at 155.105 s and default route on card 0 at 155.524 s. The
same supervisor started the relay a second time. A new server log
request succeeded on the same boot. No physical unplug or slot switch
was involved in this check. SHA-256 of the private ring is
`bb05c724413e41d4b23572cab555c5f5cd16a61e12bfdfd6af33cd4d954105a0`. The raw log includes hardware identifiers.

The [host tests](../../tools/jr510_uboot/test_sd_relay.py) model eight
clean launches on changing tty names, backoff on short exits including
status zero, five consecutive failures and a fixed session deadline.
Only one reconnect has been observed with the revised helper on hardware.

## Windows COM path on LEG9, 2026-12-22 UTC

The Windows bridge is a separate transport from the Linux tty path.
The workstation log of the previous local helper ended at
`subprocess.TimeoutExpired` for `usbipd.exe state` after 10 seconds.
There was no running user unit at inspection. The paired Windows
device was still present. A new supervisor restored server contact.
The log cannot date the loss of Wi-Fi or explain the timeout.

At 5a3098917 [windows_relay.py](../../tools/jr510_uboot/windows_relay.py)
uses the same filter as the tty path over a connected Unix socket pair.
[Windows](../../tools/jr510_uboot/windows_acm.ps1) checks the exact
device instance and resolves the current COM name before each open.
Keep the serial outside Git. Run one supervisor under the existing
user lock. No Windows driver change or WSL attachment is necessary.
See the [operator instructions](../../tools/jr510_uboot/README.md#keep-the-cable-connected-across-a-poco-update).

The 16 Python cases in test_windows_relay and test_sd_relay passed,
including simulated transient timeouts, prolonged failure, port
conflict, process cleanup and the Linux reconnect limit. The host
filter test and checks with a pipe-free local socket pair passed
with libslirp 4.7. A datagram socket and a non-socket were rejected.
An initial workstation harness used the socketpair tuple as a context
manager. Both endpoints now have individual lifetimes, exercised by
the bridge test.

On the paired POCO the deliberate switch to the new supervisor
dropped the USB link at 129241.332 seconds of uptime. The default
route became NONE at 129241.352 s. USB came up at 129243.650 s
and card 0 was default at 129244.370 s. A fresh Effector request
returned a ring through 129256.596 s with SHA-256
`5dc1d8f9059f8fa452ef4132324331e5d790893ec1ce851170b0d5d05438c009`.
The ring had no early boot record. No slot version can be inferred
from this ring. There was no usable Wi-Fi fallback during the gap.
A real Windows inventory timeout has not been induced on the phone.

## A122 and the live boot marker, 2026-12-23 UTC

On the enrolled SD56 handset the agent logged its native 1.6 boot ID at
8.876 s (trial ring SHA-256
`eae9649580e7f5bd219417b4e6b58e158766e900517e7bac22ae9c4cc01c6e61`).
After 28 hours the server still reported the same ID, but the 2,048-line
ring from 77104.621 to 102272.885 s contained no such entry (SHA-256
`009e4aedf2e1cced54837026ca9e4ae62d5fe5693be27ec1a1faa99cf9999c69`).
It did contain a USB link up and a default route on card 0 at 102203.032 s.
The read-only operator check for a previous trial requires the ID in both
rings. It cannot infer the live ID from those cable events. Restarted
agents on B115 had repeated the ID at startup. That observation does not
cover uninterrupted A122.

The change for MOB-0087 emits the same native marker on a ring request.
It means only that the agent handled that request. The gateway may still
deny collection.

### POCO B123 ring requests (2026-12-23 UTC)

The standalone EFF change f740b7bca built for aarch64 and x86_64. The
host checks passed (24 wire, 26 gateway, 16 policy, 26 session).
The paired SD56 port d80d5ac7b passed 23 wire cases. On the enrolled
card after B123 was confirmed, the ring at USB recovery (SHA-256
`53d0aaa847f8fff20d57449f7b723c87b853fd99479f26352153f886d2218aee`)
contained one boot identity at 8.821, 63.592, 115.609, 164.098 and
324.455 s. The 164.098 s request reached the agent over Wi-Fi, but its
result did not reach the operator in time. A marker is evidence of
handling a request only. The original marker was still present.
The later [B135 check](#poco-b135-after-ring-rollover-2026-12-25-utc) covers rollover on the same card.

On B123 a separate reboot was governed by the local policy
on the data volume. At 19:03 UTC the endpoint reported ready, with no
pending trial and no standalone reboot permission. A confirmed update
does not change that choice. See the [local command](../../tools/jr510_uboot/README.md)
and the initial-card option `--allow-reboot`.

### B129 retry bound (2026-12-24)

With the cable attached and only the Windows relay paused for 95 s,
the SD56 POCO used card 2 throughout [360,420) s of uptime. In that
minute on B129 (42b0ed653), WCN reported 3,212 busy replies, 28 within
the same millisecond as the preceding one. Thus at most 0.872% of
those replies could be avoided by suppressing repeat offers in that
millisecond on the recorded trace. This does not measure CPU savings.
There were 82 completed posts (32 ACK, 50 no ACK), mean 160.293 ms,
maximum 347.041 ms and zero unanswered stack calls. Two A130 trials
lost a transmit completion before a full wireless minute elapsed.

[Trial conditions and private log hashes at 1eb287b12](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/1eb287b12/docs/boards/poco-c40-wifi.md#b129-paired-timing-baseline-2026-12-24-utc).
Full B129 log SHA-256
`3fb7d07fa5fa5df1bfcd11009125bf00e2b9af11199ef1845d34c0c2898ade23`.

## USB priority after 30 hours on B135 (2026-12-25 UTC)

SD56 B135 (75d60a9ea) confirmed with fallback A134. The enrolled device
remained on the same boot as the saved confirmation. The USB relay alone
stopped. At uptime 110793.553 s USB reported link down. At 110793.783 s
the default became card 2. With the relay stopped, a fresh heartbeat and
a complete 338420-byte ring arrived. The server accepted that log at
110828.729 s, after a 10239 ms TCP read gap.

USB link up was at 110834.204 s and the DHCP default returned to card 0
at 110834.931 s. A 336995-byte ring was accepted at 110868.586 s after
another 16278 ms read gap. In the minute ending near 110880 s the stack
counted 19 frames taken on card 0 and 730 on card 2. Card 2 was still
taking 136 frames in minute 1857. Card 0 took 144 in the next minute
against four for card 2. These are interface totals, not per-flow counts.
The default alone cannot establish that an upload used USB.

In that revision netstack::begin selects the interface at TCP open
(netstack/src/main.rs:1182), and Agent::connect_until reuses a cached
connection (effector/src/main.rs:448). Neither changes the interface of
an established socket. The paired build for 100005-MOB-0088 samples
socket.wit cards at request boundaries with both MIND_POCO_USB_NET=1 and
MIND_POCO_WCN_STATION=1 on AArch64 and no MIND_POCO_SCAN_BENCH. A single
usable new default retires the idle connection before the next request.
A failed lookup preserves it. Renewing a connection does not prove which
route the new socket took. Check actual relay traffic during the exchange.
B135 predates this change.

Private Effector ring SHA-256 values, in order

- Before pause `abbe3d14edc24e130df6b83764b750c2b8b669e23b412e0dab401fd947bced49`
- Relay stopped `b64dd0babc11cfe839195790c67f307d89736ccd33314e9ab359aa1edc1da084`
- New default `977d98f9fbaa2980937031bf99c0ea9fd2e7bf924e453b83bdecfd286e32f640`
- Follow-up `cbf36c7dd326a26676c121b20f01e67ecadf93dc54425e679c98efef9abd3200`

## SD56 A136 return to the cable (2026-12-25 UTC)

A136 (2fa84de3b on 75d60a9ea) changed the agent, init carrying
the build identity and the two manifest files. The kernel and Wi-Fi
service matched B135 byte for byte. Agent patch ID 86bb1175ad8272fdb2684888bfb89f78f21e45e7
matches the three files from 7d45d9d2d. The release was packed twice,
SHA-256 `42d3803b4847d2fead85726e7434b94d9219922a49b1f04eab6b7b109b755d0d`.
There were 178 Effector host tests on SD56 and 182 on the separate
integration branch. Nine modified payloads with recomputed ZIP CRCs
were refused. In AAVMF an unconfirmed A and an altered agent both
returned to B. These rollback cases used an emulated disk.

A first attempt failed on B135 with an unhealthy journal. After the
recovery described in 7cdaa17a4, the same signed release installed via
USB. The first accepted heartbeat was three seconds after ready.
BOOT0 sequence 383 confirmed A with B as fallback. Wi-Fi keys were
confirmed at 17.631 s. The trial ring SHA-256 was
`26f3945275633420ed9a7732d0461572aa7fb2312c16ef2506e4de71882e093b`.

With the cable in place, stop only the Windows relay and collect
three rings, then restart that relay and collect twice more. Check
the same boot ID and that each new ring extends the previous one.
Check the relay process identity and the change in its Linux
`/proc/PID/io` rchar and wchar across each operation. These counters
include framing and other agent traffic. Times include the Effector
queue, transfer and retrieval on LEG9.

| Relay | Log bytes | Seconds | Relay reads / writes in bytes |
|---|---:|---:|---:|
| Before pause | 33691 | 10.740 | 66748 / 14083 |
| Stopped | 36761 | 15.559 | absent |
| Stopped | 39584 | 33.725 | absent |
| Stopped | 41883 | 10.833 | absent |
| Restored | 44859 | 11.291 | 84216 / 21099 |
| Still on | 45602 | 15.156 | 87161 / 16554 |

The default changed to card 2 at 77.424 s. The agent retired idle
TLS at 77.706 s. The default returned to card 0 at 186.722 s and
the renewal marker followed at 187.391 s. The server verified both
post-return artifacts while the local relay carried the exchanges.
The final cumulative ring SHA-256 was
`182de550d3376ccde6b23529ef2fb89d54321f6e5bc448e8cf00a32eb91c17ea`.
The last radio sample had 44 data completions without ACK out of
256. TCP logged receive gaps of 8362 and 5001 ms. A short trial of
relay withdrawal does not establish physical connector behavior or
sustained Wi-Fi throughput.

## B135 journal failure during installation (2026-12-25 UTC)

On SD56 B135 after 112884 seconds of uptime, the first A136 operation
failed with `io`. The following ring request failed with `journal`.
The endpoint remained available. The health command reported 30
services and empty parentheses for the journal step. With the local
reboot grant on, native reboot returned `journal`. The gateway
accepted the explicit exec reboot. Confirmed B135 started again,
removed the incomplete MIND/A/INSTALL, and returned a fresh ring.
The block store printed the same 3281 blocks and CORRUPT=5 DAMAGED=9
as on the earlier B135 boot. The counters concern the separate store,
not a diagnosis of the journal's filesystem. The identical signed
release later installed and confirmed A136. The cause of the first
I/O error remains unknown.

Private evidence SHA-256 on LEG9

- Failed operation `680c255a825c99d1371aa7a374aa0071a025cee55c7847fb1e01ec1a3a9c4bee`
- Health reply `246503a131d1a63b858535fd334fce4034f5fedaecc76c3490d18daf31fa0417`
- Recovered B135 ring `94ddc7485279d9edc493a33cc328bc6b8d16479c6f4d23169992c2472f381dfb`

The SD56 agent reduces a runtime journal rewrite to a boolean.
This loses the failure detail on that path. A full history can reach
the rewrite path when an expired, acknowledged record is evicted.
52f4ea627 preserves the failed replacement step and file error.
On LEG9 the faulting adapter exercised open, write, short write,
flush, removal and promotion with 64 records. In each case admission
stopped and restart recovered the intact old or new history.
The adapter does not identify which step failed on the phone.

### POCO B135 after ring rollover (2026-12-25 UTC)

On the enrolled SD56 phone the B135 agent (75d60a9ea) used the same
ring marker and validation as f740b7bca. Keep the server receipt for
the confirmed trial. Compare its ring with a new USB collection using
`tools/jr510_uboot/effector_update.py` at 9df70df04, function
`check_usb_continuity`, source B, requested version 136.

| B135 collection | First and last uptime (s) | ID records | SHA-256 |
|---|---|---:|---|
| Confirmed trial | 0.035 to 44.799 | 2 | `524d1e28507e52cd95dd6405fb1dfa8d395c313ca5c75b7a215c41c99673cd46` |
| Live | 90661.656 to 112484.913 | 6 | `4f55c9ecb7ab9a53287f27eefe1d6057c82bfbc938751aeff4d6e17d9e2256ee` |
| Before first A136 submission | 90801.607 to 112550.905 | 7 | `835bcf4d380c5b749dfa1a622a912a14bb9abdf2b3010bb24c3f22caa1a8635f` |

Both live rings contained 2,048 entries. The first two ID records
(8.364 and 44.798 s) and the trial record had rolled out. Both checks
matched the same boot and a fresh USB link followed by card 0 as the
default. With in-memory copies of the last pair the check refused a
changed live ID, a pending trial, default card 2 and a subsequent
card 0 link loss, each in isolation. All 20 operator tests passed
(`python3 -B -m unittest test_effector_update` from the tool directory).
The first installation subsequently failed with an I/O error. The
receipt check establishes continuity only. A136 was installed after
a separate B135 restart and fresh checks.

### Paired ACK diagnostics on A138 (2026-12-25 UTC)

The test agent on the POCO C40 (SD56 34fc4ddac, agent 8b69b6e2c,
paired equivalent of 422977b25) separates receive deadline and send
TLS timeout. In three relay pauses on the same boot, nine new Wi-Fi
log results each had one acceptance. The following two collections
on USB in each cycle also succeeded. From the default changing to USB
to the next pinned connection took 1.001, 1.182 and 0.505 s.
Host relay read deltas during the six collections were 93,627 and
81,164, 94,082 and 102,406, 129,168 and 120,643 bytes.

One 37,630-byte collection completed locally at uptime 87.007 s.
The agent logged Send TlsTimeout at 92.380 s before the ACK POST
failed. The stack reported 8,192 bytes queued at 92.824 s after
5,004 ms without acknowledgement. The next pinned connection at
95.123 s led to acceptance at 103.489 s. Five Receive Deadline
failures accompanied telemetry or heartbeat posts. In that agent
the TLS service uses a 5,000 ms send limit. Changing only the
agent's outer deadline would leave that limit in place.

Source on LEG9 is the 564.852 s cumulative ring, SHA-256
`9634261f84986560124563ced056807d6ea023c3dbd82b5b82adb6842d336088`.
No physical unplug, AP disappearance, recovery from an actual
power loss or update over Wi-Fi was tested. Earlier generic errors
on B137 cannot be attributed to a specific transport phase.

## Journal failure on A152, 2026-12-30

POCO C40, SD56, renewed 16 GB card, USB Ethernet, slot A version
152 (23bb5bca5), boot 203. Effector operations in Tashkent time,
with the first 14 SHA-256 digits of the locally saved JSON results:

- 14:12:18, B153 package delivery ended `io` (1adceb5d5cef90).
  Health repeatedly returned `RECOVERY/Io`. Ring collection failed.
- 14:14:31, reboot enabled, no trial reported, native reboot failed
  with `journal` (36c09b409366d5).
- 14:15:32, the allowed gateway reboot returned completed
  (04b5ba3359fc73). The endpoint briefly disappeared. At 14:17
  Windows still gave 13:06:37 for the last USB arrival, and at
  14:19 the boot ID was still 203. The new boot was not observed.

At 23bb5bca5, effector/src/main.rs unjournaled accepts the exact
exec reboot and health commands. The gateway acknowledges before
asking init after a delay. [The preserved boot log](poco-c40-recovery.md#boot-203-in-the-reader)
later showed that `init` refused the delayed request. Check the actual
boot, active slot, volume and journal before retrying delivery.

### A152 without a USB data connection, 2026-12-30

After the [card repair](poco-c40-recovery.md#a152-handset-reboot-2026-12-30)
the same owner policy admitted the native reboot twice. The receipts
name both boot IDs. All times in this section are Tashkent local time.
Boot 204 advanced to 205, then 205 advanced to 206. A USB power cable
alone does not establish a data link. The host saw no paired ACM
device and the guest used card 2.

The 98,110-byte log of boot 205 covered the first 12 complete radio
minutes. Sum the four columns in each W8 LENGTH row by minute, using
the Ethernet frame length from `wcn_wifi/src/station_service.rs` and
the inclusive bounds in `station_events.rs`. Each minute 0 through
11 occurs once. The counts are transmissions, including retries.

| Frame bytes | ACK | No ACK |
| --- | ---: | ---: |
| 0 to 128 | 484 | 75 |
| 129 to 512 | 323 | 40 |
| 513 to 1200 | 274 | 76 |
| Over 1200 | 229 | 51 |

Card 2 reported 211 TCP repeats in those minutes. The capture includes
14 Effector receive deadlines and two ACK transport failures. It
cannot locate every delay or establish a suitable MTU. A later log
request started at 23:26:08 and expired at 23:28:08. The smaller
health check completed with exit 0 at 23:29:22. No new release was
submitted during that failed preflight.

The native reboot requested at 23:29:27 completed at 23:30:49.
The local receipt SHA-256 was
`22104cd5adabe8968f01a8e7a13784d9b819b433b32448d936ef148f07bb0dde`.
Boot 206 returned a 35,147-byte log with clean FAT copies at 0.351 s
and confirmed A152 at 6.059 s. Log SHA-256
`4a1d0551743dca144b03846070bcf7f04682be265875a213080a2ab9da814a69`.
The first minute had 88 acknowledged frames and five missing ACKs.
Do not infer a lasting radio fix from this shorter capture.
