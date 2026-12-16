/* SPDX-License-Identifier: GPL-2.0 */
/* The enrolled frost's SC7A20 at 0x18, with the I2C5 probe's measured timings (100005-MOB-0046). */
#ifndef MIND_ACCEL_TREE_H
#define MIND_ACCEL_TREE_H

#define ACCEL_I2C5 0x34100000UL

static bool accel_enable(unsigned int on)
{
	unsigned int i;

	accel_write(ACCEL_I2C5 + 0x6c, on);
	for (i = 0; i < 1000; i++) {
		if ((accel_read(ACCEL_I2C5 + 0x9c) & 1) == on)
			return true;
		accel_delay(25);
	}
	return false;
}

static bool accel_ready(void)
{
	const unsigned long pclk = 0x3410300c, clock = 0x34511120, pins = 0x34501058;
	unsigned int i;
	bool matched = false;

	/* This bus belongs to the hub whenever its firmware is present. */
	for (i = 0; i < 32; i += 4)
		if (accel_read(0x3303c000 + i))
			return false;
	accel_write(pclk, accel_read(pclk) | 0x60);
	accel_write(clock, 0x00070005);
	accel_delay(10);
	if ((accel_read(clock) & 7) != 5 || (accel_read(pclk) & 0x60) != 0x60)
		return false;
	for (i = 0; i < 8; i += 4) {
		accel_write(pins + i, (accel_read(pins + i) & ~0x303U) | 0x100);
		if ((accel_read(pins + i) & 0x303) != 0x100)
			return false;
	}
	if (accel_read(ACCEL_I2C5 + 0xfc) != 0x44570140 || !accel_enable(0))
		return false;
	accel_write(ACCEL_I2C5, 0x65);
	accel_write(ACCEL_I2C5 + 0x1c, 43);
	accel_write(ACCEL_I2C5 + 0x20, 111);
	accel_write(ACCEL_I2C5 + 0x7c, 21);
	accel_write(ACCEL_I2C5 + 0x38, 0);
	accel_write(ACCEL_I2C5 + 0x3c, 0);
	accel_write(ACCEL_I2C5 + 0x30, 0);
	accel_write(ACCEL_I2C5 + 0x04, 0x18);
	if (accel_enable(1)) {
		(void)accel_read(ACCEL_I2C5 + 0x40);
		/* Read WHO_AM_I only, leaving measurement mode and axis setup to jr510_accel. */
		accel_write(ACCEL_I2C5 + 0x10, 0x0f);
		accel_write(ACCEL_I2C5 + 0x10, 0x300);
		for (i = 0; i < 2000; i++) {
			if (accel_read(ACCEL_I2C5 + 0x34) & 0x40)
				break;
			if (accel_read(ACCEL_I2C5 + 0x70) & 8) {
				if (accel_read(ACCEL_I2C5 + 0x78) == 1)
					matched = (accel_read(ACCEL_I2C5 + 0x10) & 0xff) == 0x11;
				break;
			}
			accel_delay(50);
		}
		(void)accel_read(ACCEL_I2C5 + 0x40);
	}
	return accel_enable(0) && matched;
}

static int accel_tree(void *blob, unsigned long touch_hz)
{
	const char *compat, *status;
	const fdt32_t *reg, *hz;
	int n, len;

	n = fdt_path_offset(blob, "/i2c@34100000");
	if (n < 0 || fdt_getprop(blob, n, "interrupts", NULL) || fdt_getprop(blob, n, "interrupts-extended", NULL))
		return -1;
	compat = fdt_getprop(blob, n, "compatible", &len);
	if (!compat || len != sizeof("jlq,jr510-i2c5") || memcmp(compat, "jlq,jr510-i2c5", len))
		return -1;
	reg = fdt_getprop(blob, n, "reg", &len);
	if (!reg || len != 16 || reg[0] || reg[2] ||
	    fdt32_to_cpu(reg[1]) != ACCEL_I2C5 || fdt32_to_cpu(reg[3]) != 0x1000)
		return -1;
	hz = fdt_getprop(blob, n, "clock-frequency", &len);
	if (!hz || len != 4 || fdt32_to_cpu(*hz) != 66666667)
		return -1;
	status = fdt_getprop(blob, n, "status", &len);
	if (!status || len != sizeof("disabled") || memcmp(status, "disabled", len))
		return -1;
	if (touch_hz != 80000000 || !accel_ready())
		return 0;
	return fdt_setprop_string(blob, n, "status", "okay");
}
#endif
