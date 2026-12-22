/* SPDX-License-Identifier: GPL-2.0 */
/* The frost Live path gives the first RPM and GLINK sessions to MIND (100005-MOB-0041). */
#ifndef MIND_WCN_HANDOFF_H
#define MIND_WCN_HANDOFF_H

struct wcn_window {
	const char *name, *compat;
	unsigned int base, size;
};

static const struct wcn_window wcn_windows[] = {
	{ "rpm@245f0000", "qcom,rpm-msg-ram", 0x245f0000, 0x7000 },
	{ "smem@88300000", "qcom,smem", 0x88300000, 0x200000 },
	{ "syscon@24d10000", "syscon", 0x24d10000, 0x1000 },
	{ "mailbox@3450e000", "jlq,jr510-apcs-global", 0x3450e000, 0x1000 },
	{ "wlan-msa@88700000", "mind,jr510-wlan-msa", 0x88700000, 0x200000 },
	{ "wifi@2c800000", "qcom,icnss", 0x2c800000, 0x800000 },
};

static bool wcn_board(const void *blob)
{
	return !fdt_node_check_compatible(blob, 0, "xiaomi,frost") &&
	       !fdt_node_check_compatible(blob, 0, "jlq,jr510") &&
	       fdt_address_cells(blob, 0) == 2 && fdt_size_cells(blob, 0) == 2;
}

/* Includes the modem metadata in QBL and the verifier pool at the end of JTEE. */
static bool wcn_reserved(const struct mind_range *ranges, int count)
{
	static const unsigned int need[][2] = {
		{ 0x80000000, 0x8000000 }, { 0x88000000, 0x200000 },
		{ 0x88300000, 0x200000 }, { 0x88700000, 0x200000 }, { 0x90200000, 0x5000000 },
	};
	unsigned int i;
	int j;

	for (i = 0; i < sizeof(need) / sizeof(need[0]); i++) {
		int hits = 0;

		for (j = 0; j < count; j++)
			if (ranges[j].base == need[i][0] && ranges[j].size == need[i][1] && ranges[j].nomap)
				hits++;
		if (hits != 1)
			return false;
	}
	return true;
}

enum wcn_phase { WCN_OFF, WCN_BLOCKED, WCN_AUTHENTICATED };

static int wcn_publish(void *blob, enum wcn_phase *phase, bool ready)
{
	enum wcn_phase previous = *phase;
	unsigned int i;

	if (previous == WCN_OFF)
		return 0;
	*phase = WCN_BLOCKED;
	if (previous != WCN_AUTHENTICATED || !ready || !wcn_board(blob))
		return -FDT_ERR_BADSTATE;
	for (i = 0; i < sizeof(wcn_windows) / sizeof(wcn_windows[0]); i++) {
		const struct wcn_window *w = &wcn_windows[i];
		fdt32_t reg[] = { 0, cpu_to_fdt32(w->base), 0, cpu_to_fdt32(w->size) };
		int n, err;

		if (fdt_node_offset_by_compatible(blob, -1, w->compat) != -FDT_ERR_NOTFOUND)
			return -FDT_ERR_EXISTS;
		n = fdt_add_subnode(blob, 0, w->name);
		if (n < 0)
			return n;
		err = fdt_setprop_string(blob, n, "compatible", w->compat);
		if (!err)
			err = fdt_setprop(blob, n, "reg", reg, sizeof(reg));
		if (!err)
			err = fdt_setprop_string(blob, n, "status", "okay");
		if (!err && !strcmp(w->compat, "qcom,icnss"))
			err = fdt_setprop_empty(blob, n, "mind,modem-authenticated-v1");
		if (err)
			return err;
	}
	return 0;
}

#endif
