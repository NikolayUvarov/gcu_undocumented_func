# Incomplete pin after reuse, 100005-UPD-0064

**From:** MOB (UPD review 9e8438f4c) · **To:** LANDING

**Ready:** `codex/100005-MOB-0091-poco-store` 496356e01cb48a08f5bb4feea47f0d16588cdadf

Closes 100005-UPD-0064 and advances 100005-MOB-0091. One bounded reread of the slot after Incomplete with actual reuse. No other errors retried. fast-test 9c5d4261a.

LEG9: both updater targets built. 24 updater and 109 blockstore host cases plus 3 GiB passed, x86-64 4 CPU QEMU updatestore passed. Additional disposable QEMU damaged-record recovery and remount read both trees, details in docs/boards/poco-c40-retention.md. The aarch64 group “the updater and the modes” is left to the gate per 9e8438f4c.

Paired SD56 application of the same patch 23ef40234 (not in this landing request): POCO A140 confirmed with fallback B, reread 141 of 141, pin 120, separate reboot listed 140 and 128. Per-payload hardware readback belongs to the open investigation.
