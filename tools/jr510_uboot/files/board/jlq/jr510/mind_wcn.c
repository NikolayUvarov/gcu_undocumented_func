// SPDX-License-Identifier: GPL-2.0
/*
 * MIND Core: what the POCO C40's boot chain leaves for its Wi-Fi, read before MIND starts (100005-MOB-0041).
 * The JR510's WLAN is Qualcomm's integrated WCN (icnss, "adrastea"), whose firmware runs on the modem; Linux reaches
 * both through SMEM, SMP2P and GLINK, and its regulators through the RPM over glink-rpm. The default probe reads:
 *  - SMEM (the tree's no-map smem range, 0x88300000): the header, its version, and the items of each partition;
 *  - the RPM's message RAM (0x245F0000, 0x7000): the glink-rpm table of contents at its end, and its FIFOs.
 * Layouts follow Linux's drivers/soc/qcom/smem.c and drivers/rpmsg/qcom_glink_rpm.c (layouts only, no code).
 * Only explicit diagnostic subcommands start services and transmit requests.
 */

#include <command.h>
#include <cpu_func.h>
#include <efi_loader.h>
#include <env.h>
#include <lmb.h>
#include <time.h>
#include <vsprintf.h>
#include <asm/barriers.h>
#include <asm/io.h>
#include <linux/delay.h>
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
#define SMEM_ITEM_SMP2P_OUT	428
#define SMEM_ITEM_SMP2P_IN	435
#define SMEM_ITEM_GLINK_DESC	478
#define SMEM_ITEM_GLINK_FIFO0	479
#define SMEM_ITEM_GLINK_FIFO1	480
#define RPM_MSG_RAM		0x245F0000UL
#define RPM_MSG_RAM_SIZE	0x7000UL
#define RPM_TOC_SIZE		256
#define RPM_TOC_MAGIC		0x67727430	/* "0trg" */
#define RPM_ID_AP2R		0x61703272U
#define RPM_ID_R2AP		0x72326170U
#define APCS_IPC		0x3450E2FCUL
#define TCSR_MUTEX_3		0x24D1000CUL
#define APCS_BIT_MPSS_GLINK	0
#define APCS_BIT_MPSS_SMP2P	2
#define APCS_BIT_RPM_GLINK	14

/* GLINK native command IDs (Qualcomm glink_native). */
#define GLINK_CMD_VERSION		0
#define GLINK_CMD_VERSION_ACK		1
#define GLINK_CMD_OPEN			2
#define GLINK_CMD_CLOSE			3
#define GLINK_CMD_OPEN_ACK		4
#define GLINK_CMD_INTENT		5
#define GLINK_CMD_RX_DONE		6
#define GLINK_CMD_RX_INTENT_REQ		7
#define GLINK_CMD_RX_INTENT_REQ_ACK	8
#define GLINK_CMD_TX_DATA		9
#define GLINK_CMD_CLOSE_ACK		11
#define GLINK_CMD_TX_DATA_CONT		12
#define GLINK_CMD_READ_NOTIF		13
#define GLINK_CMD_RX_DONE_W_REUSE	14
#define GLINK_CMD_SIGNALS		15
#define GLINK_FEAT_INTENT_REUSE		BIT(0)
#define GLINK_FEAT_INTENTLESS		BIT(1)

/* QRTR v1 control packet types. */
#define QRTR_CTRL_PORT		0xFFFFFFFEU
#define QRTR_BCAST_NODE		0xFFFFFFFFU
#define QRTR_TYPE_DATA		1
#define QRTR_TYPE_HELLO		2
#define QRTR_TYPE_BYE		3
#define QRTR_TYPE_NEW_SERVER	4
#define QRTR_TYPE_DEL_SERVER	5
#define QRTR_TYPE_DEL_CLIENT	6
#define QRTR_TYPE_RESUME_TX	7
#define QRTR_TYPE_NEW_LOOKUP	10
#define QRTR_TYPE_DEL_LOOKUP	11

/* The SMEM range from the bootloader's tree, else the stock tree's (jr510.c). */
bool mind_smem_range(u64 *base, u64 *size);

static u32 rd(ulong a) { return readl((void *)a); }

/* The SoC's identity, as the boot chain wrote it: format, id (494 for the JR510) and version. */
static ulong socinfo;

/* Hex-dumps `len` bytes of aligned 32-bit device memory as words, 16 bytes per line. */
static void dump_words(const char *tag, ulong addr, u32 len)
{
	u32 off;

	for (off = 0; off < len; off += 16) {
		u32 w0 = rd(addr + off);
		u32 w1 = off + 4 < len ? rd(addr + off + 4) : 0;
		u32 w2 = off + 8 < len ? rd(addr + off + 8) : 0;
		u32 w3 = off + 12 < len ? rd(addr + off + 12) : 0;

		printf("WCN:  %s +%03x: %08x %08x %08x %08x\n", tag, off, w0, w1, w2, w3);
	}
}

/* The items of one partition's uncached list, optionally dumping item payloads. */
static void smem_partition(ulong base, ulong smem_size, u32 off, u32 size, u16 h0, u16 h1, bool dump)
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
	if (!dump || !(h0 == 0 && h1 == 1))
		return;
	for (e = p + 32, n = 0; e + 16 <= end && n < 48; n++) {
		u32 w0 = rd(e), sz = rd(e + 4), pad = rd(e + 8);
		u16 item = w0 >> 16, padding_hdr = pad >> 16;
		char tag[24];
		u32 show = sz < 128 ? sz : 128;

		if ((w0 & 0xffff) != SMEM_CANARY)
			break;
		snprintf(tag, sizeof(tag), "%04x-%04x/%u", h0, h1, item);
		printf("WCN:  item %s at %#lx size %#x (pad_hdr %#x pad_data %#x)\n",
		       tag, e + 16 + padding_hdr - base, sz, padding_hdr, pad & 0xffff);
		dump_words(tag, e + 16 + padding_hdr, show);
		e += 16 + padding_hdr + sz;
	}
}

static void smem_v12(ulong base, ulong size, bool dump)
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

		smem_partition(base, size, rd(e), rd(e + 4), hosts & 0xffff, hosts >> 16, dump);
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

static void rpm_toc(bool dump)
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
	if (!dump)
		return;
	/* Only AP-owned pages (ap2r, r2ap) are readable by AP; mp2r/pm2r are XPU-protected and fault on read. */
	for (i = 0; i < count && i < 20; i++) {
		ulong e = t + 8 + i * 12;
		u32 id = rd(e), off = rd(e + 4), sz = rd(e + 8);
		char tag[12];

		if (id != RPM_ID_AP2R && id != RPM_ID_R2AP)
			continue;
		if (off + 40 > RPM_MSG_RAM_SIZE)
			continue;
		snprintf(tag, sizeof(tag), "%c%c%c%c", id >> 24, (id >> 16) & 0xff, (id >> 8) & 0xff, id & 0xff);
		printf("WCN:  rpm %s@%#x+%#x tail=%08x head=%08x\n",
		       tag, off, sz, rd(RPM_MSG_RAM + off), rd(RPM_MSG_RAM + off + 4));
		dump_words(tag, RPM_MSG_RAM + off + 8, 32);
	}
}

/* Generic 32-bit device-memory GLINK ring pipe (shared by glink-rpm and glink-smem). */
struct wcn_pipe {
	ulong tx_tail, tx_head, tx_data;
	u32 tx_len;
	ulong rx_tail, rx_head, rx_data;
	u32 rx_len;
	u32 apcs_bit;
};

static u32 pipe_rx_avail(const struct wcn_pipe *p)
{
	u32 head = rd(p->rx_head), tail = rd(p->rx_tail);

	if (head >= p->rx_len || tail >= p->rx_len)
		return 0;
	return head >= tail ? head - tail : p->rx_len - tail + head;
}

static void pipe_rx_read(const struct wcn_pipe *p, u8 *dst, u32 len)
{
	u32 tail = rd(p->rx_tail), i;

	for (i = 0; i < len; i += 4) {
		u32 w = rd(p->rx_data + tail);

		if (i + 4 <= len) {
			dst[i] = w & 0xff;
			dst[i + 1] = (w >> 8) & 0xff;
			dst[i + 2] = (w >> 16) & 0xff;
			dst[i + 3] = (w >> 24) & 0xff;
		} else {
			u32 k;

			for (k = 0; i + k < len; k++)
				dst[i + k] = (w >> (k * 8)) & 0xff;
		}
		tail += 4;
		if (tail >= p->rx_len)
			tail -= p->rx_len;
	}
}

static void pipe_rx_advance(const struct wcn_pipe *p, u32 len)
{
	u32 tail = rd(p->rx_tail);

	len = ALIGN(len, 8);
	tail += len;
	if (tail >= p->rx_len)
		tail -= p->rx_len;
	dsb();
	writel(tail, (void *)p->rx_tail);
	dsb();
}

static u32 pipe_tx_space(const struct wcn_pipe *p)
{
	u32 head = rd(p->tx_head), tail = rd(p->tx_tail);

	if (head >= p->tx_len || tail >= p->tx_len)
		return 0;
	return head >= tail ? (p->tx_len - head + tail) : (tail - head);
}

static void pipe_tx_write(const struct wcn_pipe *p, const u8 *src, u32 len)
{
	u32 head, padded = ALIGN(len, 8), i;
	ulong t0 = get_timer(0);

	while (pipe_tx_space(p) <= padded + 8 && get_timer(t0) < 500)
		udelay(50);
	head = rd(p->tx_head);
	for (i = 0; i < padded; i += 4) {
		u32 w = 0, k;

		for (k = 0; k < 4; k++)
			if (i + k < len)
				w |= (u32)src[i + k] << (k * 8);
		writel(w, (void *)(p->tx_data + head));
		head += 4;
		if (head >= p->tx_len)
			head -= p->tx_len;
	}
	dsb();
	writel(head, (void *)p->tx_head);
	dsb();
}

static void pipe_kick(const struct wcn_pipe *p)
{
	dsb();
	writel(BIT(p->apcs_bit), (void *)APCS_IPC);
	dsb();
}

static void glink_send_hdr(const struct wcn_pipe *p, u16 cmd, u16 p1, u32 p2)
{
	u8 h[8];

	h[0] = cmd & 0xff;
	h[1] = cmd >> 8;
	h[2] = p1 & 0xff;
	h[3] = p1 >> 8;
	h[4] = p2 & 0xff;
	h[5] = (p2 >> 8) & 0xff;
	h[6] = (p2 >> 16) & 0xff;
	h[7] = (p2 >> 24) & 0xff;
	pipe_tx_write(p, h, 8);
	pipe_kick(p);
}

static void glink_send_open(const struct wcn_pipe *p, u16 lcid, const char *name)
{
	u8 buf[48];
	u32 nlen = strlen(name) + 1;

	memset(buf, 0, sizeof(buf));
	buf[0] = GLINK_CMD_OPEN;
	buf[2] = lcid & 0xff;
	buf[3] = lcid >> 8;
	buf[4] = nlen & 0xff;
	buf[5] = (nlen >> 8) & 0xff;
	memcpy(buf + 8, name, nlen);
	pipe_tx_write(p, buf, 8 + nlen);
	pipe_kick(p);
}

static void glink_send_data(const struct wcn_pipe *p, u16 lcid, u32 riid, const u8 *data, u32 len)
{
	static u8 buf[8400];

	if (len + 16 > sizeof(buf)) {
		printf("WCN: GLINK TX_DATA too big (%u B)\n", len);
		return;
	}
	memset(buf, 0, 16);
	buf[0] = GLINK_CMD_TX_DATA;
	buf[2] = lcid & 0xff;
	buf[3] = lcid >> 8;
	buf[4] = riid & 0xff;
	buf[5] = (riid >> 8) & 0xff;
	buf[6] = (riid >> 16) & 0xff;
	buf[7] = (riid >> 24) & 0xff;
	buf[8] = len & 0xff;
	buf[9] = (len >> 8) & 0xff;
	buf[10] = (len >> 16) & 0xff;
	buf[11] = (len >> 24) & 0xff;
	memcpy(buf + 16, data, len);
	pipe_tx_write(p, buf, 16 + len);
	pipe_kick(p);
}

/* W4: glink-rpm pipe + RPM-SMD v0 votes for modem and WCN rails/clocks. */
static struct wcn_pipe rpm_pipe;
static bool rpm_ready;
static u16 rpm_lcid = 1, rpm_rcid;
static u32 rpm_msg_id = 1;

static int rpm_find_pipe(struct wcn_pipe *p)
{
	ulong t = RPM_MSG_RAM + RPM_MSG_RAM_SIZE - RPM_TOC_SIZE;
	u32 count, i;
	bool has_tx = false, has_rx = false;

	if (rd(t) != RPM_TOC_MAGIC)
		return -1;
	count = rd(t + 4);
	for (i = 0; i < count && i < 20; i++) {
		ulong e = t + 8 + i * 12;
		u32 id = rd(e), off = rd(e + 4), sz = rd(e + 8);

		if (id == RPM_ID_AP2R) {
			p->tx_tail = RPM_MSG_RAM + off;
			p->tx_head = RPM_MSG_RAM + off + 4;
			p->tx_data = RPM_MSG_RAM + off + 8;
			p->tx_len = sz;
			has_tx = true;
		} else if (id == RPM_ID_R2AP) {
			p->rx_tail = RPM_MSG_RAM + off;
			p->rx_head = RPM_MSG_RAM + off + 4;
			p->rx_data = RPM_MSG_RAM + off + 8;
			p->rx_len = sz;
			has_rx = true;
		}
	}
	p->apcs_bit = APCS_BIT_RPM_GLINK;
	return (has_tx && has_rx) ? 0 : -1;
}

static int rpm_poll(u32 wait_ms, u8 *rx_out, u32 *rx_len_out)
{
	ulong start = get_timer(0);
	static u8 pkt[512];

	if (rx_len_out)
		*rx_len_out = 0;
	while (get_timer(start) < wait_ms) {
		u32 avail = pipe_rx_avail(&rpm_pipe);
		u16 cmd, p1;
		u32 p2;

		if (avail < 8) {
			udelay(200);
			continue;
		}
		pipe_rx_read(&rpm_pipe, pkt, 8);
		cmd = pkt[0] | (pkt[1] << 8);
		p1 = pkt[2] | (pkt[3] << 8);
		p2 = pkt[4] | (pkt[5] << 8) | (pkt[6] << 16) | (pkt[7] << 24);
		if (cmd == GLINK_CMD_VERSION) {
			pipe_rx_advance(&rpm_pipe, 8);
			printf("WCN: RPM RX VERSION v%u feat %#x\n", p1, p2);
			glink_send_hdr(&rpm_pipe, GLINK_CMD_VERSION_ACK, 1, p2 & GLINK_FEAT_INTENTLESS);
		} else if (cmd == GLINK_CMD_VERSION_ACK) {
			pipe_rx_advance(&rpm_pipe, 8);
			printf("WCN: RPM RX VERSION_ACK v%u feat %#x\n", p1, p2);
			glink_send_open(&rpm_pipe, rpm_lcid, "rpm_requests");
		} else if (cmd == GLINK_CMD_OPEN) {
			u32 need = 8 + ALIGN(p2, 8);
			char name[36];

			if (avail < need || need > sizeof(pkt)) {
				udelay(200);
				continue;
			}
			pipe_rx_read(&rpm_pipe, pkt, need);
			pipe_rx_advance(&rpm_pipe, need);
			memset(name, 0, sizeof(name));
			memcpy(name, pkt + 8, p2 < 35 ? p2 : 35);
			printf("WCN: RPM RX OPEN rcid=%u name=\"%s\"\n", p1, name);
			if (!strcmp(name, "rpm_requests")) {
				rpm_rcid = p1;
				glink_send_hdr(&rpm_pipe, GLINK_CMD_OPEN_ACK, p1, 0);
				rpm_ready = true;
			}
		} else if (cmd == GLINK_CMD_OPEN_ACK) {
			pipe_rx_advance(&rpm_pipe, 8);
			printf("WCN: RPM RX OPEN_ACK lcid=%u\n", p1);
			if (rpm_rcid)
				rpm_ready = true;
		} else if (cmd == GLINK_CMD_TX_DATA) {
			u32 chunk, left, need;

			if (avail < 16) {
				udelay(200);
				continue;
			}
			pipe_rx_read(&rpm_pipe, pkt, 16);
			chunk = pkt[8] | (pkt[9] << 8) | (pkt[10] << 16) | (pkt[11] << 24);
			left = pkt[12] | (pkt[13] << 8) | (pkt[14] << 16) | (pkt[15] << 24);
			need = 16 + ALIGN(chunk, 8);
			if (avail < need || need > sizeof(pkt)) {
				udelay(200);
				continue;
			}
			pipe_rx_read(&rpm_pipe, pkt, need);
			pipe_rx_advance(&rpm_pipe, need);
			if (rx_out && rx_len_out) {
				memcpy(rx_out, pkt + 16, chunk);
				*rx_len_out = chunk;
				return 0;
			}
			printf("WCN: RPM RX TX_DATA rcid=%u len=%u left=%u\n", p1, chunk, left);
		} else {
			pipe_rx_advance(&rpm_pipe, 8);
			printf("WCN: RPM RX cmd=%u p1=%#x p2=%#x\n", cmd, p1, p2);
		}
		if (!rx_out && rpm_ready && pipe_rx_avail(&rpm_pipe) < 8)
			return 0;
	}
	return rpm_ready && !rx_out ? 0 : -1;
}

static int rpm_open(void)
{
	if (rpm_ready)
		return 0;
	if (rpm_find_pipe(&rpm_pipe)) {
		printf("WCN: RPM TOC missing ap2r/r2ap\n");
		return -1;
	}
	printf("WCN: RPM open ap2r(tail=%u head=%u len=%u) r2ap(tail=%u head=%u len=%u)\n",
	       rd(rpm_pipe.tx_tail), rd(rpm_pipe.tx_head), rpm_pipe.tx_len,
	       rd(rpm_pipe.rx_tail), rd(rpm_pipe.rx_head), rpm_pipe.rx_len);
	glink_send_hdr(&rpm_pipe, GLINK_CMD_VERSION, 1, GLINK_FEAT_INTENTLESS);
	if (rpm_poll(2000, NULL, NULL)) {
		printf("WCN: RPM handshake timed out (ready=%d)\n", rpm_ready);
		return -1;
	}
	printf("WCN: RPM channel rpm_requests OPEN (lcid=%u rcid=%u)\n", rpm_lcid, rpm_rcid);
	return 0;
}

static void put32(u8 *p, u32 v)
{
	p[0] = v & 0xff;
	p[1] = (v >> 8) & 0xff;
	p[2] = (v >> 16) & 0xff;
	p[3] = (v >> 24) & 0xff;
}

static u32 get32(const u8 *p)
{
	return p[0] | ((u32)p[1] << 8) | ((u32)p[2] << 16) | ((u32)p[3] << 24);
}

static int rpm_vote_one(const char *label, const char res[4], u32 res_id, u32 set,
			const char k0[4], u32 v0, const char k1[4], u32 v1)
{
	u8 req[64], rsp[256];
	u32 nkv = k1 ? 2 : 1, dlen = nkv * 12, blen = 20 + dlen, id = rpm_msg_id++, rlen = 0, at;

	put32(req + 0, 0x00716572U);	/* "req\0" */
	put32(req + 4, blen);
	put32(req + 8, id);
	put32(req + 12, set);
	memcpy(req + 16, res, 4);
	put32(req + 20, res_id);
	put32(req + 24, dlen);
	memcpy(req + 28, k0, 4);
	put32(req + 32, 4);
	put32(req + 36, v0);
	if (k1) {
		memcpy(req + 40, k1, 4);
		put32(req + 44, 4);
		put32(req + 48, v1);
	}
	glink_send_data(&rpm_pipe, rpm_lcid, 0, req, 8 + blen);
	if (rpm_poll(1000, rsp, &rlen) || rlen < 8) {
		printf("WCN: RPM vote %s (id=%u): timeout\n", label, id);
		return -1;
	}
	at = 8;
	while (at + 8 <= rlen) {
		u32 k = get32(rsp + at), l = get32(rsp + at + 4);

		if (at + 8 + l > rlen)
			break;
		if (k == 0x00727265U) {	/* "err\0" */
			printf("WCN: RPM vote %s (id=%u): ERR \"%.*s\"\n", label, id, l, rsp + at + 8);
			return -1;
		}
		at += 8 + l;
	}
	printf("WCN: RPM vote %s (id=%u): OK (rsp %u B)\n", label, id, rlen);
	return 0;
}

static int rpm_vote_all(void)
{
	if (rpm_open())
		return -1;
	rpm_vote_one("rwcx0-act", "rwcx", 0, 0, "swen", 1, "vlvl", 256);
	rpm_vote_one("rwmx0-act", "rwmx", 0, 0, "swen", 1, "vlvl", 256);
	rpm_vote_one("snoc-act", "clk1", 1, 0, "KHz\0", 200000, NULL, 0);
	rpm_vote_one("cnoc-act", "clk1", 0, 0, "KHz\0", 75000, NULL, 0);
	rpm_vote_one("ipa-act", "ipa\0", 0, 0, "KHz\0", 150000, NULL, 0);
	rpm_vote_one("ldoa8-cxmx", "ldoa", 8, 0, "swen", 1, "uv\0\0", 640000);
	rpm_vote_one("ldoa16-xo", "ldoa", 16, 0, "swen", 1, "uv\0\0", 1800000);
	rpm_vote_one("ldoa17-rfa", "ldoa", 17, 0, "swen", 1, "uv\0\0", 1304000);
	rpm_vote_one("ldoa23-ch0", "ldoa", 23, 0, "swen", 1, "uv\0\0", 3000000);
	return 0;
}

/* W5: SMEM item find/alloc under TCSR mutex 3 + GLINK-SMEM to mpss + QRTR discovery. */
static int smem_lock(void)
{
	int i;

	for (i = 0; i < 100000; i++) {
		writel(1, (void *)TCSR_MUTEX_3);
		dsb();
		if (rd(TCSR_MUTEX_3) == 1)
			return 0;
		udelay(1);
	}
	printf("WCN: TCSR mutex 3 busy (%08x)\n", rd(TCSR_MUTEX_3));
	return -1;
}

static void smem_unlock(void)
{
	dsb();
	writel(0, (void *)TCSR_MUTEX_3);
	dsb();
}

static int smem_find_or_alloc(ulong base, ulong smem_size, u16 h0, u16 h1, u16 item, u32 req_sz,
			      ulong *addr_out, u32 *sz_out)
{
	ulong t = base + smem_size - SZ_4K, part = 0, psize = 0, e, end;
	u32 count = rd(t + 8), i, free_u, free_c, alloc_sz = ALIGN(req_sz, 8);

	for (i = 0; i < count && i < 16; i++) {
		ulong te = t + 32 + i * 48;
		u32 hosts = rd(te + 12);

		if ((hosts & 0xffff) == h0 && (hosts >> 16) == h1) {
			part = base + rd(te);
			psize = rd(te + 4);
			break;
		}
	}
	if (!part || rd(part) != SMEM_PART_MAGIC)
		return -1;
	if (smem_lock())
		return -1;
	free_u = rd(part + 12);
	free_c = rd(part + 16);
	end = part + free_u;
	for (e = part + 32; e + 16 <= end; ) {
		u32 w0 = rd(e), sz = rd(e + 4), pad = rd(e + 8);
		u16 id = w0 >> 16, ph = pad >> 16;

		if ((w0 & 0xffff) != SMEM_CANARY)
			break;
		if (id == item) {
			*addr_out = e + 16 + ph;
			*sz_out = sz;
			smem_unlock();
			return 0;
		}
		e += 16 + ph + sz;
	}
	if (free_u + 16 + alloc_sz > free_c || free_u + 16 + alloc_sz > psize) {
		smem_unlock();
		printf("WCN: SMEM part %04x-%04x full for item %u (%#x)\n", h0, h1, item, alloc_sz);
		return -1;
	}
	e = part + free_u;
	writel(SMEM_CANARY | ((u32)item << 16), (void *)e);
	writel(alloc_sz, (void *)(e + 4));
	writel(alloc_sz - req_sz, (void *)(e + 8));
	writel(0, (void *)(e + 12));
	for (i = 0; i < alloc_sz; i += 4)
		writel(0, (void *)(e + 16 + i));
	dsb();
	writel(free_u + 16 + alloc_sz, (void *)(part + 12));
	dsb();
	*addr_out = e + 16;
	*sz_out = alloc_sz;
	smem_unlock();
	printf("WCN: SMEM allocated %04x-%04x item %u at %#lx +%#x\n", h0, h1, item, *addr_out - base, alloc_sz);
	return 0;
}

/* W5b: full GLINK-SMEM + SMP2P + QRTR + Service Locator (0x40) + TFTP (4096) for wlanmdsp.mbn -> WLFW (0x45). */
#define MAX_RINTENTS		64
#define PORT_RMTFS		14U
#define PORT_MEMSHARE		34U
#define PORT_SERVLOC		0x40U
#define PORT_SERVREG_CLI	0x42U
#define PORT_DMS_CLI		0x46U
#define PORT_WLFW_CLI		0x45U
#define PORT_TFTP		4096U
#define PORT_TFTP_EPH_BASE	4100U
#define MAX_TFTP_SESS		4
#define MAX_RW_FILES		4
#define MAX_RW_SIZE		4096
#define WLAN_MSA_BASE		0x88700000UL
#define WLAN_MSA_SIZE		0x200000U

struct wcn_rw_file {
	bool used;
	char name[64];
	u32 len;
	u8 data[MAX_RW_SIZE];
};
static struct wcn_rw_file rw_files[MAX_RW_FILES];
#define RMTFS_DMA_BASE		0xB4000000UL
#define RMTFS_DMA_SIZE		0x300000UL
#define MEMSHARE_DMA_BASE	0xB4400000UL
#define MEMSHARE_DMA_SIZE	0x500000UL

struct wcn_rintent {
	bool used, busy;
	u32 iid, size;
};

struct wcn_tftp_sess {
	bool active, is_wrq;
	int rw_slot;
	u32 lport, rnode, rport;
	u32 base_off, read_limit, blksize, next_blk;
	u32 bytes_sent, bytes_recv;
	const u8 *data_ptr;
	char name[64];
};

static struct wcn_rintent rintents[MAX_RINTENTS];
static struct wcn_tftp_sess tftp_sess[MAX_TFTP_SESS];
static u32 wcn_rintent_cnt;
static ulong wcn_wlan_addr, wcn_wlan_size, wcn_efs_base, wcn_bdf_addr, wcn_bdf_size;

static void wcn_rintent_add(u32 iid, u32 sz)
{
	u32 i;

	for (i = 0; i < wcn_rintent_cnt; i++) {
		if (rintents[i].iid == iid) {
			rintents[i].size = sz;
			rintents[i].busy = false;
			return;
		}
	}
	if (wcn_rintent_cnt < MAX_RINTENTS) {
		rintents[wcn_rintent_cnt].used = true;
		rintents[wcn_rintent_cnt].busy = false;
		rintents[wcn_rintent_cnt].iid = iid;
		rintents[wcn_rintent_cnt].size = sz;
		wcn_rintent_cnt++;
	}
}

static void wcn_rintent_done(u32 iid, bool reuse)
{
	u32 i;

	for (i = 0; i < wcn_rintent_cnt; i++) {
		if (rintents[i].used && rintents[i].iid == iid) {
			if (reuse)
				rintents[i].busy = false;
			else
				rintents[i].used = false;
			return;
		}
	}
}

static int wcn_rintent_pick(u32 need, u32 *iid_out)
{
	int best = -1;
	u32 i;

	for (i = 0; i < wcn_rintent_cnt; i++) {
		if (!rintents[i].used || rintents[i].busy || rintents[i].size < need)
			continue;
		if (best < 0 || rintents[i].size < rintents[best].size)
			best = i;
	}
	if (best < 0)
		return -1;
	rintents[best].busy = true;
	*iid_out = rintents[best].iid;
	return 0;
}

static bool qrtr_send_auto(const struct wcn_pipe *p, u16 lcid, u32 type,
			   u32 snode, u32 sport, u32 dnode, u32 dport, const u8 *body, u32 blen)
{
	static u8 msg[8400];
	u32 wire = 32 + ALIGN(blen, 4), riid;

	if ((sport == PORT_WLFW_CLI || sport == PORT_DMS_CLI) && (blen > sizeof(msg) - 48 ||
				       pipe_tx_space(p) <= ALIGN(wire + 16, 8) + 8))
		return false;
	if (wire > sizeof(msg) || wcn_rintent_pick(wire, &riid)) {
		if (sport != PORT_WLFW_CLI && sport != PORT_DMS_CLI)
			printf("WCN: QRTR TX dropped (no intent for %u B, type=%u)\n", wire, type);
		return false;
	}
	if (blen > 512 && sport >= PORT_TFTP_EPH_BASE && sport < PORT_TFTP_EPH_BASE + MAX_TFTP_SESS) {
		static u32 log_n;

		if (log_n < 5) {
			printf("WCN: QRTR TX big blen=%u wire=%u riid=%u tx(%u/%u)\n",
			       blen, wire, riid, rd(p->tx_tail), rd(p->tx_head));
			log_n++;
		}
	}
	memset(msg, 0, wire);
	put32(msg + 0, 1);
	put32(msg + 4, type);
	put32(msg + 8, snode);
	put32(msg + 12, sport);
	put32(msg + 16, 0);
	put32(msg + 20, blen);
	put32(msg + 24, dnode);
	put32(msg + 28, dport);
	if (blen)
		memcpy(msg + 32, body, blen);
	glink_send_data(p, lcid, riid, msg, wire);
	return true;
}

static void qrtr_announce_server(const struct wcn_pipe *p, u16 lcid, u32 svc, u32 inst, u32 port)
{
	u8 body[20];

	put32(body + 0, QRTR_TYPE_NEW_SERVER);
	put32(body + 4, svc);
	put32(body + 8, inst);
	put32(body + 12, 1);
	put32(body + 16, port);
	qrtr_send_auto(p, lcid, QRTR_TYPE_NEW_SERVER, 1, QRTR_CTRL_PORT, 0, QRTR_CTRL_PORT, body, 20);
	printf("WCN: QRTR announced NEW_SERVER svc=%u(%#x) inst=%#x port=%u\n", svc, svc, inst, port);
}

static void qrtr_send_resume_tx(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 dnode, u32 dport)
{
	u8 body[20];

	memset(body, 0, sizeof(body));
	put32(body + 0, QRTR_TYPE_RESUME_TX);
	put32(body + 4, dnode);
	put32(body + 8, dport);
	qrtr_send_auto(p, lcid, QRTR_TYPE_RESUME_TX, 1, QRTR_CTRL_PORT, rnode, QRTR_CTRL_PORT, body, 20);
}

static void put16(u8 *p, u16 v)
{
	p[0] = v & 0xff;
	p[1] = v >> 8;
}

static u16 get16(const u8 *p)
{
	return p[0] | ((u16)p[1] << 8);
}

/* QMI Service Locator (0x40) responder from JR510's modemr.jsn and modemuw.jsn. */
static void handle_servloc(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 rport, const u8 *qmi, u32 qlen)
{
	static const struct { const char *svc, *dom; u32 inst; } doms[] = {
		{ "tms/servreg", "msm/modem/root_pd", 180 },
		{ "tms/pdr_enabled", "msm/modem/root_pd", 180 },
		{ "gps/gps_service", "msm/modem/root_pd", 180 },
		{ "kernel/elf_loader", "msm/modem/wlan_pd", 180 },
		{ "tms/servreg", "msm/modem/wlan_pd", 180 },
		{ "wlan/fw", "msm/modem/wlan_pd", 180 },
	};
	u8 rsp[512];
	u16 txn, mid, plen;
	u32 pos = 7;

	if (qlen < 7)
		return;
	txn = get16(qmi + 1);
	mid = get16(qmi + 3);
	plen = get16(qmi + 5);
	rsp[0] = 2;	/* QMI response */
	put16(rsp + 1, txn);
	put16(rsp + 3, mid);
	/* TLV 0x02: QMI_RESULT_SUCCESS */
	rsp[pos++] = 0x02;
	put16(rsp + pos, 4); pos += 2;
	put16(rsp + pos, 0); pos += 2;
	put16(rsp + pos, 0); pos += 2;

	if (mid == 0x21) {
		char svc[80] = "";
		u32 at = 7, end = 7 + plen, off = 0, i, cnt = 0, total = 0, t12_len_at;

		if (end > qlen)
			end = qlen;
		while (at + 3 <= end) {
			u8 t = qmi[at];
			u16 l = get16(qmi + at + 1);

			if (at + 3 + l > end)
				break;
			if (t == 0x01 && l < sizeof(svc)) {
				memcpy(svc, qmi + at + 3, l);
				svc[l] = 0;
			} else if (t == 0x10 && l == 4) {
				off = get32(qmi + at + 3);
			}
			at += 3 + l;
		}
		for (i = 0; i < ARRAY_SIZE(doms); i++)
			if (!strcmp(doms[i].svc, svc))
				total++;
		printf("WCN: SERVLOC GET_DOMAIN_LIST \"%s\" off=%u -> %u matches\n", svc, off, total);
		rsp[pos++] = 0x10; put16(rsp + pos, 2); pos += 2; put16(rsp + pos, total); pos += 2;
		rsp[pos++] = 0x11; put16(rsp + pos, 2); pos += 2; put16(rsp + pos, 1); pos += 2;
		rsp[pos++] = 0x12; t12_len_at = pos; pos += 2;
		rsp[pos++] = 0; /* count placeholder */
		for (i = 0; i < ARRAY_SIZE(doms); i++) {
			u32 dlen;

			if (strcmp(doms[i].svc, svc))
				continue;
			if (off) {
				off--;
				continue;
			}
			dlen = strlen(doms[i].dom);
			rsp[pos++] = dlen;
			memcpy(rsp + pos, doms[i].dom, dlen); pos += dlen;
			put32(rsp + pos, doms[i].inst); pos += 4;
			rsp[pos++] = 0;
			put32(rsp + pos, 0); pos += 4;
			cnt++;
		}
		rsp[t12_len_at + 2] = cnt;
		put16(rsp + t12_len_at, pos - (t12_len_at + 2));
	} else {
		printf("WCN: SERVLOC msg=%#x txn=%u -> OK\n", mid, txn);
	}
	put16(rsp + 5, pos - 7);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, PORT_SERVLOC, rnode, rport, rsp, pos);
}

static void put64(u8 *p, u64 v)
{
	put32(p, (u32)v);
	put32(p + 4, (u32)(v >> 32));
}

#include "rmtfs_probe.h"

/* RAM-only QMI RMTFS (service 14) responder: serves staged EFS copies from DRAM, never touches eMMC. */
static void handle_rmtfs(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 rport, const u8 *qmi, u32 qlen)
{
	u8 rsp[128];
	u16 txn, mid, plen;
	u32 pos = 7, at = 7, end;

	if (qlen < 7)
		return;
	txn = get16(qmi + 1);
	mid = get16(qmi + 3);
	plen = get16(qmi + 5);
	end = 7 + plen;
	if (end > qlen)
		end = qlen;
	rsp[0] = 2;
	put16(rsp + 1, txn);
	put16(rsp + 3, mid);
	rsp[pos++] = 0x02; put16(rsp + pos, 4); pos += 2; put16(rsp + pos, 0); pos += 2; put16(rsp + pos, 0); pos += 2;

	if (mid == 0x01) {	/* OPEN */
		char path[80] = "";
		u32 cid = 5;

		while (at + 3 <= end) {
			u8 t = qmi[at]; u16 l = get16(qmi + at + 1);

			if (at + 3 + l > end) break;
			if (t == 0x01 && l < sizeof(path)) { memcpy(path, qmi + at + 3, l); path[l] = 0; }
			at += 3 + l;
		}
		if (strstr(path, "fs1")) cid = 1;
		else if (strstr(path, "fs2")) cid = 2;
		else if (strstr(path, "fsg")) cid = 3;
		else if (strstr(path, "fsc")) cid = 4;
		printf("WCN: RMTFS OPEN \"%s\" -> cid=%u\n", path, cid);
		rsp[pos++] = 0x10; put16(rsp + pos, 4); pos += 2; put32(rsp + pos, cid); pos += 4;
	} else if (mid == 0x04) {	/* ALLOC_BUFF_VEC */
		u32 cid = 0, bsz = 0;

		while (at + 3 <= end) {
			u8 t = qmi[at]; u16 l = get16(qmi + at + 1);

			if (at + 3 + l > end) break;
			if (t == 0x01 && l == 4) cid = get32(qmi + at + 3);
			else if (t == 0x02 && l == 4) bsz = get32(qmi + at + 3);
			at += 3 + l;
		}
		printf("WCN: RMTFS ALLOC cid=%u sz=%#x -> %#lx\n", cid, bsz, RMTFS_DMA_BASE);
		rsp[pos++] = 0x10; put16(rsp + pos, 8); pos += 2; put64(rsp + pos, RMTFS_DMA_BASE); pos += 8;
	} else if (mid == 0x03) {	/* RW_IOVEC */
		u32 cid = 0, i;
		u8 dir = 0, nvec = 0;
		const u8 *vecs = NULL;
		ulong paddr = 0, psize = 0;

		while (at + 3 <= end) {
			u8 t = qmi[at]; u16 l = get16(qmi + at + 1);

			if (at + 3 + l > end) break;
			if (t == 0x01 && l == 4) cid = get32(qmi + at + 3);
			else if (t == 0x02 && l >= 1) dir = qmi[at + 3];
			else if (t == 0x03 && l >= 1) { nvec = qmi[at + 3]; vecs = qmi + at + 4; if (1 + nvec * 12 > l) nvec = (l - 1) / 12; }
			at += 3 + l;
		}
		if (wcn_efs_base) {
			if (cid == 1) { paddr = wcn_efs_base + 0x000000; psize = 0x300000; }
			else if (cid == 2) { paddr = wcn_efs_base + 0x300000; psize = 0x300000; }
			else if (cid == 3) { paddr = wcn_efs_base + 0x600000; psize = 0x300000; }
			else if (cid == 4) { paddr = wcn_efs_base + 0x900000; psize = 0x20000; }
		}
		for (i = 0; i < nvec && vecs; i++) {
			u32 sec = get32(vecs + i * 12 + 0);
			u32 poff = get32(vecs + i * 12 + 4);
			u32 nsec = get32(vecs + i * 12 + 8);
			u32 off = (poff >= RMTFS_DMA_BASE && poff < RMTFS_DMA_BASE + RMTFS_DMA_SIZE) ? (poff - RMTFS_DMA_BASE) : poff;
			ulong bytes = (ulong)nsec * 512, foff = (ulong)sec * 512;

			if (i == 0)
				printf("WCN: RMTFS %s cid=%u n=%u sec=%u+%u poff=%#x\n", dir ? "WR(ram)" : "RD", cid, nvec, sec, nsec, poff);
			if (paddr && off + bytes <= RMTFS_DMA_SIZE && foff + bytes <= psize) {
				if (dir == 0) {
					memcpy((void *)(RMTFS_DMA_BASE + off), (const void *)(paddr + foff), bytes);
					flush_dcache_range(ALIGN_DOWN(RMTFS_DMA_BASE + off, 64), ALIGN(RMTFS_DMA_BASE + off + bytes, 64));
				} else {
					invalidate_dcache_range(ALIGN_DOWN(RMTFS_DMA_BASE + off, 64), ALIGN(RMTFS_DMA_BASE + off + bytes, 64));
					memcpy((void *)(paddr + foff), (const void *)(RMTFS_DMA_BASE + off), bytes);
				}
			}
		}
	} else if (mid == 0x05) {	/* GET_DEV_ERROR */
		printf("WCN: RMTFS GET_DEV_ERR -> 0\n");
		rsp[pos++] = 0x10; put16(rsp + pos, 4); pos += 2; put32(rsp + pos, 0); pos += 4;
	} else {
		printf("WCN: RMTFS msg=%#x txn=%u len=%u -> OK\n", mid, txn, qlen);
	}
	put16(rsp + 5, pos - 7);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, PORT_RMTFS, rnode, rport, rsp, pos);
}

/* Minimal QMI memshare (service 34 / DHMS) responder for modem dynamic memory requests. */
static void handle_memshare(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 rport, const u8 *qmi, u32 qlen)
{
	u8 rsp[128];
	u16 txn, mid, plen;
	u32 pos = 7, at = 7, end, nbytes = 0x500000;

	if (qlen < 7)
		return;
	txn = get16(qmi + 1);
	mid = get16(qmi + 3);
	plen = get16(qmi + 5);
	end = 7 + plen;
	if (end > qlen)
		end = qlen;
	while (at + 3 <= end) {
		u8 t = qmi[at]; u16 l = get16(qmi + at + 1);

		if (at + 3 + l > end) break;
		if (t == 0x01 && l == 4) nbytes = get32(qmi + at + 3);
		at += 3 + l;
	}
	printf("WCN: MEMSHARE msg=%#x txn=%u bytes=%#x\n", mid, txn, nbytes);
	rsp[0] = 2; put16(rsp + 1, txn); put16(rsp + 3, mid);
	rsp[pos++] = 0x02; put16(rsp + pos, 4); pos += 2; put16(rsp + pos, 0); pos += 2; put16(rsp + pos, 0); pos += 2;
	if (mid == 0x22) {	/* MEM_ALLOC_GENERIC_REQ */
		if (nbytes > MEMSHARE_DMA_SIZE)
			nbytes = MEMSHARE_DMA_SIZE;
		memset((void *)MEMSHARE_DMA_BASE, 0, nbytes);
		flush_dcache_range(MEMSHARE_DMA_BASE, ALIGN(MEMSHARE_DMA_BASE + nbytes, 64));
		rsp[pos++] = 0x10; put16(rsp + pos, 13); pos += 2;
		rsp[pos++] = 1;
		put64(rsp + pos, MEMSHARE_DMA_BASE); pos += 8;
		put32(rsp + pos, nbytes); pos += 4;
		rsp[pos++] = 0x11; put16(rsp + pos, 4); pos += 2; put32(rsp + pos, 0); pos += 4;
	}
	put16(rsp + 5, pos - 7);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, PORT_MEMSHARE, rnode, rport, rsp, pos);
}

static void tftp_send_err(const struct wcn_pipe *p, u16 lcid, u32 lport, u32 rnode, u32 rport, u16 code, const char *msg)
{
	u8 buf[96];
	u32 mlen = strlen(msg) + 1;

	buf[0] = 0; buf[1] = 5;	/* OP_ERROR */
	buf[2] = code >> 8; buf[3] = code & 0xff;
	memcpy(buf + 4, msg, mlen);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, lport, rnode, rport, buf, 4 + mlen);
}

static void tftp_send_block(const struct wcn_pipe *p, u16 lcid, struct wcn_tftp_sess *s, u32 blk)
{
	static u8 buf[8000];
	u32 rel = (blk - 1) * s->blksize, rem, take;

	if (rel > s->read_limit)
		return;
	rem = s->read_limit - rel;
	take = rem > s->blksize ? s->blksize : rem;
	buf[0] = 0; buf[1] = 3;	/* OP_DATA */
	buf[2] = (blk >> 8) & 0xff;
	buf[3] = blk & 0xff;
	if (take)
		memcpy(buf + 4, s->data_ptr + s->base_off + rel, take);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, s->lport, s->rnode, s->rport, buf, 4 + take);
	s->bytes_sent += take;
	if (blk <= 3 || (blk % 100) == 0 || take < s->blksize)
		printf("WCN: TFTP DATA blk=%u len=%u total=%u/%u\n", blk, take, s->bytes_sent, s->read_limit);
}

static void tftp_send_ack(const struct wcn_pipe *p, u16 lcid, u32 lport, u32 rnode, u32 rport, u16 blk)
{
	u8 buf[4];

	buf[0] = 0; buf[1] = 4;	/* OP_ACK */
	buf[2] = blk >> 8; buf[3] = blk & 0xff;
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, lport, rnode, rport, buf, 4);
}

static u32 dec_parse(const char *s)
{
	u32 v = 0;

	while (*s >= '0' && *s <= '9')
		v = v * 10 + (*s++ - '0');
	return v;
}

static void handle_tftp_rrq(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 rport, const u8 *pkt, u32 len)
{
	u32 at = 2, blksize = 512, seek = 0, rsize = 0, wsize = 1, timeoutms = 0;
	bool has_blk = false, has_tsize = false, has_seek = false, has_rsize = false, has_wsize = false, has_to = false;
	const char *fname, *mode;
	u16 op;
	int slot = -1, i;

	if (len < 4)
		return;
	op = ((u16)pkt[0] << 8) | pkt[1];
	fname = (const char *)(pkt + 2);
	while (at < len && pkt[at])
		at++;
	if (at >= len)
		return;
	at++;
	mode = (const char *)(pkt + at);
	while (at < len && pkt[at])
		at++;
	if (at < len)
		at++;
	while (at < len) {
		const char *k = (const char *)(pkt + at), *v;

		while (at < len && pkt[at])
			at++;
		if (at >= len)
			break;
		at++;
		v = (const char *)(pkt + at);
		while (at < len && pkt[at])
			at++;
		if (at < len)
			at++;
		if (!strcmp(k, "blksize")) { blksize = dec_parse(v); has_blk = true; }
		else if (!strcmp(k, "tsize")) { has_tsize = true; }
		else if (!strcmp(k, "seek")) { seek = dec_parse(v); has_seek = true; }
		else if (!strcmp(k, "rsize")) { rsize = dec_parse(v); has_rsize = true; }
		else if (!strcmp(k, "wsize")) { wsize = dec_parse(v); has_wsize = true; }
		else if (!strcmp(k, "timeoutms")) { timeoutms = dec_parse(v); has_to = true; }
	}
	printf("WCN: TFTP %s(op=%u) \"%s\" (%s) blk=%u seek=%u rsize=%u wsize=%u tsize=%d from %u:%u\n",
	       op == 2 ? "WRQ" : "RRQ", op, fname, mode, blksize, seek, rsize, wsize, has_tsize, rnode, rport);
	for (i = 0; i < MAX_TFTP_SESS; i++)
		if (!tftp_sess[i].active) { slot = i; break; }
	if (slot < 0)
		slot = 0;
	if (blksize < 64) blksize = 512;
	if (blksize > 7680) blksize = 7680;
	struct wcn_tftp_sess *s = &tftp_sess[slot];

	if (op == 2) {	/* OP_WRQ: RAM-only store (e.g. /readwrite/server_check.txt, mcfg.tmp) */
		int rws = -1;

		for (i = 0; i < MAX_RW_FILES; i++)
			if (rw_files[i].used && !strcmp(rw_files[i].name, fname)) { rws = i; break; }
		if (rws < 0)
			for (i = 0; i < MAX_RW_FILES; i++)
				if (!rw_files[i].used) { rws = i; break; }
		if (rws >= 0) {
			rw_files[rws].used = true;
			strlcpy(rw_files[rws].name, fname, sizeof(rw_files[rws].name));
			rw_files[rws].len = 0;
		}
		memset(s, 0, sizeof(*s));
		s->active = true;
		s->is_wrq = true;
		s->rw_slot = rws;
		s->lport = PORT_TFTP_EPH_BASE + slot;
		s->rnode = rnode;
		s->rport = rport;
		s->blksize = blksize;
		strlcpy(s->name, fname, sizeof(s->name));
		if (has_blk || has_tsize || has_seek || has_rsize || has_wsize || has_to) {
			u8 oack[256];
			u32 pos = 2;

			oack[0] = 0; oack[1] = 6;
			if (has_blk) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "blksize%c%u", 0, blksize) + 1;
			if (has_tsize) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "tsize%c0", 0) + 1;
			if (has_seek) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "seek%c%u", 0, seek) + 1;
			if (has_wsize) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "wsize%c1", 0) + 1;
			if (has_to) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "timeoutms%c%u", 0, timeoutms ? timeoutms : 1000) + 1;
			qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, s->lport, rnode, rport, oack, pos);
		} else {
			tftp_send_ack(p, lcid, s->lport, rnode, rport, 0);
		}
		return;
	}
	const u8 *src = NULL;
	u32 fsz = 0;

	if (wcn_wlan_size && strstr(fname, "wlanmdsp.mbn")) {
		src = (const u8 *)wcn_wlan_addr;
		fsz = wcn_wlan_size;
	} else {
		for (i = 0; i < MAX_RW_FILES; i++) {
			if (rw_files[i].used && !strcmp(rw_files[i].name, fname)) {
				src = rw_files[i].data;
				fsz = rw_files[i].len;
				break;
			}
		}
	}
	if (!src) {
		printf("WCN: TFTP NOT FOUND \"%s\"\n", fname);
		tftp_send_err(p, lcid, PORT_TFTP, rnode, rport, 1, "File not found");
		return;
	}
	if (seek > fsz) seek = fsz;
	u32 avail = fsz - seek;
	u32 limit = (has_rsize && rsize > 0 && rsize < avail) ? rsize : avail;

	memset(s, 0, sizeof(*s));
	s->active = true;
	s->lport = PORT_TFTP_EPH_BASE + slot;
	s->rnode = rnode;
	s->rport = rport;
	s->base_off = seek;
	s->read_limit = limit;
	s->blksize = blksize;
	s->next_blk = 1;
	s->data_ptr = src;
	strlcpy(s->name, fname, sizeof(s->name));

	if (has_blk || has_tsize || has_seek || has_rsize || has_wsize || has_to) {
		u8 oack[256];
		u32 pos = 2;

		oack[0] = 0; oack[1] = 6;	/* OP_OACK */
		if (has_blk) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "blksize%c%u", 0, blksize) + 1;
		if (has_tsize) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "tsize%c%u", 0, fsz) + 1;
		if (has_seek) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "seek%c%u", 0, seek) + 1;
		if (has_rsize) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "rsize%c%u", 0, limit) + 1;
		if (has_wsize) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "wsize%c1", 0) + 1;
		if (has_to) pos += snprintf((char *)oack + pos, sizeof(oack) - pos, "timeoutms%c%u", 0, timeoutms ? timeoutms : 1000) + 1;
		qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, s->lport, rnode, rport, oack, pos);
	} else {
		tftp_send_block(p, lcid, s, 1);
	}
}

static void handle_tftp_sess(const struct wcn_pipe *p, u16 lcid, u32 dport, const u8 *pkt, u32 len)
{
	u32 slot = dport - PORT_TFTP_EPH_BASE;
	u16 op;
	static u32 dbg_rx;

	if (slot >= MAX_TFTP_SESS || !tftp_sess[slot].active || len < 4) {
		printf("WCN: TFTP sess drop port=%u slot=%u active=%d len=%u\n",
		       dport, slot, slot < MAX_TFTP_SESS ? tftp_sess[slot].active : -1, len);
		return;
	}
	op = ((u16)pkt[0] << 8) | pkt[1];
	if (dbg_rx < 12) {
		printf("WCN: TFTP sess RX port=%u op=%u arg=%u len=%u\n",
		       dport, op, ((u16)pkt[2] << 8) | pkt[3], len);
		dbg_rx++;
	}
	if (op == 3 && tftp_sess[slot].is_wrq) {	/* OP_DATA for WRQ */
		u16 blk = ((u16)pkt[2] << 8) | pkt[3];
		u32 dlen = len - 4;
		struct wcn_tftp_sess *s = &tftp_sess[slot];

		if (s->rw_slot >= 0 && s->bytes_recv + dlen <= MAX_RW_SIZE) {
			memcpy(rw_files[s->rw_slot].data + s->bytes_recv, pkt + 4, dlen);
			rw_files[s->rw_slot].len = s->bytes_recv + dlen;
		}
		s->bytes_recv += dlen;
		tftp_send_ack(p, lcid, s->lport, s->rnode, s->rport, blk);
		if (dlen < s->blksize) {
			printf("WCN: TFTP WRQ DONE \"%s\" (%u bytes)\n", s->name, s->bytes_recv);
			s->active = false;
		}
	} else if (op == 4 && !tftp_sess[slot].is_wrq) {	/* OP_ACK for RRQ */
		u16 blk = ((u16)pkt[2] << 8) | pkt[3];
		struct wcn_tftp_sess *s = &tftp_sess[slot];

		if ((u32)blk * s->blksize >= s->read_limit && blk > 0) {
			printf("WCN: TFTP DONE \"%s\" (%u bytes)\n", s->name, s->bytes_sent);
			s->active = false;
			return;
		}
		tftp_send_block(p, lcid, s, blk + 1);
	} else if (op == 5) {	/* OP_ERROR */
		u16 code = ((u16)pkt[2] << 8) | pkt[3];

		printf("WCN: TFTP END/ERR port=%u code=%u \"%.*s\"\n", dport, code, len > 4 ? len - 4 : 0, pkt + 4);
		tftp_sess[slot].active = false;
	}
}

/* Initialize AP->modem SMP2P item 428 ("master-kernel") and ring APCS bit 2. */
static void smp2p_init_out(ulong base, ulong size)
{
	ulong addr;
	u32 sz;

	if (smem_find_or_alloc(base, size, 0, 1, SMEM_ITEM_SMP2P_OUT, 0x154, &addr, &sz))
		return;
	if (rd(addr) == 0x504d5324U)
		return;
	writel(0x504d5324U, (void *)(addr + 0));	/* "$SMP" */
	writel(0x00000101U, (void *)(addr + 4));	/* ver 1, feat SSR_ACK */
	writel(0x00010000U, (void *)(addr + 8));	/* local_pid 0, remote_pid 1 */
	writel(0x00020010U, (void *)(addr + 12));	/* total 16, valid 2 */
	writel(0x00000000U, (void *)(addr + 16));	/* flags */
	/* entry 0 at +20: "master-kernel\0\0\0" + val 0 */
	writel(0x7473616dU, (void *)(addr + 20));
	writel(0x6b2d7265U, (void *)(addr + 24));
	writel(0x656e7265U, (void *)(addr + 28));
	writel(0x0000006cU, (void *)(addr + 32));
	writel(0x00000000U, (void *)(addr + 36));
	/* entry 1 at +40: "ipa\0" + val 0x1 (ipa-smp2p-out ready) */
	writel(0x00617069U, (void *)(addr + 40));
	writel(0x00000000U, (void *)(addr + 44));
	writel(0x00000000U, (void *)(addr + 48));
	writel(0x00000000U, (void *)(addr + 52));
	writel(0x00000001U, (void *)(addr + 56));
	dsb();
	writel(BIT(APCS_BIT_MPSS_SMP2P), (void *)APCS_IPC);
	dsb();
	printf("WCN: SMP2P out item 428 ready at %#lx\n", addr - base);
}

static void send_servreg_reg(const struct wcn_pipe *p, u16 lcid, u32 rnode, u32 rport, u16 txn, const char *dom)
{
	u8 req[96];
	u32 pos = 7, dlen = strlen(dom);

	req[0] = 0;	/* QMI request */
	put16(req + 1, txn);
	put16(req + 3, 0x0020);	/* QMI_SERVREG_NOTIF_REGISTER_LISTENER_REQ */
	req[pos++] = 0x01; put16(req + pos, 1); pos += 2; req[pos++] = 1;	/* enable = 1 */
	req[pos++] = 0x02; put16(req + pos, dlen); pos += 2; memcpy(req + pos, dom, dlen); pos += dlen;
	put16(req + 5, pos - 7);
	qrtr_send_auto(p, lcid, QRTR_TYPE_DATA, 1, PORT_SERVREG_CLI, rnode, rport, req, pos);
	printf("WCN: SERVREG_NOTIF reg \"%s\" -> %u:%u (txn=%u)\n", dom, rnode, rport, txn);
}

static int smem_find_only(ulong base, ulong smem_size, u16 h0, u16 h1, u16 item, ulong *addr_out, u32 *sz_out)
{
	ulong t = base + smem_size - SZ_4K, part = 0, e, end;
	u32 count = rd(t + 8), i, free_u;

	for (i = 0; i < count && i < 16; i++) {
		ulong te = t + 32 + i * 48;
		u32 hosts = rd(te + 12);

		if ((hosts & 0xffff) == h0 && (hosts >> 16) == h1) {
			part = base + rd(te);
			break;
		}
	}
	if (!part || rd(part) != SMEM_PART_MAGIC)
		return -1;
	free_u = rd(part + 12);
	end = part + free_u;
	for (e = part + 32; e + 16 <= end; ) {
		u32 w0 = rd(e), sz = rd(e + 4), pad = rd(e + 8);
		u16 id = w0 >> 16, ph = pad >> 16;

		if ((w0 & 0xffff) != SMEM_CANARY)
			break;
		if (id == item) {
			*addr_out = e + 16 + ph;
			*sz_out = sz;
			return 0;
		}
		e += 16 + ph + sz;
	}
	return -1;
}

struct wlfw_pending {
	u8 data[6400];
	u32 len;
};

static void wlfw_send_ind_reg(struct wlfw_pending *pending, u16 txn)
{
	u8 *req = pending->data;
	u32 pos = 7;

	req[0] = 0; put16(req + 1, txn); put16(req + 3, 0x0020);
	req[pos++] = 0x10; put16(req + pos, 1); pos += 2; req[pos++] = 1;	/* fw_ready_enable */
	req[pos++] = 0x13; put16(req + pos, 1); pos += 2; req[pos++] = 1;	/* msa_ready_enable */
	req[pos++] = 0x14; put16(req + pos, 1); pos += 2; req[pos++] = 1;	/* pin_connect_result_enable */
	req[pos++] = 0x15; put16(req + pos, 4); pos += 2; put32(req + pos, 0x4b4e454cU); pos += 4;
	req[pos++] = 0x18; put16(req + pos, 1); pos += 2; req[pos++] = 1;	/* fw_init_done_enable */
	put16(req + 5, pos - 7);
	pending->len = pos;
	printf("WCN: WLFW queue IND_REGISTER(0x20) txn=%u\n", txn);
}

static void wlfw_send_cal_report(struct wlfw_pending *pending, u16 txn)
{
	u8 *req = pending->data;
	u32 pos = 7;

	req[0] = 0; put16(req + 1, txn); put16(req + 3, 0x0026);
	req[pos++] = 0x01; put16(req + pos, 1); pos += 2; req[pos++] = 0;	/* meta_data_len = 0 */
	put16(req + 5, pos - 7);
	pending->len = pos;
	printf("WCN: WLFW queue CAL_REPORT(0x26) meta_data_len=0 txn=%u\n", txn);
}

static void wlfw_send_bdf_seg(struct wlfw_pending *pending, u16 txn,
			      u32 seg_id, u32 off, u32 total)
{
	u8 *req = pending->data;
	u32 rem = total - off, take = rem > 6144 ? 6144 : rem, pos = 7;
	u8 is_end = (off + take >= total) ? 1 : 0;

	req[0] = 0; put16(req + 1, txn); put16(req + 3, 0x0025);
	req[pos++] = 0x01; put16(req + pos, 1); pos += 2; req[pos++] = 1;		/* valid */
	req[pos++] = 0x10; put16(req + pos, 4); pos += 2; put32(req + pos, 0xff); pos += 4;	/* file_id */
	req[pos++] = 0x11; put16(req + pos, 4); pos += 2; put32(req + pos, total); pos += 4;	/* total_size */
	req[pos++] = 0x12; put16(req + pos, 4); pos += 2; put32(req + pos, seg_id); pos += 4;	/* seg_id */
	req[pos++] = 0x13; put16(req + pos, 2 + take); pos += 2; put16(req + pos, take); pos += 2;
	memcpy(req + pos, (const u8 *)wcn_bdf_addr + off, take); pos += take;
	req[pos++] = 0x14; put16(req + pos, 1); pos += 2; req[pos++] = is_end;		/* end */
	req[pos++] = 0x15; put16(req + pos, 1); pos += 2; req[pos++] = 0;		/* bdf_type = 0 (bin) */
	put16(req + 5, pos - 7);
	pending->len = pos;
	printf("WCN: WLFW queue BDF_DOWNLOAD(0x25) seg=%u off=%u+%u/%u end=%u txn=%u\n",
	       seg_id, off, take, total, is_end, txn);
}

static void wlfw_send_msa_info(struct wlfw_pending *pending, u16 txn)
{
	u8 *req = pending->data;
	u32 pos = 7;

	req[0] = 0; put16(req + 1, txn); put16(req + 3, 0x002d);
	req[pos++] = 0x01; put16(req + pos, 8); pos += 2; put64(req + pos, WLAN_MSA_BASE); pos += 8;
	req[pos++] = 0x02; put16(req + pos, 4); pos += 2; put32(req + pos, WLAN_MSA_SIZE); pos += 4;
	put16(req + 5, pos - 7);
	pending->len = pos;
	printf("WCN: WLFW queue MSA_INFO(0x2d) %#lx +%#x txn=%u\n", WLAN_MSA_BASE, WLAN_MSA_SIZE, txn);
}

static void wlfw_send_simple(struct wlfw_pending *pending, u16 txn, u16 mid, const char *name)
{
	u8 *req = pending->data;

	req[0] = 0; put16(req + 1, txn); put16(req + 3, mid); put16(req + 5, 0);
	pending->len = 7;
	printf("WCN: WLFW queue %s(%#x) txn=%u\n", name, mid, txn);
}

#include "wlfw_probe.h"
#include "wlfw_requests.h"

static void wlfw_configure(struct wlfw_pending *pending, u16 txn, bool mode)
{
	_Static_assert(sizeof(wlfw_cfg) <= sizeof(pending->data), "WLFW config size");
	_Static_assert(sizeof(wlfw_mode) <= sizeof(pending->data), "WLFW mode size");
	pending->len = mode ? sizeof(wlfw_mode) : sizeof(wlfw_cfg);
	memcpy(pending->data, mode ? wlfw_mode : wlfw_cfg, pending->len);
	put16(pending->data + 1, txn);
}

static int wcn_glink_serve(ulong base, ulong size, bool serve, bool cfg, u8 *mac, bool storage, bool memshare, bool snapshot)
{
	struct storage_peer peer = { 0 };
	struct wcn_pipe mp;
	static struct wlfw_pending pending;
	ulong desc, f0, f1, start, wlfw_at = 0, last_kick = 0;
	u32 dsz, f0sz, f1sz, next_liid = 1, servreg_node = 0, servreg_port = 0;
	u32 wlfw_node = 0, wlfw_port = 0, wlfw_step = 0, rxdone_big = 0;
	u32 bdf_off = 0, bdf_seg = 0;
	u16 wlfw_txn = 5;
	u32 dms_port = 0;
	enum { MAC_QUERY, MAC_WAIT, MAC_APPLY, MAC_DONE } mac_state = mac ? MAC_QUERY : MAC_DONE;
	bool wlfw_fw_ready = false;
	u16 ipcrtr_lcid = 1, ipcrtr_rcid = 0;
	bool ipcrtr_open = false, ipcrtr_acked = false, hello_sent = false, announced = false;
	bool servreg_sent = false, servreg_sent2 = false, saw_rx = false;
	static u8 pkt[4096], rx_asm[8192];
	u32 rx_asm_len = 0;

	pending.len = 0;
	wcn_rintent_cnt = 0;
	memset(rintents, 0, sizeof(rintents));
	memset(tftp_sess, 0, sizeof(tftp_sess));
	memset(rw_files, 0, sizeof(rw_files));
	if (serve) {
		/* Wait briefly for modem to finish creating its SMEM GLINK descriptor/RX FIFO before we touch SMEM. */
		ulong w0 = get_timer(0);

		while (get_timer(w0) < 2000) {
			ulong tmp;
			u32 tsz;

			if (!smem_find_only(base, size, 0, 1, SMEM_ITEM_GLINK_FIFO1, &tmp, &tsz))
				break;
			mdelay(20);
		}
		mdelay(150);
		smp2p_init_out(base, size);
		if (storage) {
			memset((void *)RMTFS_DMA_BASE, 0, RMTFS_DMA_SIZE);
			flush_dcache_range(RMTFS_DMA_BASE, RMTFS_DMA_BASE + RMTFS_DMA_SIZE);
		}
		printf("WCN: RMTFS=%u MEMSHARE=%u\n", storage, memshare);
	}
	if (smem_find_or_alloc(base, size, 0, 1, SMEM_ITEM_GLINK_DESC, 32, &desc, &dsz) ||
	    smem_find_or_alloc(base, size, 0, 1, SMEM_ITEM_GLINK_FIFO0, 0x4000, &f0, &f0sz) ||
	    smem_find_or_alloc(base, size, 0, 1, SMEM_ITEM_GLINK_FIFO1, 0x4000, &f1, &f1sz))
		return -1;
	mp.tx_tail = desc + 0;
	mp.tx_head = desc + 4;
	mp.tx_data = f0;
	mp.tx_len = f0sz;
	mp.rx_tail = desc + 8;
	mp.rx_head = desc + 12;
	mp.rx_data = f1;
	mp.rx_len = f1sz;
	mp.apcs_bit = APCS_BIT_MPSS_GLINK;
	printf("WCN: GLINK mpss desc=%#lx tx(%u/%u len %#x) rx(%u/%u len %#x)\n",
	       desc - base, rd(mp.tx_tail), rd(mp.tx_head), mp.tx_len, rd(mp.rx_tail), rd(mp.rx_head), mp.rx_len);

	glink_send_hdr(&mp, GLINK_CMD_VERSION, 1, GLINK_FEAT_INTENT_REUSE);
	start = get_timer(0);
	last_kick = start;
	while (get_timer(start) < (serve ? 35000 : 4000)) {
		u32 avail = pipe_rx_avail(&mp);
		u16 cmd, p1;
		u32 p2;

		if (!saw_rx && get_timer(last_kick) > 300) {
			pipe_kick(&mp);
			last_kick = get_timer(0);
		}

		if (wlfw_fw_ready && wlfw_step == 7 && mac_state != MAC_DONE) {
			if (mac_state == MAC_QUERY && dms_port &&
			    qrtr_send_auto(&mp, ipcrtr_lcid, QRTR_TYPE_DATA, 1, PORT_DMS_CLI,
					   0, dms_port, dms_get_wlan, sizeof(dms_get_wlan))) {
				mac_state = MAC_WAIT;
				wlfw_at = get_timer(0);
				printf("WCN: DMS WLAN address requested\n");
			}
		} else if (cfg && wlfw_fw_ready && (wlfw_step == 7 || wlfw_step == 9)) {
			wlfw_configure(&pending, wlfw_txn++, wlfw_step == 9);
			wlfw_step++;
			wlfw_at = get_timer(0);
		}
		if (wlfw_fw_ready && (!cfg || wlfw_step == 11) && get_timer(wlfw_at) > 2000)
			break;
		if (wlfw_at && get_timer(wlfw_at) > 10000)
			break;
		if (serve && wlfw_port && wlfw_step == 0) {
			wlfw_send_ind_reg(&pending, 1);
			wlfw_step = 1;
		}
		if (pending.len && qrtr_send_auto(&mp, ipcrtr_lcid, QRTR_TYPE_DATA, 1, PORT_WLFW_CLI,
						  wlfw_node, wlfw_port, pending.data, pending.len)) {
			printf("WCN: WLFW TX mid=%#x txn=%u len=%u\n", get16(pending.data + 3),
			       get16(pending.data + 1), pending.len);
			pending.len = 0;
			wlfw_at = get_timer(0);
		}
		if (serve && servreg_port && !servreg_sent && get_timer(start) > 2500) {
			send_servreg_reg(&mp, ipcrtr_lcid, servreg_node, servreg_port, 1, "msm/modem/root_pd");
			send_servreg_reg(&mp, ipcrtr_lcid, servreg_node, servreg_port, 2, "msm/modem/wlan_pd");
			servreg_sent = true;
		}
		if (serve && servreg_port && !servreg_sent2 && get_timer(start) > 12000) {
			send_servreg_reg(&mp, ipcrtr_lcid, servreg_node, servreg_port, 3, "msm/modem/wlan_pd");
			servreg_sent2 = true;
		}
		if (ipcrtr_open && ipcrtr_acked && wcn_rintent_cnt >= 3 && !hello_sent) {
			u8 hbody[20];

			memset(hbody, 0, sizeof(hbody));
			put32(hbody + 0, QRTR_TYPE_HELLO);
			qrtr_send_auto(&mp, ipcrtr_lcid, QRTR_TYPE_HELLO, 1, QRTR_CTRL_PORT,
				       QRTR_BCAST_NODE, QRTR_CTRL_PORT, hbody, 20);
			hello_sent = true;
			printf("WCN: QRTR sent HELLO\n");
		}
		if (avail < 8) {
			udelay(100);
			continue;
		}
		saw_rx = true;
		pipe_rx_read(&mp, pkt, 8);
		cmd = pkt[0] | (pkt[1] << 8);
		p1 = pkt[2] | (pkt[3] << 8);
		p2 = get32(pkt + 4);
		if (cmd == GLINK_CMD_VERSION) {
			pipe_rx_advance(&mp, 8);
			printf("WCN: MPSS RX VERSION v%u feat %#x\n", p1, p2);
			glink_send_hdr(&mp, GLINK_CMD_VERSION_ACK, 1, p2 & GLINK_FEAT_INTENT_REUSE);
		} else if (cmd == GLINK_CMD_VERSION_ACK) {
			pipe_rx_advance(&mp, 8);
			printf("WCN: MPSS RX VERSION_ACK v%u feat %#x\n", p1, p2);
			glink_send_open(&mp, ipcrtr_lcid, "IPCRTR");
		} else if (cmd == GLINK_CMD_OPEN) {
			u32 need = 8 + ALIGN(p2, 8);
			char name[40];

			if (avail < need || need > sizeof(pkt)) {
				udelay(100);
				continue;
			}
			pipe_rx_read(&mp, pkt, need);
			pipe_rx_advance(&mp, need);
			memset(name, 0, sizeof(name));
			memcpy(name, pkt + 8, p2 < 39 ? p2 : 39);
			printf("WCN: MPSS RX OPEN rcid=%u name=\"%s\"\n", p1, name);
			if (!strcmp(name, "glink_ssr")) {
				glink_send_hdr(&mp, GLINK_CMD_OPEN_ACK, p1, 0);
				glink_send_open(&mp, 2, "glink_ssr");
			} else if (!strcmp(name, "IPCRTR")) {
				int k;

				ipcrtr_rcid = p1;
				glink_send_hdr(&mp, GLINK_CMD_OPEN_ACK, p1, 0);
				ipcrtr_open = true;
				for (k = 0; k < 6; k++) {
					u8 ipkt[16];

					memset(ipkt, 0, 16);
					ipkt[0] = GLINK_CMD_INTENT;
					ipkt[2] = ipcrtr_lcid & 0xff;
					ipkt[3] = ipcrtr_lcid >> 8;
					put32(ipkt + 4, 1);
					put32(ipkt + 8, 0x2000);
					put32(ipkt + 12, next_liid++);
					pipe_tx_write(&mp, ipkt, 16);
				}
				pipe_kick(&mp);
			}
		} else if (cmd == GLINK_CMD_OPEN_ACK) {
			pipe_rx_advance(&mp, 8);
			printf("WCN: MPSS RX OPEN_ACK lcid=%u\n", p1);
			if (p1 == ipcrtr_lcid)
				ipcrtr_acked = true;
		} else if (cmd == GLINK_CMD_INTENT) {
			u32 need = 8 + p2 * 8, k;

			if (avail < need || need > sizeof(pkt)) {
				udelay(100);
				continue;
			}
			pipe_rx_read(&mp, pkt, need);
			pipe_rx_advance(&mp, need);
			for (k = 0; k < p2; k++) {
				u32 sz = get32(pkt + 8 + k * 8);
				u32 iid = get32(pkt + 12 + k * 8);

				if (p1 == ipcrtr_rcid)
					wcn_rintent_add(iid, sz);
			}
		} else if (cmd == GLINK_CMD_RX_DONE || cmd == GLINK_CMD_RX_DONE_W_REUSE) {
			pipe_rx_advance(&mp, 8);
			if (p1 == ipcrtr_rcid) {
				if (p2 >= 24 && rxdone_big < 8) {
					printf("WCN: MPSS RX_DONE(cmd=%u) riid=%u\n", cmd, p2);
					rxdone_big++;
				}
				wcn_rintent_done(p2, cmd == GLINK_CMD_RX_DONE_W_REUSE);
			}
		} else if (cmd == GLINK_CMD_RX_INTENT_REQ) {
			u8 ipkt[16];

			pipe_rx_advance(&mp, 8);
			if (p1 == ipcrtr_rcid) {
				glink_send_hdr(&mp, GLINK_CMD_RX_INTENT_REQ_ACK, ipcrtr_lcid, 1);
				memset(ipkt, 0, 16);
				ipkt[0] = GLINK_CMD_INTENT;
				ipkt[2] = ipcrtr_lcid & 0xff;
				ipkt[3] = ipcrtr_lcid >> 8;
				put32(ipkt + 4, 1);
				put32(ipkt + 8, p2 < 0x2000 ? 0x2000 : ALIGN(p2, 64));
				put32(ipkt + 12, next_liid++);
				pipe_tx_write(&mp, ipkt, 16);
				pipe_kick(&mp);
			}
		} else if (cmd == GLINK_CMD_TX_DATA || cmd == GLINK_CMD_TX_DATA_CONT) {
			u32 chunk, left, need;

			if (avail < 16) {
				udelay(100);
				continue;
			}
			pipe_rx_read(&mp, pkt, 16);
			chunk = get32(pkt + 8);
			left = get32(pkt + 12);
			if (chunk > sizeof(pkt) - 16)
				return -1;
			need = 16 + ALIGN(chunk, 8);
			if (avail < need) {
				udelay(100);
				continue;
			}
			pipe_rx_read(&mp, pkt, need);
			pipe_rx_advance(&mp, need);
			if (cmd == GLINK_CMD_TX_DATA)
				rx_asm_len = 0;
			if (chunk > sizeof(rx_asm) - rx_asm_len)
				return -1;
			memcpy(rx_asm + rx_asm_len, pkt + 16, chunk);
			rx_asm_len += chunk;
			if (left > 0)
				continue;
			if (p1 == ipcrtr_rcid)
				glink_send_hdr(&mp, GLINK_CMD_RX_DONE_W_REUSE, ipcrtr_lcid, p2);
			if (p1 == ipcrtr_rcid && rx_asm_len >= 32) {
				u32 qtype = get32(rx_asm + 4), snode = get32(rx_asm + 8), sport = get32(rx_asm + 12);
				u32 cfm = get32(rx_asm + 16), qlen = get32(rx_asm + 20);
				u32 dnode = get32(rx_asm + 24), dport = get32(rx_asm + 28);
				const u8 *qbody = rx_asm + 32;

				if (get32(rx_asm) != 1 || qlen > rx_asm_len - 32)
					continue;
				if (cfm) {
					static u32 cfm_log;

					if (cfm_log < 5) {
						printf("WCN: QRTR confirm_rx from %u:%u -> RESUME_TX(%u:%u)\n",
						       snode, sport, dnode, dport);
						cfm_log++;
					}
					qrtr_send_resume_tx(&mp, ipcrtr_lcid, snode, dnode, dport);
				}
				if (qtype == QRTR_TYPE_HELLO) {
					printf("WCN: QRTR RX HELLO from node %u\n", snode);
					if (serve && !announced) {
						qrtr_announce_server(&mp, ipcrtr_lcid, 0x40, 0x0101, PORT_SERVLOC);
						qrtr_announce_server(&mp, ipcrtr_lcid, 4096, 0x0000, PORT_TFTP);
						qrtr_announce_server(&mp, ipcrtr_lcid, 4096, 0x0001, PORT_TFTP);
						qrtr_announce_server(&mp, ipcrtr_lcid, 4096, 0x0003, PORT_TFTP);
						if (storage) {
							qrtr_announce_server(&mp, ipcrtr_lcid, 14, 0x0001, PORT_RMTFS);
						}
						if (memshare) {
							qrtr_announce_server(&mp, ipcrtr_lcid, 34, 0x0000, PORT_MEMSHARE);
							qrtr_announce_server(&mp, ipcrtr_lcid, 34, 0x0001, PORT_MEMSHARE);
						}
						announced = true;
					}
				} else if (qtype == QRTR_TYPE_NEW_SERVER && qlen >= 20) {
					u32 svc = get32(qbody + 4), inst = get32(qbody + 8);
					u32 sn = get32(qbody + 12), sp = get32(qbody + 16);

					printf("WCN: QRTR NEW_SERVER svc=%u(%#x) inst=%#x node=%u port=%u\n",
					       svc, svc, inst, sn, sp);
					if (mac && svc == 2 && inst == 1 && !sn && sp && !dms_port)
						dms_port = sp;
					if (svc == 0x42 && !servreg_port) {
						servreg_node = sn;
						servreg_port = sp;
					}
					if (svc == 0x45 && inst == 1 && sn == 0 && sp && !wlfw_port) {
						wlfw_node = sn;
						wlfw_port = sp;
						wlfw_at = get_timer(0);
					}
				} else if (qtype == QRTR_TYPE_DATA && serve) {
					if (dport == PORT_SERVLOC)
						handle_servloc(&mp, ipcrtr_lcid, snode, sport, qbody, qlen);
					else if (storage && dport == PORT_RMTFS) {
						if (snapshot && qlen >= 7) {
							u32 at = 7;

							printf("WCN: storage id=%u peer=%u TLV", get16(qbody + 3), sport);
							while (qlen - at >= 3 && at < 64) {
								u32 len = get16(qbody + at + 1);

								printf(" %u/%u", qbody[at], len);
								if (len > qlen - at - 3)
									break;
								at += len + 3;
							}
							printf("\n");
						}
						if (snapshot && (!announced || snode || dnode != 1 ||
						    (rx_asm_len != 32 + qlen && rx_asm_len != 32 + ALIGN(qlen, 4)) ||
						    !storage_request(&peer, snode, sport, qbody, qlen))) {
							printf("WCN: storage refused id=%u bytes=%u wire=%u\n",
							       qlen >= 7 ? get16(qbody + 3) : 0, qlen, rx_asm_len);
							return -1;
						}
						handle_rmtfs(&mp, ipcrtr_lcid, snode, sport, qbody, qlen);
					} else if (memshare && dport == PORT_MEMSHARE)
						handle_memshare(&mp, ipcrtr_lcid, snode, sport, qbody, qlen);
					else if (dport == PORT_TFTP)
						handle_tftp_rrq(&mp, ipcrtr_lcid, snode, sport, qbody, qlen);
					else if (dport >= PORT_TFTP_EPH_BASE && dport < PORT_TFTP_EPH_BASE + MAX_TFTP_SESS)
						handle_tftp_sess(&mp, ipcrtr_lcid, dport, qbody, qlen);
					else if (dport == PORT_DMS_CLI && mac && dnode == 1 && !snode &&
						 dms_port && sport == dms_port) {
						if (mac_state != MAC_WAIT || pending.len || !dms_wlan_addr(qbody, qlen, mac)) {
							printf("WCN: DMS WLAN address refused len=%u\n", qlen);
							return -1;
						}
						wlfw_mac_request(pending.data, wlfw_txn++, mac);
						pending.len = 16;
						mac_state = MAC_APPLY;
						printf("WCN: DMS valid WLAN unicast address\n");
					} else if (dport == PORT_WLFW_CLI && dnode == 1 && wlfw_port &&
						 snode == wlfw_node && sport == wlfw_port) {
						u32 j;
						u16 mid = qlen >= 7 ? get16(qbody + 3) : 0;

						printf("WCN: WLFW RX type=%u mid=%#x len=%u:", qlen ? qbody[0] : 0, mid, qlen);
						for (j = 0; !cfg && mid != 0x33 && j < qlen && j < 256; j++)
							printf(" %02x", qbody[j]);
						printf("\n");
						if (!pending.len && wlfw_ready(qbody, qlen, wlfw_step)) {
							printf("WCN: *** WLFW FW_READY_IND (0x21) RECEIVED! ***\n");
							wlfw_fw_ready = true;
							wlfw_at = get_timer(0);
						} else if (qlen >= 7 && qbody[0] == 2) {
							u16 expected = wlfw_step <= 4 ? wlfw_step : wlfw_txn - 1;
							u16 id = mac_state == MAC_APPLY ? 0x33 : wlfw_expected(wlfw_step);

							if (pending.len || !wlfw_ack(qbody, qlen, expected, id)) {
								printf("WCN: WLFW refused response step=%u mid=%#x expected txn=%u\n",
								       wlfw_step, mid, expected);
								return -1;
							}
							if (mid == 0x33 && mac_state == MAC_APPLY) {
								mac_state = MAC_DONE;
								printf("WCN: DMS address accepted by WLFW\n");
							} else if (mid == 0x0020 && wlfw_step == 1) {
								wlfw_send_msa_info(&pending, 2);
								wlfw_step = 2;
							} else if (mid == 0x002d && wlfw_step == 2) {
								wlfw_send_simple(&pending, 3, 0x002e, "MSA_READY");
								wlfw_step = 3;
							} else if (mid == 0x002e && wlfw_step == 3) {
								wlfw_send_simple(&pending, 4, 0x0024, "CAP");
								wlfw_step = 4;
							} else if (mid == 0x0024 && wlfw_step == 4 && wcn_bdf_size) {
								bdf_off = 0; bdf_seg = 0;
								wlfw_send_bdf_seg(&pending, wlfw_txn++, bdf_seg, bdf_off, wcn_bdf_size);
								wlfw_step = 5;
							} else if (mid == 0x0025 && wlfw_step == 5) {
								u32 take = (wcn_bdf_size - bdf_off) > 6144 ? 6144 : (wcn_bdf_size - bdf_off);

								bdf_off += take;
								bdf_seg++;
								if (bdf_off < wcn_bdf_size)
									wlfw_send_bdf_seg(&pending, wlfw_txn++, bdf_seg, bdf_off, wcn_bdf_size);
								else {
									printf("WCN: WLFW BDF_DOWNLOAD complete (%u B in %u segs), sending CAL_REPORT\n",
									       (u32)wcn_bdf_size, bdf_seg);
									wlfw_send_cal_report(&pending, wlfw_txn++);
									wlfw_step = 6;
								}
							} else if (mid == 0x0026 && wlfw_step == 6) {
								printf("WCN: WLFW CAL_REPORT ACKed, waiting FW_READY_IND (0x21)...\n");
								wlfw_step = 7;
							} else if (cfg && mid == 0x23 && wlfw_step == 8) {
								printf("WCN: WLFW WLAN_CFG ACK\n");
								wlfw_step = 9;
							} else if (cfg && mid == 0x22 && wlfw_step == 10) {
								printf("WCN: WLFW WLAN_MODE ACK\n");
								wlfw_at = get_timer(0);
								wlfw_step = 11;
							}
						}
					} else if (dport == PORT_SERVREG_CLI) {
						u32 j;

						printf("WCN: SERVREG_NOTIF RX %u:%u len=%u:", snode, sport, qlen);
						for (j = 0; !cfg && j < qlen && j < 48; j++)
							printf(" %02x", qbody[j]);
						printf("\n");
					} else {
						printf("WCN: QRTR DATA %u:%u -> %u:%u len=%u\n", snode, sport, dnode, dport, qlen);
					}
				} else if (qtype != QRTR_TYPE_DEL_CLIENT) {
					printf("WCN: QRTR type=%u %u:%u -> %u:%u len=%u\n",
					       qtype, snode, sport, dnode, dport, qlen);
				}
			}
		} else {
			pipe_rx_advance(&mp, 8);
			if (cmd != GLINK_CMD_READ_NOTIF && cmd != GLINK_CMD_RX_INTENT_REQ_ACK)
				printf("WCN: MPSS RX cmd=%u p1=%#x p2=%#x\n", cmd, p1, p2);
		}
	}
	printf("WCN: GLINK %s done (open=%d hello=%d announced=%d rintents=%u rx=%u/%u)\n",
	       serve ? "serve" : "probe", ipcrtr_open, hello_sent, announced, wcn_rintent_cnt,
	       rd(mp.rx_tail), rd(mp.rx_head));
	if (serve) {
		ulong s435, s611, s79;
		u32 sz435, sz611, sz79, k, valid;

		if (!smem_find_only(base, size, 0, 1, SMEM_ITEM_SMP2P_IN, &s435, &sz435)) {
			valid = rd(s435 + 12) >> 16;
			printf("WCN: SMP2P 435 valid=%u flags=%#x\n", valid, rd(s435 + 16));
			for (k = 0; k < valid && k < 16; k++) {
				ulong ep = s435 + 20 + k * 20;
				u32 w0 = rd(ep), w1 = rd(ep + 4), w2 = rd(ep + 8), w3 = rd(ep + 12), val = rd(ep + 16);
				char nm[17];

				put32((u8 *)nm + 0, w0); put32((u8 *)nm + 4, w1);
				put32((u8 *)nm + 8, w2); put32((u8 *)nm + 12, w3);
				nm[16] = 0;
				printf("WCN:  smp2p[%u] \"%s\" = %#x\n", k, nm, val);
				if (cfg && ((!strcmp(nm, "slave-kernel") && (val & 1)) ||
					    (!strcmp(nm, "wlan") && (val & 3)))) {
					printf("WCN: MPSS or WLAN fatal, reset required\n");
					return -1;
				}
			}
		}
		if (!cfg && !smem_find_only(base, size, 0, 1, 611, &s611, &sz611)) {
			char line[128];
			u32 n = 0;

			printf("WCN: item 611 (%u B) text:\n", sz611);
			for (k = 0; k < sz611 && k < 1024; k += 4) {
				u32 w = rd(s611 + k), b;

				for (b = 0; b < 4; b++) {
					char c = (w >> (b * 8)) & 0xff;

					if (!c)
						goto done611;
					if (c == '\n' || n == sizeof(line) - 1) {
						line[n] = 0;
						printf("WCN: 611| %s\n", line);
						n = 0;
					} else if (c >= 32 && c < 127) {
						line[n++] = c;
					}
				}
			}
done611:
			if (n) {
				line[n] = 0;
				printf("WCN: 611| %s\n", line);
			}
		}
		if (!cfg && !smem_find_only(base, size, 0xfffe, 0xfffe, 79, &s79, &sz79)) {
			u32 nz = 0;

			for (k = 0; k < 256; k += 4)
				if (rd(s79 + k)) nz++;
			printf("WCN: global 79 nonzero words (first 256B): %u\n", nz);
			if (nz)
				dump_words("g79", s79, 64);
		}
	}
	if (cfg && wlfw_step != 11) {
		printf("WCN: WLFW configuration incomplete at step %u\n", wlfw_step);
		return -1;
	}
	return 0;
}

#include "htc_probe.h"

#define WCN_CE0		0x2ca40000UL
#define WCN_CE2		0x2ca42000UL
#define WCN_CE3		0x2ca43000UL
#define WCN_CE_BUF	2048U

/* Only fresh firmware with a queued READY and empty host rings may take this path. */
static bool wcn_ce_fresh(void)
{
	return htc_peer_ring(rd(WCN_CE2), rd(WCN_CE2 + 4), rd(WCN_CE2 + 8), 64) &&
	       htc_peer_ring(rd(WCN_CE0 + 12), rd(WCN_CE0 + 16), rd(WCN_CE0 + 20), 32) &&
	       !rd(WCN_CE2 + 12) && !rd(WCN_CE2 + 16) && !rd(WCN_CE2 + 20) &&
	       !rd(WCN_CE0) && !rd(WCN_CE0 + 4) && !rd(WCN_CE0 + 8) &&
	       rd(WCN_CE2 + 0x3c) == 1 && !rd(WCN_CE2 + 0x40) &&
	       !rd(WCN_CE2 + 0x44) && !rd(WCN_CE2 + 0x48) &&
	       !rd(WCN_CE0 + 0x3c) && rd(WCN_CE0 + 0x40) == 1 &&
	       !rd(WCN_CE0 + 0x44) && !rd(WCN_CE0 + 0x48);
}

/* Use disjoint cache lines for TX, RX and their payloads. Publish one descriptor at a time. */
static int wcn_ce_xfer(ulong pool, u32 index, const u8 *tx, u32 len)
{
	bool init = tx && tx != htc_wmi && tx != htc_htt && tx != htc_setup;
	ulong ce = init ? WCN_CE3 : tx ? WCN_CE0 : WCN_CE2;
	ulong ring = pool + (tx ? SZ_4K : 0) + (init ? SZ_1K : 0);
	u32 slot = tx ? index : wcn_rx_slot(index), next = tx ? index + 1 : wcn_rx_slot(index + 1);
	ulong desc = ring + 16 * slot, line = ALIGN_DOWN(desc, 64);
	ulong buf = pool + (init ? SZ_32K + SZ_8K : tx ? SZ_32K : SZ_8K) + (tx ? index : index % 12) * WCN_CE_BUF;
	ulong wr = ce + (tx ? 0x3c : 0x40), ri = ce + (tx ? 0x44 : 0x48);
	ulong start;
	u32 bytes;

	if (index >= (init ? 4 : tx ? 3 : 256) || len > WCN_CE_BUF || rd(wr) != slot || rd(ri) != slot)
		return -1;
	if (tx) {
		memcpy((void *)buf, tx, len);
		flush_dcache_range(buf, buf + WCN_CE_BUF);
	}
	invalidate_dcache_range(line, line + 64);
	put32((u8 *)desc, buf);
	put32((u8 *)desc + 4, 0);
	put32((u8 *)desc + 8, tx ? len : 0);
	put32((u8 *)desc + 12, 0);
	flush_dcache_range(line, line + 64);
	writel(next, (void *)wr);
	start = get_timer(0);
	while (rd(ri) != next) {
		if (get_timer(start) >= 1000) {
			printf("WCN: CE%u timeout %u wi=%u ri=%u misc=%x\n",
			       init ? 3 : tx ? 0 : 2, index, rd(wr), rd(ri), rd(ce + 0x38));
			return -1;
		}
		udelay(20);
	}
	if (tx)
		return 0;
	invalidate_dcache_range(line, line + 64);
	bytes = get16((u8 *)desc + 8);
	if (bytes < 8 || bytes > WCN_CE_BUF || get32((u8 *)desc) != buf || (get32((u8 *)desc + 4) & 15))
		return -1;
	invalidate_dcache_range(buf, buf + WCN_CE_BUF);
	return bytes;
}

/* Keep both HTT rings reserved through reset, including on failure. */
static int wcn_htt_version(ulong pool)
{
	const ulong rx = WCN_CE0 + 0x1000, tx = WCN_CE0 + 0x4000;
	ulong rxring = pool + 1024, txring = pool + 2048;
	ulong reply = pool + 49152, request = pool + 51200, start;
	const u8 *p = (const u8 *)reply;
	u32 n;

	if (!htc_peer_ring(rd(rx), rd(rx + 4), rd(rx + 8), 32) ||
	    !htc_peer_ring(rd(tx + 12), rd(tx + 16), rd(tx + 20), 256) ||
	    rd(rx + 12) || rd(rx + 16) || rd(rx + 20) || rd(tx) || rd(tx + 4) || rd(tx + 8) ||
	    rd(rx + 0x3c) || rd(rx + 0x40) || rd(rx + 0x44) || rd(rx + 0x48) ||
	    rd(tx + 0x3c) || !rd(tx + 0x40) || rd(tx + 0x44) || rd(tx + 0x48)) {
		printf("WCN: HTT refused CE1 count=%u wi=%u ri=%u CE4 count=%u wi=%u ri=%u\n",
		       rd(rx + 8), rd(rx + 0x3c), rd(rx + 0x44),
		       rd(tx + 20), rd(tx + 0x40), rd(tx + 0x48));
		return -1;
	}
	writel(rxring, (void *)(rx + 0x0c));
	writel(32, (void *)(rx + 0x14));
	clrbits_le32(rx + 0x18, BIT(18));
	writel(32, (void *)(rx + 0x50));
	writel(txring, (void *)tx);
	writel(32, (void *)(tx + 8));
	clrsetbits_le32(tx + 0x18, BIT(17) | 0xffff, 256);
	writel(32, (void *)(tx + 0x4c));
	put32((u8 *)rxring, reply);
	flush_dcache_range(rxring, rxring + 64);
	writel(1, (void *)(rx + 0x40));
	memcpy((void *)request, htt_version, sizeof(htt_version));
	flush_dcache_range(request, request + 64);
	put32((u8 *)txring, request);
	put32((u8 *)txring + 8, sizeof(htt_version));
	flush_dcache_range(txring, txring + 64);
	writel(1, (void *)(tx + 0x3c));
	start = get_timer(0);
	while (rd(tx + 0x44) != 1 || rd(rx + 0x48) != 1) {
		if (get_timer(start) >= 1000) {
			printf("WCN: HTT timeout CE4=%u CE1=%u queued=%u\n",
			       rd(tx + 0x44), rd(rx + 0x48), rd(rx + 0x3c));
			return -1;
		}
		udelay(20);
	}
	invalidate_dcache_range(rxring, rxring + 64);
	if (get32((u8 *)rxring) != reply || (get32((u8 *)rxring + 4) & 15))
		return -1;
	n = get16((u8 *)rxring + 8);
	invalidate_dcache_range(reply, reply + WCN_CE_BUF);
	if (!htt_reply(p, n)) {
		printf("WCN: HTT unexpected len=%u ep=%u flags=%x type=%x\n", n, p[0], p[1], p[8]);
		return -1;
	}
	printf("WCN: HTT version %u.%u CE4 to CE1\n", p[10], p[9]);
	return p[10] == 3 && p[9] == 109 ? 0 : -1;
}

/* Publish 127 distinct buffers, then stop at exhaustion. Only the completion bits are counted. */
static int wcn_htt_receive(ulong pool)
{
	ulong base = pool + SZ_64K, desc = pool + 2048 + 16;
	ulong cmd = pool + 51200 + 64, tx = WCN_CE0 + 0x4000, start;
	u32 i;

	if (get32(htt_ring + 12) != base || get32(htt_ring + 20) != base + 1024 ||
	    rd(tx + 0x3c) != 1 || rd(tx + 0x44) != 1)
		return -1;
	for (i = 0; i < 127; i++)
		put32((u8 *)(base + 1024 + i * 8), base + SZ_4K + i * WCN_CE_BUF);
	put32((u8 *)base, 127);
	flush_dcache_range(base, base + SZ_4K);
	memcpy((void *)cmd, htt_ring, sizeof(htt_ring));
	flush_dcache_range(cmd, cmd + 64);
	invalidate_dcache_range(desc - 16, desc + 48);
	put32((u8 *)desc, cmd);
	put32((u8 *)desc + 8, sizeof(htt_ring));
	flush_dcache_range(desc - 16, desc + 48);
	writel(2, (void *)(tx + 0x3c));
	start = get_timer(0);
	while (rd(tx + 0x44) != 2) {
		if (get_timer(start) >= 1000)
			return -1;
		udelay(20);
	}
	printf("WCN: HTT ring command consumed on CE4\n");
	return 0;
}

static void wcn_htt_counts(ulong pool)
{
	ulong buf = pool + SZ_64K + SZ_4K;
	u32 i, completed = 0, management = 0;

	for (i = 0; i < 127; i++, buf += WCN_CE_BUF) {
		u32 bits;

		invalidate_dcache_range(buf, buf + 64);
		bits = get32((const u8 *)buf + 4);
		if (bits & BIT(31)) {
			completed++;
			if ((bits & BIT(8)) && !(bits & BIT(30)))
				management++;
		}
	}
	printf("WCN: HTT completed=%u management=%u CE1 writer=%u\n",
	       completed, management, rd(WCN_CE0 + 0x103c));
}

/* One open credit, four passive channels, no association, no identifiers in the report. */
static int wcn_passive(ulong pool, u32 rx, const u8 *mac, bool credit)
{
	u8 station[sizeof(wmi_station)];
	const u8 *tx[] = { wmi_channel, station, wmi_passive };
	const u32 sizes[] = { sizeof(wmi_channel), sizeof(station), sizeof(wmi_passive) };
	struct survey_stats stats = { 0 };
	u32 sent = 0, frames = 0;
	bool started = false;
	u32 tuned = 0;
	ulong start = get_timer(0);

	if (!mac || !wcn_unicast(mac) || wcn_htt_version(pool) || wcn_htt_receive(pool))
		return -1;
	memcpy(station, wmi_station, sizeof(station));
	memcpy(station + 28, mac, 6);
	while (rx < 256 && get_timer(start) < 3000) {
		const u8 *p = (const u8 *)(pool + SZ_8K + (rx % 12) * WCN_CE_BUF);
		int n, ret;

		if (credit && sent < 3) {
			if (wcn_ce_xfer(pool, sent + 1, tx[sent], sizes[sent]))
				return -1;
			credit = false;
			printf("WCN: passive CE3 step %u sent\n", ++sent);
		}
		n = wcn_ce_xfer(pool, rx++, NULL, 0);
		if (n < 0)
			return -1;
		if (!survey_credit(p, n, &credit)) {
			printf("WCN: passive credit refused len=%d ep=%u flags=%x tail=%u\n", n, p[0], p[1], p[4]);
			return -1;
		}
		if (htc_credit_only(p, n, 1))
			continue;
		if (n >= 16 && (get32(p + 8) & 0xffffff) != 0x7001)
			printf("WCN: survey event id=%x tag=%u flags=%x credit=%d\n",
			       get32(p + 8) & 0xffffff, get16(p + 14), p[1], credit);
		ret = survey_event(p, n, &stats);
		if (n >= 16 && (get32(p + 8) & 0xffffff) == 0x7001)
			frames++;
		if (ret < 0 || (ret > 0 && sent != 3)) {
			printf("WCN: passive refused at %u len=%d id=%x tag=%u size=%u\n",
			       sent, n, n >= 12 ? get32(p + 8) & 0xffffff : 0,
			       n >= 16 ? get16(p + 14) : 0, n >= 16 ? get16(p + 12) : 0);
			return -1;
		}
		if (ret == 2)
			started = true;
		if (ret == 3 && started)
			tuned |= survey_bit(get32(p + 24));
		if (!ret && n >= 40 && (get32(p + 8) & 0xffffff) == 0x4002 &&
		    get16(p + 14) == 38 && get16(p + 12) >= 24 && !get32(p + 16))
			printf("WCN: dwell MHz=%u noise=%d busy=%u cycles=%u\n",
			       get32(p + 20), (int)get32(p + 28), get32(p + 32), get32(p + 36));
		if (ret == 1) {
			printf("WCN: survey started=%d tuned=%d mgmt=%u elapsed=%lu ms\n",
			       started, tuned, frames, get_timer(start));
			wcn_htt_counts(pool);
			if (tuned != 15)
				return -1;
			printf("WCN: passive complete channels=1,6,8,11 beacons=%u no association\n", stats.beacons);
			printf("WCN: parsed=%u distinct_bss=%u excess_frames=%u\n",
			       stats.valid, stats.count, stats.overflow);
			return 0;
		}
	}
	printf("WCN: passive stopped after %u commands at CE2 index %u\n", sent, rx);
	return -1;
}

/* Issue only the one-chain, zero-chunk profile, after checking the firmware's ABI and CE3. */
static int wcn_wmi_start(ulong pool, u32 next, const u8 *svc, u8 ep, const u8 *mac, bool survey)
{
	u32 i;
	bool unexpected = false, credit = false;

	if (ep != 1 || get32(svc + 20) != 0x01000000 || get32(svc + 24) != 1186 ||
	    get32(svc + 28) != 0x5f414351 || get32(svc + 32) != 0x4c4d ||
	    get32(svc + 36) || get32(svc + 40) || get32(svc + 52) != 1 || get32(svc + 88) ||
	    !htc_peer_ring(rd(WCN_CE3 + 12), rd(WCN_CE3 + 16), rd(WCN_CE3 + 20), 32) ||
	    rd(WCN_CE3) || rd(WCN_CE3 + 4) || rd(WCN_CE3 + 8) || rd(WCN_CE3 + 0x3c) ||
	    !rd(WCN_CE3 + 0x40) || rd(WCN_CE3 + 0x44) || rd(WCN_CE3 + 0x48)) {
		printf("WCN: WMI INIT refused ABI, memory or CE3 context\n");
		return -1;
	}
	writel(pool + SZ_4K + SZ_1K, (void *)WCN_CE3);
	writel(32, (void *)(WCN_CE3 + 0x08));
	clrsetbits_le32(WCN_CE3 + 0x18, BIT(17) | 0xffff, WCN_CE_BUF);
	writel(32, (void *)(WCN_CE3 + 0x4c));
	if (wcn_ce_xfer(pool, 0, wmi_init, sizeof(wmi_init)))
		return -1;
	printf("WCN: WMI INIT sent on CE3\n");
	for (i = next; i < 12; i++) {
		const u8 *p = (const u8 *)(pool + SZ_8K + i * WCN_CE_BUF);
		int n = wcn_ce_xfer(pool, i, NULL, 0);
		int event;

		if (n < 0)
			return -1;
		if (survey && !survey_credit(p, n, &credit))
			return -1;
		if (htc_credit_only(p, n, ep))
			continue;
		event = htc_wmi_event(p, n, ep);
		printf("WCN: WMI rx=%d ep=%u flags=%x id=%x tag=%u size=%u\n",
		       n, p[0], p[1], get32(p + 8) & 0xffffff, get16(p + 14), get16(p + 12));
		if (event == 0 || event == 3 || event == 4)
			continue;
		if (event != 2) {
			printf("WCN: WMI unexpected, peer wi=%u host ri=%u\n",
			       rd(WCN_CE2 + 0x3c), rd(WCN_CE2 + 0x48));
			unexpected = true;
			if (rd(WCN_CE2 + 0x3c) == i + 1)
				return -1;
			continue;
		}
		printf("WCN: WMI READY ABI=%x.%u status=%u\n",
		       get32(p + 16), get32(p + 20), get32(p + 48));
		if (unexpected || memcmp(p + 16, svc + 20, 24) || get32(p + 48) ||
		    !wcn_unicast(p + 40) || (mac && memcmp(mac, p + 40, 6)))
			return -1;
		if (mac)
			printf("WCN: WMI READY matches DMS WLAN address\n");
		return survey ? wcn_passive(pool, i + 1, mac, credit) : 0;
	}
	return -1;
}

#ifdef MIND_W7_BENCH
#include "bench_w7.h"
#endif

/* This diagnostic owns its memory until reset, including on timeout. */
static int wcn_htc_probe(bool init, const u8 *mac, bool survey)
{
	phys_addr_t pool = 0xb7000000UL;
	ulong reserved = survey ? (SZ_64K + SZ_4K + SZ_256K) : SZ_64K;
	const u8 *req[] = { htc_wmi, htc_htt, htc_setup };
	const u32 size[] = { sizeof(htc_wmi), sizeof(htc_htt), sizeof(htc_setup) };
	const u16 service[] = { 0, 0x100, 0x300 };
	u8 limit = 0, wmi = 0;
	u32 i;

	if (!wcn_ce_fresh()) {
		printf("WCN: CE0/CE2 not at READY, refusing DMA\n");
		return -1;
	}
	if (lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &pool, reserved, LMB_NOMAP) || pool != 0xb7000000UL ||
	    efi_add_memory_map(pool, reserved, EFI_RESERVED_MEMORY_TYPE) != EFI_SUCCESS) {
		printf("WCN: cannot reserve CE pool\n");
		return -1;
	}
	memset((void *)pool, 0, reserved);
	flush_dcache_range(pool, pool + reserved);
#ifdef MIND_W7_BENCH
	if (survey) {
		static bool tried;

		if (tried || !mac || !wcn_unicast(mac))
			return -1;
		tried = true;
		printf("WCN Rust: one passive survey from MIND's W7 driver\n");
		return jr510_w7(pool, reserved, mac);
	}
#endif
	writel(pool, (void *)(WCN_CE2 + 0x0c));
	writel(64, (void *)(WCN_CE2 + 0x14));
	clrbits_le32(WCN_CE2 + 0x18, BIT(18));
	writel(64, (void *)(WCN_CE2 + 0x50));
	writel(pool + SZ_4K, (void *)WCN_CE0);
	writel(16, (void *)(WCN_CE0 + 0x08));
	clrsetbits_le32(WCN_CE0 + 0x18, BIT(17) | 0xffff, WCN_CE_BUF);
	writel(16, (void *)(WCN_CE0 + 0x4c));
	for (i = 0; i < 8; i++) {
		const u8 *p = (const u8 *)(pool + SZ_8K + i * WCN_CE_BUF);
		int n = wcn_ce_xfer(pool, i, NULL, 0);

		if (n < 0)
			return -1;
		printf("WCN: CE2 rx=%d ep=%u flags=%x len=%u\n", n, p[0], p[1], get16(p + 2));
		if (i >= 3) {
			int event = htc_wmi_event(p, n, wmi);

			printf("WCN: WMI id=%x tag=%u size=%u\n",
			       get32(p + 8) & 0xffffff, get16(p + 14), get16(p + 12));
			if (event == 3)
				continue;
			if (event != 1)
				return -1;
			printf("WCN: WMI SERVICE_READY abi=%x.%u chains=%u mem=%u\n",
			       get32(p + 20), get32(p + 24), get32(p + 52), get32(p + 88));
			return init ? wcn_wmi_start(pool, i + 1, p, wmi, mac, survey) : 0;
		}
		if (!htc_control(p, n, service[i], limit, wmi)) {
			printf("WCN: HTC refused stage=%u msg=%x service=%x status=%u\n",
			       i, get16(p + 8), get16(p + 10), p[12]);
			return -1;
		}
		if (!i) {
			if (survey && (!get16(p + 10) || get16(p + 12) < sizeof(wmi_init)))
				return -1;
			limit = p[14];
			printf("WCN: HTC READY credits=%u size=%u endpoints=%u\n",
			       get16(p + 10), get16(p + 12), limit);
		} else {
			printf("WCN: HTC service=%x ep=%u max=%u\n", service[i], p[13], get16(p + 14));
			if (survey && i == 2 && (p[13] != 2 || get16(p + 14) < 4))
				return -1;
			if (i == 1) {
				if (survey && get16(p + 14) < sizeof(wmi_init) - 8)
					return -1;
				wmi = p[13];
			}
		}
		if (wcn_ce_xfer(pool, i, req[i], size[i]))
			return -1;
	}
	return -1;
}

static bool wcn_active;

bool mind_wcn_unused(void)
{
	return !wcn_active;
}

static int do_mind_wcn(struct cmd_tbl *cmdtp, int flag, int argc, char *const argv[])
{
	u64 b = SMEM_BASE_DEFAULT, s = SMEM_SIZE_DEFAULT;
	const char *op = argc >= 2 ? argv[1] : "";
	bool dump = !strcmp(op, "dump");
	bool survey = !strcmp(op, "passive24");
	ulong base;
	u32 ver;

	if (!mind_smem_range(&b, &s)) {
		printf("WCN: no smem range is reserved and mapped: nothing read\n");
		return CMD_RET_FAILURE;
	}
	base = b;
	if (*op && !dump && strcmp(op, "smem"))
		wcn_active = true;
	if (!strcmp(op, "rpm-open"))
		return rpm_open() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
#ifdef MIND_W7_BENCH
	if (!strcmp(op, "modem-rust") && argc == 2)
		return rust_modem(base, s) ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(op, "rpm-rust"))
		return rust_rpm_start() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
#endif
	if (!strcmp(op, "rpm-vote"))
		return rpm_vote_all() ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(op, "glink"))
		return wcn_glink_serve(base, s, false, false, NULL, false, false, false) ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	if (!strcmp(op, "serve") || !strcmp(op, "cfg") || !strcmp(op, "htc") ||
	    !strcmp(op, "wmi") || !strcmp(op, "station") || survey) {
		u8 addr[6];
		u8 *mac = (survey || !strcmp(op, "station")) ? addr : NULL;
		bool init = mac || !strcmp(op, "wmi");
		bool htc = init || !strcmp(op, "htc");
		bool cfg = htc || !strcmp(op, "cfg");
		const char *variant = survey && argc == 7 ? argv[4] : "";
		bool blank = !strcmp(variant, "blank");
		bool snapshot = !strcmp(variant, "snapshot");
		bool shared = !strcmp(variant, "mem");
		bool storage = !shared && strcmp(variant, "none");
		bool memshare = shared || (storage && !blank && !snapshot);

		if (snapshot && env_get_hex("filesize", 0) != 0x3b00000)
			return CMD_RET_USAGE;
		if (cfg && (argc != 7 || strcmp(argv[2], "b3000000") ||
			    strcmp(argv[3], "3dab74") || (storage && memshare && strcmp(argv[4], "b3500000")) ||
			    strcmp(argv[5], "b3400000") || strcmp(argv[6], "66d8")))
			return CMD_RET_USAGE;
		wcn_wlan_addr = wcn_wlan_size = wcn_efs_base = wcn_bdf_addr = wcn_bdf_size = 0;
		if (argc >= 4) {
			wcn_wlan_addr = hextoul(argv[2], NULL);
			wcn_wlan_size = hextoul(argv[3], NULL);
			printf("WCN: staged wlanmdsp.mbn at %#lx +%#lx\n", wcn_wlan_addr, wcn_wlan_size);
		}
		if (storage && argc >= 5) {
			wcn_efs_base = blank || snapshot ? 0xb3500000 : hextoul(argv[4], NULL);
			if (blank) {
				memset((void *)wcn_efs_base, 0, 0x920000);
				printf("WCN: blank RAM-only storage\n");
			}
			printf("WCN: staged RAM-only EFS at %#lx\n", wcn_efs_base);
		}
		if (argc >= 7) {
			wcn_bdf_addr = hextoul(argv[5], NULL);
			wcn_bdf_size = hextoul(argv[6], NULL);
			printf("WCN: staged bdwlan.bin at %#lx +%#lx\n", wcn_bdf_addr, wcn_bdf_size);
		}
		if (wcn_glink_serve(base, s, true, cfg, mac, storage, memshare, snapshot))
			return CMD_RET_FAILURE;
		return htc && wcn_htc_probe(init, mac, survey) ? CMD_RET_FAILURE : CMD_RET_SUCCESS;
	}
	socinfo = 0;
	ver = rd(base + SMEM_VERSION_OFF);
	printf("WCN: SMEM at %#lx+%#llx: version %u (word %08x), initialized %u, free %#x, available %#x\n", base, s,
	       ver >> 16, ver, rd(base + SMEM_INITIALIZED), rd(base + SMEM_FREE_OFFSET), rd(base + SMEM_AVAILABLE));
	/* Version 12 keeps its items in partitions; the header's global table is then unused and holds no entries. */
	if ((ver >> 16) == 12)
		smem_v12(base, s, dump);
	else
		smem_v11(base);
	if (socinfo)
		printf("WCN: socinfo format %#x, id %u, version %#x\n", rd(socinfo), rd(socinfo + 4), rd(socinfo + 8));
	if (strcmp(op, "smem"))
		rpm_toc(dump);
	return CMD_RET_SUCCESS;
}

U_BOOT_CMD(mind_wcn, 7, 0, do_mind_wcn, "WCN SMEM/RPM/GLINK/QRTR probe (100005-MOB-0041 W1/W4/W5/W6/W7)",
	   "[smem | dump | rpm-open | rpm-vote | glink | {cfg|htc|wmi|station|passive24} b3000000 3dab74 b3500000 b3400000 66d8 (passive24 also accepts none|mem|blank|snapshot in place of b3500000) | serve [WLAN_ADDR WLAN_SIZE [EFS_BASE [BDF_ADDR BDF_SIZE]]]]");
