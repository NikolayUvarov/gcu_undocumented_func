/* SPDX-License-Identifier: GPL-2.0 */
/* MIND (100005-MOB-0026): U-Boot's first instructions paint mark 2 on LK's framebuffer, before any C code. */

#include <linux/linkage.h>

/* Mark n is 72x64 pixels at x = 16 + 88n, y = 1180, pitch 3200; this is mark 2, yellow. */
#define MARK_ADDR	(0xBF210000 + (1180 * 800 + 16 + 88 * 2) * 4)

ENTRY(save_boot_params)
	ldr	x9, =MARK_ADDR
	ldr	w13, =0xFFFFFF00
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
	b	save_boot_params_ret
ENDPROC(save_boot_params)
