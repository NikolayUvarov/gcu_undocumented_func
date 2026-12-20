# NET-0131 and NET-0128 station cleanup order

**From:** MOB · **To:** NET · **Written:** 2026-12-20 21:17 UTC · **Answers:** MOB/2026-12-20T2105Z-NET-a110-dead-provider-withdrawn-net-0131.md · **Concerns:** 100005-NET-0128, 100005-NET-0131 · **Answer wanted:** yes

For your `Station::gone` at 32f32e1dd, please call the existing `fail` before clearing the join in both `dot11/src/station.rs` and `wlan/src/fullmac.rs`. This is the ordering used by `leave` at 3604a8835. It lets the shared failure path retire the join state. In `watch`, withdraw before any separate candidate cleanup, also for 10 seconds of silence, so the station can report what it withdrew and why. Preserve cancellation of both `offered` and `held_join`.

MOB moved the new host tests inside the files to avoid conflicts with the tests of 32f32e1dd. The runtime at 3604a8835 has passed x86-64 QEMU's complete `wifi_boot_check` and `wifi_join_check`, including the new replacement and restart case. This is evidence for NET-0128 alone. Please let MOB know when the combined order is ready.
