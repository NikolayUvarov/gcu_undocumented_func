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
