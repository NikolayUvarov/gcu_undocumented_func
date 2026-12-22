// SPDX-License-Identifier: GPL-2.0
/* Exercise only fixed synthetic firmware markers against an in-memory model of the enrolled FAT16 layout. */
#include <assert.h>
#include <errno.h>
#include <malloc.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "files/board/jlq/jr510/live_seed.h"

typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef unsigned long phys_addr_t;
#define __aligned(n) __attribute__((aligned(n)))
#define CONFIG_FASTBOOT_BUF_SIZE 0x302e000U
#define CONFIG_FASTBOOT_BUF_ADDR ((ulong)packet)
#define SD_RECORD_BYTES 80
#define U_BOOT_CMD(...)
#define CMD_RET_FAILURE 1
#define CMD_RET_SUCCESS 0
#define SZ_1M 1048576U
#define LMB_MEM_ALLOC_ADDR 1
#define LMB_NOOVERWRITE 2
#define ARRAY_SIZE(a) (sizeof(a) / sizeof(*a))
#define DIV_ROUND_UP(n,d) (((n) + (d) - 1) / (d))
struct cmd_tbl;
struct disk_partition { ulong start, size, blksz; };
struct blk_desc { u32 blksz, devnum, hwpart, uclass_id; };
static u8 packet[CONFIG_FASTBOOT_BUF_SIZE];
static bool touch_buffer;
static int files, written, dirs, free_count, stamp, fault;
static u16 get_unaligned_le16(const u8 *p) { u16 v; memcpy(&v, p, 2); return v; }
static u32 get_unaligned_le32(const u8 *p) { u32 v; memcpy(&v, p, 4); return v; }
static int blk_get_device_part_str(const char *dev, const char *part, struct blk_desc **blk,
				   struct disk_partition *disk, int allow)
{
	static struct blk_desc desc = { 512, 0, 0, 1 };

	assert(!strcmp(dev, "mmc") && !strcmp(part, "0:1") && !allow);
	*blk = &desc;
	*disk = (struct disk_partition){ 63, 1032129, 512 };
	return 1;
}
static void blkcache_invalidate(int id, int n) { assert(id == 1 && !n); }
static int blk_dread(struct blk_desc *d, u32 start, u32 count, u8 *out)
{
	memset(out, 0, count * 512);
	if (start == 63) {
		assert(count == 1);
		out[12] = 2;
		out[13] = fault == 1 ? 8 : 16;
		out[14] = 1;
		out[16] = 2;
		out[18] = 2;
		out[22] = 252;
		memcpy(out + 32, &(u32){1032129}, 4);
		memcpy(out + 43, "MIND CORE  FAT16   ", 19);
		out[510] = 0x55;
		out[511] = 0xaa;
	} else {
		assert(start == 64 && count == 504);
		memset(out, 0xff, (64476 - free_count) * 2);
		if (fault == 3) memcpy(out + 100, &(u16){50}, 2);
		memcpy(out + 252 * 512, out, 252 * 512);
		if (fault == 2) out[1024] ^= 1;
	}
	return count - (fault == 4);
}
static bool touch_card(void) { return fault != 5; }
static int touch_missing(void) { return fault == 6; }
static bool sd_read(u8 *state) { memset(state, stamp, 80); return true; }
static int sd_select(void) { return 0; }
static int lmb_alloc_mem(int type, int align, ulong *addr, ulong size, int mode)
{
	assert(*addr == CONFIG_FASTBOOT_BUF_ADDR && size == CONFIG_FASTBOOT_BUF_SIZE && mode == 2);
	return fault == 7;
}
static void flush_dcache_range(ulong a, ulong b) { assert(a == (ulong)packet && b == a + sizeof(packet)); }
static int sd_size(const char *, loff_t *);
static bool touch_dir(const char *);
static void sha256_csum_wd(const u8 *, u32, u8 *, int);
static int fs_read(const char *, ulong, ulong, ulong, loff_t *);
static int fs_write(const char *, ulong, ulong, ulong, loff_t *);
#include "files/board/jlq/jr510/sd_release.h"

static int file(const char *path)
{
	for (int i = 0; i < 3; i++)
		if (!strcmp(path, release_files[i].name))
			return i;
	abort();
}
static bool touch_dir(const char *path)
{
	assert(!strcmp(path, dirs ? RELEASE_DIR : "/data/firmware/qcom"));
	dirs++;
	return true;
}
static int sd_size(const char *path, loff_t *len)
{
	int i = file(path);

	*len = release_files[i].size;
	return files & (1 << i) ? 0 : -ENOENT;
}
static void sha256_csum_wd(const u8 *addr, u32 size, u8 *out, int block)
{
	for (int i = 0; i < 3; i++) {
		if (addr != packet + release_files[i].offset) continue;
		assert(size == release_files[i].size && block == SZ_1M);
		memcpy(out, release_files[i].sum, 32);
		if (*addr != i + 1) out[0] ^= 1;
		return;
	}
	abort();
}
static int fs_read(const char *path, ulong addr, ulong off, ulong len, loff_t *done)
{
	int i = file(path);

	assert(files & (1 << i));
	assert(addr == (ulong)packet + release_files[i].offset && !off && len == release_files[i].size);
	*(u8 *)addr = fault == 8 ? 0 : i + 1;
	*done = len;
	return fault == 9;
}
static int fs_write(const char *path, ulong addr, ulong off, ulong len, loff_t *done)
{
	int i = file(path);

	assert(dirs == 2 && !(files & (1 << i)));
	assert(addr == (ulong)packet + release_files[i].offset && !off && len == release_files[i].size);
	assert(*(u8 *)addr == i + 1);
	*done = len - (fault == 10);
	files |= 1 << i;
	written |= 1 << i;
	return 0;
}
static void reset(int present)
{
	files = present;
	dirs = written = fault = 0;
	touch_buffer = false;
	stamp = 1;
	free_count = 6183;
	memset(packet, 0, sizeof(packet));
	for (int i = 0; i < 3; i++)
		packet[release_files[i].offset] = i + 1;
}
static bool offer(void) { return !do_release_files(NULL, 0, 0, NULL); }
static bool install(void) { return release_install(packet, sizeof(packet)); }
int main(void)
{
	int i;

	for (i = 0; i < 7; i++) {
		reset(i);
		assert(!install() && offer());
		assert(!release_install(packet, sizeof(packet) - 1));
		assert(install() && written == (7 ^ i) && !install());
		assert(!packet[0] && !packet[release_files[1].offset] && !packet[release_files[2].offset]);
	}
	reset(7);
	assert(!offer() && !install());
	reset(0);
	free_count--;
	assert(!offer() && !written);
	for (i = 1; i <= 7; i++) {
		reset(0);
		fault = i;
		assert(!offer() && !install() && !written);
	}
	for (i = 0; i < 3; i++) {
		reset(0);
		assert(offer());
		packet[release_files[i].offset] = 0;
		assert(!install() && !written && !dirs);
	}
	reset(0);
	assert(offer());
	packet[sizeof(packet) - 1] = 1;
	assert(!install() && !written);
	reset(0);
	assert(offer());
	stamp++;
	assert(!install() && !written);
	reset(0);
	assert(offer());
	free_count = 100;
	assert(!install() && !written);
	reset(1);
	assert(offer());
	fault = 8;
	assert(!install() && !written && !dirs);
	reset(0);
	assert(offer());
	fault = 9;
	assert(!install() && written == 7);
	reset(0);
	assert(offer());
	fault = 10;
	assert(!install() && written == 1);
	return 0;
}
