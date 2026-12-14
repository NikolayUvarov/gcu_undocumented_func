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

/* DMS Get MAC Address, device WLAN. */
static const u8 dms_get_wlan[] = { 0, 1, 0, 0x5c, 0, 7, 0, 1, 4, 0, 0, 0, 0, 0 };

static bool wcn_unicast(const u8 *mac)
{
	return !(mac[0] & 1) && (mac[0] | mac[1] | mac[2] | mac[3] | mac[4] | mac[5]);
}

/* Validate the result and all TLV boundaries before using any address. */
static bool dms_wlan_addr(const u8 *msg, u32 len, u8 *mac)
{
	const u8 *found = NULL;
	u32 off;

	if (!wlfw_ack(msg, len, 1, 0x5c))
		return false;
	for (off = 7; off < len; off += 3 + get16(msg + off + 1)) {
		if (msg[off] != 0x10)
			continue;
		if (found || get16(msg + off + 1) != 7 || msg[off + 3] != 6)
			return false;
		found = msg + off + 4;
	}
	if (!found || !wcn_unicast(found))
		return false;
	memcpy(mac, found, 6);
	return true;
}

static void wlfw_mac_request(u8 *req, u16 txn, const u8 *mac)
{
	const u8 header[] = { 0, (u8)txn, (u8)(txn >> 8), 0x33, 0, 9, 0, 0x10, 6, 0 };

	memcpy(req, header, sizeof(header));
	memcpy(req + sizeof(header), mac, 6);
}

#endif
