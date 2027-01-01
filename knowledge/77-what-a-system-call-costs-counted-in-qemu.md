# 72 — What a system call costs, counted in instructions under QEMU

**Scope:** QEMU 8.2.2, x86-64 under TCG, one virtual CPU, kernels of 2026-12-31 and 2027-01-01 (000-KRN-0490 to 0492), beside the same bench on the Orange Pi 4 Pro (A733, eight CPUs). Not tried: several virtual CPUs (`-icount` runs them in turn on one host thread), aarch64 by this method.

## Why not the clock on the wall

Under TCG the time of one build differs by up to a factor of two from run to run, with the host's load and with what the translator has cached. Three rounds of `netbench` once showed a change to be 13 to 20 % quicker; ten rounds showed no difference; by instructions it was 19 to 28 % slower (205-NET-0146). So a wall-clock bench under TCG proves only large differences, and only over many rounds.

## The clock in instructions

`-icount shift=2` makes the guest's clock its instructions: 4 ns each, whatever the host does. A program in the guest then measures itself with its usual clock.

- The numbers repeat exactly: of 4000 bare calls the least and the median were the same, 34831 instructions.
- The system's own work shows as the tail (a tick, a service that runs in between), so the median tells the call's cost and the mean does not.
- While the guest sleeps, virtual time follows the host's clock. So this measures work, not waits.

## Where the instructions go

A plugin of some forty lines for TCG (`docs/devel/tcg-plugins` in QEMU's tree) counts how often each translated block runs and writes address, length and count when QEMU ends. `qemu_plugin_register_vcpu_tb_exec_inline` adds to a counter without a call into the plugin, so the run is hardly slower.

1. Run the bench twice, with 2000 and with 32000 calls. The difference divided by 30000 is one call; the boot and the services fall out.
2. Group the addresses by the kernel's symbols (`nm -n -C` on the ELF **before** it is stripped). The kernel runs at another address than the ELF's; the distance is the one at which most symbols' addresses meet a block's.
3. The kernel's ELF must be the very one in the image. A newer build gives plausible names and wrong numbers.

What it showed (a frame of 1514 bytes sent in a call, before 000-KRN-0490): two thirds of a bare call was `select`, and nearly all the rest of what a buffer adds was `sealed` and `referenced`, each walking every task's capability table.

## What it does not tell

A cache miss costs as much as an addition here. On the A733 the order of the gains was the same and their size was not:

| A call | Instructions, before and after | The A733, before and after |
|---|---|---|
| Bare | 34831, 14741 (42 %) | 42.0 µs, 27.0 µs (64 %) |
| That sends 1514 bytes | 115289, 39230 (34 %) | 204 µs, 79.5 µs (39 %) |

So instructions find the place and prove that a change does less work. What it is worth, only the hardware tells.
