/* AArch64 entry with the arm64 Image header: LK (or our stub through the secure monitor) enters with x0=DTB. */
	.section .text.head, "ax"
	.global _start
_start:
	b	entry			/* code0 */
	.word	0			/* code1 */
	.quad	0x80000			/* text_offset */
	.quad	_image_end - _start	/* image_size */
	.quad	0xA			/* flags: little-endian, 4K pages, anywhere */
	.quad	0, 0, 0			/* res2, res3, res4 */
	.word	0x644D5241		/* "ARM\x64" */
	.word	0			/* res5 */

entry:
	mov	x19, x0
	mov	x20, x1
	msr	daifset, #0xf
	ldr	x2, =STACK_TOP
	mov	sp, x2
	ldr	x0, =__bss_start
	ldr	x1, =__bss_end
1:	cmp	x0, x1
	b.hs	2f
	str	wzr, [x0], #4
	b	1b
2:	mov	x0, x19
	mov	x1, x20
	mov	w2, #2
	bl	probe_main
3:	b	3b
