/* SPDX-License-Identifier: GPL-2.0 */
/* Private, one-device SD state for 100005-MOB-0063. All words on disk are big endian. */
#ifndef JR510_SD_STATE_H
#define JR510_SD_STATE_H

#define SD_ROOT_BYTES 161280U
#define SD_RECORD_BYTES 80
#define SD_STAMP_MIN 1767225600U
#define SD_STAMP_END 4102444800U

static const unsigned char sd_root_hash[] = {
	0x1b, 0x6b, 0x80, 0x1a, 0xd3, 0x28, 0x7f, 0x7e, 0x6c, 0x30, 0xa7, 0x15, 0xc6, 0x39, 0x94, 0xac,
	0xa9, 0x54, 0xda, 0xfa, 0x8b, 0x0c, 0xbb, 0x3a, 0x98, 0x44, 0x95, 0xe5, 0xbe, 0x74, 0xca, 0xd6,
};

static unsigned int sd_get(const unsigned char *p)
{
	return (unsigned int)p[0] << 24 | p[1] << 16 | p[2] << 8 | p[3];
}

static void sd_put(unsigned char *p, unsigned int x)
{
	p[0] = x >> 24;
	p[1] = x >> 16;
	p[2] = x >> 8;
	p[3] = x;
}

static int sd_diverse(const unsigned char *seed)
{
	unsigned int i, diff = 0;

	for (i = 1; i < 32; i++)
		diff |= seed[0] ^ seed[i];
	return diff != 0;
}

#ifndef CONFIG_MIND_SD_WCN
static int sd_enrollment(const unsigned char *p, unsigned int len)
{
	return len == 76 && !memcmp(p, "MIND-A01", 8) && !memcmp(p + 8, sd_root_hash, 32) &&
	       sd_diverse(p + 40) && sd_get(p + 72) >= SD_STAMP_MIN && sd_get(p + 72) < SD_STAMP_END;
}

#endif

/* A counter reading can be seconds since power-on. Never interpret it as a Unix timestamp. */
static unsigned int sd_utc(unsigned int utc, unsigned int anchor, unsigned int now)
{
	if (utc < SD_STAMP_MIN || utc >= SD_STAMP_END || now <= anchor ||
	    now - anchor >= SD_STAMP_END - utc)
		return 0;
	return utc + (now - anchor);
}

static void sd_record(unsigned char *record, const unsigned char *seed, unsigned int raw, unsigned int utc)
{
	memcpy(record, "MIND-D01", 8);
	sd_put(record + 8, utc ? raw : 0);
	sd_put(record + 12, utc);
	memcpy(record + 16, seed, 32);
	sha256_csum_wd(record, 48, record + 48, 64);
}

static int sd_valid(const unsigned char *record)
{
	unsigned char sum[32];
	unsigned int utc = sd_get(record + 12);
	int ok;

	sha256_csum_wd(record, 48, sum, 64);
	ok = !memcmp(record, "MIND-D01", 8) && !memcmp(sum, record + 48, 32) && sd_diverse(record + 16) &&
	     (utc ? utc >= SD_STAMP_MIN && utc < SD_STAMP_END : !sd_get(record + 8));
	seed_wipe(sum, sizeof(sum));
	return ok;
}

/* The timer varies the input. All entropy comes from the original OS random packet. */
static void sd_parts(const unsigned char *old, unsigned int timer, unsigned char *use, unsigned char *next)
{
	unsigned char input[56];

	memcpy(input, "MIND-SD-THIS", 12);
	memcpy(input + 12, old + 8, 40);
	sd_put(input + 52, timer);
	sha256_csum_wd(input, sizeof(input), use, 64);
	memcpy(input, "MIND-SD-NEXT", 12);
	sha256_csum_wd(input, sizeof(input), next, 64);
	seed_wipe(input, sizeof(input));
}

#endif
