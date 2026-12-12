/* SPDX-License-Identifier: GPL-2.0 */
/* MIND (100005-MOB-0027): U-Boot's first instructions keep the bootloader's tree (x0) and paint mark 0. */

#include <linux/linkage.h>

/* Mark n is 72x64 pixels at x = 16 + 88n, y = 1550 on the D32's scanout, stride 2880; this is mark 0, white. */
#define MARK_ADDR	(0xA0000000 + 1550 * 2880 + 16 * 4)

ENTRY(save_boot_params)
	adrp	x9, mind_prev_fdt
	add	x9, x9, :lo12:mind_prev_fdt
	str	x0, [x9]
	ldr	x9, =MARK_ADDR
	mov	w13, #0xFFFFFFFF
	mov	w12, #64
1:	mov	x10, x9
	mov	w11, #72
2:	str	w13, [x10], #4
	subs	w11, w11, #1
	b.ne	2b
	add	x9, x9, #2880
	subs	w12, w12, #1
	b.ne	1b
	dsb	sy
	b	save_boot_params_ret
ENDPROC(save_boot_params)
