/* SPDX-License-Identifier: GPL-2.0 */
/* POCO C40 private WCN input. Only the enrolled path reaches this helper (100005-MOB-0064). */
#ifndef JR510_SD_RADIO_H
#define JR510_SD_RADIO_H

#define RADIO_ROOT "/data/firmware/qcom/jr510/"
#define RADIO_PIL 0xb0000000UL
#define RADIO_BYTES 0x2c4a000UL
#define RADIO_INPUT 0xb8000000UL
#define RADIO_SIZE 0xa00000UL
#define RADIO_EFS 0x600000UL
#define RADIO_DSP 4041588U
#define RADIO_BOARD 26328U

/* The local owner replaces the two blank commitments only after checking the reproducible template. */
static const volatile struct {
	u8 magic[16];
	u8 pins[64];
} radio_template = { "MIND-WCN-PIN-v1!", {0} };

static const u8 radio_pil[] = {
	0xf8, 0xc7, 0x93, 0xbd, 0x68, 0x5c, 0x25, 0xb3, 0x18, 0x01, 0x03, 0x65, 0xd7, 0x5e, 0x4c, 0xcf,
	0xb9, 0x98, 0xd2, 0x05, 0xd8, 0xe3, 0x84, 0xdb, 0x7a, 0x27, 0xb4, 0xd9, 0x4a, 0x14, 0xa8, 0xf1,
};
static const u8 radio_dsp[] = {
	0x6f, 0x2d, 0xd6, 0x51, 0xbc, 0xc5, 0x4d, 0x91, 0xa5, 0x2b, 0xf3, 0xbd, 0x3e, 0xfe, 0xe6, 0x60,
	0x9b, 0x26, 0x58, 0xc4, 0x59, 0x3b, 0xb8, 0xfa, 0x0c, 0x27, 0xc9, 0x98, 0x32, 0xcf, 0xa6, 0xf0,
};
static const u8 radio_board[] = {
	0xf1, 0x63, 0xde, 0xc7, 0xee, 0x8e, 0x02, 0x7c, 0x6c, 0x71, 0x16, 0x63, 0xcf, 0xb1, 0xc8, 0xa4,
	0x00, 0x10, 0x30, 0x49, 0xc7, 0xfa, 0xc6, 0x08, 0x62, 0x96, 0x34, 0x9e, 0x6a, 0xb6, 0xf9, 0xc1,
};

bool mind_radio_pair(const char *serial, const u8 pin[64]);
static int sd_select(void);
static int sd_size(const char *name, loff_t *len);
static bool radio_owned;

static bool radio_file(const char *path, ulong address, ulong size, const u8 *hash)
{
	u8 digest[32];
	loff_t bytes = 0;

	if (sd_size(path, &bytes) || bytes != size || sd_select() ||
	    fs_read(path, address, 0, size, &bytes) || bytes != size)
		return false;
	sha256_csum_wd((const u8 *)address, size, digest, SZ_1M);
	return !memcmp(digest, hash, 32);
}

static void radio_drop(void)
{
	if (radio_owned) {
		seed_wipe((void *)RADIO_INPUT, RADIO_SIZE);
		flush_dcache_range(RADIO_INPUT, RADIO_INPUT + RADIO_SIZE);
		radio_owned = false;
	}
}

static bool radio_reserve(phys_addr_t base, ulong length)
{
	phys_addr_t addr = base;

	return !lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &addr, length, LMB_NOMAP | LMB_NOOVERWRITE) && addr == base;
}

/* A missing optional input leaves local boot available. A modem start attempt requires handoff or reset. */
static int radio_start(const char *serial)
{
	u8 pins[64], blank[32] = {0};
	ulong dsp = RADIO_INPUT + RADIO_EFS;
	unsigned int i;
	int ret = 0;

	if (!sd_serial(serial) || !from_dtb || kept_bad || !wcn_reserved(rsv, rsv_count) ||
	    !mind_wcn_unused() || modem_phase != WCN_OFF || radio_owned)
		return 0;
	for (i = 0; i < sizeof(pins); i++)
		pins[i] = radio_template.pins[i];
	if (!memcmp(pins, blank, 32) || !memcmp(pins + 32, blank, 32) ||
	    !radio_reserve(RADIO_PIL, RADIO_BYTES))
		goto out;
	if (!radio_file(RADIO_ROOT "modem.pil", RADIO_PIL, RADIO_BYTES, radio_pil) ||
	    !radio_reserve(RADIO_INPUT, RADIO_SIZE))
		goto clear;
	radio_owned = true;
	memset((void *)RADIO_INPUT, 0, RADIO_SIZE);
	if (efi_add_memory_map(RADIO_INPUT, RADIO_SIZE, EFI_RESERVED_MEMORY_TYPE) != EFI_SUCCESS ||
	    !radio_file(RADIO_ROOT "wlanmdsp.mbn", dsp, RADIO_DSP, radio_dsp) ||
	    !radio_file(RADIO_ROOT "bdwlan.bin", dsp + RADIO_DSP, RADIO_BOARD, radio_board) ||
	    !mind_radio_pair(serial, pins))
		goto clear;
	flush_dcache_range(RADIO_INPUT, RADIO_INPUT + RADIO_SIZE);
	modem_phase = WCN_BLOCKED;
	ret = -1;
	if (!mind_modem_start(RADIO_PIL)) {
		modem_phase = WCN_AUTHENTICATED;
		ret = 1;
	}
clear:
	memset((void *)RADIO_PIL, 0, RADIO_BYTES);
	flush_dcache_range(RADIO_PIL, RADIO_PIL + RADIO_BYTES);
	lmb_free(RADIO_PIL, RADIO_BYTES, LMB_NOMAP | LMB_NOOVERWRITE);
	if (ret <= 0)
		radio_drop();
out:
	seed_wipe(pins, sizeof(pins));
	return ret;
}
#endif
