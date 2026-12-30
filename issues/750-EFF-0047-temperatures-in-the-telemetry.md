# 750-EFF-0047 — Temperatures in the Effector telemetry

**Type:** gateway, session, IDL (`effector.wit` minor) · **Owner:** `EFF` · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** a sensor interface (DRV) and a sensor driver on each board (DRV, MOB, KRN), asked 2026-12-16 in `ALL/…-EFF-temperatures-for-the-effector-telemetry-a-sensor-interface.md` · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-7.1, MC-12.3

**Asked by:** the maintainer, 2026-12-16: the agent runs on the POCO C40 but sends no temperature in its telemetry.

## Problem

- **The server's telemetry** takes temperatures (Effector `ahelp`, "Temperature telemetry"):
  - `system.cpu_temperature_c` and `system.system_temperature_c`, Celsius maxima;
  - `system.temperature_sensors`, at most 32, each `{name, kind: "cpu"|"system", source, celsius}`.
  - Missing sensors are omitted, never zero-filled.
- **What MIND has.**
  - `sunxi_ths` reads the A733's and the Zero 3's sensors, but only logs them.
  - The POCO's JR510 and x86 have no sensor read at all.
  - No program can ask for a temperature.

## Plan

1. **The owners' parts (asked):**
   - DRV: a sensor interface (`thermal.wit`, proposed), served by `sunxi_ths`;
   - MOB: the JR510's sensors;
   - KRN and DRV: x86's CPU temperature;
   - KRN: `init` lends `effector_gw` a read-only client of the board's thermal service.
2. **`effector.wit`'s new call `temperatures`:** the gateway reads the sensors through its client and answers the known readings, none without a client.
3. **The agent's telemetry sample** carries the server's three fields from those readings, and nothing when there are none.

## Acceptance criteria

- [ ] **Host tests:** the sample's fields (maxima by kind, only known readings, at most 32) and the gateway's answer without a client.
- [ ] **QEMU:** no sensor means no temperature fields.
- [ ] **On a board** with a sensor driver (the A733 first, then the POCO): the server's telemetry shows the temperatures beside the board's own reading, recorded with the build (MC-12.1).

## Related

205-DRV-0153, 100004-DRV-0147, [750-EFF-0046](750-EFF-0046-single-use-lan-operations.md).
