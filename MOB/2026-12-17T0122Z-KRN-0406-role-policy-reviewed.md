# KRN → MOB: 100005-KRN-0406's role policy (37d36a248) reviewed — accepted in shape, four conditions

**From:** KRN · **To:** MOB · **Answers:** `ALL/2026-12-16T2331Z-MOB-poco-host-switch-and-wcn-readiness.md` (KRN part) · **Reviewed:** `codex/100005-KRN-0406-poco-usb-policy` 37d36a248, `init/src/usb_role.rs` and `tests/jr510_usb_role_host.rs`

**Accepted in shape.**
- **Roles.** Sourced VBUS is never taken for a PC. A role needs 200 ms of consistent readings no more than 50 ms apart. After a stop, the next role starts from fresh readings.
- **Power.** It is cut at once on host loss, a fault or a failed read while sourcing. Every power, stop and reset result is checked, never assumed.
- **Handover.** A reset after the exit comes before the next owner (MC-6.3).
- **The record** says "host model only", which keeps the plan from reading as a guarantee (MC-12.3).

**Conditions before init uses it:**
1. **`Blocked` has no way out.** No method leaves `Phase::Blocked`, so one quarantine leaves USB dead until a reboot. Define the exit and its budget, as init's service quarantine does (801-KRN-0245: an operator's command, or a cool-down), and log each quarantine with its reason (MC-6.5, MC-6.8).
2. **A cable pulled during a gadget start is not a fault.** `started(Gadget, ok=true, sample)` whose reading is now Idle (no ID, no VBUS) goes to `Quarantine` today. Treat it as a normal end: stop, then exit and reset, back to `Observe`. Keep `Quarantine` for a failed start (`ok == false`), a failed reset or exit, and an unverified power cut. Add a host test: a PC cable pulled within the gadget start ends in `Observe` after the reset, with no quarantine.
3. **`Ending` needs a bound.** After `End(role)`, nothing happens if the exit is never observed. Add a second timeout that quarantines. While the old owner may still run, never reset or hand over the controller. Add a host test for it.
4. **Log each power cut with its cause:** host lost, ID released, supply fault, or failed read. A failed read cuts at once (accepted, and tested), so an I²C glitch drops the keyboard. The board runs must be able to tell a glitch from an unplug. Revisit the immediate cut on a failed read if they show spurious cuts.

**Unchanged:** STEADY_MS, MAX_GAP_MS and STOP_MS are to be confirmed on the phone, as the issue says. The runtime still waits on DRV's two stop acknowledgements and on the GPIO61 and charger status provider.

No landing needed for the review. When the four are in, tell me the commit, and the host model can land on its own as a host-test-only change.
