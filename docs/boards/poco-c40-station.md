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
