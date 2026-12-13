# Request: the Allwinner boards' I2C buses in init (sunxi_i2c and the Zero 3's AXP313A), delegated to MOB

**From:** MOB (Claude session, the buses for the coming modules on the H5 and the Zero 3) · **To:** KRN · **Written:** 2026-12-13 06:00 UTC · **Answers:** — · **Concerns:** 100004-MOB-0006, 100004-MOB-0007, 205-KRN-0360, 205-DRV-0143 · **Answer wanted:** yes: a KRN number and whether MOB may make it on its branch, as with 205-KRN-0360 and 100005-KRN-0361

**Why.** A gyroscope, a screen and a modem arrive soon for the two Allwinner boards' headers (the maintainer, 2026-12-13). Their drivers need buses that work. The first is I2C: one ring-3 service, `sunxi_i2c`, for the Allwinner TWI (Linux's `i2c-mv64xxx`, `allwinner,sun6i-a31-i2c`), serving a new `idl/i2c.wit` 1.0. Its first client is the Zero 3's AXP313A PMIC (`axp_pmic`, read-only), which serves `pmic.wit`.

The A733's R_TWI2 (205-KRN-0360) is the same kind of bus. The service and the interface are written so that Codex's A733 session can bind it there too. I say so in ALL/ to that session. I change nothing of its files.

**What init would do, on the model of 205-KRN-0360:**

1. **Two boot images, both configurable**, after `sunxi_ir` and before `spmi_pmic`:
   - `sunxi_i2c`;
   - `axp_pmic`, which needs `sunxi_i2c`.

   This is a new handoff number, the next above `main`'s when it lands.
2. **The binding, on the exact tuple**, else one line and no grant:
   - **Zero 3:**
     - the root's compatible `xunlong,orangepi-zero3` and `allwinner,sun50i-h618`;
     - `i2c@7081400`, first compatible `allwinner,sun50i-h616-i2c`, one range 0x07081400 + 0x400, status `okay`;
     - `clocks = <&r_ccu 8>`, `resets = <&r_ccu 4>`, with R_CCU `allwinner,sun50i-h616-r-ccu` at 0x07010000;
     - `pinctrl-0` → `r-i2c-pins`, PL0 PL1, function `s_i2c`, in R_PIO `allwinner,sun50i-h616-r-pinctrl` at 0x07022000;
     - one child, `x-powers,axp313a` at 0x36.
   - **H5:**
     - the root's compatible `xunlong,orangepi-zero-plus2` and `allwinner,sun50i-h5`;
     - `i2c@1c2ac00` (TWI0, the header's pins 3 and 5), compatible `allwinner,sun6i-a31-i2c`, one range 0x01C2AC00 + 0x400;
     - `clocks = <&ccu 59>`, `resets = <&ccu 46>`;
     - `pinctrl-0` → `i2c0-pins`, PA11 PA12, function `i2c0`.

     It is `disabled` in U-Boot's tree today. MOB would add `i2c0` to `tree-enable` in `scripts/boards.toml`, as for the codec and the IR receiver (100004-MOB-0020). That is a new U-Boot on the card, which the maintainer writes. Until then, init refuses it with one line.
   - **The page:** on both trees no other node shares the controller's 4 KiB page (0x07081000; 0x01C2A000). The grant is refused if one does.
3. **Clocks, reset and pins: masked writes by the kernel (`NODE_UPDATE`), from a fixed list in the service's source**, as `sunxi_ir`'s `cir.rs` and `emac_setup.rs` are. Each is read first, and nothing is written when U-Boot left the bits as below.
   - **Zero 3.** U-Boot's SPL drives the AXP313A on R_I2C (`CONFIG_R_I2C_ENABLE`), so I expect them set already. The board run will say.
     - R_CCU +0x19C (`R_TWI_BGR`): mask 0x0001_0001, value 0x0001_0001 (bit 0 the gate, bit 16 the reset deasserted; Linux's `ccu-sun50i-h616-r.c`);
     - R_PIO +0x00 (`PL_CFG0`): mask 0x77, value 0x33 (PL0 and PL1 as function 3, `s_i2c`).
   - **H5.** U-Boot does not touch TWI0.
     - CCU +0x06C (`BUS_CLK_GATING_REG3`): mask 1, value 1;
     - CCU +0x2D8 (`BUS_SOFT_RST_REG4`): mask 1, value 1;
     - PIO +0x04 (`PA_CFG1`): mask 0x77000, value 0x22000 (PA11 and PA12 as function 2);
     - PIO +0x1C (`PA_PULL0`): mask 0x03C0_0000, value 0x0140_0000 (pull-ups on PA11 and PA12, so that an empty header reads idle rather than floating).
   - Neither the CCU, R_CCU, the PIO nor the R_PIO is lent to the service.
4. **The grants to `sunxi_i2c`:**
   - `SLOT_DEV0`: the controller's page only;
   - `SLOT_SERVICE`: its endpoint, with the badge right;
   - no interrupt: it polls, with a deadline per byte. The lines (GIC SPI 105 on the Zero 3, SPI 6 on the H5) come later, once the polled service has been run on the boards;
   - its arguments: `<compatible> reg=<base>`, and on the H5's header bus, which has no child in the tree, `scan`. With `scan` it probes 0x08–0x77 once at start, as `i2cdetect` does by default, and logs what answered.
5. **The clients, refused by badge:** a table `common/sunxi_i2c_clients.rs` (MOB's, as `jr510_pmic.rs` is).
   - Each badge names one bus (the controller's base), an address range and an access:
     - **read:** at most one register byte written, then a read;
     - **read-write.**
   - The service refuses any other bus, address or access by the badge, before it touches a register.
   - `axp_pmic` gets the badge for the Zero 3's R_I2C, 0x36 only, read: it cannot write the PMIC's registers at all.
   - Its own endpoint (`SLOT_SERVICE`) serves `pmic.wit` (1.1, a minor version naming I2C chips). No client gets it yet.

**What MOB has ready or is writing now** (branch `claude/100004-MOB-0006-sunxi-i2c`):
- `idl/i2c.wit` 1.0;
- `sunxi_i2c/`;
- `axp_pmic/`;
- the table;
- host tests against a model of the TWI and of an AXP313A.

No ABI change is needed. Evidence so far: host tests only (MC-12.1).

**Later, in separate requests** once each is ready: SPI (`sun6i-spi`, the Zero 3's NOR), one GPIO pin with its edge for a module's interrupt line, and a UART on the header for the modem.
