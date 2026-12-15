/* SPDX-License-Identifier: GPL-2.0 */
/* Exercise the actual Novatek file installer with a synthetic SD backend. */
#include <assert.h>
#include <stdbool.h>
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include "files/board/jlq/jr510/live_seed.h"

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long ulong, phys_addr_t;
#define U_BOOT_CMD(...)
#define CMD_RET_SUCCESS 0
#define CMD_RET_FAILURE 1
#define SZ_1M 1048576
#define CONFIG_MIND_SD_TOUCH 1
#define CONFIG_FASTBOOT_BUF_SIZE 237568
#define CONFIG_FASTBOOT_BUF_ADDR ((ulong)packet)
#define SD_RECORD_BYTES 80
#define __aligned(n) __attribute__((aligned(n)))
#define LMB_NOOVERWRITE 4
struct cmd_tbl;
static u8 packet[CONFIG_FASTBOOT_BUF_SIZE], dir[3];
static int written, existing, bad, failed_read, short_write, enabled;
static bool valid, loader;
static int sd_size(const char *, loff_t *);
static int fs_write(const char *, ulong, ulong, loff_t, loff_t *);
static int fs_read(const char *, ulong, ulong, loff_t, loff_t *);
static int fs_mkdir(const char *);
static int sd_select(void) { return 0; }
static bool sd_root(void) { return loader; }
static bool sd_read(u8 *state) { memset(state, 7, SD_RECORD_BYTES); return valid; }
static int lmb_alloc_mem(int type, ulong align, phys_addr_t *addr, ulong size, int flags)
{
	assert(*addr == CONFIG_FASTBOOT_BUF_ADDR && size == sizeof(packet) && flags == LMB_NOOVERWRITE);
	return 0;
}
#define LMB_MEM_ALLOC_ADDR 1
static void lmb_free(ulong base, ulong size, int flags) { assert(base == (ulong)packet && size == sizeof(packet)); }
static void flush_dcache_range(ulong start, ulong end) { assert(end == start + sizeof(packet)); }
static void sha256_csum_wd(const u8 *, ulong, u8 *, int);
#include "files/board/jlq/jr510/sd_touch.h"

int mind_touch_setup(void) { enabled++; return 0; }
static void sha256_csum_wd(const u8 *data, ulong len, u8 *out, int block)
{
	assert(len == TOUCH_BYTES && block == SZ_1M);
	memcpy(out, touch_hash[data[0] == 2], 32);
	if (data[0] < 1 || data[0] > 2)
		out[0] ^= 1;
}
static int file(const char *path)
{
	assert(!strcmp(path, TOUCH_DIR "/novatek_ts_fw_lv.bin") || !strcmp(path, TOUCH_DIR "/novatek_ts_fw.bin"));
	return !strcmp(path, TOUCH_DIR "/novatek_ts_fw.bin");
}
static int directory(const char *path)
{
	if (!strcmp(path, "/data")) return 0;
	if (!strcmp(path, "/data/firmware")) return 1;
	if (!strcmp(path, TOUCH_DIR)) return 2;
	return -1;
}
static int sd_size(const char *path, loff_t *len)
{
	int d = directory(path);

	*len = d >= 0 ? 0 : TOUCH_BYTES;
	if (d >= 0)
		return dir[d] ? 0 : -ENOENT;
	return existing & (1 << file(path)) ? 0 : -ENOENT;
}
static int fs_mkdir(const char *path)
{
	int d = directory(path);

	assert(d >= 0 && !dir[d] && (!d || dir[d - 1]));
	dir[d] = 1;
	return 0;
}
static int fs_write(const char *path, ulong addr, ulong off, loff_t len, loff_t *done)
{
	int i = file(path);

	assert(dir[2] && !off && len == TOUCH_BYTES && !(existing & (1 << i)));
	assert(addr == (ulong)packet + i * TOUCH_BYTES && *(u8 *)addr == i + 1);
	*done = len - short_write;
	written++;
	existing |= 1 << i;
	return 0;
}
static int fs_read(const char *path, ulong addr, ulong off, loff_t len, loff_t *done)
{
	int i = file(path);

	assert(existing & (1 << i));
	assert(len == TOUCH_BYTES && !off);
	memset((void *)addr, bad ? 0 : i + 1, len);
	*done = len;
	return failed_read ? -EIO : 0;
}
static void prepare(int present)
{
	memset(packet, 1, TOUCH_BYTES);
	memset(packet + TOUCH_BYTES, 2, TOUCH_BYTES);
	existing = present;
	written = short_write = enabled = failed_read = bad = 0;
	valid = loader = true;
	touch_window = touch_buffer = false;
	memset(dir, present ? 1 : 0, sizeof(dir));
}
static bool offer(void) { return !do_touch_files(NULL, 0, 0, NULL); }
static bool install(void) { return touch_install(packet, sizeof(packet)); }
static bool bus(void) { return !do_touch_bus(NULL, 0, 0, NULL); }

int main(void)
{
	int i;

	for (i = 0; i < 3; i++) {
		prepare(i);
		assert(!install() && offer());
		assert(!touch_install(packet, sizeof(packet) - 1));
		assert(install() && !install() && written == (i ? 1 : 2));
		assert(bus() && enabled == 1 && !offer());
	}
	prepare(0);
	valid = false;
	assert(!offer() && !install() && !bus() && !written);
	valid = true;
	loader = false;
	assert(!offer() && !bus() && !written);
	prepare(1);
	bad = 1;
	assert(!offer() && !bus() && !written);
	prepare(3);
	assert(!offer() && bus() && enabled && !written);
	for (i = 0; i < 2; i++) {
		prepare(0);
		assert(offer());
		packet[i * TOUCH_BYTES] = 0;
		assert(!install() && !written && !dir[0] && !bus());
	}
	prepare(0);
	assert(offer());
	valid = false;
	assert(!install() && !written);
	prepare(0);
	assert(offer());
	short_write = 1;
	assert(!install() && !bus());
	prepare(0);
	assert(offer());
	failed_read = 1;
	assert(!install() && !bus());
	prepare(0);
	assert(offer() && !bus() && !install() && !written);
	return 0;
}
