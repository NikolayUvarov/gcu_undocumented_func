# POCO C40 external power bench

On 2026-12-16 the operator tested one enrolled Xiaomi frost with the BOE panel, SH366101 gauge, SC7A20 and USB to the host. The installed test card has confirmed B 27 and fallback A 26. Both use the bench shutdown protocol. See [100005-MOB-0072](../../issues/100005-MOB-0072-poco-power-off.md).

## Reproduction

1. Keep the enrolled phone's USB cable connected. On the running desktop hold Power for two seconds, release, select shutdown with the volume keys and tap Power. Confirm with a two to three second hold and release. A tap outside a menu controls the screen only.
2. Observe the phone, including the interval before USB would normally return. The stock firmware can light the logo before it hands control to the paired boot image. Check for the charge indicator, subsequent blanking and absence of a desktop. A black screen alone does not show whether the phone is electrically off.
3. Tap Power to show the gauge, then let the display blank. Remove the cable, wait and reconnect without pressing any key. A new logo and battery reading are evidence of a new start. Hold Power two seconds and release to request MIND. Power with Volume Down remains the independent route to stock fastboot.

## Observations

The original boot image, SHA-256 `c3bdafd6dfc71bd4f0b18997516d74845abb1678967cd608ac9d4bf2da2cfe66`, restarted the full desktop after shutdown on USB. Disabling the cable trigger during MIND did not suppress the wake. On release 25 with no USB, the panel remained dark for over 100 seconds. Connecting USB alone brought MIND back.

The paired test image from ecf7f8c7d, SHA-256 `95e20af1814c2ff57e92e7119ad52bbc7b12c43207d8c16d62245b11dac83660`, was written to boot_a using stock fastboot at 15:05:33 UTC. It left the card, logo and other boot partition in place. A normal reboot brought up B 27, wm and the wired agent. The ring showed PON 41, WARM 00, POFF 02 and SEQ 80 in hexadecimal. Private ring SHA-256 `9efb62af425f5e76a261a2257fbacce9c24cf5bde7c8f6f90bf7435c9d1b8da2`.

At 15:10:14 UTC the relay exited after the menu test with the cable attached. The camera saw the logo, the indicator with 69 percent at 15:10:29 and a dark screen by 15:10:56. The USB gadget did not enumerate in that interval. Private camera frame SHA-256 values are `b6f4b622c878bb670a8c3e5c7447470722acbfb84e0b018d6779b84dca59a31d` and `2567bfd3db1561f58a865d2794c983d099b1b04b143ea4411b56ef3129011f64`. The bolt indicates external power. Charge current and gauge accuracy have not been measured.

At 15:13:07 UTC the camera recorded 69 percent again after a short Power press. The operator waited for blanking and reconnected USB after a pause. The next frames showed a logo at 15:13:50, a battery with 69 percent at 15:14:01 and a dark screen at 15:14:10. The display was still dark at 15:14:45. No desktop or MIND USB session appeared. The logo alone does not identify a MIND session. These observations do not establish when power was removed from the SoC.

| UTC | Private camera frame SHA-256 |
| --- | --- |
| 15:13:07 | `a89749bd5a3c6349557a948aae53dec2ddfe71146fad692d127de98c8a6c1bcb` |
| 15:13:50 | `40aaa0410b09e3ac8b78e5c50985e55e694f92096f778b2d07e97b91d90d086d` |
| 15:14:01 | `01c1790f6378dbde3001edc609e2a7ca8d7f7d14a4f26350f15508811bfd673c` |
| 15:14:10 | `a0249409863a159e1c0b5c67958b6cd734e236d9d4781afe66cee99b46c13622` |

## Power key and battery runs

With USB still attached, the operator held Power for two to three seconds and released it from the charging screen. USB enumerated at 15:21:20 UTC. The desktop appeared and the agent returned a fresh log. It identified confirmed B 27 and PON 40, WARM 00, POFF 02, SEQ 80 in hex. These reasons describe the supply wake that preceded the intentional start. Private log SHA-256 `72676f969a88b6e438242764b0f4bd1ec181ccdac0dfc8812ebb4c73b3198f3e`.

| Power source | Action from the desktop | What the operator and camera saw |
| --- | --- | --- |
| USB | Menu shutdown | Logo, 69 percent, blank. A tap showed 69 percent again. |
| USB | Power held until blanking | Relay stopped at 15:23:05 UTC. Logo, 70 percent at 15:23:23, blank by 15:23:32. No new desktop before intentional Power. |
| Battery | Power held until blanking | Menu during the hold, then dark from 15:27:46 through 15:29:42. No intervening logo observed. |
| Battery | Menu shutdown | Intentional battery start reached wm. The operator confirmed both start and shutdown worked on the first try. Confirmation visible at 15:32:46, dark by 15:32:50 and still dark at 15:34:56. |

Private frame SHA-256 values for 15:23:23, 15:29:42 and 15:34:56 UTC are `0514e641fcef01badd9b1cc74fbf9afb5b344641c85d7fdcf475b0388a502a71`, `ec023975d892ff6ff0d54d20546af0d83a11ea2dfe3409b1c6a0d1bf99ca4600` and `afe9ae588b9d5bde1e48fc06fd4f0f9bd4cd1512adf1bc3cb3967a35b33a81a3`. Sampling does not establish electrical power draw or an absence of brief events between frames. The newer init implementation for 100005-KRN-0401 was not installed for these runs.

## Integration after round 243

The enrolled loader rebuilt from 6744b8d42 matched the installed image byte for byte. The Live USB input and touch ID commands were present in the ordinary Live binary and absent from the paired binary. A merge initially made the Live firmware switch populate the card installer list. The three staged transfer tests timed out. The fix in be51378a7 separates the two settings, rejects mixed modes before opening the USB lock, and adds two regression tests. Use fast-test e38413cec or a descendant for further bench transfers.

On each of be51378a7 and 6744b8d42, all 47 JR510 tools tests, 14 JR510 node tests, 9 boot ABI tests, 24 services tests and the local and USB SD tree checks passed. These checks ran on the two topic branches. The phone retained the installed B 27 build.

## Recovery

Use the paired private image for this handset only. Keep the original matching image and its hash on the bench. To recover, use stock fastboot, check the enrolled serial, product frost, unlocked state and current partition a before writing the matching boot_a. Leave the card and the other boot partition intact. No private image, identity, log or photo is distributed here.

## PMIC review, 2026-12-30

On the release 26 and 27 bench a change from e4 to a4 did not prevent
a cable start. The next boot read e4 again (see the logs in
[0072](../../issues/100005-MOB-0072-poco-power-off.md)). The paired loader
selects the charger screen. Following DRV review fa7ce12d4, the new service
leaves 0x880 intact and still requires Power wake enabled. An unwritable
cable mask cannot veto low-charge shutdown. The four timer bytes at 0x840,
0x841, 0x848 and 0x849 are observations only. They do not establish which
action wins if both timers run.

If either key is down at startup, the next released key sample from
pmic_keys prompts a fresh hardware check before arming Power alone.
No timer or recovery action is changed. A failed prepare reply to init
now causes a verified attempt to restore the previous PS_HOLD action.
The service logs the result and reads back 0x85a, 0x85b and 0x880 after
a hardware refusal or lost reply. A bus error may prevent restoration.
Repeat both power-off routes and the recovery chord on a corresponding
handset build before treating this as physical evidence.
