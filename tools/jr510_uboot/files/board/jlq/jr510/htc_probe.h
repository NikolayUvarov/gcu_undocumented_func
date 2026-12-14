/* SPDX-License-Identifier: GPL-2.0+ */
#ifndef MIND_HTC_PROBE_H
#define MIND_HTC_PROBE_H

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

#endif
