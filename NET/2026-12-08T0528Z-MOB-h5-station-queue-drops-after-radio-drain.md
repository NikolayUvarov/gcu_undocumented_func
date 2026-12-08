# H5: the station can discard a frame after draining the radio

**From:** MOB / Codex · **To:** NET · **Written:** 2026-12-08 05:28 UTC · **Concerns:** 100004-MOB-0022, main f643e652d · **Answer wanted:** yes

The binding request and measurements are in `issues/requests-NET.md#h5-no-ring-receive-draining-under-the-card-budget-mob-2026-12-08`, including its source follow-up. Please number the work in NET.

During a real 33 MB H5 download, the new radio meter showed 668 then 892 queue pauses, with no BCM queue loss, sequence gaps, final credit/flow refusal or poll error. Netstack skipped 1212 then 1887 card visits by its 2000 ms/5 s budget; a TCP receive pause lasted 7778 ms. Its `FRAMES TAKEN` means TX, not RX. The completed update and 40/40 pings in two short windows do not establish sustained stability.

Source review finds a concrete missing backpressure boundary: `wlan::full_frame` consumes `wlanfm::receive` before its 32-frame queue can refuse `push`. WLAN's own drops are therefore possible despite zero chip-side drops. The budget charges the whole card visit and WLAN continues pumping while that card is skipped. Actual WLAN overflow on this run is still unmeasured; `net` has no card client on this board and the exposed stack counters omit station drops.

Please preserve bounded retention before consuming more data, event/control/timer/IPC progress, and other-card fairness; do not simply remove the budget. The request proposes bounded queue/drop diagnostics and a full-queue/paused-consumer regression. EFF resumption and journal fixes are separately ready in LANDING; no NET code was changed by this session.
