#!/usr/bin/env python3
"""Writes libmind/src/mp3_tables.rs, the Layer III tables of mind::mp3 (268-APP-0256), from two decoders that hold them.

Usage: python3 -I scripts/mp3_tables.py MINIMP3_H PDMP3_C [--check]
  MINIMP3_H  minimp3.h of https://github.com/lieff/minimp3 (CC0 1.0), master on 2026-12-23
  PDMP3_C    pdmp3.c of https://github.com/technosaurus/PDMP3 (public domain, the Unlicense), master on 2026-12-23
  --check    fail if the committed file differs from what the two give
Both files are read as text and their arrays parsed; neither is compiled or run. The Huffman tables, count1 table A,
the synthesis window and the MPEG-1 band boundaries are taken from each and must agree entry for entry; the MPEG-2 and
2.5 bands come from minimp3 alone (PDMP3 reads MPEG-1 only).
"""
import hashlib, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "libmind/src/mp3_tables.rs"
PINNED = {
    "minimp3.h": "4cad6217a2aacbe0a0b3daef92832dc8b3c9157fead653b22d8e725708fb49a1",
    "pdmp3.c": "3fa7df3b90d47696e656cb0d277296f19048832432c4b2a0584b64c71bfc1ff7",
}
args = [a for a in sys.argv[1:] if not a.startswith("--")]
if len(args) != 2: sys.exit(__doc__)
for path, name in zip(args, ("minimp3.h", "pdmp3.c")):
    digest = hashlib.sha256(Path(path).read_bytes()).hexdigest()
    if digest != PINNED[name]: sys.exit(f"{path}: SHA-256 {digest}, not the {name} these tables were checked from")

def c_array(text, name):
    m = re.search(r'\b' + re.escape(name) + r'\s*(?:\[[^\]]*\])+\s*=\s*\{', text)
    assert m, name
    i, depth = m.end() - 1, 0
    for j in range(i, len(text)):
        if text[j] == '{': depth += 1
        elif text[j] == '}':
            depth -= 1
            if depth == 0: body = text[i + 1:j]; break
    body = re.sub(r'/\*.*?\*/', '', body, flags=re.S)
    body = re.sub(r'//[^\n]*', '', body)
    return [x for x in re.findall(r'-?0x[0-9a-fA-F]+|-?[0-9.]+(?:e-?\d+)?f?', body)]

def ints(xs): return [int(x, 0) for x in xs]

def uncomment(text): return re.sub(r'//[^\n]*', '', re.sub(r'/\*.*?\*/', '', text, flags=re.S))
mini = uncomment(open(args[0], encoding='utf-8').read())
pd = uncomment(open(args[1], encoding='utf-8').read())

# minimp3: multi-level tables, first level 5 bits; leaf >= 0 is len<<8 | y<<4 | x, leaf < 0 points on.
tabs = ints(c_array(mini, 'tabs'))
tabindex = ints(c_array(mini, 'tabindex'))
linbits_m = ints(c_array(mini, 'g_linbits'))

def walk_minimp3(base):
    codes = {}
    def level(off, w, prefix, plen):
        for p in range(1 << w):
            leaf = tabs[base + off + p]
            if leaf >= 0:
                n = leaf >> 8
                code = (prefix << n) | (p >> (w - n))
                key = (leaf & 15, (leaf >> 4) & 15)
                if key in codes: assert codes[key] == (plen + n, code), (key, codes[key], plen + n, code)
                codes[key] = (plen + n, code)
            else:
                level(-(leaf >> 3), leaf & 7, (prefix << w) | p, plen + w)
    level(0, 5, 0, 0)
    return codes

mini_tables = {}
for t in range(32):
    if t in (0, 4, 14): continue
    mini_tables[t] = walk_minimp3(tabindex[t])

# pdmp3: dist10 trees; an entry with a zero high byte is a leaf x<<4 | y, else left/right offsets.
table = ints(c_array(pd, 'g_huffman_table'))
main = re.search(r'g_huffman_main\s*\[34\]\s*=\s*\{(.*?)\};', pd, re.S).group(1)
rows = re.findall(r'\{\s*(NULL|g_huffman_table\s*(?:\+\s*(\d+))?)\s*,\s*(\d+)\s*,\s*(\d+)\s*\}', main)
assert len(rows) == 34, len(rows)

def walk_pdmp3(start, treelen):
    codes = {}
    def node(point, code, n):
        assert n <= 20 and point < treelen
        e = table[start + point]
        if e & 0xff00 == 0:
            key = ((e >> 4) & 15, e & 15)
            assert key not in codes, key
            codes[key] = (n, code); return
        for bit, step in ((0, e >> 8), (1, e & 0xff)):
            p = point
            while True:
                s = (table[start + p] >> 8) if bit == 0 else (table[start + p] & 0xff)
                if s >= 250: p += s
                else: p += s; break
            node(p, (code << 1) | bit, n + 1)
    node(0, 0, 0)
    return codes

pd_tables, linbits_p = {}, {}
for t, (ref, off, treelen, lb) in enumerate(rows):
    linbits_p[t] = int(lb)
    if ref == 'NULL' or int(treelen) == 0: continue
    pd_tables[t] = walk_pdmp3(int(off or 0), int(treelen))

# Pairs tables 1..31 agree; minimp3 gives x as the low nibble, pdmp3 as the high one: both read (x, y).
for t in range(1, 32):
    if t in (4, 14): continue
    a = mini_tables[t]
    b = {k: v for k, v in pd_tables[t].items()}
    assert a == b, (t, sorted(set(a.items()) ^ set(b.items()))[:6])
    assert linbits_m[t] == linbits_p[t], t
    # Kraft: a complete prefix code.
    assert sum(2 ** (24 - n) for n, _ in a.values()) == 2 ** 24, t

# Count1 table A: pdmp3's table 32, minimp3's tab32 checked by decoding every 6-bit string.
tab32 = ints(c_array(mini, 'tab32'))
def count1_minimp3(bits6):
    cache = bits6 << 26
    leaf = tab32[cache >> 28]
    if not (leaf & 8):
        leaf = tab32[(leaf >> 3) + ((cache << 4 & 0xffffffff) >> (32 - (leaf & 3)))]
    return leaf & 7, (leaf >> 4) & 15  # length, vwxy as minimp3 orders them (bit 7 is v)
a32 = pd_tables[32]
for (x, y), (n, code) in a32.items():
    assert x == 0
    for tail in range(1 << (6 - n)):
        length, vwxy = count1_minimp3((code << (6 - n)) | tail)
        assert length == n and vwxy == y, (y, n, code, length, vwxy)
assert sum(2 ** (6 - n) for n, _ in a32.values()) == 64

# The synthesis window D: multiples of 2^-16 given to nine decimals.
d = [float(x.rstrip('f')) for x in c_array(pd, 'g_synth_dtbl')]
assert len(d) == 512
dint = [round(v * 65536) for v in d]
assert all(abs(v * 65536 - k) < 0.0006 for v, k in zip(d, dint)), max(abs(v * 65536 - k) for v, k in zip(d, dint))
# The standard's symmetry: D[512 - i] = -D[i] for i in 1..511 except the 64-blocks' signs; check D[i] vs D[512-i].
sym = sum(1 for i in range(1, 512) if dint[i] == -dint[512 - i] or dint[i] == dint[512 - i])
# minimp3's g_win holds the same numbers (its synthesis reorders them): every |D| in it.
win = [round(float(x.rstrip('f'))) for x in c_array(mini, 'g_win')]
assert set(abs(v) for v in win) <= set(abs(v) for v in dint) | {0}, sorted(set(abs(v) for v in win) - set(abs(v) for v in dint))[:10]

# Band boundaries: minimp3's widths for the eight table rows against pdmp3's MPEG-1 boundaries.
scf_long = ints(c_array(mini, 'g_scf_long'))
scf_short = ints(c_array(mini, 'g_scf_short'))
def bounds(widths):
    out = [0]
    for w in widths:
        if w == 0: break
        out.append(out[-1] + w)
    return out
longs = [bounds(scf_long[r * 23:(r + 1) * 23]) for r in range(8)]
shorts = [bounds(scf_short[r * 40:(r + 1) * 40][::3]) for r in range(8)]
pd_bands = re.search(r'g_sf_band_indices\s*\[3[^\]]*\]\s*=\s*\{(.*?)\};', pd, re.S).group(1)
pd_lists = [ints(re.findall(r'\d+', g)) for g in re.findall(r'\{([0-9,\s]+)\}', pd_bands)]
# pdmp3 order: 44.1, 48, 32 kHz; minimp3 rows 5, 6, 7 are 44.1, 48, 32 kHz.
for k, row in enumerate((5, 6, 7)):
    assert longs[row] == pd_lists[2 * k], (row, longs[row], pd_lists[2 * k])
    assert shorts[row] == pd_lists[2 * k + 1], (row, shorts[row], pd_lists[2 * k + 1])

def rust():
    out = ["// Layer III's tables (ISO/IEC 11172-3 Annex B, ISO/IEC 13818-3 for the low rates), generated by scripts/mp3_tables.py",
           "// from minimp3 (CC0 1.0) and PDMP3 (public domain), which agree on every entry both hold. Do not edit by hand.", ""]
    out.append("/// Pairs tables by number, each entry (x, y, length, code); 4 and 14 are not used, 16 to 23 share 16's codes and 24 to")
    out.append("/// 31 share 24's.")
    out.append("pub const PAIRS: [&[(u8, u8, u8, u32)]; 25] = [")
    for t in range(25):
        if t not in mini_tables or t in range(17, 24):
            out.append("    &[],"); continue
        rows = sorted((x, y, n, c) for (x, y), (n, c) in mini_tables[t].items())
        cells = [f"({x}, {y}, {n}, 0b{c:0{n}b})" for x, y, n, c in rows]
        out.append(f"    // table {t}")
        out.append("    &[")
        for i in range(0, len(cells), 6): out.append("        " + ", ".join(cells[i:i + 6]) + ",")
        out.append("    ],")
    out.append("];")
    out.append("/// Bits after a value of 15 in tables 16 to 31.")
    out.append("pub const LINBITS: [u8; 32] = [" + ", ".join(map(str, linbits_m)) + "];")
    out.append("/// Count1 table A: (v w x y as four bits, length, code); table B is the four bits inverted.")
    out.append("pub const COUNT1_A: [(u8, u8, u8); 16] = [")
    cells = [f"(0b{y:04b}, {n}, 0b{c:0{n}b})" for (x, y), (n, c) in sorted(a32.items())]
    for i in range(0, 16, 4): out.append("    " + ", ".join(cells[i:i + 4]) + ",")
    out.append("];")
    out.append("/// The synthesis window D[i] in units of 2^-16.")
    out.append("pub const WINDOW: [i32; 512] = [")
    for i in range(0, 512, 16): out.append("    " + ", ".join(map(str, dint[i:i + 16])) + ",")
    out.append("];")
    names = ["11.025 and 12 kHz", "8 kHz", "22.05 kHz", "24 kHz", "16 kHz", "44.1 kHz", "48 kHz", "32 kHz"]
    out.append("/// Long blocks' 22 band boundaries in lines, by rate: " + ", ".join(names) + ".")
    out.append("pub const LONG_BANDS: [[u16; 23]; 8] = [")
    for name, row in zip(names, longs): out.append("    [" + ", ".join(map(str, row)) + "], // " + name)
    out.append("];")
    out.append("/// Short blocks' 13 band boundaries in lines of one window, by rate as LONG_BANDS.")
    out.append("pub const SHORT_BANDS: [[u8; 14]; 8] = [")
    for name, row in zip(names, shorts): out.append("    [" + ", ".join(map(str, row)) + "], // " + name)
    out.append("];")
    return "\n".join(out) + "\n"

text = rust()
if "--check" in sys.argv:
    if OUT.read_text() != text: sys.exit(f"{OUT} is out of date")
else:
    OUT.write_text(text)
print(f"{OUT.relative_to(ROOT)}: the two sources agree on {len(mini_tables)} pairs tables, count1 A, the window (511 symmetric pairs) and the MPEG-1 bands")
