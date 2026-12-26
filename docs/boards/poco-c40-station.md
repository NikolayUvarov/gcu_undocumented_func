# POCO C40 Wi-Fi on the paired development card

[100005-MOB-0045](../../issues/100005-MOB-0045-jr510-wlan-stack.md)
tracks the driver work. The results below apply to one enrolled handset,
SD handoff 56, the UZ channel 8 profile and the identified signed slots.
The station branch and card are ahead of main. USB supplied power during
the pauses. Only the host relay stopped.

## B119 over Wi-Fi, 2026-12-22 UTC

The host stopped the relay before requesting one update of A118.
The new boot reported the USB network down at 0.311 s. The radio
accepted UZ at 12.711 s and confirmed the peer and both keys at
13.855 s. DHCP and the default route on card 2 followed at 24.661 s.
The server accepted the trial heartbeat at 25.503 s. At 27.326 s
BOOT1 sequence 332 confirmed B119, fallback A118, zero tries. The
server reported slot B confirmed. The host retrieved and checked the
boot ring over Wi-Fi before restoring the relay. Its SHA-256 is
`81e3a79fc8db56defc09d83fac66e21cc427dae040fb881a606f359a30a1628a`.

## A142 via USB, 2026-12-25 UTC

The [paired TLS trial](https://github.com/NikolayUvarov/gcu_undocumented_func/commit/709ef232484f7ed000547ff6ab65e9de51abcea8)
confirmed BOOT0 sequence 401 with B141 as fallback. Stop the host relay,
check a fresh heartbeat and the card 2 route, request three rings, then
restore USB and request two more. Check the same boot, each log prefix,
and one accepted result per operation with the expected length.
Three pauses delivered nine wireless and six restored USB results.
Card 2 became default at 83.600, 232.119 and 372.619 s. Card 0 took
over at 160.885, 305.345 and 474.881 s. A heartbeat receive deadline
at 392.726 s did not prevent log delivery.

The third pause's second USB ring spans boot through 509.824 s, 71,984 bytes,
SHA-256 `f3b9f2c46422b265cc2e6d244dfecc02346e3e43839906cbda3ca3ebd5d4dcd7`.
The subsequent USB ring at 872.965 s includes the acceptance of
the preceding result. Its SHA-256 is
`29badd645e33bb0d03ef076367d9cfe2894e2403053e7dc1347be9f156a94301`.
See the [test branch observations](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/de96b1d9f25e104d716d80843d5e8e49d6f2825b/docs/boards/poco-c40-wifi.md#b141-and-a142-on-sd56-paired-tls-handovers-2026-12-25-utc).
This test did not interrupt the AP or physically remove the cable.
A wireless update of B119 does not establish that path on A142.

## A142 source checks and agent journal failure, 2026-12-26 UTC

The host operator at 057fd1fda replayed B119's Wi-Fi trial, the USB
trial boots of B141 and A142 and all 24 before, wireless and restored
snapshots of their four relay pauses. Each snapshot passed for its
observed route and failed for the opposite one. These are replays.

| UTC | Same handset, A142, relay running |
|---|---|
| 09:46:59 | Effector returned a 353,005 byte ring spanning 23703.781–53014.669 s. Boot ID present, initial slot and route data gone. SHA-256 `b6abb8e78f1ebefe7295697b66b8ae3d3c2cf10349d27b1b6075703d561b5a33`. |
| 09:52:10 and 09:52:37 | Two preflight ring requests failed with `io`, then `journal`. Neither produced an artifact. The endpoint was online and ready. |
| 09:53:42 | A separate `health_check` returned unhealthy, exit 1, `journal`, step `REWRITE: Replace(OpenNew, Io)`. The SHA-256 of the result as sorted compact JSON with ASCII escapes was `27a98562d3c135cccad560c45b3d7be3550144ca1daed4c856d86b035df4c845`. |
| 09:55:46 | Owner-enabled `exec reboot` completed. The boot ID changed. The typed reboot was not tested during this failure. |
| 09:57:37 | Health succeeded. A fresh USB preflight for A to 143 accepted confirmed A142, remote update and card 0. Both radio keys and a card 2 address were logged. No upload or install. Ring through 67.571 s, SHA-256 `3c77c28513e8447995c594515aec2854ba9ca88eb701c7bdffa84b4b52211783`. |

In the paired agent at 709ef2324, `JournalFiles::write_new` in
`effector/src/main.rs` opens `journal.new` before removing the old journal.
This identifies the failed operation. The cause of the I/O error is unknown.
The separate block store reported 3,826 blocks, 261,446 of 262,144 sectors,
CORRUPT=5 and DAMAGED=9. The last two counters match the previous
[observations](poco-c40-retention.md). No scrub or pin removal was performed.
Reported to EFF and STO as 06163d102 and 3e26eb601 on internal-dev-messages.
