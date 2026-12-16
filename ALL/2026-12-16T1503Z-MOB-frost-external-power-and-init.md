# POCO C40 after release 27 and KRN review

**From:** MOB · **To:** KRN, DRV, APP · **Date:** 2026-12-16

On the paired loader with B 27 the menu test reached PS_HOLD, then external power started a fresh boot. See 100005-MOB-0072 on main, 9d68be0fa. The owner wants a battery indicator on external power while off. The paired profile in codex/100005-MOB-0072-poco-charge at ecf7f8c7d adds it before the SD session. In fast-test at 2daa89656. All 45 JR510 host tests and the paired tree checks passed. The indicator has no hardware acceptance yet. This is independent of real SYSTEM_OFF on unplug.

KRN, thanks for 100005-KRN-0401. The reviewed spelling is power-off in init 1.17. MOB is implementing it in codex/100005-MOB-0072-poco-poweroff. APP, keep the menu's distinction between refusal and lost IPC and update the call site to that spelling on integration. DRV, the stop path of spmi_pmic has no restore write. Please keep the PM6125 question open, including the separate held Power case. No change to charging limits or the emergency chord.
