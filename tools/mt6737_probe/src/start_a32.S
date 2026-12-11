/* AArch32 entry in zImage form: LK finds the DTB at the zImage's end and enters with r0=0, r1=machtype, r2=DTB. */
	.syntax unified
	.arch armv7-a
	.arch_extension sec
	.arm
	.section .text.head, "ax"
	.global _start
_start:
	.rept 8
	mov	r0, r0
	.endr
	b	entry
	.word	0x016F2818		/* zImage magic at 0x24 */
	.word	0			/* start, at 0x28 */
	.word	_image_end - _start	/* end, at 0x2c: LK reads the DTB here */
	.word	0x04030201		/* little-endian marker */

entry:
	mov	r4, r0
	mov	r5, r1
	mov	r6, r2
#ifdef QEMU_TEST_DTB
	/* Emulator builds only: an ELF started by QEMU gets no DTB in r2. */
	cmp	r6, #0
	ldreq	r6, =QEMU_TEST_DTB
#endif
	cpsid	aif
	ldr	sp, =STACK_TOP
	ldr	r0, =__bss_start
	ldr	r1, =__bss_end
	mov	r3, #0
1:	cmp	r0, r1
	strlo	r3, [r0], #4
	blo	1b
	mov	r0, r6
	mov	r1, r5
	mov	r2, #VARIANT
	bl	probe_main
#if VARIANT == 3
	/* The stub: put the A64 code at its link address and ask the secure monitor to enter it in AArch64. */
	ldr	r0, =a64_payload
	ldr	r1, =a64_payload_end
	ldr	r2, =A64_LOAD
2:	cmp	r0, r1
	ldrlo	r3, [r0], #4
	strlo	r3, [r2], #4
	blo	2b
#ifdef TRAMP_LOAD
	/* A payload elsewhere: the trampoline at TRAMP_LOAD paints mark 1 and jumps to it. */
	ldr	r0, =tramp
	ldr	r1, =tramp_end
	ldr	r2, =TRAMP_LOAD
4:	cmp	r0, r1
	ldrlo	r3, [r0], #4
	strlo	r3, [r2], #4
	blo	4b
#endif
	mov	r0, #0
	mcr	p15, 0, r0, c7, c5, 0	/* invalidate the instruction cache */
	dsb
	isb
	ldr	r0, =0x82000200		/* MTK_SIP_KERNEL_BOOT_AARCH32, as LK's jumparch64_smc */
#ifdef TRAMP_LOAD
	ldr	r1, =TRAMP_LOAD		/* entry: the trampoline */
#else
	ldr	r1, =A64_LOAD		/* entry */
#endif
	mov	r2, r6			/* x0: the DTB */
	ldr	r3, =0x4D494E44		/* x1: says the stub sent it */
	mov	r4, #1			/* KERNEL_64BITS */
	smc	#0
	mov	r1, r0
	mov	r0, r6
	bl	probe_smc_returned
#endif
3:	b	3b

#if VARIANT == 3
	.section .rodata.payload, "a"
	.balign	4
a64_payload:
	.incbin	PAYLOAD
	.balign	4
a64_payload_end:
#ifdef TRAMP_LOAD
	.balign	4
tramp:
	.incbin	TRAMP
	.balign	4
tramp_end:
#endif
#endif
