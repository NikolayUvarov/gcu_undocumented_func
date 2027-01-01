"""Writes the pictures of tests/image_host.rs and the wm suite (000-APP-0047, 000-APP-0050) with Pillow, and libjpeg's
own decoding of each JPEG beside it as RGB bytes (`<name>.rgb`); of the progressive ones of 268-APP-0265 an eighth of
their size (`<name>.eighth`). Run from anywhere: python3 tests/data/images/make.py"""
import io
from pathlib import Path
import zlib
from PIL import Image

HERE = Path(__file__).resolve().parent
W, H = 40, 24


def small(x, y):
    return ((x * 6) & 255, (y * 10) & 255, ((x + y) * 4) & 255)


def big(x, y):
    n = (x * 7919 + y * 104_729 + x * y * 31) % 251
    return ((x * 3 + n // 8) & 255, (y * 5 + n // 4) & 255, n & 255)


def picture(w, h, pixel, mode="RGB"):
    im = Image.new("RGB", (w, h))
    im.putdata([pixel(x, y) for y in range(h) for x in range(w)])
    return im if mode == "RGB" else im.convert(mode)


def save_jpeg(im, name, **options):
    im.save(HERE / name, quality=75, **options)
    (HERE / f"{name}.rgb").write_bytes(Image.open(HERE / name).convert("RGB").tobytes())


rgb, large = picture(W, H, small), picture(160, 96, big)
rgb.save(HERE / "rgb.png")
rgb.convert("RGBA").save(HERE / "rgba.png")
rgb.convert("L").save(HERE / "grey.png")
Image.frombytes("I;16", (W, H), b"".join((x * 1500 + y * 100).to_bytes(2, "little") for y in range(H) for x in range(W))).save(HERE / "grey16.png")
rgb.quantize(16).save(HERE / "palette.png", bits=4)
large.save(HERE / "big.png")
large.save(HERE / "stored.png", compress_level=0)
save_jpeg(rgb, "plain.jpg")
save_jpeg(rgb, "444.jpg", subsampling=0)
save_jpeg(rgb.convert("L"), "grey.jpg")
save_jpeg(rgb, "restart.jpg", restart_marker_blocks=3)
save_jpeg(large, "big.jpg")
save_jpeg(large, "big444.jpg", subsampling=0)
rgb.save(HERE / "progressive.jpg", quality=75, progressive=True)


def save_progressive(data, name):
    """The JPEG and libjpeg's eighth of it: its own scaling, which reads the blocks' means alone."""
    (HERE / name).write_bytes(data)
    im = Image.open(HERE / name)
    size = im.size
    im.draft(None, (size[0] // 8, size[1] // 8))
    assert im.size == (-(-size[0] // 8), -(-size[1] // 8)), name
    (HERE / f"{name}.eighth").write_bytes(im.convert("RGB").tobytes())


def progressive(im, **options):
    out = io.BytesIO()
    im.save(out, "JPEG", quality=75, progressive=True, **options)
    return out.getvalue()


def means_alone(width, height, factors, mean, quant=16):
    """A progressive JPEG of the blocks' means only, one scan for each component (Pillow puts them all in one), so each
    has the blocks its own samples take. `mean(component, x, y)`: the block's, in steps of quant/8 from the middle grey."""
    segment = lambda marker, body: bytes([0xFF, marker]) + (len(body) + 2).to_bytes(2, "big") + body
    out = b"\xFF\xD8" + segment(0xDB, b"\0" + bytes([quant] * 64))
    out += segment(0xC2, bytes([8]) + height.to_bytes(2, "big") + width.to_bytes(2, "big") + bytes([3]) + b"".join(bytes([i + 1, h << 4 | v, 0]) for i, (h, v) in enumerate(factors)))
    out += segment(0xC4, b"\0" + bytes([0, 0, 0, 12] + [0] * 12) + bytes(range(12)))  # twelve codes of four bits
    hmax, vmax = max(h for h, _ in factors), max(v for _, v in factors)
    for i, (h, v) in enumerate(factors):
        across, down = -(-width * h // (hmax * 8)), -(-height * v // (vmax * 8))
        bits, last = "", 0
        for y in range(down):
            for x in range(across):
                value = mean(i, x, y)
                step, last = value - last, value
                size = abs(step).bit_length()
                bits += f"{size:04b}" + (f"{step if step > 0 else step + (1 << size) - 1:0{size}b}" if size else "")
        bits += "1" * (-len(bits) % 8)
        out += segment(0xDA, bytes([1, i + 1, 0, 0, 0, 0])) + int(bits, 2).to_bytes(len(bits) // 8, "big").replace(b"\xFF", b"\xFF\0")
    return out + b"\xFF\xD9"


# Neither side a whole number of blocks; smooth, so that the means are a picture.
slopes = picture(203, 90, lambda x, y: (x * 255 // 202, y * 255 // 89, 255 - (x + 2 * y) * 255 // 380))
save_progressive(progressive(slopes, subsampling=2), "eighth420.jpg")
save_progressive(progressive(slopes, subsampling=0, restart_marker_blocks=5), "eighth444.jpg")
save_progressive(progressive(slopes.convert("L")), "eighthgrey.jpg")
# The same pictures as baseline files, which hold the same coefficients (266-APP-0277).
slopes.save(HERE / "whole420.jpg", quality=75, subsampling=2)
slopes.save(HERE / "whole444.jpg", quality=75, subsampling=0)
slopes.convert("L").save(HERE / "wholegrey.jpg", quality=75)
(HERE / "eighthsplit.jpg").write_bytes(means_alone(203, 90, ((2, 2), (1, 1), (1, 1)), lambda i, x, y: [(x * 5 - y * 9) % 50 - 25, x * 3 - 20, 25 - y * 7][i]))
Image.open(HERE / "eighthsplit.jpg").load()  # libjpeg reads it
# Two flat halves on block edges: the wm suite's PNG and JPEG backgrounds, decoded exactly.
halves = picture(64, 40, lambda x, y: (0xC0, 0x80, 0x40) if x < 32 else (0x40, 0x80, 0xC0))
halves.save(HERE / "halves.png")
halves.save(HERE / "halves.jpg", quality=95, subsampling=0)
halves.save(HERE / "halvesprog.jpg", quality=95, subsampling=0, progressive=True)  # the cover of read_book_check
# Fixed Huffman codes only.
packer = zlib.compressobj(9, zlib.DEFLATED, 15, 9, zlib.Z_FIXED)
(HERE / "fixed.zlib").write_bytes(packer.compress(b"MIND Core " * 50 + bytes(range(256))) + packer.flush())

# BMPs of 267-APP-0281, each with Pillow's own decoding beside it: the kinds Pillow writes, and by hand those it only reads.
BW, BH = 13, 7
little = picture(BW, BH, lambda x, y: (x * 19 & 255, y * 36 & 255, (x + y) * 12 & 255))


def hand(name, bits, rows, extra=b"", packing=0, colours=0, down=False):
    stride = (BW * bits + 31) // 32 * 4
    data = b"".join(row.ljust(stride, b"\0") for row in (rows if down else reversed(rows)))
    offset = 54 + len(extra)
    head = b"BM" + (offset + len(data)).to_bytes(4, "little") + bytes(4) + offset.to_bytes(4, "little")
    info = (40, BW, (-BH if down else BH) & 0xFFFFFFFF)
    head += b"".join(v.to_bytes(4, "little") for v in info) + (1).to_bytes(2, "little") + bits.to_bytes(2, "little")
    head += b"".join(v.to_bytes(4, "little") for v in (packing, len(data), 2835, 2835, colours, 0))
    (HERE / name).write_bytes(head + extra + data)


def pixels(im):
    raw = im.tobytes()
    return [[tuple(raw[(y * BW + x) * 3:][:3]) for x in range(BW)] for y in range(BH)]


rows = pixels(little)
little.save(HERE / "bmp24.bmp")
little.convert("RGBA").save(HERE / "bmp32.bmp")
little.convert("L").save(HERE / "bmp8grey.bmp")
little.quantize(40).save(HERE / "bmp8.bmp")
little.convert("1").save(HERE / "bmp1.bmp")
hand("bmp24down.bmp", 24, [b"".join(bytes((b, g, r)) for r, g, b in row) for row in rows], down=True)
hand("bmp555.bmp", 16, [b"".join((r >> 3 << 10 | g >> 3 << 5 | b >> 3).to_bytes(2, "little") for r, g, b in row) for row in rows])
masks = b"".join(v.to_bytes(4, "little") for v in (0xF800, 0x7E0, 0x1F))
hand("bmp565.bmp", 16, [b"".join((r >> 3 << 11 | g >> 2 << 5 | b >> 3).to_bytes(2, "little") for r, g, b in row) for row in rows], masks, 3)
nibbles = [[(x * 5 + y) % 11 for x in range(BW)] + [0] for y in range(BH)]
hand("bmp4.bmp", 4, [bytes(row[i] << 4 | row[i + 1] for i in range(0, BW + 1, 2)) for row in nibbles], b"".join(bytes((c * 23, 255 - c * 20, c * 9, 0)) for c in range(11)), 0, 11)
for name in ("bmp24", "bmp32", "bmp8grey", "bmp8", "bmp1", "bmp24down", "bmp555", "bmp565", "bmp4"):
    (HERE / f"{name}.bmp.rgb").write_bytes(Image.open(HERE / f"{name}.bmp").convert("RGB").tobytes())

# A photo as a phone held upright writes one: its picture lies on its side, and EXIF says so.
exif = Image.Exif()
exif[0x112], exif[0x10F], exif[0x110], exif[0x132] = 6, "MIND", "MIND Phone 1", "2026:12:01 00:00:00"
exif.get_ifd(0x8769)[0x9003] = "2026:11:30 09:08:07"
rgb.save(HERE / "exif.jpg", quality=75, exif=exif)

# GIF pictures and interlaced PNG ones of 000-APP-0387, each with Pillow's own decoding over GROUND beside it.
GROUND = (0x33, 0x66, 0x99)


def over_ground(name):
    im = Image.open(HERE / name)
    im.seek(0)
    ground = Image.new("RGBA", im.size, GROUND + (255,))
    ground.alpha_composite(im.convert("RGBA"))
    (HERE / f"{name}.rgb").write_bytes(ground.convert("RGB").tobytes())


def noise(x, y):
    n = (x * 7919 + y * 104_729 + x * y * 31) % 65_521
    return (n * n % 65_521) & 255


few = little.quantize(5)
few.save(HERE / "few.gif", interlace=0)
rgb.quantize(64).save(HERE / "clear.gif", interlace=1, transparency=7, comment=b"a comment " * 40)
# Noise: its codes fill their table of 4096 several times.
grains = Image.frombytes("P", (160, 96), bytes(noise(x, y) for y in range(96) for x in range(160)))
grains.putpalette([v for n in range(256) for v in (n, 255 - n, n * 7 & 255)])
grains.save(HERE / "noise.gif", interlace=0)
# Two pictures of half a second; the first is the one shown.
few.save(HERE / "moving.gif", save_all=True, append_images=[few.transpose(Image.FLIP_LEFT_RIGHT)], duration=500, loop=0)


def stored(im, left, top, interlace, clear=None):
    """A picture as Pillow stores it, at a place of its own and with its own palette. A low one it does not interlace: its
    rows are put in that order before."""
    if interlace:
        rows = [row for first, step in ((0, 8), (4, 8), (2, 4), (1, 2)) for row in range(first, im.height, step)]
        woven = im.copy()
        for to, row in enumerate(rows):
            woven.paste(im.crop((0, row, im.width, row + 1)), (0, to))
        im = woven
    out = io.BytesIO()
    im.save(out, "GIF", interlace=0)
    data = out.getvalue()
    size = data[10] & 7
    at = 13 + (6 << size)
    palette = data[13:at]
    while data[at] == 0x21:
        at += 2
        while data[at]:
            at += data[at] + 1
        at += 1
    place = b"," + left.to_bytes(2, "little") + top.to_bytes(2, "little") + data[at + 5:at + 9]
    return place + bytes([0x80 | interlace << 6 | size]) + palette + data[at + 10:].rstrip(b";")


# A GIF that moves (267-APP-0389), shown four times: six pictures, each at its place, which stay, go or give back what was
# there. What is seen is put together here: ImageMagick and ffmpeg show the same, while Pillow fills what goes with a colour.
def part(w, h, shift, colours):
    return Image.frombytes("RGB", (w, h), bytes(v & 255 for y in range(h) for x in range(w) for v in (x * 11 + shift, y * 17 + shift * 3, (x ^ y) * 15 + shift))).quantize(colours)


body, shown, seen = b"", b"", Image.new("RGB", (24, 16), GROUND)
for w, h, left, top, colours, interlace, clear, pause, after in (
    (24, 16, 0, 0, 32, 0, None, 20, 0), (8, 6, 3, 2, 8, 0, 2, 5, 2), (10, 5, 10, 8, 16, 1, 5, 0, 3),
    (6, 9, 0, 0, 4, 0, None, 70, 1), (24, 16, 0, 0, 64, 1, 9, 12, 2), (5, 5, 19, 11, 6, 0, 1, 33, 0)):
    one, before = part(w, h, 40 * after + w, colours), seen.copy()
    body += b"!\xf9\x04" + bytes([after << 2 | (clear is not None), pause, 0, clear or 0, 0]) + stored(one, left, top, interlace)
    seen.paste(one.convert("RGB"), (left, top), one.point([0 if n == clear else 255 for n in range(256)], "L"))
    shown += seen.tobytes()
    if after == 2:
        seen.paste(GROUND, (left, top, left + w, top + h))
    elif after == 3:
        seen = before
(HERE / "moves.gif").write_bytes(b"GIF89a" + bytes([24, 0, 16, 0, 0, 0, 0]) + b"!\xff\x0bNETSCAPE2.0\x03\x01\x03\x00\x00" + body + b";")
(HERE / "moves.gif.rgb").write_bytes(shown)


def woven(name, depth, colour, samples, w=BW, h=BH, more=b""):
    """An interlaced PNG, `samples(x, y)` the numbers of a pixel; the rows' filters in turn."""
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    step, data = max(channels * depth // 8, 1), b""
    for left, top, across, down in ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)):
        if left >= w or top >= h:
            continue
        above = None
        for nth, y in enumerate(range(top, h, down)):
            bits = "".join(f"{sample:0{depth}b}" for x in range(left, w, across) for sample in samples(x, y))
            bits += "0" * (-len(bits) % 8)
            row = int(bits, 2).to_bytes(len(bits) // 8, "big")
            above, kind = above or bytes(len(row)), nth % 5
            out = bytes([kind])
            for i, byte in enumerate(row):
                a, b, c = (row[i - step] if i >= step else 0), above[i], (above[i - step] if i >= step else 0)
                nearest = min((abs(b - c), 0, a), (abs(a - c), 1, b), (abs(a + b - 2 * c), 2, c))[2]
                out += bytes([(byte - (0, a, b, (a + b) // 2, nearest)[kind]) & 255])
            data, above = data + out, row
    chunk = lambda kind, body: len(body).to_bytes(4, "big") + kind + body + zlib.crc32(kind + body).to_bytes(4, "big")
    head = w.to_bytes(4, "big") + h.to_bytes(4, "big") + bytes([depth, colour, 0, 0, 1])
    (HERE / name).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + more + chunk(b"IDAT", zlib.compress(data, 9)) + chunk(b"IEND", b""))


woven("woven1.png", 1, 0, lambda x, y: [(x * x + 3 * y) // 4 & 1])
colours = bytes(v & 255 for n in range(16) for v in (n * 17, 255 - n * 9, n * 40))
woven("woven4.png", 4, 3, lambda x, y: [(x * 5 + y * 3) % 16], more=len(colours).to_bytes(4, "big") + b"PLTE" + colours + zlib.crc32(b"PLTE" + colours).to_bytes(4, "big"))
woven("woven8.png", 8, 2, small, W, H)
woven("woven16.png", 16, 6, lambda x, y: [x * 4999, y * 9001, (x + y) * 3001, 65535 - x * 5000])
for name in ("few.gif", "clear.gif", "noise.gif", "moving.gif", "woven1.png", "woven4.png", "woven8.png", "woven16.png"):
    over_ground(name)


# WebP pictures (000-APP-0391), each with the dots that Pillow's own decoder, libwebp, gives beside it: how clear a dot is, and
# its red, green and blue.
def as_libwebp(name):
    argb = Image.open(HERE / name).convert("RGBA").tobytes()
    (HERE / f"{name}.argb").write_bytes(b"".join(argb[i + 3:i + 4] + argb[i:i + 3] for i in range(0, len(argb), 4)))


veiled = rgb.convert("RGBA")
veiled.putalpha(Image.frombytes("L", (W, H), bytes(min(255, (x * 9 + y * y) & 511) for y in range(H) for x in range(W))))
for name, im, options in (
    ("usual.webp", slopes, {"quality": 60, "method": 4}), ("sharp.webp", rgb, {"quality": 95, "method": 6}), ("rough.webp", large, {"quality": 4, "method": 0}),
    ("veiled.webp", veiled, {"quality": 70, "method": 4, "alpha_quality": 100}), ("thin.webp", veiled, {"quality": 40, "method": 2, "alpha_quality": 40}),
    ("exact.webp", rgb, {"lossless": True, "method": 4}), ("smooth.webp", slopes, {"lossless": True, "method": 6, "quality": 100}), ("few.webp", few.convert("RGB"), {"lossless": True}),
    ("two.webp", little.convert("1").convert("RGB"), {"lossless": True}), ("clear.webp", veiled, {"lossless": True, "exact": True})):
    im.save(HERE / name, "WEBP", **options)
    as_libwebp(name)
# As exif.jpg: held on its side, by the same camera.
rgb.save(HERE / "exif.webp", "WEBP", quality=75, exif=exif)
# More dots than are held at a time, 1500 by 1500, and rows that come again after more than a million others; tests/webp_host.rs
# has the same colours: too many for several of them to be put in one dot.
far = Image.frombytes("RGB", (1500, 1500), b"".join(bytes((n, x >> 6, 90)) for y in range(1500) for x in range(1500) for n in ((60 + 100 * (noise(x, y % 690) & 1) if y % 690 < 3 else 200),)))
far.save(HERE / "far.webp", "WEBP", lossless=True, method=6, quality=100)


# A WebP that moves, shown four times: five pictures, each at its place. The last word of each: 1, it goes before the next one;
# 2, its clear dots are not laid over what is there but take its place. What is seen is put together here.
def chunk(name, body):
    return name + len(body).to_bytes(4, "little") + body + bytes(len(body) % 2)


def low(*values):
    return b"".join(value.to_bytes(3, "little") for value in values)


body, shown, seen = b"", b"", Image.new("RGB", (24, 16), GROUND)
for w, h, left, top, exact, holes, pause, after in (
    (24, 16, 0, 0, True, 0, 200, 0), (8, 6, 4, 2, True, 3, 50, 1), (10, 5, 10, 8, False, 0, 5, 2), (6, 9, 0, 0, True, 2, 700, 2), (5, 5, 18, 10, True, 4, 33, 0)):
    one = part(w, h, 40 * after + w, 200).convert("RGBA")
    if holes:
        one.putalpha(Image.frombytes("L", (w, h), bytes(0 if (x + y) % holes == 0 else 255 for y in range(h) for x in range(w))))
    out = io.BytesIO()
    one.save(out, "WEBP", lossless=exact, quality=80, exact=True)
    own = Image.open(io.BytesIO(out.getvalue())).convert("RGBA")
    data = out.getvalue()[12:]
    if data[:4] == b"VP8X":
        data = data[18:]
    body += chunk(b"ANMF", low(left // 2, top // 2, w - 1, h - 1, pause) + bytes([(after & 1) | (after & 2)]) + data)
    ground = Image.new("RGBA", (w, h), GROUND + (255,)) if after & 2 else seen.crop((left, top, left + w, top + h)).convert("RGBA")
    ground.alpha_composite(own)
    seen.paste(ground.convert("RGB"), (left, top))
    shown += seen.tobytes()
    if after & 1:
        seen.paste(GROUND, (left, top, left + w, top + h))
body = b"WEBP" + chunk(b"VP8X", bytes([0x12, 0, 0, 0]) + low(23, 15)) + chunk(b"ANIM", bytes(4) + b"\x04\x00") + body
(HERE / "moves.webp").write_bytes(b"RIFF" + len(body).to_bytes(4, "little") + body)
(HERE / "moves.webp.rgb").write_bytes(shown)
