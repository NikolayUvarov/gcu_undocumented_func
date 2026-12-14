// SPDX-License-Identifier: GPL-2.0
// Host checks for the JR510 probe. Include the generated header from the U-Boot work tree.
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;

static u16 get16(const u8 *p)
{
	return p[0] | ((u16)p[1] << 8);
}

#include "files/board/jlq/jr510/wlfw_probe.h"
#include "wlfw_requests.h"

int main(void)
{
	u8 rsp[] = { 2, 11, 0, 0x23, 0, 7, 0, 2, 4, 0, 0, 0, 0, 0 };
	u8 ready[] = { 4, 3, 0, 0x21, 0, 0, 0 };
	u8 extra[21];
	unsigned int i;

	assert(sizeof(wlfw_cfg) == 574 && sizeof(wlfw_mode) == 18);
	assert(get16(wlfw_cfg + 3) == wlfw_expected(8));
	assert(get16(wlfw_cfg + 5) == sizeof(wlfw_cfg) - 7);
	assert(wlfw_cfg[22] == 0x11 && wlfw_cfg[25] == 12);
	assert(wlfw_cfg[266] == 0x12 && wlfw_cfg[269] == 21);
	assert(wlfw_cfg[522] == 0x13 && wlfw_cfg[525] == 12);
	assert(get16(wlfw_mode + 3) == wlfw_expected(10));
	assert(get16(wlfw_mode + 5) == sizeof(wlfw_mode) - 7);
	assert(!memcmp(wlfw_mode + 7, (u8[]){1,4,0,0,0,0,0,0x10,1,0,0}, 11));
	assert(wlfw_ready(ready, sizeof(ready), 6));
	assert(wlfw_ready(ready, sizeof(ready), 7));
	assert(!wlfw_ready(ready, sizeof(ready), 5));
	assert(!wlfw_ready(ready, sizeof(ready), 8));
	assert(!wlfw_ready(ready, sizeof(ready) - 1, 7));
	assert(wlfw_ack(rsp, sizeof(rsp), 11, wlfw_expected(8)));
	assert(!wlfw_ack(rsp, sizeof(rsp), 12, wlfw_expected(8)));
	assert(!wlfw_ack(rsp, sizeof(rsp), 11, wlfw_expected(10)));
	for (i = 0; i < sizeof(rsp); i++) {
		assert(!wlfw_ack(rsp, i, 11, 0x23));
		rsp[i] ^= 1;
		assert(!wlfw_ack(rsp, sizeof(rsp), 11, 0x23));
		rsp[i] ^= 1;
	}
	memcpy(extra, rsp, sizeof(rsp));
	memcpy(extra + sizeof(rsp), rsp + 7, 7);
	extra[5] = 14;
	assert(!wlfw_ack(extra, sizeof(extra), 11, 0x23));
	extra[7] = 0x10;
	assert(wlfw_ack(extra, sizeof(extra), 11, 0x23));
	extra[15] = 5;
	assert(!wlfw_ack(extra, sizeof(extra), 11, 0x23));
	assert(!wlfw_expected(7) && !wlfw_expected(9) && !wlfw_expected(11));
	puts("JR510 WLFW request layouts, READY ordering and response checks passed");
	return 0;
}
