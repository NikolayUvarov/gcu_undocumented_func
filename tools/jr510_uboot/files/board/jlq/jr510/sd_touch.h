/* SPDX-License-Identifier: GPL-2.0 */
/* Already enrolled SD only. The BOE panel uses LV. Both names and digests are fixed (100005-MOB-0066). */
#ifndef MIND_SD_TOUCH_H
#define MIND_SD_TOUCH_H
#include <malloc.h>

#define TOUCH_DIR "/data/firmware/novatek"
#define TOUCH_BYTES 118784U
static const char *const touch_path[] = {
	TOUCH_DIR "/novatek_ts_fw_lv.bin", TOUCH_DIR "/novatek_ts_fw.bin",
};
static const u8 touch_hash[2][32] = {
	{
		0x7e, 0xee, 0x0b, 0x71, 0xd8, 0x73, 0x3f, 0xc8, 0x4d, 0x1a, 0xe7, 0xa4, 0x38, 0x5b, 0x40, 0x17,
		0x11, 0xe0, 0x93, 0x37, 0x41, 0x0c, 0x68, 0x8a, 0xf2, 0x1b, 0x07, 0xde, 0x13, 0x75, 0xb0, 0x8e,
	}, {
		0x6b, 0xca, 0x0c, 0xaa, 0x5a, 0x34, 0x5f, 0x78, 0x36, 0x72, 0xa0, 0x53, 0x67, 0x54, 0x9a, 0x4d,
		0x4c, 0x5d, 0xf1, 0xec, 0x1e, 0xad, 0xd7, 0xfb, 0xfb, 0x12, 0x20, 0x2d, 0x64, 0xf4, 0x71, 0x59,
	},
};

int mind_touch_setup(void);
int mind_touch_fixup(void *blob);
#ifdef CONFIG_MIND_SD_TOUCH
#ifndef CONFIG_MIND_SD_RADIO_FILES
static bool touch_window;
#endif
static bool touch_buffer;
#endif

static bool touch_digest(const u8 *bytes, int file)
{
	u8 digest[32];

	sha256_csum_wd(bytes, TOUCH_BYTES, digest, SZ_1M);
	return !memcmp(digest, touch_hash[file], sizeof(digest));
}

/* Refuse a wrong existing file. A missing file can be installed once. */
static int touch_missing(void)
{
	u8 *buf = memalign(64, TOUCH_BYTES);
	int i, missing = 0;
	loff_t len;

	if (!buf)
		return -1;
	for (i = 0; i < 2; i++) {
		int rc = sd_size(touch_path[i], &len);

		if (rc == -ENOENT) {
			missing |= 1 << i;
		} else if (rc || len != TOUCH_BYTES || sd_select() ||
			   fs_read(touch_path[i], (ulong)buf, 0, TOUCH_BYTES, &len) || len != TOUCH_BYTES ||
			   !touch_digest(buf, i)) {
			missing = -1;
			break;
		}
	}
	seed_wipe(buf, TOUCH_BYTES);
	free(buf);
	return missing;
}

#ifdef CONFIG_MIND_SD_TOUCH
static bool touch_card(void)
{
	u8 state[SD_RECORD_BYTES] __aligned(64);
	bool valid = sd_root() && sd_read(state);

	seed_wipe(state, sizeof(state));
	return valid;
}

static bool touch_dir(const char *dir)
{
	loff_t len;
	int ret = sd_size(dir, &len);

	if (ret == -ENOENT && !sd_select() && !fs_mkdir(dir))
		ret = sd_size(dir, &len);
	return !ret && !len;
}

#ifndef CONFIG_MIND_SD_RADIO_FILES
static bool touch_install(u8 *bytes, u32 len)
{
	loff_t written;
	int i, missing;
	bool ok = false;

	if (!touch_window || (ulong)bytes != CONFIG_FASTBOOT_BUF_ADDR || len != 2 * TOUCH_BYTES)
		return false;
	touch_window = false;
	if (!touch_digest(bytes, 0) || !touch_digest(bytes + TOUCH_BYTES, 1) || !touch_card())
		goto out;
	missing = touch_missing();
	if (missing <= 0 || !touch_dir("/data") || !touch_dir("/data/firmware") || !touch_dir(TOUCH_DIR))
		goto out;
	for (i = 0; i < 2; i++) {
		if (!(missing & (1 << i)))
			continue;
		if (sd_size(touch_path[i], &written) != -ENOENT || sd_select() ||
		    fs_write(touch_path[i], (ulong)(bytes + i * TOUCH_BYTES), 0, TOUCH_BYTES, &written) ||
		    written != TOUCH_BYTES)
			goto out;
	}
	ok = touch_missing() == 0;
out:
	seed_wipe(bytes, len);
	flush_dcache_range((ulong)bytes, (ulong)bytes + len);
	return ok;
}

static int do_touch_files(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	phys_addr_t base = CONFIG_FASTBOOT_BUF_ADDR;

	touch_window = touch_card() && touch_missing() > 0 && CONFIG_FASTBOOT_BUF_SIZE == 2 * TOUCH_BYTES &&
		       !lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &base, CONFIG_FASTBOOT_BUF_SIZE, LMB_NOOVERWRITE) &&
		       base == CONFIG_FASTBOOT_BUF_ADDR;
	touch_buffer = touch_window;
	return touch_window ? CMD_RET_SUCCESS : CMD_RET_FAILURE;
}

#endif

#ifdef CONFIG_MIND_SD_RADIO_FILES
static void release_forget(void);
#endif

static int do_touch_bus(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
#ifdef CONFIG_MIND_SD_RADIO_FILES
	release_forget();
#else
	touch_window = false;
#endif
	if (touch_buffer) {
		seed_wipe((void *)CONFIG_FASTBOOT_BUF_ADDR, CONFIG_FASTBOOT_BUF_SIZE);
		flush_dcache_range(CONFIG_FASTBOOT_BUF_ADDR, CONFIG_FASTBOOT_BUF_ADDR + CONFIG_FASTBOOT_BUF_SIZE);
		lmb_free(CONFIG_FASTBOOT_BUF_ADDR, CONFIG_FASTBOOT_BUF_SIZE, LMB_NOOVERWRITE);
		touch_buffer = false;
	}
	if (!touch_card() || touch_missing()) {
		printf("MIND SD: missing or unverified Novatek files, touch disabled\n");
		return CMD_RET_FAILURE;
	}
	return mind_touch_setup() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

#ifndef CONFIG_MIND_SD_RADIO_FILES
U_BOOT_CMD(mind_touch_files, 1, 0, do_touch_files, "open the one-time Novatek transfer if needed", "");
#endif
U_BOOT_CMD(mind_touch, 1, 0, do_touch_bus, "verify the panel files and prepare SSI1", "");
#endif
#endif
