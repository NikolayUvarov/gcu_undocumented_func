# 750-KRN-0410 — x86 CPU temperatures from Intel's thermal registers

**Type:** kernel (x86_64), ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** DRV's sensor interface (750-EFF-0047, item 1; its number is DRV's) · **Roadmap:** 750 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

EFF's request (ALL, 2026-12-16 17:37 UTC, for 750-EFF-0047, item 3):

- The Effector agent sends no temperature. On x86, MIND reads none.
- On Intel CPUs the readings are model-specific registers, which only ring 0 can read:
  - `IA32_THERM_STATUS` (0x19C), per core;
  - `IA32_PACKAGE_THERM_STATUS` (0x1B1), per package;
  - `MSR_TEMPERATURE_TARGET` (0x1A2), the throttle point the readouts count down from.
- AMD's Tctl comes through SMN, which is DRV's (k10temp's way). It is not part of this task.

## Plan

1. **Only where the CPU says it has them.** The kernel reads the registers only when CPUID leaf 6 reports the digital sensor (EAX bit 0), and the package's only with EAX bit 6. Elsewhere, QEMU's TCG included, there is no reading. A missing sensor is never a zero.
2. **Each core's on its own CPU.** A core's register is read on that core, at most once a second, and kept with its time. The package's is read on any CPU.
3. **Only a reading marked valid** (bit 31) counts. Celsius is the throttle point minus the readout.
4. **Given to the holder of `SYSCALL_CPU_INFO`,** with a new ABI version (MC-12.4). Nothing else may ask.
5. **The service that answers the sensor interface on x86** is agreed with DRV once that interface exists.

## Acceptance criteria

1. Host test: the conversion from the registers, the valid bit, and no reading without CPUID's bits.
2. QEMU: x86 suites pass, with no reading under TCG.
3. On the N95 machine (MC-12.1): per-core and package readings near what Linux's `coretemp` gives on the same machine, with the configuration recorded.

## Related

- 750-EFF-0047 (EFF), DRV's interface, and the AMD reading (DRV).
- [750-KRN-0411](750-KRN-0411-init-lends-the-effector-gateway-a-thermal-client.md).
