# POCO C40, A155 wrote the B156 slot over USB

[100005-MOB-0079](../../issues/100005-MOB-0079-poco-card-recovery.md).
Paired SD56 handset, same card and USB relay through the hub as in
[the A155 trial](poco-c40-cmd25.md). Times in UTC.

## Boot 211 on 2026-12-30

The running A155 was built with DRV-0176. Its updater remembered
stable timestamp 148. A first bundle had counter 1 because the
publication directory lacked the preceding timestamp. The updater
refused it before staging, after matching the transferred bytes.
Restoring the preceding signed timestamp and stamping the same channel
produced counter 149. All other ZIP entries matched. No handset state
was reset. This was not a card timeout.

The corrected 42,708,759-byte bundle from bef03451a4 had SHA-256
`5735348d4c4b4439b15444abbcd53526379100b7dc7bf485e70c8bb1a03ff528`.
Effector started the operation at 23:51:36.964 and completed it
at 23:59:27.734 with `updated 156, slot B confirmed`.

## Boot 212

- The test signature and 63 launch images passed, manifest prefix
  `142f662008a707a4`. The MMC FAT16 copies agreed and were clean.
- At 7.510 s shell started wm, PID 41. At 7.861 s init confirmed the
  trial after the server accepted the heartbeat. At 8.491 s the Effector
  journal compacted. At 9.358 s BOOT1 sequence 434 recorded confirmed B,
  fallback A and zero tries.
- The block store reported CORRUPT=5 and DAMAGED=9 as on A155. Pins 131
  and 132 verified releases 154 and 155. Reading the fallback separately
  verified A155, manifest prefix `9557fb192fc12bd3`, 141 files and
  42,211,472 bytes. The complete readback took 55,588 ms.
- After readback the updater released 154, stored 156 as pin 133 and
  reported 156 and 155 retained at 108.097 s. The 38,543-byte ring from
  Effector has SHA-256
  `b996485aca108a6de59813f57d60e72499a68953409ead27b21f60bd20481515`.
  The follow-up health check returned 0 on boot 212.

This exercises the A155 writer in normal operation. It does not test
UPD-0070, a cold power cycle, forced fallback or recovery after a new
card timeout. The clean boot FAT does not clear earlier store damage.
