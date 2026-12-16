/* SPDX-License-Identifier: GPL-2.0 */
/* Enroll once in diagnostics, then start only the pinned loader from this test card (100005-MOB-0063). */
#ifndef JR510_SD_AUTOBOOT_H
#define JR510_SD_AUTOBOOT_H

#include "sd_state.h"

#define SD_ROOT "/EFI/BOOT/BOOTAA64.EFI"
#define SD_PRIVATE "/system/bootrng"
#define SD_STATE SD_PRIVATE "/seed"
static bool sd_handoff;
static u32 sd_stamp;
static struct udevice *mind_pmic(void);

static int sd_select(void)
{
	return fs_set_blk_dev("mmc", "0:1", FS_TYPE_FAT);
}

static int sd_size(const char *name, loff_t *len)
{
	return sd_select() ? -EIO : fs_size(name, len);
}

static bool sd_slots(void)
{
	loff_t size;

	return (!sd_size("/MIND/BOOT0", &size) && size == 512) ||
	       (!sd_size("/MIND/BOOT1", &size) && size == 512);
}

/* Use load's memory reservation check and EFI device binding. Limit even a replaced file. */
static bool sd_root(void)
{
	struct disk_partition part;
	struct blk_desc *dev;
	u8 digest[32];
	loff_t len;

	if (boot_seed.state || trial_utc || modem_phase != WCN_OFF || !from_dtb || kept_bad ||
	    !wcn_board(gd->fdt_blob) || env_get_yesno("mind_auto") != 1 ||
	    blk_get_device_part_str("mmc", "0:1", &dev, &part, 0) != 1 || part.start != 63 ||
	    part.size != 1032129 || part.blksz != 512 || !sd_slots() ||
	    sd_size(SD_ROOT, &len) || len != SD_ROOT_BYTES ||
	    run_command("load mmc 0:1 0xc8000000 " SD_ROOT " 27600", 0) ||
	    env_get_hex("filesize", 0) != SD_ROOT_BYTES)
		return false;
	sha256_csum_wd((const u8 *)0xc8000000, SD_ROOT_BYTES, digest, SZ_1M);
	return !memcmp(digest, sd_root_hash, sizeof(digest));
}

/* PM6125 SID 0, pm8941-rtc. Retry if the least significant byte has wrapped while reading. */
static bool sd_seconds(struct udevice *pmic, u32 *raw)
{
	int i, j, r;
	u32 s;

	for (j = 0; j < 2; j++) {
		s = 0;
		for (i = 0; i < 4; i++) {
			r = pmic_reg_read(pmic, 0x6048 + i);
			if (r < 0)
				return false;
			s |= (u32)r << (8 * i);
		}
		r = pmic_reg_read(pmic, 0x6048);
		if (r < 0)
			return false;
		if (r >= (s & 255)) {
			*raw = s;
			return true;
		}
	}
	return false;
}

static int sd_clock(u32 *raw)
{
	struct udevice *pmic = mind_pmic();
	u32 before;
	int control = pmic ? pmic_reg_read(pmic, 0x6046) : -1;

	if (control < 0)
		return -EIO;
	if (!(control & 0x80))
		return -ERANGE;
	if (!sd_seconds(pmic, &before))
		return -EIO;
	mdelay(1100);
	if (!sd_seconds(pmic, raw))
		return -EIO;
	return *raw > before && *raw - before <= 2 ? 0 : -ERANGE;
}

static bool sd_read(u8 *data)
{
	loff_t len, done = 0;

	return !sd_size(SD_STATE, &len) && len == SD_RECORD_BYTES && !sd_select() &&
	       !fs_read(SD_STATE, (ulong)data, 0, len, &done) && done == len && sd_valid(data);
}

static bool sd_store(u8 *data)
{
	u8 check[SD_RECORD_BYTES] __aligned(64);
	loff_t done = 0;
	bool ok = !sd_select() && !fs_write(SD_STATE, (ulong)data, 0, SD_RECORD_BYTES, &done) &&
		  done == SD_RECORD_BYTES && sd_read(check) && !memcmp(check, data, sizeof(check));

	seed_wipe(check, sizeof(check));
	return ok;
}

/* A private directory without a valid file is a failed enrollment. Never recreate it silently. */
#ifndef CONFIG_MIND_SD_WCN
static bool sd_enroll(const u8 *packet, u32 size)
{
	u8 record[SD_RECORD_BYTES] __aligned(64);
	loff_t len;
	u32 raw = 0, utc = 0;
	bool ok;

	if (!sd_enrollment(packet, size) || !sd_root() || sd_size("/system", &len) || len ||
	    sd_size(SD_PRIVATE, &len) != -ENOENT || sd_select() || fs_mkdir(SD_PRIVATE))
		return false;
	if (!sd_clock(&raw))
		utc = sd_get(packet + 72) + 1;
	if (utc >= SD_STAMP_END)
		utc = 0;
	sd_record(record, packet + 40, raw, utc);
	ok = sd_store(record);
	seed_wipe(record, sizeof(record));
	if (ok)
		printf("MIND SD: enrolled, PMIC clock %s\n", utc ? "calibrated" : "unavailable");
	return ok;
}

#endif

static int do_mind_auto_sd(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	u8 record[SD_RECORD_BYTES] __aligned(64), next[32];
	u32 raw = 0, utc = 0;
	loff_t len;
	int clock = -ERANGE, ret = CMD_RET_FAILURE;

	if (!sd_root()) {
		printf("MIND SD: board, card or EFI loader refused\n");
		return ret;
	}
	if (sd_size(SD_PRIVATE, &len) == -ENOENT) {
#ifdef CONFIG_MIND_SD_WCN
		printf("MIND SD: enroll with the independent profile first\n");
#else
		printf("MIND SD: missing enrollment, opening diagnostics\n");
		env_set("mind_recover", "1");
#endif
		return ret;
	}
	if (!sd_read(record)) {
		printf("MIND SD: enrollment unreadable or damaged\n");
		goto out;
	}
	if (sd_get(record + 12))
		clock = sd_clock(&raw);
	if (!clock)
		utc = sd_utc(sd_get(record + 12), sd_get(record + 8), raw);
	sd_parts(record, get_timer(0), boot_seed.bytes, next);
	if (clock == -EIO)
		sd_record(record, next, sd_get(record + 8), sd_get(record + 12));
	else
		sd_record(record, next, raw, utc);
	if (!sd_store(record)) {
		printf("MIND SD: seed renewal failed\n");
		goto out;
	}
	memcpy(boot_seed.digest, sd_root_hash, 32);
	boot_seed.state = 1;
	if (seed_bind(&boot_seed, sd_root_hash, 1))
		goto out;
#ifdef CONFIG_MIND_SD_WCN_TOUCH
	if (touch_missing() || mind_touch_setup())
		printf("MIND SD: panel unavailable, touch disabled\n");
#endif
#ifdef CONFIG_MIND_SD_WCN
	if (radio_start(env_get("serial#")) < 0) {
		printf("MIND SD: modem start failed, restart required\n");
		goto out;
	}
	printf("MIND SD: radio %s\n", radio_owned ? "verified" : "unavailable, ordinary boot");
#endif
	sd_handoff = true;
	sd_stamp = utc;
	printf("MIND SD: loader pinned, seed renewed, PMIC UTC %s\n", utc ? "ready" : "unavailable");
	ret = CMD_RET_SUCCESS;
out:
	if (ret)
		seed_wipe(&boot_seed, sizeof(boot_seed));
	seed_wipe(next, sizeof(next));
	seed_wipe(record, sizeof(record));
	return ret;
}

U_BOOT_CMD(mind_auto_sd, 1, 0, do_mind_auto_sd, "check the POCO card and rotate its private seed", "");

#endif
