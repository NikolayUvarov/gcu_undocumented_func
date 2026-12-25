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
Repeat the USB receipt check after that marker rolls out.

On this card a separate reboot is still governed by the local policy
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
