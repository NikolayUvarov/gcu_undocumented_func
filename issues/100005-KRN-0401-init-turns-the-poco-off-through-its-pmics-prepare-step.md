# 100005-KRN-0401 — `init` turns the POCO C40 off through its PMIC's prepare step

**Type:** init (aarch64), IDL · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** in progress (2026-12-16) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-3.8, MC-12.1, MC-12.3, MC-12.4

## Problem

MOB's request in `issues/requests-KRN.md`, POCO power off (2026-12-16), for 100005-MOB-0072.

- On the JR510, a PSCI SYSTEM_OFF alone gives the PM6125's default PS_HOLD action, a warm reset. The phone comes back to its logo.
- The bench (`codex/100005-MOB-0072-poco-poweroff`, e2c349074 to 5a2ee4d86) has `init` ask `spmi_pmic` to prepare a shutdown, through a prepare-only badge, before it stops services. The steps:
  - wait for the Power key's release;
  - set PS_HOLD's action to shutdown;
  - mask the cable's wake triggers;
  - verify each by readback.
- The bench calls this `init.wit` 1.17 `phone-off`. This task is its production form.

## Plan

KRN's decisions of 2026-12-16, on the bench's route:

1. **One general call, not a phone's.**
   - `init.wit` 1.17 names it `power-off: func(force: bool)`, with this text: init turns the machine off; a platform whose power controller needs a prepare step asks it first and refuses with `failed` if it does not confirm; then init writes what the volumes cache, stops the services (not with `force`), and turns the machine off.
   - Only the JR510 has a prepare step now. Elsewhere the call does the same as the shell's `poweroff` route.
   - Who may ask stays the bench's rule: the operator shell, by its pid and its mode badge (MC-3.8). Any other caller gets `denied`.
   - Moving the shell's own `poweroff` to this call on other platforms is not part of this task.
2. **The prepare-only badge.**
   - `pmic.wit` 1.2 `prepare-off` grants no register range.
   - `spmi_pmic` answers it only for `BADGE_OFF` from pid 1.
   - `init` mints that client for the call and drops it after, as the bench does.
   - Other power controllers (`axp_pmic`) answer `denied`.
3. **No restart after a refusal, and none after an ambiguous answer.**
   - `prepare-off` must end within its own bound, about 2.5 s on the bench, well inside `init`'s 6 s wait.
   - A wait that runs out is a refusal. `init` neither retries nor restarts, and it logs that the PMIC may have taken the change.
   - Once the PMIC has confirmed, `init` answers the caller first and then goes down. A lost caller does not strand the power off.
4. **The order on the power button's path** is the same: on the JR510, `init` prepares first. If the prepare is refused, it does not go down and logs the refusal.
5. **If SYSTEM_OFF returns,** `init` halts, as the bench does. It does not restart the machine.

## Acceptance criteria

1. `init.wit` 1.17 with `power-off`, and `pmic.wit` 1.2 with `prepare-off`, both regenerated with `scripts/mind_idl.py`. The IDL fuzzer passes.
2. Host tests:
   - the prepare's bound, readback and refusal paths, and the cable mask kept or restored;
   - `init`'s policy: `denied` for any caller but the operator shell, `failed` with no going down after a refused or timed-out prepare.
3. QEMU: `init` builds for both architectures, and the aarch64 shutdown checks pass unchanged.
4. On the POCO C40 (MC-12.1):
   - the menu's power off and the key's long hold both leave the phone off, with the USB cable in and out;
   - the PON and POFF reasons are logged at the next start;
   - nothing is claimed until it is seen.

## Progress on 2026-12-16

- MOB implemented the reviewed `power-off` call at 9062e9973 on `codex/100005-MOB-0072-poco-poweroff`. The branch at edacf97fd went into fast-test at 87b7c3ee7 before the checks on the branch. Both init targets built. The panel-only aarch64 image check covered 62 services. All 39 generated bindings were checked.
- 382 Rust host tests passed, including 17 PMIC tests and the caller and prepare policy checks. The IDL fuzzer passed all three tests. The IDL tools passed 13 tests, the JR510 tools 39 and the WCN library 33. Four-CPU aarch64 QEMU passed normal, lifecycle with the RTC restart fixture, shutdown, poweroff -f and reboot --off. QEMU does not exercise PM6125.
- Inspection of the service stop path found no PMIC restore write after prepare. The paired handset still runs the earlier card build B 27. The [loader observations](../docs/boards/poco-c40-external-power.md) are separate from acceptance of the new init. The physical matrix and DRV review remain open.

## Related

- 100005-MOB-0072.
- 100005-APP-0210 (the shell's menu).
- DRV's review of `pmic.wit` 1.2 and the PMIC request in `issues/requests-DRV.md`.
- The cable wake that the runtime mask did not stop on release 26: a question on the PM6125, recorded in 100005-MOB-0072 and not in this task.
