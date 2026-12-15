// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: read-only RPMB for the POCO C40's TEE, from U-Boot (100005-MOB-0042). The verifier TA checks a modem
 * image's version against a record in the eMMC's RPMB partition; its reads reach the REE as the stock teei_daemon's
 * RPMB requests (VFS 0x300 open, 0x301 read the write counter, 0x304 read blocks). The maintainer allowed reads only
 * (2026-12-13), under these rules, which this file keeps:
 *  - only reads: write-block and write-key requests are refused and logged;
 *  - CMD6 changes only PARTITION_CONFIG's partition-access bits, to RPMB and back to what EXT_CSD said, on every path;
 *    BOOT_PARTITION_ENABLE and BOOT_ACK are kept as read; no other EXT_CSD byte is written;
 *  - the only multi-block write is the 512-byte request frame, sent after EXT_CSD has been read back with RPMB access;
 *  - nothing happens unless `mind_tee rpmb-ro on` was given in this boot.
 * The eMMC is used as the stock bootloader left it (selected, in transfer state, its bus set up): the host's
 * registers (a Synopsys DWC MSHC, SDHCI at 0x34458000) are driven directly in PIO, the card is never reset or
 * re-initialised, and the host's interrupt-status enables are restored after each request.
 */

#include <command.h>
#include <cpu_func.h>
#include <env.h>
#include <time.h>
#include <vsprintf.h>
#include <u-boot/sha256.h>
#include <asm/io.h>
#include <asm/unaligned.h>
#include <linux/delay.h>
#include <linux/errno.h>
#include <linux/string.h>
#include <linux/types.h>

#define EMMC			0x34458000UL
#define SD_BLKSIZE		0x04
#define SD_BLKCNT		0x06
#define SD_ARG			0x08
#define SD_XFER			0x0C
#define SD_CMD			0x0E
#define SD_RESP0		0x10
#define SD_DATA			0x20
#define SD_PRESENT		0x24
#define SD_CLOCK		0x2C
#define SD_RESET		0x2F
#define SD_INT			0x30
#define SD_INT_EN		0x34
#define PRESENT_CMD_INHIBIT	BIT(0)
#define PRESENT_DAT_INHIBIT	BIT(1)
#define INT_CMD_DONE		BIT(0)
#define INT_XFER_DONE		BIT(1)
#define INT_WRITE_READY		BIT(4)
#define INT_READ_READY		BIT(5)
#define INT_ERROR		BIT(15)
#define XFER_BLKCNT		BIT(1)
#define XFER_READ		BIT(4)
#define XFER_MULTI		BIT(5)
#define RSP_48			0x1A	/* 48-bit, CRC and index checked */
#define RSP_48_BUSY		0x1B
#define CMD_DATA		BIT(5)

#define EXT_CSD_PART_CONFIG	179
#define PART_ACCESS_MASK	0x7
#define PART_ACCESS_RPMB	0x3
#define FRAME			512
#define RPMB_REQ_COUNTER	0x0002
#define R1_ERRORS		0xE4F80000	/* out of range, address, block length, WP, CRC, illegal, ECC, CC, error */

#define VFS_RPMB_OPEN		0x300
#define VFS_RPMB_COUNTER	0x301
#define VFS_RPMB_WRITE_KEY	0x302
#define VFS_RPMB_READ		0x304
#define VFS_RPMB_WRITE		0x305
#define VFS_RPMB_CLOSE		0x306
#define VFS_DATA		0x1000
#define RPMB_FD			90

static bool rpmb_ro;
static int requests;

void mind_rpmb_enable(bool on)
{
	rpmb_ro = on;
	printf("RPMB: read-only service for the TEE %s\n", on ? "on" : "off");
}

static int wait_int(u32 bits, int ms)
{
	ulong start = get_timer(0);

	while (get_timer(start) < ms) {
		u32 s = readl(EMMC + SD_INT);

		if (s & INT_ERROR) {
			printf("RPMB: host error, status %08x\n", s);
			return -EIO;
		}
		if ((s & bits) == bits) {
			writel(bits, EMMC + SD_INT);
			return 0;
		}
	}
	printf("RPMB: timeout waiting for %x, status %08x\n", bits, readl(EMMC + SD_INT));
	return -ETIMEDOUT;
}

static void reset_lines(void)
{
	writeb(0x6, EMMC + SD_RESET);	/* the command and data lines; the card is not touched */
	udelay(100);
	writel(0xFFFFFFFF, EMMC + SD_INT);
}

/* One command; `data` blocks of 512 bytes read into or written from `buf` (dir: 1 read, 0 write); R1 in *r1. */
static int cmd(u32 idx, u32 arg, u32 flags, int blocks, int read, u8 *buf, u32 *r1)
{
	ulong start = get_timer(0);
	u32 inhibit = PRESENT_CMD_INHIBIT | (blocks || (flags & 3) == 3 ? PRESENT_DAT_INHIBIT : 0);
	int b, i, ret;

	while (readl(EMMC + SD_PRESENT) & inhibit)
		if (get_timer(start) > 500) {
			printf("RPMB: CMD%u: the line stays busy (%08x)\n", idx, readl(EMMC + SD_PRESENT));
			return -EBUSY;
		}
	writel(0xFFFFFFFF, EMMC + SD_INT);
	if (blocks) {
		writew(FRAME, EMMC + SD_BLKSIZE);
		writew(blocks, EMMC + SD_BLKCNT);
		writew(XFER_BLKCNT | (blocks > 1 ? XFER_MULTI : 0) | (read ? XFER_READ : 0), EMMC + SD_XFER);
	} else {
		writew(0, EMMC + SD_XFER);
	}
	writel(arg, EMMC + SD_ARG);
	writew(idx << 8 | flags | (blocks ? CMD_DATA : 0), EMMC + SD_CMD);
	ret = wait_int(INT_CMD_DONE, 1000);
	if (ret)
		goto fail;
	*r1 = readl(EMMC + SD_RESP0);
	for (b = 0; b < blocks; b++) {
		ret = wait_int(read ? INT_READ_READY : INT_WRITE_READY, 1000);
		if (ret)
			goto fail;
		for (i = 0; i < FRAME; i += 4) {
			if (read)
				put_unaligned_le32(readl(EMMC + SD_DATA), buf + b * FRAME + i);
			else
				writel(get_unaligned_le32(buf + b * FRAME + i), EMMC + SD_DATA);
		}
	}
	if (blocks || (flags & 3) == 3) {
		ret = wait_int(INT_XFER_DONE, 2000);
		if (ret)
			goto fail;
	}
	if (*r1 & R1_ERRORS) {
		printf("RPMB: CMD%u: card status %08x\n", idx, *r1);
		return -EIO;
	}
	return 0;
fail:
	printf("RPMB: CMD%u arg %08x failed (%d)\n", idx, arg, ret);
	reset_lines();
	return ret;
}

static u8 ext_csd[FRAME] __aligned(8);

static int read_ext_csd(void)
{
	u32 r1;

	return cmd(8, 0, RSP_48, 1, 1, ext_csd, &r1);
}

/* PARTITION_CONFIG with only its access bits changed. */
static int switch_access(u8 original, u8 access)
{
	u32 r1;
	u8 value = (original & ~PART_ACCESS_MASK) | access;

	return cmd(6, (3 << 24) | (EXT_CSD_PART_CONFIG << 16) | (value << 8), RSP_48_BUSY, 0, 0, NULL, &r1);
}

/* A read request frame, then `n` answer frames into `out`, inside RPMB access, the user area's access restored. */
static int rpmb_transfer(const u8 *request, u8 *out, int n)
{
	u32 saved_en = readl(EMMC + SD_INT_EN), r1;
	u8 original;
	int ret, ret2;

	if (n < 1 || n > 32)
		return -EINVAL;
	if (!(readw(EMMC + SD_CLOCK) & BIT(2))) {
		printf("RPMB: the eMMC's clock is off: nothing sent\n");
		return -EIO;
	}
	writel(0xFFFF00FF, EMMC + SD_INT_EN);
	ret = read_ext_csd();
	if (ret)
		goto out;
	original = ext_csd[EXT_CSD_PART_CONFIG];
	if (requests++ < 4)
		printf("RPMB: PARTITION_CONFIG %02x, RPMB size %u x 128 KiB\n", original, ext_csd[168]);
	ret = switch_access(original, PART_ACCESS_RPMB);
	if (ret)
		goto restore;
	/* The request goes out only once EXT_CSD reads back with RPMB access. */
	ret = read_ext_csd();
	if (!ret && (ext_csd[EXT_CSD_PART_CONFIG] & PART_ACCESS_MASK) != PART_ACCESS_RPMB) {
		printf("RPMB: access did not switch (%02x): no request sent\n", ext_csd[EXT_CSD_PART_CONFIG]);
		ret = -EIO;
	}
	if (ret)
		goto restore;
	ret = cmd(23, 1, RSP_48, 0, 0, NULL, &r1);	/* one block, not a reliable write: a read request */
	if (!ret)
		ret = cmd(25, 0, RSP_48, 1, 0, (u8 *)request, &r1);
	if (!ret)
		ret = cmd(23, n, RSP_48, 0, 0, NULL, &r1);
	if (!ret)
		ret = cmd(18, 0, RSP_48, n, 1, out, &r1);
restore:
	ret2 = switch_access(original, original & PART_ACCESS_MASK);
	if (!ret2) {
		ret2 = read_ext_csd();
		if (!ret2 && ext_csd[EXT_CSD_PART_CONFIG] != original) {
			printf("RPMB: PARTITION_CONFIG reads %02x after the restore, not %02x\n",
			       ext_csd[EXT_CSD_PART_CONFIG], original);
			ret2 = -EIO;
		}
	}
	if (ret2)
		printf("RPMB: the access bits were NOT restored (%d)\n", ret2);
	ret = ret ? ret : ret2;
out:
	writel(saved_en, EMMC + SD_INT_EN);
	writel(0xFFFFFFFF, EMMC + SD_INT);
	return ret;
}

/* One RPMB request of the TEE's file service in `buf` (teei_daemon's layout); returns the answer's value. */
int mind_rpmb_vfs(ulong buf, int func)
{
	u8 *data = (u8 *)(buf + VFS_DATA);
	static u8 frame[FRAME] __aligned(8);

	switch (func) {
	case VFS_RPMB_OPEN:
		return rpmb_ro ? RPMB_FD : -19;
	case VFS_RPMB_CLOSE:
		return 0;
	case VFS_RPMB_COUNTER: {
		int ret;

		if (!rpmb_ro)
			return -19;
		memset(frame, 0, FRAME);
		frame[510] = RPMB_REQ_COUNTER >> 8;
		frame[511] = RPMB_REQ_COUNTER & 0xff;
		ret = rpmb_transfer(frame, frame, 1);
		if (ret)
			return ret;
		ret = frame[508] << 8 | frame[509];
		printf("RPMB: write counter %u, result %d\n", get_unaligned_be32(frame + 500), ret);
		if (ret)
			return ret;
		put_unaligned_le32(get_unaligned_be32(frame + 500), data);
		return 0;
	}
	case VFS_RPMB_READ: {
		int n = get_unaligned_le32(data) >> 9, ret;

		if (!rpmb_ro)
			return -19;
		memcpy(frame, data + 4, FRAME);
		ret = rpmb_transfer(frame, data + 4, n);
		if (ret)
			return ret;
		ret = data[4 + (n - 1) * FRAME + 508] << 8 | data[4 + (n - 1) * FRAME + 509];
		printf("RPMB: read %d block(s) at %u, result %d\n", n, frame[504] << 8 | frame[505], ret);
		return ret;
	}
	case VFS_RPMB_WRITE:
	case VFS_RPMB_WRITE_KEY:
		printf("RPMB: the TEE asked to %s: refused (read-only)\n", func == VFS_RPMB_WRITE ? "write blocks" :
		       "program the key");
		return -1;
	default:
		return -38;
	}
}

/* Read-only eMMC user-area reader for verified backups over fastboot get_staged (CMD8/17/18/23 only, never writes). */
static int emmc_ro_init(u32 *sec_count_out)
{
	int ret;

	if (!(readw(EMMC + SD_CLOCK) & BIT(2))) {
		printf("EMMC-RO: clock is off\n");
		return -EIO;
	}
	ret = read_ext_csd();
	if (ret)
		return ret;
	if ((ext_csd[EXT_CSD_PART_CONFIG] & PART_ACCESS_MASK) != 0) {
		printf("EMMC-RO: PARTITION_CONFIG %02x is not user area: refused\n", ext_csd[EXT_CSD_PART_CONFIG]);
		return -EIO;
	}
	*sec_count_out = get_unaligned_le32(ext_csd + 212);
	return 0;
}

static int emmc_ro_read(u32 lba, u32 count, u8 *out)
{
	u32 done = 0, r1;
	int ret;

	while (done < count) {
		u32 chunk = count - done > 128 ? 128 : count - done;

		if (chunk == 1) {
			ret = cmd(17, lba + done, RSP_48, 1, 1, out + (ulong)done * FRAME, &r1);
		} else {
			ret = cmd(23, chunk, RSP_48, 0, 0, NULL, &r1);
			if (!ret)
				ret = cmd(18, lba + done, RSP_48, chunk, 1, out + (ulong)done * FRAME, &r1);
		}
		if (ret) {
			printf("EMMC-RO: read failed at lba %u (+%u/%u): %d\n", lba + done, done, count, ret);
			return ret;
		}
		done += chunk;
	}
	return 0;
}

#ifdef CONFIG_MIND_SD_WCN
#include <u-boot/crc.h>
#include "sd_pair.h"

/* No command or caller-supplied address, partition, length or LBA in this build. */
bool mind_radio_pair(const char *serial, const u8 pin[64])
{
	u8 *pair = (u8 *)0xb8000000UL;
	u32 sectors, en, arg;
	u16 size, count, xfer;
	bool ok;

	if (!(readw(EMMC + SD_CLOCK) & BIT(2)) ||
	    (readl(EMMC + SD_PRESENT) & (PRESENT_CMD_INHIBIT | PRESENT_DAT_INHIBIT)))
		return false;
	en = readl(EMMC + SD_INT_EN);
	size = readw(EMMC + SD_BLKSIZE);
	count = readw(EMMC + SD_BLKCNT);
	arg = readl(EMMC + SD_ARG);
	xfer = readw(EMMC + SD_XFER);
	writel(0xFFFF00FF, EMMC + SD_INT_EN);
	ok = !emmc_ro_init(&sectors) && pair_copy(pair, sectors, serial, pin);
	writel(0xFFFFFFFF, EMMC + SD_INT);
	writew(size, EMMC + SD_BLKSIZE);
	writew(count, EMMC + SD_BLKCNT);
	writel(arg, EMMC + SD_ARG);
	writew(xfer, EMMC + SD_XFER);
	writel(en, EMMC + SD_INT_EN);
	pair_clear(ext_csd, sizeof(ext_csd));
	if (!ok)
		pair_clear(pair, 2 * PAIR_BYTES);
	return ok;
}
#else
static void emmc_ro_stage_buf(ulong bytes, const char *tag, u64 lba, u64 count)
{
	u8 sum[SHA256_SUM_LEN];
	int i;

	sha256_csum_wd((const u8 *)CONFIG_FASTBOOT_BUF_ADDR, bytes, sum, CHUNKSZ_SHA256);
	flush_dcache_range(CONFIG_FASTBOOT_BUF_ADDR, ALIGN(CONFIG_FASTBOOT_BUF_ADDR + bytes, 64));
	env_set_hex("fastboot_upload_size", bytes);
	printf("EMMC-RO: %s lba %llu +%llu (%lu bytes) sha256 ", tag, lba, count, bytes);
	for (i = 0; i < SHA256_SUM_LEN; i++)
		printf("%02x", sum[i]);
	printf("\n");
}

/* Parses primary GPT in CONFIG_FASTBOOT_BUF_ADDR; prints all entries if `show`, or locates `find_name`. */
static int emmc_ro_gpt(bool show, const char *find_name, u64 *out_lba, u64 *out_cnt, u32 *gpt_sectors_out)
{
	u8 *buf = (u8 *)CONFIG_FASTBOOT_BUF_ADDR;
	u64 ent_lba, backup_lba, first_usable, last_usable;
	u32 num_ent, ent_sz, need_sects, i;
	int ret, found = 0;

	ret = emmc_ro_read(0, 34, buf);
	if (ret)
		return ret;
	if (memcmp(buf + FRAME, "EFI PART", 8)) {
		printf("EMMC-RO: no EFI PART signature at LBA 1\n");
		return -EINVAL;
	}
	backup_lba = get_unaligned_le64(buf + FRAME + 32);
	first_usable = get_unaligned_le64(buf + FRAME + 40);
	last_usable = get_unaligned_le64(buf + FRAME + 48);
	ent_lba = get_unaligned_le64(buf + FRAME + 72);
	num_ent = get_unaligned_le32(buf + FRAME + 80);
	ent_sz = get_unaligned_le32(buf + FRAME + 84);
	if (ent_sz < 128 || ent_sz > 512 || num_ent > 256 || ent_lba > 32) {
		printf("EMMC-RO: unexpected GPT layout ent_lba=%llu num=%u sz=%u\n", ent_lba, num_ent, ent_sz);
		return -EINVAL;
	}
	need_sects = (u32)ent_lba + ((num_ent * ent_sz + FRAME - 1) / FRAME);
	if (need_sects > 34) {
		if (need_sects > 128)
			return -EINVAL;
		ret = emmc_ro_read(34, need_sects - 34, buf + 34 * FRAME);
		if (ret)
			return ret;
	}
	if (gpt_sectors_out)
		*gpt_sectors_out = need_sects;
	if (show)
		printf("EMMC-RO: GPT backup_lba=%llu usable=%llu..%llu entries=%u x %u at lba %llu (table %u sects)\n",
		       backup_lba, first_usable, last_usable, num_ent, ent_sz, ent_lba, need_sects);
	for (i = 0; i < num_ent; i++) {
		const u8 *e = buf + (ulong)ent_lba * FRAME + (ulong)i * ent_sz;
		u64 flba, llba, cnt;
		char name[37];
		int j, nonzero = 0;

		for (j = 0; j < 16; j++)
			nonzero |= e[j];
		if (!nonzero)
			continue;
		flba = get_unaligned_le64(e + 32);
		llba = get_unaligned_le64(e + 40);
		cnt = llba >= flba ? llba - flba + 1 : 0;
		for (j = 0; j < 36; j++) {
			u16 ch = get_unaligned_le16(e + 56 + j * 2);

			if (!ch)
				break;
			name[j] = (ch >= 32 && ch < 127) ? (char)ch : '?';
		}
		name[j] = 0;
		if (show)
			printf("GPT %3u: %-20s lba %8llu..%8llu (%8llu sects, %llu KiB)\n",
			       i + 1, name, flba, llba, cnt, cnt / 2);
		if (find_name && !strcmp(name, find_name)) {
			*out_lba = flba;
			*out_cnt = cnt;
			found = 1;
		}
	}
	if (find_name && !found) {
		printf("EMMC-RO: partition \"%s\" not found in GPT\n", find_name);
		return -ENOENT;
	}
	return 0;
}

static int do_mind_emmc_ro(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	u32 saved_en = readl(EMMC + SD_INT_EN), sec_count = 0, gpt_sects = 34;
	const char *op = argc > 1 ? argv[1] : "info";
	u64 lba = 0, cnt = 0;
	int ret;

	writel(0xFFFF00FF, EMMC + SD_INT_EN);
	ret = emmc_ro_init(&sec_count);
	if (ret)
		goto out;
	if (!strcmp(op, "info")) {
		printf("EMMC-RO: PARTITION_CONFIG %02x, SEC_COUNT %u (%llu MiB), RPMB %u x 128 KiB\n",
		       ext_csd[EXT_CSD_PART_CONFIG], sec_count, ((u64)sec_count * FRAME) >> 20, ext_csd[168]);
		ret = emmc_ro_gpt(true, NULL, NULL, NULL, &gpt_sects);
	} else if (!strcmp(op, "gpt")) {
		ret = emmc_ro_gpt(false, NULL, NULL, NULL, &gpt_sects);
		if (!ret)
			emmc_ro_stage_buf((ulong)gpt_sects * FRAME, "gpt", 0, gpt_sects);
	} else if (!strcmp(op, "bkgpt")) {
		if (sec_count < 33) {
			ret = -EINVAL;
		} else {
			lba = sec_count - 33;
			cnt = 33;
			ret = emmc_ro_read((u32)lba, (u32)cnt, (u8 *)CONFIG_FASTBOOT_BUF_ADDR);
			if (!ret)
				emmc_ro_stage_buf((ulong)cnt * FRAME, "bkgpt", lba, cnt);
		}
	} else if (!strcmp(op, "part") && argc >= 3) {
		ret = emmc_ro_gpt(false, argv[2], &lba, &cnt, NULL);
		if (!ret) {
			if (!cnt || cnt > CONFIG_FASTBOOT_BUF_SIZE / FRAME || lba + cnt > sec_count) {
				printf("EMMC-RO: %s (%llu sects) out of range (max %u sects)\n",
				       argv[2], cnt, CONFIG_FASTBOOT_BUF_SIZE / FRAME);
				ret = -EINVAL;
			} else {
				ret = emmc_ro_read((u32)lba, (u32)cnt, (u8 *)CONFIG_FASTBOOT_BUF_ADDR);
				if (!ret)
					emmc_ro_stage_buf((ulong)cnt * FRAME, argv[2], lba, cnt);
			}
		}
	} else if (!strcmp(op, "stage") && argc >= 4) {
		lba = simple_strtoull(argv[2], NULL, 0);
		cnt = simple_strtoull(argv[3], NULL, 0);
		if (!cnt || cnt > CONFIG_FASTBOOT_BUF_SIZE / FRAME || lba + cnt > sec_count) {
			printf("EMMC-RO: range %llu +%llu out of bounds (sec_count %u, buf %u sects)\n",
			       lba, cnt, sec_count, CONFIG_FASTBOOT_BUF_SIZE / FRAME);
			ret = -EINVAL;
		} else {
			ret = emmc_ro_read((u32)lba, (u32)cnt, (u8 *)CONFIG_FASTBOOT_BUF_ADDR);
			if (!ret)
				emmc_ro_stage_buf((ulong)cnt * FRAME, "range", lba, cnt);
		}
	} else {
		ret = -EINVAL;
	}
out:
	writel(saved_en, EMMC + SD_INT_EN);
	writel(0xFFFFFFFF, EMMC + SD_INT);
	return ret ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_emmc_ro, 4, 0, do_mind_emmc_ro, "read-only eMMC GPT and partition backup into fastboot buffer",
	   "info | gpt | bkgpt | part NAME | stage LBA COUNT");
#endif
