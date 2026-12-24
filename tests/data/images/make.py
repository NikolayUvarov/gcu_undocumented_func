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
