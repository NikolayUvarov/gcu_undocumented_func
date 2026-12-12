/* AArch64 entry with the arm64 Image header; position-independent, since the bootloader picks the address. */
	.section .text.head, "ax"
	.global _start
_start:
	b	entry			/* code0 */
	.word	0			/* code1 */
	.quad	0x80000			/* text_offset, as the stock kernel's */
	.quad	_end - _start		/* image_size, bss and stack included */
	.quad	0xA			/* flags: little-endian, 4K pages, anywhere */
	.quad	0, 0, 0			/* res2, res3, res4 */
	.word	0x644D5241		/* "ARM\x64" */
	.word	0			/* res5 */

entry:
	mov	x19, x0
	mov	x20, x1
	mov	x21, x2
	mov	x22, x3
	msr	daifset, #0xf
	adrp	x4, __stack_top
	add	x4, x4, :lo12:__stack_top
	mov	sp, x4
	adrp	x4, __bss_start
	add	x4, x4, :lo12:__bss_start
	adrp	x5, __bss_end
	add	x5, x5, :lo12:__bss_end
1:	cmp	x4, x5
	b.hs	2f
	str	xzr, [x4], #8
	b	1b
2:	mov	x0, x19
	mov	x1, x20
	mov	x2, x21
	mov	x3, x22
	adr	x4, _start
	bl	probe_main
3:	wfe
	b	3b
