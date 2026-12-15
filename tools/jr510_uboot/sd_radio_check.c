// SPDX-License-Identifier: GPL-2.0
/* Test the radio policy without any real chipset, private binding or file. */
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "files/board/jlq/jr510/live_seed.h"

typedef uint8_t u8;
typedef unsigned long phys_addr_t;
#define SZ_1M 1048576U
#define LMB_MEM_ALLOC_ADDR 1
#define LMB_NOMAP 2
#define LMB_NOOVERWRITE 4
#define EFI_RESERVED_MEMORY_TYPE 0
#define EFI_SUCCESS 0
enum wcn_phase { WCN_OFF, WCN_BLOCKED, WCN_AUTHENTICATED };
static enum wcn_phase modem_phase;
static int failure, loaded, touched, started;
static int from_dtb = 1, kept_bad, rsv, rsv_count;
static u8 staging[0x2c4a000], private[0xa00000];
static bool sd_serial(const char *s) { return s && !strcmp(s, "sample"); }
static bool mind_wcn_unused(void) { return true; }
static bool wcn_reserved(int a, int b) { return true; }
static int lmb_alloc_mem(int type, ulong align, phys_addr_t *base, ulong size, int flags)
{
	assert(type == 1 && flags == 6);
	assert((*base == (ulong)private && size == sizeof(private)) ||
	       (*base == (ulong)staging && size == sizeof(staging)));
	return failure == 9;
}
static void lmb_free(ulong addr, ulong size, int flags) { assert(addr == (ulong)staging); }
static void flush_dcache_range(ulong start, ulong end) { assert(start == (ulong)staging || start == (ulong)private); }
static int efi_add_memory_map(ulong addr, ulong len, int type)
{
	assert(addr == (ulong)private && len == sizeof(private) && !type);
	return failure == 10;
}
static void sha256_csum_wd(const u8 *, ulong, u8 *, int);
static int mind_modem_start(ulong);
static int fs_read(const char *, ulong, ulong, ulong, loff_t *);
#include "mock_radio.h"
static int sd_select(void) { return 0; }
static int sd_size(const char *path, loff_t *n)
{
	static const char *names[] = {
		RADIO_ROOT "modem.pil", RADIO_ROOT "wlanmdsp.mbn", RADIO_ROOT "bdwlan.bin",
	};
	static const ulong lengths[] = { RADIO_BYTES, RADIO_DSP, RADIO_BOARD };

	assert(loaded < 3 && !strcmp(path, names[loaded]));
	*n = lengths[loaded];
	return ++loaded == failure;
}
static int fs_read(const char *path, ulong addr, ulong off, ulong len, loff_t *done)
{
	assert(!off && len < sizeof(staging) + 1);
	assert(addr == (loaded == 1 ? RADIO_PIL : RADIO_INPUT + RADIO_EFS + (loaded == 3 ? RADIO_DSP : 0)));
	memset((void *)addr, loaded, len);
	*done = len - (failure == 11);
	return 0;
}
static void sha256_csum_wd(const u8 *in, ulong n, u8 *out, int block)
{
	assert(*in == loaded && block == SZ_1M);
	memcpy(out, loaded == 1 ? radio_pil : loaded == 2 ? radio_dsp : radio_board, 32);
	if (loaded + 3 == failure)
		out[0] ^= 1;
}
bool mind_radio_pair(const char *s, const u8 pin[64])
{
	assert(loaded == 3 && !touched++ && pin[0] && pin[32]);
	memset(private, 4, RADIO_EFS);
	return failure != 7;
}
static int mind_modem_start(ulong buf)
{
	assert(touched && !started++ && buf == RADIO_PIL && modem_phase == WCN_BLOCKED);
	return failure == 8;
}

int main(void)
{
	assert(!radio_start("sample") && !loaded && !touched);
	radio_template.pins[0] = radio_template.pins[32] = 1;
	assert(!radio_start("") && !loaded && !touched);
	kept_bad = 1;
	assert(!radio_start("sample") && !loaded && !touched);
	kept_bad = 0;
	for (failure = 0; failure < 12; failure++) {
		int ret;

		loaded = touched = started = 0;
		modem_phase = WCN_OFF;
		ret = radio_start("sample");
		assert(ret == (!failure ? 1 : failure == 8 ? -1 : 0));
		assert(touched == (!failure || failure == 7 || failure == 8));
		assert(started == (!failure || failure == 8));
		assert(radio_owned == !failure);
		if (!failure) {
			assert(modem_phase == WCN_AUTHENTICATED && private[0] == 4);
			radio_drop();
		}
		if (failure == 8) assert(modem_phase == WCN_BLOCKED);
		for (unsigned int i = 0; i < sizeof(private); i++) assert(!private[i]);
		assert(!staging[0] && !staging[sizeof(staging) - 1]);
	}
	return 0;
}
