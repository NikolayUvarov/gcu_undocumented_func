# Requests for the neural-runtime track (NRL), not numbered yet

**Owner:** NRL · **Status:** open · **Recorded by:** MOB / Codex, 2026-12-09

## A733 compiled graphs (2026-12-09)

**For:** [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md) · **Priority:** P1 feasibility · **Roadmap:** G / 178 · **Constitution:** MC-5.1, MC-12.1, MC-12.3

Please agree a compiled-graph boundary with APP/DRV for the A733 VIPLite NPU, following task 178's common accelerator interface. Linux executes the supplied `.nb` graph, but its sample has no golden output; `libVIPhal.so` depends on Linux ioctl/pthread. The vendor describes Pegasus conversion, whose source/licensing and model coverage are unverified.

Requested outcome: a numbered task or existing task mapping for a reproducible compiler/runtime path, graph and target/version metadata, operator/precision rejection, a redistributable golden model, and explicit CPU fallback. Native execution is blocked on the platform and resource grants; feasibility and model selection can proceed now. Do not infer model accuracy or general performance from the three Ubuntu runs. See the [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).
