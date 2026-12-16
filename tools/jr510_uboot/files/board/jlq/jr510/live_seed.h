/* SPDX-License-Identifier: GPL-2.0 */
/* One USB delivery, one verified Live ISO, one EFI handoff (100005-MOB-0049). */
#ifndef JR510_LIVE_SEED_H
#define JR510_LIVE_SEED_H

struct live_seed {
	unsigned char digest[32];
	unsigned char bytes[32];
	unsigned int state;
};

static void seed_wipe(void *ptr, unsigned int size)
{
	volatile unsigned char *p = ptr;

	while (size--)
		*p++ = 0;
}

#ifndef CONFIG_MIND_SD_WCN
static int seed_take(struct live_seed *s, const unsigned char *input, unsigned int size)
{
	unsigned int i, different = 0;

	seed_wipe(s, sizeof(*s));
	if (size != 72 || memcmp(input, "MIND-R01", 8))
		return -1;
	for (i = 1; i < 32; i++)
		different |= input[40 + i] ^ input[40];
	if (!different)
		return -1;
	memcpy(s->digest, input + 8, 32);
	memcpy(s->bytes, input + 40, 32);
	s->state = 1;
	return 0;
}

#endif

static int seed_bind(struct live_seed *s, const unsigned char *digest, int staged_iso)
{
	if (!s->state)
		return 0;
	if (s->state != 1 || !staged_iso || memcmp(s->digest, digest, 32)) {
		seed_wipe(s, sizeof(*s));
		return -1;
	}
	s->state = 2;
	return 0;
}

static int seed_publish(struct live_seed *s, void *tree, int (*put)(void *, const void *, int))
{
	int ret = 0;

	if (s->state == 2)
		ret = put(tree, s->bytes, sizeof(s->bytes));
	seed_wipe(s, sizeof(*s));
	return ret;
}

#endif
