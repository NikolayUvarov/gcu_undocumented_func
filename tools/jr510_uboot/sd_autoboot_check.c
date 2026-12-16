/* SPDX-License-Identifier: GPL-2.0 */
/* 100005-MOB-0063. The board code against a model of the PMIC and one test FAT. */
#include <assert.h>
#include <errno.h>
#include <openssl/sha.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "files/board/jlq/jr510/live_seed.h"

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long ulong;
#define __aligned(n) __attribute__((aligned(n)))
#define U_BOOT_CMD(...)
#define CMD_RET_FAILURE 1
#define CMD_RET_SUCCESS 0
#define FS_TYPE_FAT 1
#define SZ_1M 1048576
#define WCN_OFF 0
struct udevice { int value; };
struct blk_desc;
struct cmd_tbl;
struct disk_partition { ulong start, size, blksz; };
static struct board { void *fdt_blob; } board, *gd = &board;
static struct live_seed boot_seed;
static int trial_utc, modem_phase, from_dtb = 1, kept_bad;
static bool wrong, slot = true, enrolled, read_error, write_error, short_write, stale, recovery;
static u8 stored[80], root[32];
static int writes, failure, enable = 128;
static u32 counter = 0x02b9e9b5, delta = 1;

static void sha256_csum_wd(const u8 *p, unsigned int n, u8 *out, int block)
{
	if (p == (const u8 *)0xc8000000) {
		assert(n == 161280);
		memcpy(out, root, 32);
		out[0] ^= wrong;
	} else {
		assert(SHA256(p, n, out));
	}
}
static struct udevice *mind_pmic(void) { static struct udevice dummy; return &dummy; }
static int pmic_reg_read(struct udevice *d, unsigned int reg)
{
	if (failure)
		return -EIO;
	if (reg == 0x6046)
		return enable;
	assert(reg >= 0x6048 && reg <= 0x604b);
	return counter >> (8 * (reg - 0x6048)) & 255;
}
static void mdelay(unsigned int ms) { assert(ms == 1100); counter += delta; }
static int fs_set_blk_dev(const char *dev, const char *part, int type)
{
	assert(!strcmp(dev, "mmc") && !strcmp(part, "0:1") && type == FS_TYPE_FAT);
	return 0;
}
static int fs_size(const char *path, loff_t *len)
{
	if (!strcmp(path, "/EFI/BOOT/BOOTAA64.EFI"))
		*len = 161280;
	else if (!strcmp(path, "/MIND/BOOT0") || !strcmp(path, "/MIND/BOOT1"))
		*len = slot ? 512 : 0;
	else if (!strcmp(path, "/system"))
		*len = 0;
	else if (!enrolled)
		return -ENOENT;
	else if (!strcmp(path, "/system/bootrng"))
		*len = 0;
	else {
		assert(!strcmp(path, "/system/bootrng/seed"));
		*len = sizeof(stored);
	}
	return 0;
}
static int fs_mkdir(const char *path)
{
	assert(!strcmp(path, "/system/bootrng") && !enrolled);
	enrolled = true;
	return 0;
}
static int fs_write(const char *path, ulong data, ulong off, loff_t len, loff_t *done)
{
	assert(!strcmp(path, "/system/bootrng/seed") && !off && len == sizeof(stored));
	writes++;
	if (write_error)
		return -EIO;
	if (!stale)
		memcpy(stored, (void *)data, len);
	*done = len - short_write;
	return 0;
}
static int fs_read(const char *path, ulong data, ulong off, loff_t len, loff_t *done)
{
	assert(!strcmp(path, "/system/bootrng/seed") && !off && len == sizeof(stored));
	if (read_error)
		return -EIO;
	memcpy((void *)data, stored, len);
	*done = len;
	return 0;
}
static int blk_get_device_part_str(const char *dev, const char *part, struct blk_desc **desc,
				   struct disk_partition *info, int whole)
{
	assert(!strcmp(dev, "mmc") && !strcmp(part, "0:1") && !whole);
	*info = (struct disk_partition){63, 1032129, 512};
	return 1;
}
static int run_command(const char *cmd, int flags)
{
	assert(!strcmp(cmd, "load mmc 0:1 0xc8000000 /EFI/BOOT/BOOTAA64.EFI 27600"));
	return 0;
}
static int wcn_board(const void *tree) { return 1; }
static int env_get_yesno(const char *name) { return !strcmp(name, "mind_auto"); }
static int env_get_hex(const char *name, int def) { return !strcmp(name, "filesize") ? 161280 : 0; }
static void env_set(const char *name, const char *value)
{
	assert(!strcmp(name, "mind_recover") && !strcmp(value, "1"));
	recovery = true;
}
static ulong get_timer(ulong start) { return 127; }

#ifdef CONFIG_MIND_SD_WCN_TOUCH
static int panel_missing, panel_error, radio_result, checked, panels, radios;
static bool radio_owned;
static int touch_missing(void)
{
	assert(boot_seed.state == 2);
	checked++;
	return panel_missing;
}
static int mind_touch_setup(void)
{
	assert(!panel_missing);
	panels++;
	return panel_error;
}
static const char *env_get(const char *name)
{
	assert(!strcmp(name, "serial#"));
	return "id0";
}
static int radio_start(const char *serial)
{
	assert(!strcmp(serial, "id0") && checked == radios + 1 && boot_seed.state == 2);
	radios++;
	radio_owned = radio_result == 1;
	return radio_result;
}
#endif

#include "files/board/jlq/jr510/sd_autoboot.h"

static bool start(void)
{
	seed_wipe(&boot_seed, sizeof(boot_seed));
	sd_handoff = false;
	recovery = false;
	sd_stamp = 0;
	bool result = do_mind_auto_sd(NULL, 0, 0, NULL) == CMD_RET_SUCCESS;
	assert(sd_handoff == result && boot_seed.state == 2 * result);
	return result;
}

#ifdef CONFIG_MIND_SD_WCN_TOUCH
int main(void)
{
	u8 secret[32] = {1};
	int i;

	memcpy(root, sd_root_hash, sizeof(root));
	assert(!start() && !recovery && !writes);
	enrolled = true;
	assert(!start() && !writes);
	sd_record(stored, secret, counter, 1797357787);
	wrong = true;
	assert(!start() && !writes);
	wrong = false;
	stale = true;
	assert(!start() && writes == 1 && !checked && !panels && !radios);
	stale = false;
	for (i = -1; i <= 3; i++) {
		panel_missing = i;
		radio_result = i & 1;
		assert(start() && checked == i + 2 && panels == (i >= 0));
		assert(radio_owned == radio_result);
	}
	panel_missing = 0;
	panel_error = -1;
	radio_result = 1;
	assert(start() && radio_owned && panels == 2);
	panel_error = 0;
	radio_result = -1;
	assert(!start() && !radio_owned && !recovery && radios == 7 && panels == 3);
	assert(!memcmp(&boot_seed, &(struct live_seed){0}, sizeof(boot_seed)));
	return 0;
}
#else
int main(void)
{
	u8 packet[76] = "MIND-A01", saved[80], first[32];
	const u32 now = 1797357787;
	int i;

	/* PM6125 snapshots at 18:03:07 and 18:03:10 UTC on 2026-12-15. */
	assert(sd_utc(now, 0x02b9e9b5, 0x02b9e9b8) == 1797357790);
	memcpy(root, sd_root_hash, sizeof(root));
	memcpy(packet + 8, root, 32);
	sd_put(packet + 72, now);
	assert(!start() && recovery && !writes);
	assert(!sd_enroll(packet, sizeof(packet)));
	packet[40] = 1;
	assert(!sd_enroll(packet, 75));
	packet[8] ^= 1;
	assert(!sd_enroll(packet, sizeof(packet)));
	packet[8] ^= 1;
	wrong = true;
	assert(!sd_enroll(packet, sizeof(packet)) && !writes);
	wrong = false;
	assert(sd_enroll(packet, sizeof(packet)) && writes == 1);
	assert(!sd_enroll(packet, sizeof(packet)) && writes == 1);
	assert(sd_valid(stored));
	memcpy(saved, stored, sizeof(saved));
	for (i = 0; i < sizeof(stored); i++) {
		stored[i] ^= 1;
		assert(!sd_valid(stored));
		stored[i] ^= 1;
	}
	stored[0] ^= 1;
	assert(!start() && !recovery && writes == 1);
	assert(!sd_enroll(packet, sizeof(packet)));
	memcpy(stored, saved, sizeof(saved));
	wrong = true;
	assert(!start() && writes == 1);
	wrong = false;
	slot = false;
	assert(!start() && !recovery && writes == 1);
	slot = true;
	read_error = true;
	assert(!start() && writes == 1);
	read_error = false;
	write_error = true;
	assert(!start() && writes == 2);
	write_error = false;
	stale = true;
	assert(!start() && writes == 3);
	stale = false;
	short_write = true;
	assert(!start() && writes == 4);
	short_write = false;
	assert(start() && sd_stamp == now + 5);
	memcpy(first, boot_seed.bytes, 32);
	assert(memcmp(first, stored + 16, 32));
	assert(start() && sd_stamp == now + 6 && memcmp(first, boot_seed.bytes, 32));
	failure = 1;
	assert(start() && !sd_stamp && sd_get(stored + 12) == now + 6);
	failure = 0;
	counter += 20;
	assert(start() && sd_stamp == now + 27);
	counter = 1;
	assert(start() && !sd_stamp && !sd_get(stored + 8) && !sd_get(stored + 12));
	memcpy(stored, saved, sizeof(saved));
	delta = 0;
	assert(start() && !sd_stamp && sd_valid(stored));
	assert(!sd_utc(now, 0xffffffff, 4) && !sd_utc(now, 9, 9));
	assert(!sd_utc(now, 1, 0xffffffff) && !sd_utc(SD_STAMP_END - 1, 1, 2));
	assert(sd_utc(SD_STAMP_END - 2, 1, 2) == SD_STAMP_END - 1);
	return 0;
}
#endif
