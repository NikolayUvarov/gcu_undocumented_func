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
