#!/usr/bin/env python3
"""Writes the ALAC files FFmpeg's encoder has no way to (268-APP-0267): 20 and 32 bits, packets with other elements in them,
the coder's rarer choices, chunks in 64-bit places and iTunes's free-form tags. Usage: make.py [--plain], in this directory;
--plain leaves out the elements that hold no sound, which FFmpeg's decoder does not take: make.sh checks that file with it.

The packets are the inverse of what libmind/src/alac.rs decodes, written from Apple's decoder (Apache-2.0); no code is taken."""
import hashlib, math, struct, sys


class Bits:
    def __init__(self): self.value, self.length = 0, 0
    def put(self, value, n):
        assert 0 <= value < 1 << n if n else value == 0
        self.value, self.length = self.value << n | value, self.length + n
    def bytes(self):
        pad = -self.length % 8
        return (self.value << pad).to_bytes((self.length + pad) // 8, "big")


def signed(value, bits): return (value + (1 << bits - 1)) % (1 << bits) - (1 << bits - 1)


def golomb(bits, n, k, m, most):
    """`n` by the parameter `k`, or as `most` bits after nine ones."""
    ones, rest = divmod(n, m)
    if ones >= 9:
        bits.put(0x1FF, 9); bits.put(n, most)
    else:
        bits.put((1 << ones) - 1 << 1, ones + 1)
        bits.put(rest + 1, k) if rest else bits.put(0, k - 1)


def residuals(bits, values, width, mb=10, pb=40, kb=14):
    mean, after, at = mb, 0, 0
    while at < len(values):
        k = min(((mean >> 9) + 3).bit_length() - 1, kb)
        coded = 2 * values[at] if values[at] >= 0 else -2 * values[at] - 1
        n = coded - after
        golomb(bits, n, k, (1 << k) - 1, width)
        at += 1
        mean = 0xFFFF if n > 0xFFFF else pb * coded + mean - (pb * mean >> 9)
        after = 0
        if mean < 128 and at < len(values):
            k = 32 - mean.bit_length() - 24 + (mean + 16 >> 6)
            run = next((i for i, v in enumerate(values[at:at + 65535]) if v), min(65535, len(values) - at))
            golomb(bits, run, k, (1 << k) - 1 & (1 << kb) - 1, 16)
            at, after, mean = at + run, int(run < 65535), 0


def difference(x, width): return [x[0]] + [signed(b - a, width) for a, b in zip(x, x[1:])]


def foretell(x, weights, width, shift):
    """The residuals of the adaptive predictor; `weights` are those of the newest sample first."""
    w, out = list(weights), difference(x, width)[:len(weights) + 1]
    for j in range(len(w) + 1, len(x)):
        base = x[j - len(w) - 1]
        total = sum(c * (x[j - 1 - i] - base) for i, c in enumerate(w))
        e = signed(x[j] - base - (signed(total + (1 << shift >> 1), 32) >> shift), width) # the decoder's sum wraps at 32 bits
        out.append(e)
        left = e
        for i in reversed(range(len(w))):
            if left == 0 or (left > 0) != (e > 0): break
            d = base - x[j - 1 - i]
            sign = ((d > 0) - (d < 0)) * (1 if e > 0 else -1)
            w[i] = signed(w[i] - sign, 16)
            left -= (len(w) - i) * (sign * d >> shift)
    return out


def packet(channels, bits, full, low=0, mix=(0, 0), order=4, twice=False, plain=False, extra=False):
    """One packet of a mono or stereo stream: `low` bits apart, `mix` as (shift, weight), `order` 31 for the difference."""
    out, count = Bits(), len(channels[0])
    if extra: # five bytes of data, aligned, then fillings of 3 and of 20 bytes
        for value, n in ((4, 3), (0, 4), (1, 1), (5, 8), (0x123456789A, 40)): out.put(value, n)
        for value, n in ((6, 3), (3, 4), (0xABCDEF, 24), (6, 3), (15, 4), (6, 8), (1, 160)): out.put(value, n)
    out.put(len(channels) - 1, 3); out.put(0, 16)
    out.put(int(count != full), 1); out.put(low // 8, 2); out.put(int(plain), 1)
    if count != full: out.put(count, 32)
    if plain:
        for frame in zip(*channels):
            for s in frame: out.put(s % (1 << bits), bits)
        out.put(7, 3)
        return out
    width = bits - low + len(channels) - 1
    high = [[s >> low for s in c] for c in channels]
    if mix[1]:
        left, right = high
        v = [l - r for l, r in zip(left, right)]
        high = [[l - d + (mix[1] * d >> mix[0]) for l, d in zip(left, v)], v]
    out.put(mix[0], 8); out.put(mix[1] % 256, 8)
    weights = [200, -90, 40, 10, -5, 3, -2, 1, 7][:order] if order < 31 else [0] * 31 # there, though not used
    for _ in high:
        out.put(15 if twice else 0, 4); out.put(9, 4); out.put(4, 3); out.put(order, 5)
        for w in weights: out.put(w % 65536, 16)
    if low:
        for frame in zip(*channels):
            for s in frame: out.put(s % (1 << low), low)
    for c in high:
        e = difference(c, width) if order == 31 else foretell(c, weights, width, 9) if order else c
        residuals(out, difference(e, width) if twice else e, width)
    out.put(7, 3) # the end
    return out


def atom(kind, *bodies):
    body = b"".join(bodies)
    return struct.pack(">I", 8 + len(body)) + kind + body


def u32(*values): return struct.pack(">%dI" % len(values), *values)


def mp4(path, packets, rate, bits, channels, frames, total, tags=(), chunk=2):
    """An MP4 file of `packets`, `chunk` in each chunk, in 64-bit places."""
    packets = [p.bytes() for p in packets]
    chunks = [packets[i:i + chunk] for i in range(0, len(packets), chunk)]
    setup = u32(frames) + bytes([0, bits, 40, 10, 14, channels]) + struct.pack(">H", 255) + u32(0, 0, rate)
    sound = bytes(6) + struct.pack(">HHHIHHHHI", 1, 0, 0, 0, channels, bits, 0, 0, min(rate, 65535) << 16)
    last = total - frames * (len(packets) - 1)
    runs = u32(1, chunk, 1) + (u32(len(chunks), len(chunks[-1]), 1) if len(chunks[-1]) != chunk else b"")
    head = atom(b"ftyp", b"M4A ", u32(0), b"M4A mp42isom")
    def movie(places):
        tables = atom(b"stbl", atom(b"stsd", u32(0, 1), atom(b"alac", sound, atom(b"alac", u32(0), setup))),
                      atom(b"stts", u32(0, 2, len(packets) - 1, frames, 1, last)), atom(b"stsc", u32(0, len(runs) // 12), runs),
                      atom(b"stsz", u32(0, 0, len(packets)), u32(*map(len, packets))),
                      atom(b"co64", u32(0, len(places)), struct.pack(">%dQ" % len(places), *places)))
        media = atom(b"mdia", atom(b"mdhd", u32(0, 0, 0, rate, total, 0x55C40000)), atom(b"hdlr", u32(0, 0), b"soun", bytes(13)),
                     atom(b"minf", atom(b"smhd", u32(0, 0)), atom(b"dinf", atom(b"dref", u32(0, 1), atom(b"url ", u32(1)))), tables))
        matrix = u32(0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000)
        track = atom(b"trak", atom(b"tkhd", u32(7, 0, 0, 1, 0, total, 0, 0, 0, 0x01000000), matrix, u32(0, 0)), media)
        user = atom(b"udta", atom(b"meta", u32(0), atom(b"hdlr", u32(0, 0), b"mdirappl", bytes(9)), atom(b"ilst", *tags))) if tags else b""
        return atom(b"moov", atom(b"mvhd", u32(0, 0, 0, rate, total, 0x10000, 0x01000000, 0, 0), matrix, bytes(24), u32(2)), track, user)
    size, places = len(movie([0] * len(chunks))), []
    # The data in an atom of a 64-bit size, after the movie.
    at = len(head) + size + 16
    for c in chunks: places.append(at); at += sum(map(len, c))
    data = b"".join(packets)
    open(path, "wb").write(head + movie(places) + u32(1) + b"mdat" + struct.pack(">Q", 16 + len(data)) + data)


def text(kind, value): return atom(kind, atom(b"data", u32(1, 0), value.encode()))
def free(name, value): return atom(b"----", atom(b"mean", u32(0), b"com.apple.iTunes"), atom(b"name", u32(0), name.encode()), atom(b"data", u32(1, 0), value.encode()))


def wave(rate, count, bits, *parts):
    return [round((1 << bits - 1) * sum(a * math.sin(2 * math.pi * f * i / rate + p) for a, f, p in parts)) for i in range(count)]


def digest(channels, bits):
    """The MD5 of the samples in 32 bits, the way tests/alac_host.rs and FFmpeg's s32le give them."""
    return hashlib.md5(b"".join(struct.pack("<i", s << 32 - bits) for frame in zip(*channels) for s in frame)).hexdigest()


def write(name, kind, rate, bits, frames, channels, choices, tags=()):
    total = len(channels[0])
    parts = [[c[i:i + frames] for c in channels] for i in range(0, total, frames)]
    mp4(name + kind + ".m4a", [packet(p, bits, frames, **choices[i % len(choices)]) for i, p in enumerate(parts)], rate, bits, len(channels), frames, total, tags)
    print(digest(channels, bits), name)


if __name__ == "__main__":
    plain = "--plain" in sys.argv[1:]
    kind = ".plain" if plain else ""
    # 20 bits: mixed and not, and a packet as it is.
    left, right = wave(48000, 2500, 20, (0.4, 440, 0), (0.1, 3000, 1)), wave(48000, 2500, 20, (0.3, 440, 0.4), (0.2, 660, 0))
    write("stereo20", kind, 48000, 20, 1024, [left, right], [dict(mix=(2, 1), order=8), dict(plain=True), dict(mix=(3, 5), order=5)])
    # 32 bits, with 16 and with 8 of them apart, as wide as they go.
    left, right = wave(96000, 1500, 32, (0.99, 1000, 0)), wave(96000, 1500, 32, (0.5, 1000, 2), (0.49, 11000, 0))
    write("stereo32", kind, 96000, 32, 512, [left, right], [dict(low=16, mix=(2, 1)), dict(low=16, order=0), dict(low=8, order=6)])
    # One channel with silences in it and other elements before it; the rarer predictors; tags.
    mono = [0] * 700 + wave(22050, 900, 16, (0.5, 440, 0)) + [0] * 1200 + [1, 0, 0, -1] + [0] * 96 + wave(22050, 500, 16, (0.9, 5000, 0))
    x = not plain
    tags = [text(b"\xa9nam", "Тон 440"), text(b"aART", "MIND Core"), text(b"\xa9alb", "Проба"), free("replaygain_track_gain", "-6.02 dB"),
            free("REPLAYGAIN_ALBUM_GAIN", "+1.50 dB"), atom(b"covr", atom(b"data", u32(13, 0), open("../images/eighth420.jpg", "rb").read()))]
    write("mono16_tagged", kind, 22050, 16, 400, [mono], [dict(extra=x, order=4), dict(order=31, twice=True), dict(extra=x, order=2, twice=True), dict(order=31), dict(order=0)], tags)
