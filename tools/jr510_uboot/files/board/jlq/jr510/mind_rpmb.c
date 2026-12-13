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
#include <time.h>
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
		printf("RPMB: read %d block(s) at %u, result %d\n", n, frame[506] << 8 | frame[507], ret);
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
