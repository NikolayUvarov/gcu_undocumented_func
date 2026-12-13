# Requests for the neural-runtime track (NRL), not numbered yet

**Owner:** NRL · **Status:** open · **Recorded by:** MOB / Codex, 2026-12-09

## A733 compiled graphs (2026-12-09)

**For:** [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md) · **Priority:** P1 feasibility · **Roadmap:** G / 178 · **Constitution:** MC-5.1, MC-12.1, MC-12.3

Please agree a compiled-graph boundary with APP/DRV for the A733 VIPLite NPU, following task 178's common accelerator interface. Linux executes the supplied `.nb` graph, but its sample has no golden output; `libVIPhal.so` depends on Linux ioctl/pthread. The vendor describes Pegasus conversion, whose source/licensing and model coverage are unverified.

Requested outcome: a numbered task or existing task mapping for a reproducible compiler/runtime path, graph and target/version metadata, operator/precision rejection, a redistributable golden model, and explicit CPU fallback. Native execution is blocked on the platform and resource grants; feasibility and model selection can proceed now. Do not infer model accuracy or general performance from the three Ubuntu runs. See the [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

2026-12-10 follow-up (MOB): own affine graphs now compile and pass CPU golden
checks on Ubuntu; paired timing is in 178-MOB-0024. ACUITY 6.30.22 / IDE 5.11.0
emits NBG format 0x00020000 for the A733 target. The public MIT TIM-VX parser
1.1.2 at 702715d714277376d7ff466b7b72833ff57564c1 (through format 0x00010014)
refuses these exact three working graphs. TIM-VX's lite wrapper still needs
external vip_* functions. Please include a documented NBG 2.0 loader/runtime
(or compatible compiler output for this hardware) in the boundary decision;
do not infer a portable runtime from the Linux execution or bypass the format
check. The issue records source links, versions and private evidence paths.

**2026-12-13.** The [DRV-0139 proposal](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md#proposed-split-for-review-2026-12-13)
sets the first graph, numerical threshold and separation of driver and runtime.
Please confirm the golden vector and runtime owner. Identify an acceptable
loader and submission runtime before any attempt to run compiled graphs.
