/* SPDX-License-Identifier: GPL-2.0 */
/* XRGB8888 battery indicator, centered on the paired 720 by 1650 framebuffer. */
#ifndef FROST_METER_H
#define FROST_METER_H

static void meter_box(unsigned int *pixels, int x, int y, int w, int h, unsigned int color)
{
	int i, j;

	for (j = y; j < y + h; j++)
		for (i = x; i < x + w; i++)
			pixels[j * 720 + i] = color;
}

static void meter_symbol(unsigned int *pixels, int x, int y, int symbol)
{
	static const unsigned char glyphs[][7] = {
		{14,17,17,17,17,17,14}, {4,12,4,4,4,4,14}, {14,17,1,2,4,8,31},
		{30,1,1,14,1,1,30}, {2,6,10,18,31,2,2}, {31,16,16,30,1,1,30},
		{14,16,16,30,17,17,14}, {31,1,2,4,8,8,8}, {14,17,17,14,17,17,14},
		{14,17,17,15,1,1,14}, {25,25,2,4,8,19,19}, {14,17,1,2,4,0,4},
	};
	int row, col;

	for (row = 0; row < 7; row++)
		for (col = 0; col < 5; col++)
			if (glyphs[symbol][row] & (16 >> col))
				meter_box(pixels, x + col * 7, y + row * 7, 7, 7, 0xffe8f0f5);
}

static void meter_paint(unsigned int *pixels, int soc, bool connected)
{
	unsigned int edge = connected ? 0xff91dacb : 0xffabb3be;
	int x, y, fill;

	memset(pixels, 0, 720 * 1650 * 4);
	meter_box(pixels, 334, 658, 52, 12, edge);
	meter_box(pixels, 288, 676, 144, 232, edge);
	meter_box(pixels, 295, 683, 130, 218, 0xff101821);
	if (soc >= 0 && soc <= 100) {
		fill = soc * 2;
		meter_box(pixels, 304, 892 - fill, 112, fill, soc < 15 ? 0xfff09a57 : 0xff23b99c);
		x = 360 - (soc == 100 ? 4 : soc >= 10 ? 3 : 2) * 23;
		if (soc == 100) {
			meter_symbol(pixels, x, 953, 1);
			x += 46;
		}
		if (soc >= 10) {
			meter_symbol(pixels, x, 953, soc / 10 % 10);
			x += 46;
		}
		meter_symbol(pixels, x, 953, soc % 10);
		meter_symbol(pixels, x + 46, 953, 10);
	} else {
		meter_symbol(pixels, 342, 953, 11);
	}
	if (connected) {
		for (y = 0; y < 46; y++) {
			meter_box(pixels, 365 - y * 7 / 8, 734 + y, 12 + y * 4 / 5, 1, 0xffffffff);
			meter_box(pixels, 353 - y / 5, 780 + y, 40 - y * 4 / 5, 1, 0xffffffff);
		}
	}
}
#endif
