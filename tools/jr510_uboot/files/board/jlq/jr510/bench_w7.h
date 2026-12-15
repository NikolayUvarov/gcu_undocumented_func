/* SPDX-License-Identifier: GPL-2.0 */
#include <hang.h>

int jr510_w7(ulong pool, ulong bytes, const u8 *mac);
ulong probe_timer(void);
void probe_delay(void);
u32 probe_reg_read(ulong offset);
void probe_reg_write(ulong offset, u32 value);
void probe_sync(ulong start, ulong end, u32 write);
void probe_report(u32 stage, u32 ready, u32 htt, u32 count, u32 code);
void probe_halt(void);

ulong probe_timer(void) { return get_timer(0); }
void probe_delay(void) { udelay(20); }

u32 probe_reg_read(ulong offset)
{
	return rd(0x2c800000UL + offset);
}

void probe_reg_write(ulong offset, u32 value)
{
	writel(value, (void *)(0x2c800000UL + offset));
}

void probe_sync(ulong start, ulong end, u32 write)
{
	if (write)
		flush_dcache_range(start, end);
	else
		invalidate_dcache_range(start, end);
}

/* Report only counters, never addresses or frame bytes. */
void probe_report(u32 stage, u32 ready, u32 htt, u32 count, u32 code)
{
	printf("WCN Rust: stage=%u ready=%u HTT=%u.%u BSS=%u error=%u\n",
	       stage, ready, htt / 1000, htt % 1000, count, code);
	printf("WCN Rust: CE0=%u CE1=%u CE2=%u CE3=%u CE4=%u\n",
	       rd(WCN_CE0 + 0x44), rd(WCN_CE0 + 0x1048), rd(WCN_CE2 + 0x48),
	       rd(WCN_CE3 + 0x44), rd(WCN_CE0 + 0x4044));
}

void probe_halt(void)
{
	printf("WCN Rust: invariant failed, reset required\n");
	hang();
}

u32 jr510_w4(void);
u32 probe_rpm_read(ulong at);
void probe_rpm_write(ulong at, u32 val);
void probe_wait(void);
void probe_rpm_kick(void);

u32 probe_rpm_read(ulong at) { return rd(RPM_MSG_RAM + at); }
void probe_rpm_write(ulong at, u32 val) { writel(val, (void *)(RPM_MSG_RAM + at)); }
void probe_wait(void) { udelay(1000); }

void probe_rpm_kick(void)
{
	dsb();
	writel(BIT(APCS_BIT_RPM_GLINK), (void *)APCS_IPC);
}

static int rust_rpm_start(void)
{
	static bool attempted;
	u32 result;

	if (attempted)
		return -1;
	attempted = true;
	result = jr510_w4();
	printf("WCN Rust: W4 result=%u all_nine=%u\n", result, result ? 0 : 1);
	return result ? -1 : 0;
}

int jr510_modem(void);
void probe_bytes(const u8 *p, ulong n);
u32 probe_share_read(bool lock, ulong at);
void probe_share_write(bool lock, ulong at, u32 val);
void probe_ring(u32 bit);

void probe_bytes(const u8 *p, ulong n)
{
	printf("%.*s", (int)n, (const char *)p);
}

u32 probe_share_read(bool lock, ulong at)
{
	return rd(lock ? TCSR_MUTEX_3 : SMEM_BASE_DEFAULT + at);
}

void probe_share_write(bool lock, ulong at, u32 val)
{
	writel(val, (void *)(lock ? TCSR_MUTEX_3 : SMEM_BASE_DEFAULT + at));
	dsb();
}

void probe_ring(u32 bit)
{
	dsb();
	writel(BIT(bit), (void *)APCS_IPC);
}

static int rust_modem(ulong base, ulong size)
{
	static bool attempted;
	phys_addr_t pool = 0xb7000000UL;
	ulong len = SZ_64K + SZ_4K + SZ_256K;
	int result;

	if (attempted || base != SMEM_BASE_DEFAULT || size != SMEM_SIZE_DEFAULT ||
	    CONFIG_FASTBOOT_BUF_ADDR != 0xb0000000UL || CONFIG_FASTBOOT_BUF_SIZE != 0x7000000 ||
	    env_get_hex("filesize", 0) != 0x3b00000)
		return -1;
	attempted = true;
	if (lmb_alloc_mem(LMB_MEM_ALLOC_ADDR, 0, &pool, len, LMB_NOMAP) || pool != 0xb7000000UL ||
	    efi_add_memory_map(pool, len, EFI_RESERVED_MEMORY_TYPE) != EFI_SUCCESS)
		return -1;
	memset((void *)RMTFS_DMA_BASE, 0, RMTFS_DMA_SIZE);
	flush_dcache_range(RMTFS_DMA_BASE, RMTFS_DMA_BASE + RMTFS_DMA_SIZE);
	printf("WCN Rust: MPSS on the authenticated bench, storage in RAM only\n");
	result = jr510_modem();
	memset((void *)0xb5000000UL, 0, 10 * SZ_1M);
	flush_dcache_range(0xb5000000UL, 0xb5a00000UL);
	memset((void *)0xb3500000UL, 0, 6 * SZ_1M);
	flush_dcache_range(0xb3500000UL, 0xb3b00000UL);
	printf("WCN Rust: modem result=%d reset required\n", result);
	return result;
}
