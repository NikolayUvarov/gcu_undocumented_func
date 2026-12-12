/* The stub's AArch64 landing for a payload elsewhere: paints mark 1 (orange), then jumps to it with x0 = the DTB. */
	.section .text.head, "ax"
	.global _start
_start:
	mov	x19, x0
	mov	x20, x1
	ldr	x9, =MARK1_ADDR
	ldr	w13, =0xFFFF8000
	mov	w12, #64
1:	mov	x10, x9
	mov	w11, #72
2:	str	w13, [x10], #4
	subs	w11, w11, #1
	b.ne	2b
	add	x9, x9, #3200
	subs	w12, w12, #1
	b.ne	1b
	dsb	sy
	mov	x0, x19
	mov	x1, #0
	mov	x2, #0
	mov	x3, #0
	ldr	x9, =PAYLOAD_ENTRY
	br	x9
	.ltorg
