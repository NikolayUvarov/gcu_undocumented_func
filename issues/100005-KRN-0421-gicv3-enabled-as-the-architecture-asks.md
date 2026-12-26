# 100005-KRN-0421 — GICv3 enabled as the architecture asks: affinity routing set with the distributor off, each RWP and the redistributor's wake bounded and read back

**Type:** kernel, aarch64 · **Owner:** `KRN` (made by `MOB` on its nitrogen branch, KRN reviews) · **Priority:** P1 · **Status:** reviewed, awaiting the gate (2026-12-25) · **Blocked by:** landing gate · **Roadmap:** H / 100005 · **Constitution:** MC-1.2, MC-12.1, MC-12.3

**Asked by:** MOB, `PRT/2026-12-20T0749Z-MOB-nitrogen-gic-timer-and-kernel-tree.md`, for 100005-MOB-0083 · **Recorded:** 2026-12-20, by the kernel session

## Problem

`interrupts::init` and `load` (`kernel/src/arch/aarch64/interrupts.rs`) do several things on a GICv3 that hold on QEMU and the A733, but which the architecture does not promise. On nitrogen, ABL leaves `GICD_CTLR` with bits 31, 4 and 1:0 clear in the non-secure view (boot 46), and a lone enable of INTID 19 failed its readback (boot 45).
1. **One write enables everything.** `GICD_CTLR` gets `ARE_NS | EnableGrp1A` in one write. The GIC specification asks for the group enables to be clear when affinity routing changes, and for `RWP` to clear after each write. Nothing waits on `RWP`, and nothing reads back that `ARE_NS` took.
2. **An unbounded wake.** The redistributor's wake spins on `ChildrenAsleep` without a bound.
3. **No readback of the enable.** `ISENABLER0` is written for the timer's PPI and the SGIs, and the result is never read back.

If any of these does not take on a phone, the tick never comes and the kernel hangs with nothing said.

## Plan

1. **The distributor:**
   - write `GICD_CTLR` = 0 and wait for `RWP`;
   - write `ARE_NS` and wait for `RWP`, then read `ARE_NS` back;
   - then the SPIs' configuration, then the group enable, and wait for `RWP` again.
   - Each wait is bounded by `CNTVCT`, at about 10 ms.
   - If `ARE_NS` does not read back set, the kernel says so in a line and stops. It does not run without a tick.
2. **The redistributor:**
   - `ProcessorSleep` off, then `ChildrenAsleep` bounded the same way;
   - the timer's and the SGIs' enables read back from `ISENABLER0`.
   - Each failure says which register and value, in a line.
3. **The budget** is recounted in a commit of its own, with the reason (MC-1.2).

## Acceptance criteria

- [ ] QEMU `virt` with GICv3 and the A733's QEMU stand-ins are unchanged: the usual suites, GICv2 with GICv2m untouched.
- [x] A test kernel whose `RWP` never clears says which wait ran out and stops.
- [x] **On nitrogen,** with 100005-KRN-0420's milestone kernel: the tick is seen, or the line that names the failure is shown by its timed return. Only for that phone and build (MC-12.1).

## RAM trial progress, 2026-12-22 UTC

The distributor keeps ARE_NS if already set and disables groups before changing routing. Each wait is bounded at 10 ms. QEMU acknowledged PPI 27. A forced RWP timeout stopped normal progress and the timed failure variant returned at 30.24 s. The separate budget recount is f928d0f4e. A733 regressions and physical PPI 19 remain unverified.

See the [configuration, results and negative tests](../docs/boards/xiaomi-mi-max3.md#ram-only-loader-and-first-kernel-test-2026-12-22-utc) at 085f09c2a.

## Related

[100005-KRN-0420](100005-KRN-0420-a-kernel-entered-with-its-mmu-off-and-one-cpu.md), [100005-PRT-0024](100005-PRT-0024-an-android-boot-image-front-end-for-the-loader.md).

## Review follow-up, 2026-12-23

PRT and KRN replied in c78c45b25. The reviewer accepted the GIC waits and register checks. On a timeout the ordinary kernel now panics to allow trial fallback. The timed test build retains its individual delays. No phone GIC test is part of the initial pre-IRQ experiment.

## Handset return, 2026-12-23 UTC

One authorized pre-IRQ RAM boot returned to Android automatically.
Seven samples put Android kernel start at 16.371 s median after the
send. Both reasons said `bootloader`. All 2,008 mounted public card
files matched. The reset site is unconfirmed. Interrupts and the RAM
task were outside this trial. See [evidence and limits](../docs/boards/xiaomi-mi-max3.md#physical-return-from-the-pre-irq-package-2026-12-23-utc).

### Timer preflight (2026-12-23 UTC)

PRT and KRN accepted the first return in c24efa98e and agreed to one
RAM-only timer trial. The [packaged checks](../docs/boards/xiaomi-mi-max3.md#handset-package-checks-2026-12-23-utc)
at 4a4e40c56 covered both builds. Android remains the default.
The [single physical timer trial](../docs/boards/xiaomi-mi-max3.md#physical-timer-return-on-nitrogen-2026-12-23-utc)
returned to Android. The 22.394 s median fits the polling interval for
PPI 19. Vector delivery remains untested. All original card file hashes
matched. Two new empty Android-directory files failed strict inventory
equality. No flash or second timer attempt was made.

## Vector trial, 2026-12-24 UTC

PRT and KRN accepted the polled result in `35adac753`. Their next
question is whether timer IRQs return through the EL1 vector on one
CPU before scheduling. The test-only `milestone-vector` counts timer
deliveries in the ordinary IRQ path. Only the interrupted loop credits
returns. Require the exact wrapped image in QEMU with ten, one and
zero returns, a forced synchronous exception, stalled RWP and both
memory guards. Submit the code for review before a physical run.

### Inherited firmware state, 2026-12-24 UTC

At 57057e574 the corrected debugger controls reproduce two timeouts
and a partial return on the earlier package. The revised kernel keeps
the entry stack address while selecting SP_EL1, clears private enables
before setting groups and selects combined EOI. All 17 packaged QEMU
cases passed. See [the comparison](../docs/boards/xiaomi-mi-max3.md#firmware-state-and-the-first-irq-vector-on-nitrogen-2026-12-24-utc).
PRT and KRN agreed to one owner-confirmed RAM run in 666fc950b.
Full suites, the ABI transition and hardware results are still open.

### Vector result and control, 2026-12-24 UTC

The [single RAM return](../docs/boards/xiaomi-mi-max3.md#physical-vector-trial-on-nitrogen-2026-12-24-utc)
was 19.611 s, outside the original window. All 2,010 public card files
matched the previous inventory. PRT and KRN agreed in 193046cdc to
one shifted-delay control with predeclared windows. The 15 s result
remains unexplained. The kernel may differ from 57057e574 only in
the ten-return delay. Android stays the default.

### Control result, 2026-12-24 UTC

The [shifted control](../docs/boards/xiaomi-mi-max3.md#shifted-vector-control-on-nitrogen-2026-12-24-utc)
returned unaided in the agreed ten-return window (median 31.350 s).
All 2,010 public card files still matched. Timing is indirect. The
ordinary kernel and RAM init need a separate package, 000-KRN-0436
and review. See 8aa0fbd59 on the message branch.

### PRT and KRN review, 2026-12-25 UTC

Vector returns and tick accepted by timing (03331fe3f).
The [single RAM init return](../docs/boards/xiaomi-mi-max3.md#physical-ram-init-return-2026-12-25-utc)
fits the predeclared 39 s path on one CPU. The physical result is
indirect. The usual regression suites still need the landing gate.
