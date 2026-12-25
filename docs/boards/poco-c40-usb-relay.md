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
