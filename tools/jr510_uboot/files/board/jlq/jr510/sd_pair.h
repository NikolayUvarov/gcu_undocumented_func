/* SPDX-License-Identifier: GPL-2.0 */
/* Exact primary GPT from the authorized backup, with only the two modem partitions admitted. */
#ifndef JR510_SD_PAIR_H
#define JR510_SD_PAIR_H

#define PAIR_GPT_SECTORS 17U
#define PAIR_GPT_BYTES (PAIR_GPT_SECTORS * FRAME)
#define PAIR_SECTORS 6144U
#define PAIR_BYTES (PAIR_SECTORS * FRAME)

static void pair_clear(void *ptr, unsigned int n)
{
	volatile u8 *p = ptr;

	while (n--)
		*p++ = 0;
}

static bool pair_name(const u8 *raw, const char *name)
{
	unsigned int i;

	for (i = 0; i < 36; i++) {
		if (raw[i * 2] != (u8)*name || raw[i * 2 + 1])
			return false;
		if (*name)
			name++;
	}
	return true;
}

static bool pair_layout(u8 *gpt, u32 sectors, u32 lba[2])
{
	u8 *h = gpt + FRAME, *table = h + FRAME;
	u32 crc, n = get_unaligned_le32(h + 80), i;
	u64 first = get_unaligned_le64(h + 40), last = get_unaligned_le64(h + 48);
	u8 zero[16] = {0};

	lba[0] = lba[1] = 0;
	if (sectors < 2 * (PAIR_GPT_SECTORS + PAIR_SECTORS) ||
	    memcmp(h, "EFI PART", 8) || get_unaligned_le32(h + 8) != 0x10000 ||
	    get_unaligned_le32(h + 12) != 92 || get_unaligned_le32(h + 20) ||
	    get_unaligned_le64(h + 24) != 1 || get_unaligned_le64(h + 32) != sectors - 1 ||
	    first < PAIR_GPT_SECTORS || first > last || last > sectors - PAIR_GPT_SECTORS ||
	    get_unaligned_le64(h + 72) != 2 || n < 57 || n > 60 || get_unaligned_le32(h + 84) != 128 ||
	    crc32(0, table, n * 128) != get_unaligned_le32(h + 88))
		return false;
	crc = get_unaligned_le32(h + 16);
	memset(h + 16, 0, 4);
	if (crc32(0, h, 92) != crc)
		return false;
	for (i = 0; i < n; i++) {
		const u8 *e = table + i * 128;
		u64 lo = get_unaligned_le64(e + 32), hi = get_unaligned_le64(e + 40);
		unsigned int j, part;

		if (!memcmp(e, zero, 16))
			continue;
		if (lo < first || hi < lo || hi > last)
			return false;
		for (j = 0; j < i; j++) {
			const u8 *p = table + j * 128;

			if (memcmp(p, zero, 16) && lo <= get_unaligned_le64(p + 40) && hi >= get_unaligned_le64(p + 32))
				return false;
		}
		if (pair_name(e + 56, "modemst1"))
			part = 0;
		else if (pair_name(e + 56, "modemst2"))
			part = 1;
		else
			continue;
		if (lba[part] || hi - lo + 1 != PAIR_SECTORS)
			return false;
		lba[part] = (u32)lo;
	}
	return lba[0] && lba[1];
}

/* Check the primary GPT and handset together before either private read. */
static bool pair_copy(u8 *out, u32 sectors, const char *serial, const u8 pin[64])
{
	u8 work[104] = {0}, sum[32];
	u32 lba[2], i;
	bool ok = false;

	if (!serial || !*serial || strlen(serial) > 31 || sectors < PAIR_GPT_SECTORS ||
	    emmc_ro_read(0, PAIR_GPT_SECTORS, out))
		return false;
	memcpy(work, "MIND-G01", 8);
	memcpy(work + 8, serial, strlen(serial));
	sha256_csum_wd(out, PAIR_GPT_BYTES, work + 40, 65536);
	sha256_csum_wd(work, 72, sum, 65536);
	if (memcmp(sum, pin, 32) || !pair_layout(out, sectors, lba))
		goto done;
	memcpy(work, "MIND-P01", 8);
	memcpy(work + 8, pin, 32);
	for (i = 0; i < 2; i++) {
		u8 *p = out + i * PAIR_BYTES;

		if (emmc_ro_read(lba[i], PAIR_SECTORS, p))
			goto done;
		sha256_csum_wd(p, PAIR_BYTES, work + 40 + 32 * i, 65536);
	}
	sha256_csum_wd(work, sizeof(work), sum, 65536);
	ok = !memcmp(sum, pin + 32, 32);
done:
	pair_clear(work, sizeof(work));
	pair_clear(sum, sizeof(sum));
	return ok;
}

#endif
