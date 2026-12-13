// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: what the POCO C40's boot chain leaves for its Wi-Fi, read before MIND starts (100005-MOB-0041).
 * The JR510's WLAN is Qualcomm's integrated WCN (icnss, "adrastea"), whose firmware runs on the modem; Linux reaches
 * both through SMEM, SMP2P and GLINK, and its regulators through the RPM over glink-rpm. `mind_wcn` only reads:
 *  - SMEM (the tree's no-map smem range, 0x88300000): the header, its version, and the items of each partition;
 *  - the RPM's message RAM (0x245F0000, 0x7000): the glink-rpm table of contents at its end, and its FIFOs.
 * Layouts follow Linux's drivers/soc/qcom/smem.c and drivers/rpmsg/qcom_glink_rpm.c (layouts only, no code).
 * Nothing is written. The SMEM range is mapped as device memory for this (jr510.c), so nothing speculates into it.
 */

#include <command.h>
#include <asm/io.h>
#include <linux/sizes.h>
#include <linux/string.h>
#include <linux/types.h>

#define SMEM_BASE_DEFAULT	0x88300000UL
#define SMEM_SIZE_DEFAULT	0x200000UL
#define SMEM_VERSION_OFF	(64 + 7 * 4)	/* version[SMEM_MASTER_SBL_VERSION_INDEX] after 4 proc_comm words */
#define SMEM_INITIALIZED	192
#define SMEM_FREE_OFFSET	196
#define SMEM_AVAILABLE		200
#define SMEM_TOC		208		/* 512 global entries: allocated, offset, size, aux_base */
#define SMEM_ITEMS		512
#define SMEM_PTABLE_MAGIC	0x434f5424	/* "$TOC" */
#define SMEM_PART_MAGIC		0x54525024	/* "$PRT" */
#define SMEM_CANARY		0xa5a5
#define SMEM_ITEM_SOCINFO	137
#define RPM_MSG_RAM		0x245F0000UL
#define RPM_MSG_RAM_SIZE	0x7000UL
#define RPM_TOC_SIZE		256
#define RPM_TOC_MAGIC		0x67727430	/* "0trg" */

/* The SMEM range from the bootloader's tree, else the stock tree's (jr510.c). */
bool mind_smem_range(u64 *base, u64 *size);

static u32 rd(ulong a) { return readl((void *)a); }

/* The SoC's identity, as the boot chain wrote it: format, id (494 for the JR510) and version. */
static ulong socinfo;

/* The items of one partition's uncached list, at most `room` lines' worth. */
static void smem_partition(ulong base, ulong smem_size, u32 off, u32 size, u16 h0, u16 h1)
{
	ulong p = base + off, e, end;
	u32 free_uncached;
	int n = 0;

	if (off >= smem_size || size > smem_size - off || size < 32 || rd(p) != SMEM_PART_MAGIC) {
		printf("WCN:  part %04x-%04x at %#x+%#x: no $PRT header\n", h0, h1, off, size);
		return;
	}
	free_uncached = rd(p + 12);
	printf("WCN:  part %04x-%04x at %#x+%#x, uncached used %#x:", h0, h1, off, size, free_uncached);
	end = p + (free_uncached < size ? free_uncached : size);
	for (e = p + 32; e + 16 <= end && n < 48; n++) {
		u32 w0 = rd(e), sz = rd(e + 4), pad = rd(e + 8);
		u16 item = w0 >> 16, padding_hdr = pad >> 16;

		if ((w0 & 0xffff) != SMEM_CANARY) {
			printf(" [bad canary at %#lx]", e - p);
			break;
		}
		printf(" %u(%#x)", item, sz);
		if (item == SMEM_ITEM_SOCINFO && sz >= 12)
			socinfo = e + 16 + padding_hdr;
		e += 16 + padding_hdr + sz;
	}
	printf("\n");
}

static void smem_v12(ulong base, ulong size)
{
	ulong t = base + size - SZ_4K;
	u32 count, i;

	if (rd(t) != SMEM_PTABLE_MAGIC) {
		printf("WCN: SMEM v12 without a $TOC at the range's last 4 KiB\n");
		return;
	}
	count = rd(t + 8);
	printf("WCN: SMEM $TOC version %u, %u partitions\n", rd(t + 4), count);
	for (i = 0; i < count && i < 16; i++) {
		ulong e = t + 32 + i * 48;
		u32 hosts = rd(e + 12);

		smem_partition(base, size, rd(e), rd(e + 4), hosts & 0xffff, hosts >> 16);
	}
}

static void smem_v11(ulong base)
{
	int i, n = 0;

	printf("WCN: SMEM global items:");
	for (i = 0; i < SMEM_ITEMS; i++) {
		ulong e = base + SMEM_TOC + i * 16;

		if (rd(e) == 1) {
			printf(" %d(%#x)", i, rd(e + 8));
			n++;
		}
	}
	printf("%s\n", n ? "" : " none");
	if (!socinfo && rd(base + SMEM_TOC + SMEM_ITEM_SOCINFO * 16) == 1)
		socinfo = base + rd(base + SMEM_TOC + SMEM_ITEM_SOCINFO * 16 + 4);
}

static void rpm_toc(void)
{
	ulong t = RPM_MSG_RAM + RPM_MSG_RAM_SIZE - RPM_TOC_SIZE;
	u32 count, i;

	if (rd(t) != RPM_TOC_MAGIC) {
		printf("WCN: RPM message RAM %#lx: no glink-rpm table of contents (%08x)\n", RPM_MSG_RAM, rd(t));
		return;
	}
	count = rd(t + 4);
	printf("WCN: RPM glink-rpm table, %u entries:", count);
	for (i = 0; i < count && i < 20; i++) {
		ulong e = t + 8 + i * 12;
		u32 id = rd(e);

		printf(" %c%c%c%c@%#x+%#x", id >> 24, (id >> 16) & 0xff, (id >> 8) & 0xff, id & 0xff, rd(e + 4), rd(e + 8));
	}
	printf("\n");
}

static int do_mind_wcn(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	u64 b = SMEM_BASE_DEFAULT, s = SMEM_SIZE_DEFAULT;
	ulong base;
	u32 ver;

	if (!mind_smem_range(&b, &s)) {
		printf("WCN: no smem range is reserved and mapped: nothing read\n");
		return CMD_RET_FAILURE;
	}
	base = b;
	socinfo = 0;
	ver = rd(base + SMEM_VERSION_OFF);
	printf("WCN: SMEM at %#lx+%#llx: version %u (word %08x), initialized %u, free %#x, available %#x\n", base, s,
	       ver >> 16, ver, rd(base + SMEM_INITIALIZED), rd(base + SMEM_FREE_OFFSET), rd(base + SMEM_AVAILABLE));
	/* Version 12 keeps its items in partitions; the header's global table is then unused and holds no entries. */
	if ((ver >> 16) == 12)
		smem_v12(base, s);
	else
		smem_v11(base);
	if (socinfo)
		printf("WCN: socinfo format %#x, id %u, version %#x\n", rd(socinfo), rd(socinfo + 4), rd(socinfo + 8));
	if (argc < 2 || strcmp(argv[1], "smem"))
		rpm_toc();
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_wcn, 2, 0, do_mind_wcn, "read what the boot chain left for the Wi-Fi: SMEM and the RPM's glink table",
	   "[smem]\n  smem: SMEM only, the RPM's message RAM is not read");
