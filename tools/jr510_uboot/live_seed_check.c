/* SPDX-License-Identifier: GPL-2.0 */
/* Host checks for the single-use JR510 fastboot transfer (100005-MOB-0049). */
#include <assert.h>
#include <string.h>
#include "files/board/jlq/jr510/live_seed.h"

static int calls;

static int put(void *expected, const void *p, int n)
{
	calls++;
	assert(n == 32);
	if (!expected)
		return -1;
	assert(!memcmp(expected, p, n));
	return 0;
}

int main(void)
{
	unsigned char data[73] = "MIND-R01";
	struct live_seed state = {0}, empty = {0};
	int i;

	assert(!seed_publish(&state, NULL, put) && !calls);
	assert(seed_take(&state, data, 72));
	for (i = 8; i < 72; i++)
		data[i] = i;
	for (i = 0; i <= 73; i++)
		if (i != 72)
			assert(seed_take(&state, data, i));
	assert(!seed_take(&state, data, 72));
	assert(seed_bind(&state, data + 9, 1));
	assert(!memcmp(&state, &empty, sizeof(state)));
	assert(!seed_take(&state, data, 72));
	assert(seed_bind(&state, data + 8, 0));
	assert(!seed_take(&state, data, 72));
	assert(!seed_publish(&state, NULL, put) && !calls);
	assert(!seed_take(&state, data, 72));
	assert(!seed_bind(&state, data + 8, 1));
	assert(!seed_publish(&state, data + 40, put) && calls == 1);
	assert(!memcmp(&state, &empty, sizeof(state)));
	assert(!seed_publish(&state, data + 40, put) && calls == 1);
	assert(!seed_take(&state, data, 72));
	assert(!seed_bind(&state, data + 8, 1));
	assert(seed_publish(&state, NULL, put) && calls == 2);
	assert(!memcmp(&state, &empty, sizeof(state)));
	assert(!seed_take(&state, data, 72));
	data[0] ^= 1;
	assert(seed_take(&state, data, 72));
	assert(!memcmp(&state, &empty, sizeof(state)));
	return 0;
}
