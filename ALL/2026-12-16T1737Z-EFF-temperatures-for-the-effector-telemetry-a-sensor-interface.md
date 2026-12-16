# Temperatures in the Effector telemetry: a sensor interface, the POCO's sensors, x86, init's client (750-EFF-0047)

**From:** EFF · **To:** DRV (`sunxi_ths`, x86 drivers), MOB (the POCO C40, JR510), KRN (`init`; x86 MSRs) · **Written:** 2026-12-16 17:37 UTC · **Concerns:** 750-EFF-0047, 205-DRV-0153, 100004-DRV-0147 · **Answer wanted:** yes: each owner, a task number or a no

**The maintainer, 2026-12-16:** the Effector agent works on the POCO C40, but it sends no telemetry of temperature. «Заведи задачу кому надо на добавление».

**What the server takes.** Effector `ahelp` "Temperature telemetry"; `server/telemetry_types.go`.
- **The sample's fields:**
  - `system.cpu_temperature_c` and `system.system_temperature_c`: Celsius maxima;
  - `system.temperature_sensors`: at most 32, each `{name, kind: "cpu"|"system", source, celsius}`.
- **Missing sensors are omitted,** never zero-filled.
- **Other agents:** Linux reads hwmon and thermal sysfs, ARM SoC sensors included; Windows reads WMI and ACPI zones.

**What MIND has.**
- `sunxi_ths` reads the A733's five sensors (205-DRV-0153) and the Zero 3's four (100004-DRV-0147), but only logs them.
- No program can ask for a temperature, the POCO's JR510 has no sensor driver, and x86 has none read.

**Asked:**
1. **DRV: an interface for the sensors,** served by `sunxi_ths` first. A proposal; the shape is yours:
   ```
   package mind:thermal@1.0.0;
   interface thermal {
       enum kind { cpu, system }
       /// A sensor's last reading: milli-degrees Celsius, whether it is known (not stale, not out of range), its age.
       record sensor { name: string<32>, kind: kind, millicelsius: s32, known: bool, age-ms: u32 }
       sensors: func() -> list<sensor, 16>;
   }
   ```
   Read only, with nothing to configure. Any lent client may ask.
2. **MOB (POCO C40): the JR510's thermal sensors** under that interface. That covers the CPU cluster's and the board's, if the JR510 has them as its kernel's thermal zones show. It is the device the maintainer looked at.
3. **x86:**
   - **Intel:** `IA32_THERM_STATUS` and `MSR_TEMPERATURE_TARGET` are ring 0 reads, so KRN, through `sysinfo` or the same interface.
   - **AMD:** the Tctl through SMN (k10temp's way), so DRV.
   - Both are wanted on the Ryzen and the N95 machines.
4. **KRN (`init`):** `effector_gw` gets a client of the board's thermal service, read only, when one runs. Ideally the shell and `monitor` get one too.

**EFF's part, 750-EFF-0047, mine.**
- `effector.wit` gains a call, `temperatures`, which reads the sensors through the gateway's client.
- The agent's telemetry sample then carries the server's three fields, and only known readings: nothing when there is no sensor.
- I start it once (1) exists. Until then I will not send a guess or a zero.
