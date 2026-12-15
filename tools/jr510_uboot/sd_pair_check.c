// SPDX-License-Identifier: GPL-2.0
/* The eMMC helper under synthetic SDHCI. The test copies only the board source, with the RAM address redirected. */
#include <assert.h>
#include <errno.h>
#include <openssl/sha.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <zlib.h>

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef uint64_t u64;
#define __aligned(n) __attribute__((aligned(n)))
#define BIT(n) (1U << (n))
#define CONFIG_MIND_SD_WCN 1

static u8 memory[0x600000], input[8704], extended[512];
static u32 readl(ulong addr);
static u16 readw(ulong addr);
static void writeb(u8 val, ulong addr);
static void writew(u16 val, ulong addr);
static void writel(u32 val, ulong addr);
static void udelay(int n) { assert(n == 100); }
static ulong get_timer(ulong n) { static ulong t; return ++t - n; }
static void put_unaligned_le32(u32 v, u8 *p) { memcpy(p, &v, 4); }
static u32 get_unaligned_le32(const u8 *p) { u32 v; memcpy(&v, p, 4); return v; }
static u64 get_unaligned_le64(const u8 *p) { u64 v; memcpy(&v, p, 8); return v; }
static u32 get_unaligned_be32(const u8 *p) { return __builtin_bswap32(get_unaligned_le32(p)); }
static void sha256_csum_wd(u8 *p, u32 n, u8 *out, int block) { assert(block == 65536 && SHA256(p, n, out)); }
#include "mock_rpmb.c"

static u16 xfer = 1, size = 2, count = 3, clock_en = 4;
static u32 arg = 5, en = 6, ready, status, last_cmd, words, first, second, commands, resets, fault, next;
static bool do_error;

static u16 readw(ulong addr)
{
	switch (addr - EMMC) {
	case SD_CLOCK: return clock_en;
	case SD_BLKSIZE: return size;
	case SD_BLKCNT: return count;
	case SD_XFER: return xfer;
	default: abort();
	}
}

static u32 readl(ulong addr)
{
	switch (addr - EMMC) {
	case SD_ARG: return arg;
	case SD_INT_EN: return en;
	case SD_PRESENT: return status;
	case SD_INT: return ready;
	case SD_RESP0: return 0;
	case SD_DATA: {
		u32 pos = 4 * words++;

		assert(pos < count * FRAME);
		if (pos + 4 == count * FRAME)
			ready = INT_XFER_DONE;
		assert(xfer & XFER_READ);
		if (last_cmd == 8)
			return get_unaligned_le32(extended + pos);
		if (!arg)
			return get_unaligned_le32(input + pos);
		return arg >= 8192 ? 0x02020202 : 0x01010101;
	}
	default: abort();
	}
}

static void writel(u32 val, ulong addr)
{
	switch (addr - EMMC) {
	case SD_ARG: arg = val; break;
	case SD_INT_EN: en = val; break;
	case SD_INT: ready &= ~val; if (val == INT_READ_READY) ready |= INT_READ_READY; break;
	default: abort();
	}
}

static void writeb(u8 val, ulong addr)
{
	assert(do_error && addr == EMMC + SD_RESET && val == 6);
	resets++;
}

static void writew(u16 val, ulong addr)
{
	switch (addr - EMMC) {
	case SD_XFER: xfer = val; break;
	case SD_BLKSIZE: size = val; break;
	case SD_BLKCNT: count = val; break;
	case SD_CMD:
		commands++;
		last_cmd = val >> 8;
		words = 0;
		ready = INT_CMD_DONE;
		if (last_cmd == 23) {
			assert(!xfer && arg && arg <= 128);
			next = arg;
			break;
		}
		assert(size == FRAME && (xfer & XFER_READ) && (val & CMD_DATA));
		ready |= INT_READ_READY;
		if (last_cmd == 8) {
			assert(!arg && count == 1);
			break;
		}
		assert(last_cmd == 18 && count == next && (xfer & XFER_MULTI));
		next = 0;
		if (!arg) {
			assert(count == PAIR_GPT_SECTORS);
		} else if (arg < 8192) {
			assert(arg == 2048 + first && count == 128 && first < PAIR_SECTORS);
			first += count;
		} else {
			assert(arg == 8192 + second && count == 128 && second < PAIR_SECTORS);
			second += count;
		}
		if (fault && arg == fault) {
			do_error = true;
			ready = INT_ERROR;
		}
		break;
	default: abort();
	}
}

int main(int argc, char **argv)
{
	u8 pin[64];
	int mode;
	bool ok;

	assert(argc == 2 && fread(pin, 1, sizeof(pin), stdin) == sizeof(pin));
	assert(fread(input, 1, sizeof(input), stdin) == sizeof(input));
	assert(sizeof(memory) == 2 * PAIR_BYTES);
	mode = atoi(argv[1]);
	put_unaligned_le32(32768, extended + 212);
	if (mode == 3) extended[EXT_CSD_PART_CONFIG] = PART_ACCESS_RPMB;
	if (mode == 4) clock_en = 0;
	if (mode == 5) status = PRESENT_CMD_INHIBIT;
	if (mode == 6) fault = 8320;
	if (mode == 7) pin[63] ^= 1;
	ok = mind_radio_pair(mode == 2 ? "different" : "sample", pin);
	assert(ok == (mode == 0));
	assert(xfer == 1 && size == 2 && count == 3 && arg == 5 && en == 6);
	assert(!memcmp(ext_csd, (u8[512]) {0}, FRAME));
	assert(resets == (mode == 6));
	if (mode == 4 || mode == 5) assert(!commands);
	if (mode == 3) assert(commands == 1);
	if (mode == 1 || mode == 2) assert(commands == 3);
	if (mode >= 1 && mode <= 5) assert(!first && !second);
	if (!mode || mode == 7) assert(first == PAIR_SECTORS && second == PAIR_SECTORS);
	for (unsigned int i = 0; i < sizeof(memory); i++)
		assert(memory[i] == (ok ? (i < PAIR_BYTES ? 1 : 2) : 0));
	return 0;
}
