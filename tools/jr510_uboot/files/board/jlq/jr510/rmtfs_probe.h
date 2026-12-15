/* SPDX-License-Identifier: GPL-2.0 */
/* The two-volume probe accepts the same JR510 request shapes as qcom_ipc::rmtfs. */
#ifndef MIND_RMTFS_PROBE_H
#define MIND_RMTFS_PROBE_H

struct storage_peer {
	u32 port[2];
	bool open[2];
	bool allocated;
};

static bool storage_request(struct storage_peer *peer, u32 port, const u8 *q, u32 size)
{
	const u8 *field[4] = { 0 };
	u16 len[4] = { 0 };
	u32 i, mid, count, cid, budget = 6144;

	if (size < 7 || q[0] || get16(q + 5) != size - 7 ||
	    !port || port >= 0xfffffffeU)
		return false;
	mid = get16(q + 3);
	if (mid < 1 || mid > 4)
		return false;
	count = mid == 3 ? 4 : mid == 4 ? 2 : 1;
	for (i = 7; i < size;) {
		u32 tag = q[i];

		if (size - i < 3 || !tag || tag > count || field[tag - 1])
			return false;
		len[tag - 1] = get16(q + i + 1);
		i += 3;
		if (len[tag - 1] > size - i)
			return false;
		field[tag - 1] = q + i;
		i += len[tag - 1];
	}
	if (mid == 1) {
		if (len[0] != 15 || memcmp(field[0], "/boot/modem_fs", 14) ||
		    (field[0][14] != '1' && field[0][14] != '2'))
			return false;
		i = field[0][14] - '1';
		if (peer->port[i] && port != peer->port[i])
			return false;
		peer->port[i] = port;
		peer->open[i] = true;
		return true;
	}
	if (len[0] != 4)
		return false;
	cid = get32(field[0]);
	if (cid < 1 || cid > 2 || !peer->open[cid - 1] || port != peer->port[cid - 1])
		return false;
	if (mid == 2) {
		peer->open[cid - 1] = false;
		if (!peer->open[0] && !peer->open[1])
			peer->allocated = false;
		return true;
	}
	if (mid == 4) {
		if (len[1] != 4 || get32(field[1]) != RMTFS_DMA_SIZE)
			return false;
		peer->allocated = true;
		return true;
	}
	if (!peer->allocated || len[1] != 1 || field[1][0] > 1 || len[3] != 1 || field[3][0] > 1 ||
	    !len[2] || !field[2][0] || len[2] != 1 + 12 * field[2][0])
		return false;
	for (i = 0; i < field[2][0]; i++) {
		const u8 *v = field[2] + 1 + 12 * i;
		u32 sector = get32(v), addr = get32(v + 4), n = get32(v + 8);

		if (!n || n > budget || sector > 6144 - n || addr < RMTFS_DMA_BASE ||
		    (addr & 511) || addr - RMTFS_DMA_BASE > RMTFS_DMA_SIZE - n * 512)
			return false;
		budget -= n;
	}
	return true;
}

#endif
