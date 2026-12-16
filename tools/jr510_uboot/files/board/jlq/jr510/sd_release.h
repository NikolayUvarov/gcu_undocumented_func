/* SPDX-License-Identifier: GPL-2.0 */
/* MOB-0067 accepts one fixed release packet on the already enrolled, touch-enabled FAT16 card. */
#ifndef MIND_SD_RELEASE_H
#define MIND_SD_RELEASE_H
#define RELEASE_DIR "/data/firmware/qcom/jr510"
#define RELEASE_BYTES 0x302e000U
#define RELEASE_CLUSTER 8192U
#define RELEASE_FAT_SECTORS 252U
#define RELEASE_CLUSTERS 64474U
static const struct {
	const char *name;
	u32 offset, size;
	u8 sum[32];
} release_files[] = {
	{ RELEASE_DIR "/modem.pil", 0, 46440448, {
		0xf8, 0xc7, 0x93, 0xbd, 0x68, 0x5c, 0x25, 0xb3, 0x18, 0x01, 0x03, 0x65, 0xd7, 0x5e, 0x4c, 0xcf,
		0xb9, 0x98, 0xd2, 0x05, 0xd8, 0xe3, 0x84, 0xdb, 0x7a, 0x27, 0xb4, 0xd9, 0x4a, 0x14, 0xa8, 0xf1,
	} },
	{ RELEASE_DIR "/wlanmdsp.mbn", 0x2c4a000, 4041588, {
		0x6f, 0x2d, 0xd6, 0x51, 0xbc, 0xc5, 0x4d, 0x91, 0xa5, 0x2b, 0xf3, 0xbd, 0x3e, 0xfe, 0xe6, 0x60,
		0x9b, 0x26, 0x58, 0xc4, 0x59, 0x3b, 0xb8, 0xfa, 0x0c, 0x27, 0xc9, 0x98, 0x32, 0xcf, 0xa6, 0xf0,
	} },
	{ RELEASE_DIR "/bdwlan.bin", 0x3026000, 26328, {
		0xf1, 0x63, 0xde, 0xc7, 0xee, 0x8e, 0x02, 0x7c, 0x6c, 0x71, 0x16, 0x63, 0xcf, 0xb1, 0xc8, 0xa4,
		0x00, 0x10, 0x30, 0x49, 0xc7, 0xfa, 0xc6, 0x08, 0x62, 0x96, 0x34, 0x9e, 0x6a, 0xb6, 0xf9, 0xc1,
	} },
};

static int release_window;
static u8 release_stamp[32];

static void release_forget(void)
{
	release_window = 0;
	seed_wipe(release_stamp, sizeof(release_stamp));
}

/* Count actual allocatable FAT16 clusters. The pinned FAT writer scans from entry three. */
static bool release_room(u32 need)
{
	u8 boot[512] __aligned(64);
	u32 i, space = 0, bytes = RELEASE_FAT_SECTORS * 512;
	struct disk_partition part;
	struct blk_desc *dev;
	u8 *tables;
	bool ok = false;

	if (blk_get_device_part_str("mmc", "0:1", &dev, &part, 0) != 1 || part.start != 63 ||
	    part.size != 1032129 || part.blksz != 512 || dev->blksz != 512 || dev->devnum || dev->hwpart)
		return false;
	blkcache_invalidate(dev->uclass_id, dev->devnum);
	if (blk_dread(dev, part.start, 1, boot) != 1 || get_unaligned_le16(boot + 11) != 512 ||
	    boot[13] != 16 || get_unaligned_le16(boot + 14) != 1 || boot[16] != 2 ||
	    get_unaligned_le16(boot + 17) != 512 || get_unaligned_le16(boot + 19) ||
	    get_unaligned_le16(boot + 22) != RELEASE_FAT_SECTORS || get_unaligned_le32(boot + 32) != part.size ||
	    memcmp(boot + 43, "MIND CORE  FAT16   ", 19) || get_unaligned_le16(boot + 510) != 0xaa55)
		return false;
	tables = memalign(64, 2 * bytes);
	if (!tables)
		return false;
	if (blk_dread(dev, part.start + 1, 2 * RELEASE_FAT_SECTORS, tables) != 2 * RELEASE_FAT_SECTORS ||
	    memcmp(tables, tables + bytes, bytes))
		goto out;
	for (i = 2; i < RELEASE_CLUSTERS + 2; i++) {
		u32 next = get_unaligned_le16(tables + 2 * i);

		if (!next)
			space += i >= 3;
		else if (next == i || next == 1 || (next >= RELEASE_CLUSTERS + 2 && next < 0xfff7))
			goto out;
	}
	printf("MIND SD: %u free clusters, %u plus directory reserve needed\n", space, need);
	ok = !need || space >= need + 16;
out:
	free(tables);
	return ok;
}

static int release_missing(void)
{
	u32 i, need = 0;
	int missing = 0;

	for (i = 0; i < ARRAY_SIZE(release_files); i++) {
		loff_t len;
		int rc = sd_size(release_files[i].name, &len);

		if (rc == -ENOENT) {
			missing |= 1 << i;
			need += DIV_ROUND_UP(release_files[i].size, RELEASE_CLUSTER);
		} else if (rc || len != release_files[i].size) {
			return -1;
		}
	}
	return release_room(need) ? missing : -1;
}

static bool release_digest(const u8 *buf, u32 i)
{
	u8 digest[32];

	sha256_csum_wd(buf, release_files[i].size, digest, SZ_1M);
	return !memcmp(digest, release_files[i].sum, 32);
}

/* Only already verified packet ranges can be reused as readback buffers. */
static bool release_check(u8 *data, int skip)
{
	u32 i;

	for (i = 0; i < ARRAY_SIZE(release_files); i++) {
		u8 *buf = data + release_files[i].offset;
		loff_t done = 0;

		if (skip & (1 << i))
			continue;
		if (sd_select() || fs_read(release_files[i].name, (ulong)buf, 0, release_files[i].size, &done) ||
		    done != release_files[i].size || !release_digest(buf, i))
			return false;
	}
	return true;
}

static bool release_card(bool opening)
{
	u8 state[SD_RECORD_BYTES] __aligned(64);
	bool ok = touch_card() && !touch_missing() && sd_read(state);

	if (ok && opening)
		memcpy(release_stamp, state + 48, 32);
	else if (ok)
		ok = !memcmp(release_stamp, state + 48, 32);
	seed_wipe(state, sizeof(state));
	return ok;
}

static bool release_install(u8 *data, u32 len)
{
	int wanted = release_window;
	u32 i;
	bool ok = false;

	if (!wanted || !touch_buffer || (ulong)data != CONFIG_FASTBOOT_BUF_ADDR || len != RELEASE_BYTES)
		return false;
	release_window = 0;
	for (i = 0; i < ARRAY_SIZE(release_files); i++) {
		u32 end = i + 1 < ARRAY_SIZE(release_files) ? release_files[i + 1].offset : RELEASE_BYTES;
		u32 j;

		if (!release_digest(data + release_files[i].offset, i))
			goto out;
		for (j = release_files[i].offset + release_files[i].size; j < end; j++)
			if (data[j])
				goto out;
	}
	if (release_missing() != wanted || !release_card(false) || !release_check(data, wanted) ||
	    !touch_dir("/data/firmware/qcom") || !touch_dir(RELEASE_DIR))
		goto out;
	for (i = 0; i < ARRAY_SIZE(release_files); i++) {
		loff_t done = 0;
		const char *name = release_files[i].name;

		if (!(wanted & (1 << i)))
			continue;
		if (sd_size(name, &done) != -ENOENT || sd_select() ||
		    fs_write(name, (ulong)(data + release_files[i].offset), 0, release_files[i].size, &done) ||
		    done != release_files[i].size)
			goto out;
	}
	ok = !release_missing() && release_check(data, 0) && release_card(false);
out:
	release_forget();
	seed_wipe(data, len);
	flush_dcache_range((ulong)data, (ulong)data + len);
	return ok;
}

static int do_release_files(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	phys_addr_t base = CONFIG_FASTBOOT_BUF_ADDR;
	int missing;

	release_forget();
	if (!release_card(true))
		return CMD_RET_FAILURE;
	missing = release_missing();
	if (missing <= 0 || CONFIG_FASTBOOT_BUF_SIZE != RELEASE_BYTES ||
	    lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &base, CONFIG_FASTBOOT_BUF_SIZE, LMB_NOOVERWRITE) ||
	    base != CONFIG_FASTBOOT_BUF_ADDR) {
		release_forget();
		return CMD_RET_FAILURE;
	}
	touch_buffer = true;
	release_window = missing;
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_release_files, 1, 0, do_release_files, "open the one-time release file transfer if needed", "");
#endif
