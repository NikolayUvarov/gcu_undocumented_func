/* SPDX-License-Identifier: GPL-2.0+ */
#ifndef MIND_HTC_PROBE_H
#define MIND_HTC_PROBE_H

/* One outstanding RX buffer and a bounded logical count across descriptor wrap. */
static u32 wcn_rx_slot(u32 index)
{
	return index & 63;
}

/* The firmware owns the other half of each CE. Check it before publishing any DMA address. */
static bool htc_peer_ring(u32 base, u32 high, u32 count, u32 expected)
{
	return !(high & 0xf) && !(base & 7) && count == expected &&
	       base >= 0x88700000 && base <= 0x88900000 - expected * 16;
}

/* Accept only control frames without trailers during the initial exchange. */
static bool htc_control(const u8 *frame, u32 n, u16 service, u8 limit, u8 used)
{
	const u8 *p;

	if (n < 16 || n > 2048 || frame[0] || (frame[1] & 2) || get16(frame + 2) != n - 8)
		return false;
	p = frame + 8;
	if (!service)
		return (n == 16 || n == 20) && get16(p) == 1 && get16(p + 4) && p[6] >= 3;
	return get16(p) == 3 && get16(p + 2) == service && !p[4] && p[5] &&
	       p[5] < limit && p[5] < 9 && p[5] != used && get16(p + 6);
}

/* Firmware can advertise extra service bitmaps before the base capabilities. */
static int htc_wmi_event(const u8 *p, u32 n, u8 ep)
{
	u32 id, pos = 12, end = n;

	if (n < 16 || n > 2048 || p[0] != ep || !ep || get16(p + 2) != n - 8)
		return -1;
	if (p[1] & 2) {
		if (p[4] < 4 || p[4] > n - 16)
			return -1;
		end -= p[4];
	}
	id = get16(p + 8) | ((u32)p[10] << 16);
	while (pos < end) {
		u32 size;

		if (end - pos < 4)
			return -1;
		size = get16(p + pos);
		if ((size & 3) || size > end - pos - 4)
			return -1;
		pos += 4 + size;
	}
	if (id == 2 && get16(p + 14) == 35 && get16(p + 12) >= 36)
		return 2;
	/* This asynchronous notification is intermediate, never a READY result. */
	if (id == 0x3a001 && get16(p + 14) == 609 && get16(p + 12) == 56)
		return 0;
	if (id == 0x4022 && get16(p + 14) == 820 && get16(p + 12) == 56)
		return 4;
	if (id == 0x4009 && get16(p + 14) == 428 && get16(p + 12) >= 4)
		return 4;
	if (id == 3 && get16(p + 14) == 559 && get16(p + 12) >= 4)
		return 3;
	if (id == 1 && get16(p + 14) == 32 && get16(p + 12) >= 104)
		return 1;
	return -1;
}

static bool htc_credit_only(const u8 *p, u32 n, u8 ep)
{
	return n == 16 && (!p[0] || p[0] == ep) && (p[1] & 2) && p[4] == 8 && get16(p + 2) == 8 &&
	       p[8] == 1 && p[9] == 4 && p[12] == ep;
}

static bool htt_reply(const u8 *p, u32 n)
{
	return n == 12 && p[0] == 2 && !(p[1] & 2) && get16(p + 2) == 4 &&
	       !p[8] && (p[10] == 2 || p[10] == 3);
}

/* A credit may share a frame with an asynchronous event. Limit the endpoint to its one credit. */
static bool survey_credit(const u8 *p, u32 n, bool *credit)
{
	u32 off;
	bool next = *credit;

	if (!htc_credit_only(p, n, 1) && (n < 8 || n > 2048 || p[0] != 1 || get16(p + 2) != n - 8))
		return false;
	if (!(p[1] & 2))
		return true;
	if (p[4] < 4 || p[4] > n - 8)
		return false;
	for (off = n - p[4]; off < n; ) {
		u32 len;

		if (n - off < 4)
			return false;
		len = p[off + 1];
		if (len > n - off - 4)
			return false;
		if (p[off] == 1) {
			if (next || len != 4 || p[off + 4] != 1 || p[off + 5] != 1)
				return false;
			next = true;
		}
		off += 4 + len;
	}
	*credit = next;
	return true;
}

static u32 survey_bit(u32 ch)
{
	switch (ch) {
	case 1: case 2412: return 1;
	case 6: case 2437: return 2;
	case 8: case 2447: return 4;
	case 11: case 2462: return 8;
	default: return 0;
	}
}

/* Keep identifiers local to this scan. Only aggregate counts go to the console. */
struct survey_stats {
	u32 beacons, valid, count, overflow;
	u8 bss[32][6];
};

/* Use the same element boundaries and channel checks as the JR510 Rust beacon reader. */
static bool survey_elements(const u8 *p, u32 n, u32 ch)
{
	bool ssid = false, ds = false, rsn = false, wpa = false;
	u32 i, len;

	if (n < 36 || p[0] != 0x80 || !wcn_unicast(p + 16))
		return false;
	for (i = 36; i < n; i += len + 2) {
		if (n - i < 2)
			return false;
		len = p[i + 1];
		if (len > n - i - 2)
			return false;
		switch (p[i]) {
		case 0:
			if (ssid || len > 32)
				return false;
			ssid = true;
			break;
		case 3:
			if (ds || len != 1 || p[i + 2] != ch)
				return false;
			ds = true;
			break;
		case 48:
			if (rsn)
				return false;
			rsn = true;
			break;
		case 221:
			if (len >= 4 && get32(p + i + 2) == 0x01f25000) {
				if (wpa)
					return false;
				wpa = true;
			}
			break;
		}
	}
	return ssid;
}

static void survey_beacon(struct survey_stats *s, const u8 *p, u32 n, u32 ch)
{
	u32 i;

	if (n < 36 || p[0] != 0x80 || !survey_bit(ch))
		return;
	s->beacons++;
	if (!survey_elements(p, n, ch > 2400 ? (ch - 2407) / 5 : ch))
		return;
	s->valid++;
	for (i = 0; i < s->count; i++)
		if (!memcmp(s->bss[i], p + 16, 6))
			return;
	if (s->count == sizeof(s->bss) / sizeof(s->bss[0])) {
		s->overflow++;
		return;
	}
	memcpy(s->bss[s->count++], p + 16, 6);
}

/* Only a matching, successful completion may finish the single passive request. */
static int survey_event(const u8 *p, u32 n, struct survey_stats *stats)
{
	u32 id, size, end = n;

	if (n < 16 || n > 2048 || p[0] != 1 || get16(p + 2) != n - 8)
		return -1;
	if (p[1] & 2) {
		if (p[4] < 4 || p[4] > n - 16)
			return -1;
		end -= p[4];
	}
	id = get32(p + 8) & 0xffffff;
	size = get16(p + 12);
	if ((size & 3) || size > end - 16)
		return -1;
	if (id == 0x3001) {
		if (get16(p + 14) != 36 || size < 24 || get32(p + 28) != 0xa001 ||
		    get32(p + 32) != 0xa001 || get32(p + 36))
			return -1;
		if (get32(p + 16) == 1)
			return 2;
		if (get32(p + 16) == 8 && get32(p + 24) > 2400 && survey_bit(get32(p + 24)))
			return 3;
		return get32(p + 16) == 2 && !get32(p + 20) ? 1 : -1;
	}
	if (id == 0x7001) {
		u32 off = 16 + size, len;

		if (get16(p + 14) != 44 || size < 40 || end - off < 4 ||
		    get16(p + off + 2) != 17 || get16(p + off) > end - off - 4)
			return -1;
		len = get32(p + 32);
		if (len > get16(p + off))
			return -1;
		if (!get32(p + 36))
			survey_beacon(stats, p + off + 4, len, get32(p + 16));
		return 0;
	}
	/* Other well-framed notifications cannot complete a survey or supply a beacon. */
	for (u32 off = 12; off < end; ) {
		if (end - off < 4 || (get16(p + off) & 3) || get16(p + off) > end - off - 4)
			return -1;
		off += 4 + get16(p + off);
	}
	return 0;
}

#endif
