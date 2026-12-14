/* SPDX-License-Identifier: GPL-2.0+ */
#ifndef MIND_WLFW_PROBE_H
#define MIND_WLFW_PROBE_H

static u16 wlfw_expected(u32 step)
{
	static const u16 ids[] = { 0, 0x20, 0x2d, 0x2e, 0x24, 0x25, 0x26, 0, 0x23, 0, 0x22 };

	return step < sizeof(ids) / sizeof(ids[0]) ? ids[step] : 0;
}

/* Require the expected response and exactly one successful result, even after optional TLVs. */
static bool wlfw_ack(const u8 *msg, u32 len, u16 txn, u16 mid)
{
	u32 off = 7;
	bool seen = false;

	if (!mid || len < off || msg[0] != 2 || get16(msg + 1) != txn ||
	    get16(msg + 3) != mid || get16(msg + 5) != len - off)
		return false;
	while (off < len) {
		u16 n;

		if (len - off < 3)
			return false;
		n = get16(msg + off + 1);
		if (n > len - off - 3)
			return false;
		if (msg[off] == 2) {
			if (seen || n != 4 || get16(msg + off + 3) || get16(msg + off + 5))
				return false;
			seen = true;
		}
		off += n + 3;
	}
	return seen;
}

static bool wlfw_ready(const u8 *msg, u32 len, u32 step)
{
	return (step == 6 || step == 7) && len == 7 && msg[0] == 4 &&
	       get16(msg + 3) == 0x21 && !get16(msg + 5);
}

#endif
