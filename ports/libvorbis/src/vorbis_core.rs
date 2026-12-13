#![forbid(unsafe_code)]
//! Pure safe `#![no_std]` Xiph Vorbis I audio decoder (identification, comment, and setup headers;
//! canonical Huffman & VQ codebooks; Floor 0 & Floor 1; Residue 0, 1, & 2; Mapping 0 with square-polar
//! channel decoupling; `O(N log N)` radix-2 FFT IMDCT; Vorbis slope windowing & overlap-add synthesis)
//! for `ports/libvorbis/` (`650-DEV-0013`).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::f32::consts::{FRAC_PI_2, PI};

pub const OV_FALSE: i32 = -1;
pub const OV_EOF: i32 = -2;
pub const OV_HOLE: i32 = -3;
pub const OV_EREAD: i32 = -128;
pub const OV_EFAULT: i32 = -129;
pub const OV_EINVAL: i32 = -131;
pub const OV_ENOTVORBIS: i32 = -132;
pub const OV_EBADHEADER: i32 = -133;
pub const OV_EVERSION: i32 = -134;
pub const OV_ENOTAUDIO: i32 = -135;
pub const OV_EBADPACKET: i32 = -136;
pub const OV_ENOSEEK: i32 = -138;

// ============================================================================
// `#![no_std]` Floating-Point Math Helpers
// ============================================================================

#[inline]
fn sin_cos_f64_to_f32(angle_rad: f64) -> (f32, f32) {
    let two_pi = 2.0 * core::f64::consts::PI;
    let pi = core::f64::consts::PI;
    let half_pi = core::f64::consts::FRAC_PI_2;
    let eval_sin = |x: f64| -> f64 {
        let mut r = x % two_pi;
        if r > pi {
            r -= two_pi;
        } else if r < -pi {
            r += two_pi;
        }
        if r > half_pi {
            r = pi - r;
        } else if r < -half_pi {
            r = -pi - r;
        }
        let r2 = r * r;
        r * (1.0
            + r2 * (-1.0 / 6.0
                + r2 * (1.0 / 120.0
                    + r2 * (-1.0 / 5040.0
                        + r2 * (1.0 / 362_880.0 + r2 * (-1.0 / 39_916_800.0))))))
    };
    (eval_sin(angle_rad) as f32, eval_sin(angle_rad + half_pi) as f32)
}

#[inline]
pub fn sin_f32(x: f32) -> f32 {
    sin_cos_f64_to_f32(x as f64).0
}

#[inline]
pub fn cos_f32(x: f32) -> f32 {
    sin_cos_f64_to_f32(x as f64).1
}

#[inline]
fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    // Initial IEEE-754 bit guess + 4 Newton-Raphson iterations
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

#[inline]
fn ldexp_f32(mant: f32, mut exp: i32) -> f32 {
    if mant == 0.0 {
        return 0.0;
    }
    let mut v = mant;
    while exp > 60 {
        v *= (1u64 << 60) as f32;
        exp -= 60;
    }
    while exp < -60 {
        v /= (1u64 << 60) as f32;
        exp += 60;
    }
    if exp >= 0 {
        v * ((1u64 << exp) as f32)
    } else {
        v / ((1u64 << (-exp)) as f32)
    }
}

/// Vorbis I §9.2.1 `ilog(x)`: count of bits needed to represent positive integer `x` (`ilog(0) = 0`).
#[inline]
pub fn vorbis_ilog(x: i32) -> u32 {
    if x <= 0 {
        0
    } else {
        32 - (x as u32).leading_zeros()
    }
}

/// Vorbis I §9.2.2 `float32_unpack(x)`.
pub fn float32_unpack(x: u32) -> f32 {
    let mantissa = (x & 0x001F_FFFF) as f32;
    let sign = (x & 0x8000_0000) != 0;
    let exponent = ((x & 0x7FE0_0000) >> 21) as i32 - 788;
    let signed = if sign { -mantissa } else { mantissa };
    ldexp_f32(signed, exponent)
}

/// Vorbis I §9.2.3 `lookup1_values(entries, dimensions)`: greatest integer `r` with `r^dimensions <= entries`.
pub fn lookup1_values(entries: u32, dimensions: u32) -> u32 {
    if dimensions == 0 || entries == 0 {
        return 0;
    }
    let mut r = 1u32;
    loop {
        let next = r + 1;
        let mut prod: u64 = 1;
        let mut overflow = false;
        for _ in 0..dimensions {
            prod = prod.saturating_mul(next as u64);
            if prod > entries as u64 {
                overflow = true;
                break;
            }
        }
        if overflow {
            return r;
        }
        r = next;
    }
}

// Vorbis I §7.2.2 Floor 1 inverse dB lookup table (256 entries: `10^(-0.25 * (255 - i) / 20)` = `10^((i - 255)*140/(256*20))`).
pub static FLOOR1_INVERSE_DB_TABLE: [f32; 256] = [
    1.0649863e-07, 1.1341951e-07, 1.2079015e-07, 1.2863978e-07, 1.3699951e-07, 1.4590251e-07,
    1.5538408e-07, 1.6548181e-07, 1.7623575e-07, 1.8768855e-07, 1.9988561e-07, 2.1287530e-07,
    2.2670913e-07, 2.4144197e-07, 2.5713223e-07, 2.7384213e-07, 2.9163793e-07, 3.1059021e-07,
    3.3077411e-07, 3.5226968e-07, 3.7516214e-07, 3.9954229e-07, 4.2550680e-07, 4.5315863e-07,
    4.8260743e-07, 5.1397067e-07, 5.4737065e-07, 5.8294187e-07, 6.2082472e-07, 6.6116941e-07,
    7.0413592e-07, 7.4989464e-07, 7.9862701e-07, 8.5052630e-07, 9.0579828e-07, 9.6466216e-07,
    1.0273513e-06, 1.0941144e-06, 1.1652161e-06, 1.2409384e-06, 1.3215816e-06, 1.4074654e-06,
    1.4989305e-06, 1.5963394e-06, 1.7000785e-06, 1.8105592e-06, 1.9282195e-06, 2.0535261e-06,
    2.1869758e-06, 2.3290978e-06, 2.4804557e-06, 2.6416497e-06, 2.8133190e-06, 2.9961443e-06,
    3.1908506e-06, 3.3982101e-06, 3.6190449e-06, 3.8542308e-06, 4.1047004e-06, 4.3714470e-06,
    4.6555282e-06, 4.9580707e-06, 5.2802740e-06, 5.6234160e-06, 5.9888572e-06, 6.3780469e-06,
    6.7925283e-06, 7.2339451e-06, 7.7040476e-06, 8.2047000e-06, 8.7378876e-06, 9.3057248e-06,
    9.9104632e-06, 1.0554501e-05, 1.1240392e-05, 1.1970856e-05, 1.2748789e-05, 1.3577278e-05,
    1.4459606e-05, 1.5399272e-05, 1.6400004e-05, 1.7465768e-05, 1.8600792e-05, 1.9809576e-05,
    2.1096914e-05, 2.2467911e-05, 2.3928002e-05, 2.5482978e-05, 2.7139006e-05, 2.8902651e-05,
    3.0780908e-05, 3.2781225e-05, 3.4911534e-05, 3.7180282e-05, 3.9596466e-05, 4.2169667e-05,
    4.4910090e-05, 4.7828601e-05, 5.0936773e-05, 5.4246931e-05, 5.7772202e-05, 6.1526565e-05,
    6.5524908e-05, 6.9783085e-05, 7.4317983e-05, 7.9147585e-05, 8.4291040e-05, 8.9768747e-05,
    9.5602426e-05, 0.00010181521, 0.00010843174, 0.00011547824, 0.00012298267, 0.00013097477,
    0.00013948625, 0.00014855085, 0.00015820453, 0.00016848555, 0.00017943469, 0.00019109536,
    0.00020351382, 0.00021673929, 0.00023082423, 0.00024582449, 0.00026179955, 0.00027881276,
    0.00029693158, 0.00031622787, 0.00033677814, 0.00035866388, 0.00038197188, 0.00040679456,
    0.00043323036, 0.00046138411, 0.00049136745, 0.00052329927, 0.00055730621, 0.00059352311,
    0.00063209358, 0.00067317058, 0.00071691700, 0.00076350630, 0.00081312324, 0.00086596457,
    0.00092223983, 0.00098217216, 0.0010459992, 0.0011139742, 0.0011863665, 0.0012634633,
    0.0013455702, 0.0014330129, 0.0015261382, 0.0016253153, 0.0017309374, 0.0018434235,
    0.0019632195, 0.0020908006, 0.0022266726, 0.0023713743, 0.0025254795, 0.0026895994,
    0.0028643847, 0.0030505286, 0.0032487691, 0.0034598925, 0.0036847358, 0.0039241906,
    0.0041792066, 0.0044507950, 0.0047400328, 0.0050480668, 0.0053761186, 0.0057254891,
    0.0060975636, 0.0064938176, 0.0069158225, 0.0073652516, 0.0078438871, 0.0083536271,
    0.0088964928, 0.009474637, 0.010090352, 0.010746080, 0.011444421, 0.012188144,
    0.012980198, 0.013823725, 0.014722068, 0.015678791, 0.016697687, 0.017782797,
    0.018938423, 0.020169149, 0.021479854, 0.022875735, 0.024362330, 0.025945531,
    0.027631618, 0.029427276, 0.031339626, 0.033376252, 0.035545228, 0.037855157,
    0.040315199, 0.042935108, 0.045725273, 0.048696758, 0.051861348, 0.055231591,
    0.058820850, 0.062643361, 0.066714279, 0.071049749, 0.075666962, 0.080584227,
    0.085821044, 0.091398179, 0.097337747, 0.10366330, 0.11039993, 0.11757434,
    0.12521498, 0.13335215, 0.14201813, 0.15124727, 0.16107617, 0.17154380,
    0.18269168, 0.19456402, 0.20720788, 0.22067342, 0.23501402, 0.25028656,
    0.26655159, 0.28387361, 0.30232132, 0.32196786, 0.34289114, 0.36517414,
    0.38890521, 0.41417847, 0.44109412, 0.46975890, 0.50028648, 0.53279791,
    0.56742212, 0.60429640, 0.64356699, 0.68538959, 0.72993007, 0.77736504,
    0.82788260, 0.88168307, 0.9389798, 1.0,
];

// ============================================================================
// LSB-First Bit Reader
// ============================================================================

pub struct LsbReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}

impl<'a> LsbReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }

    pub fn read_bit(&mut self) -> Option<u32> {
        let byte_idx = self.bit_pos >> 3;
        if byte_idx >= self.data.len() {
            return None;
        }
        let bit = ((self.data[byte_idx] >> (self.bit_pos & 7)) & 1) as u32;
        self.bit_pos += 1;
        Some(bit)
    }

    pub fn read_bool(&mut self) -> Option<bool> {
        self.read_bit().map(|b| b != 0)
    }

    pub fn read_bits(&mut self, count: u32) -> Option<u32> {
        if count == 0 {
            return Some(0);
        }
        if count > 32 {
            return None;
        }
        let n = count as usize;
        if self.bit_pos + n > self.data.len() * 8 {
            return None;
        }
        let mut val = 0u32;
        for k in 0..n {
            let b = self.read_bit()?;
            val |= b << k;
        }
        Some(val)
    }

    pub fn read_bytes(&mut self, out: &mut [u8]) -> Option<()> {
        for slot in out {
            *slot = self.read_bits(8)? as u8;
        }
        Some(())
    }
}

// ============================================================================
// Vorbis I Codebook (Canonical Binary Huffman Tree + Scalar / VQ Lookup)
// ============================================================================

#[derive(Clone, Copy, Debug)]
enum HuffNode {
    Branch { left: u32, right: u32 },
    Leaf(u32),
}

#[derive(Clone, Debug)]
pub struct Codebook {
    pub dimensions: usize,
    pub entries: usize,
    nodes: Vec<HuffNode>,
    single_entry: Option<u32>,
    vq_vectors: Option<Vec<f32>>, // Flattened `entries * dimensions`
}

impl Codebook {
    pub fn parse(r: &mut LsbReader<'_>) -> Result<Self, i32> {
        if r.read_bits(24) != Some(0x564342) {
            return Err(OV_EBADHEADER);
        }
        let dimensions = r.read_bits(16).ok_or(OV_EBADHEADER)? as usize;
        let entries = r.read_bits(24).ok_or(OV_EBADHEADER)? as usize;
        if entries > 65_536 || dimensions > 1024 {
            return Err(OV_EBADHEADER);
        }

        let ordered = r.read_bool().ok_or(OV_EBADHEADER)?;
        let mut lengths = vec![0u8; entries];
        if !ordered {
            let sparse = r.read_bool().ok_or(OV_EBADHEADER)?;
            for slot in &mut lengths {
                if sparse {
                    let used = r.read_bool().ok_or(OV_EBADHEADER)?;
                    if !used {
                        *slot = 0;
                        continue;
                    }
                }
                *slot = (r.read_bits(5).ok_or(OV_EBADHEADER)? as u8) + 1;
            }
        } else {
            let mut cur_entry = 0usize;
            let mut cur_len = (r.read_bits(5).ok_or(OV_EBADHEADER)? as u8) + 1;
            while cur_entry < entries {
                if cur_len > 32 {
                    return Err(OV_EBADHEADER);
                }
                let rem = (entries - cur_entry) as i32;
                let num = r.read_bits(vorbis_ilog(rem)).ok_or(OV_EBADHEADER)? as usize;
                if cur_entry + num > entries {
                    return Err(OV_EBADHEADER);
                }
                for k in 0..num {
                    lengths[cur_entry + k] = cur_len;
                }
                cur_entry += num;
                cur_len += 1;
            }
        }

        let (nodes, single_entry) = build_vorbis_huffman(&lengths)?;

        let lookup_type = r.read_bits(4).ok_or(OV_EBADHEADER)?;
        let vq_vectors = match lookup_type {
            0 => None,
            1 | 2 => {
                if dimensions == 0 {
                    return Err(OV_EBADHEADER);
                }
                let min_val = float32_unpack(r.read_bits(32).ok_or(OV_EBADHEADER)?);
                let delta_val = float32_unpack(r.read_bits(32).ok_or(OV_EBADHEADER)?);
                let value_bits = r.read_bits(4).ok_or(OV_EBADHEADER)? + 1;
                let sequence_p = r.read_bool().ok_or(OV_EBADHEADER)?;
                let lookup_values = if lookup_type == 1 {
                    lookup1_values(entries as u32, dimensions as u32) as usize
                } else {
                    entries.checked_mul(dimensions).ok_or(OV_EBADHEADER)?
                };
                if lookup_values == 0 || lookup_values > 262_144 {
                    return Err(OV_EBADHEADER);
                }
                let mut mults = Vec::with_capacity(lookup_values);
                for _ in 0..lookup_values {
                    mults.push(r.read_bits(value_bits).ok_or(OV_EBADHEADER)?);
                }
                let mut table = vec![0.0f32; entries * dimensions];
                for e in 0..entries {
                    if lengths[e] == 0 {
                        continue;
                    }
                    let mut last = 0.0f32;
                    let mut index_divisor = 1usize;
                    for d in 0..dimensions {
                        let m_off = if lookup_type == 1 {
                            (e / index_divisor) % lookup_values
                        } else {
                            e * dimensions + d
                        };
                        let val = (mults[m_off] as f32) * delta_val + min_val + last;
                        table[e * dimensions + d] = val;
                        if sequence_p {
                            last = val;
                        }
                        if lookup_type == 1 {
                            index_divisor = index_divisor.saturating_mul(lookup_values);
                        }
                    }
                }
                Some(table)
            }
            _ => return Err(OV_EBADHEADER),
        };

        Ok(Self {
            dimensions,
            entries,
            nodes,
            single_entry,
            vq_vectors,
        })
    }

    pub fn decode_scalar(&self, r: &mut LsbReader<'_>) -> Option<u32> {
        if let Some(only) = self.single_entry {
            // Single-entry Vorbis codebook with length 1 still consumes 1 bit (`0`).
            let _ = r.read_bit()?;
            return Some(only);
        }
        if self.nodes.is_empty() {
            return None;
        }
        let mut cur = 0usize;
        loop {
            match *self.nodes.get(cur)? {
                HuffNode::Leaf(sym) => return Some(sym),
                HuffNode::Branch { left, right } => {
                    let bit = r.read_bit()?;
                    let next = if bit == 0 { left } else { right };
                    if next == u32::MAX {
                        return None;
                    }
                    cur = next as usize;
                }
            }
        }
    }

    pub fn decode_vq<'a>(&'a self, r: &mut LsbReader<'_>) -> Option<&'a [f32]> {
        let sym = self.decode_scalar(r)? as usize;
        let tbl = self.vq_vectors.as_ref()?;
        let start = sym * self.dimensions;
        tbl.get(start..start + self.dimensions)
    }
}

fn build_vorbis_huffman(lengths: &[u8]) -> Result<(Vec<HuffNode>, Option<u32>), i32> {
    let used: Vec<(usize, u8)> = lengths
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, l)| l > 0)
        .collect();
    if used.is_empty() {
        return Ok((Vec::new(), None));
    }
    if used.len() == 1 && used[0].1 == 1 {
        return Ok((Vec::new(), Some(used[0].0 as u32)));
    }

    // Vorbis I §3.2.1 marker array `avail[0..=32]` tracks lowest available prefix at each depth.
    let mut avail = [0u32; 33];
    let mut nodes = Vec::with_capacity(used.len() * 2 + 1);
    nodes.push(HuffNode::Branch {
        left: u32::MAX,
        right: u32::MAX,
    });

    for &(entry_idx, len_u8) in &used {
        let len = len_u8 as usize;
        if !(1..=32).contains(&len) {
            return Err(OV_EBADHEADER);
        }
        let code = avail[len];
        if len < 32 && (code >> len) != 0 {
            return Err(OV_EBADHEADER);
        }
        // Advance `avail` per Vorbis I §3.2.1 (`sharedbook.c` `_make_words`)
        let mut d = len;
        while d > 0 {
            if (avail[d] & 1) != 0 {
                if d == 1 {
                    avail[1] = avail[1].wrapping_add(1);
                } else {
                    avail[d] = avail[d - 1] << 1;
                }
                break;
            }
            avail[d] = avail[d].wrapping_add(1);
            d -= 1;
        }
        for deeper in (len + 1)..=32 {
            if (avail[deeper] >> 1) == code {
                avail[deeper] = avail[deeper - 1] << 1;
            } else {
                break;
            }
        }

        // Insert `(code, len)` MSB-first (`bit = (code >> (len - 1 - step)) & 1`) into trie
        let mut cur = 0usize;
        for step in 0..len {
            let bit = (code >> (len - 1 - step)) & 1;
            let is_leaf = step + 1 == len;
            let next_node_idx = nodes.len() as u32;
            let HuffNode::Branch { left, right } = nodes[cur] else {
                return Err(OV_EBADHEADER);
            };
            let target = if bit == 0 { left } else { right };
            if is_leaf {
                if target != u32::MAX {
                    return Err(OV_EBADHEADER);
                }
                nodes.push(HuffNode::Leaf(entry_idx as u32));
                if bit == 0 {
                    nodes[cur] = HuffNode::Branch {
                        left: next_node_idx,
                        right,
                    };
                } else {
                    nodes[cur] = HuffNode::Branch {
                        left,
                        right: next_node_idx,
                    };
                }
            } else if target == u32::MAX {
                nodes.push(HuffNode::Branch {
                    left: u32::MAX,
                    right: u32::MAX,
                });
                if bit == 0 {
                    nodes[cur] = HuffNode::Branch {
                        left: next_node_idx,
                        right,
                    };
                } else {
                    nodes[cur] = HuffNode::Branch {
                        left,
                        right: next_node_idx,
                    };
                }
                cur = next_node_idx as usize;
            } else {
                cur = target as usize;
            }
        }
    }
    Ok((nodes, None))
}

// ============================================================================
// Floors (Floor 0 & Floor 1), Residues (0, 1, 2), Mappings, & Modes
// ============================================================================

#[derive(Clone, Debug)]
pub struct Floor0Config {
    pub order: usize,
    pub rate: u32,
    pub bark_map_size: u32,
    pub amplitude_bits: u32,
    pub amplitude_offset: u32,
    pub books: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Floor1Class {
    pub dimensions: usize,
    pub subclasses: u32,
    pub masterbook: usize,
    pub subclass_books: Vec<i32>,
}

#[derive(Clone, Debug)]
pub struct Floor1Config {
    pub partition_classes: Vec<usize>,
    pub classes: Vec<Floor1Class>,
    pub multiplier: i32,
    pub rangebits: u32,
    pub x_list: Vec<i32>,
    pub low_neighbors: Vec<usize>,
    pub high_neighbors: Vec<usize>,
    pub sorted_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
pub enum FloorConfig {
    Type0(Floor0Config),
    Type1(Floor1Config),
}

impl FloorConfig {
    pub fn parse(r: &mut LsbReader<'_>, num_books: usize) -> Result<Self, i32> {
        let ftype = r.read_bits(16).ok_or(OV_EBADHEADER)?;
        match ftype {
            0 => {
                let order = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                let rate = r.read_bits(16).ok_or(OV_EBADHEADER)?;
                let bark_map_size = r.read_bits(16).ok_or(OV_EBADHEADER)?;
                let amplitude_bits = r.read_bits(6).ok_or(OV_EBADHEADER)?;
                let amplitude_offset = r.read_bits(8).ok_or(OV_EBADHEADER)?;
                let nbooks = (r.read_bits(4).ok_or(OV_EBADHEADER)? as usize) + 1;
                let mut books = Vec::with_capacity(nbooks);
                for _ in 0..nbooks {
                    let b = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                    if b >= num_books {
                        return Err(OV_EBADHEADER);
                    }
                    books.push(b);
                }
                Ok(Self::Type0(Floor0Config {
                    order,
                    rate,
                    bark_map_size,
                    amplitude_bits,
                    amplitude_offset,
                    books,
                }))
            }
            1 => {
                let partitions = r.read_bits(5).ok_or(OV_EBADHEADER)? as usize;
                let mut partition_classes = Vec::with_capacity(partitions);
                let mut max_cls = 0usize;
                for _ in 0..partitions {
                    let c = r.read_bits(4).ok_or(OV_EBADHEADER)? as usize;
                    if c > max_cls {
                        max_cls = c;
                    }
                    partition_classes.push(c);
                }
                let mut classes = Vec::with_capacity(max_cls + 1);
                for _ in 0..=max_cls {
                    let dimensions = (r.read_bits(3).ok_or(OV_EBADHEADER)? as usize) + 1;
                    let subclasses = r.read_bits(2).ok_or(OV_EBADHEADER)?;
                    let masterbook = if subclasses != 0 {
                        let mb = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                        if mb >= num_books {
                            return Err(OV_EBADHEADER);
                        }
                        mb
                    } else {
                        0
                    };
                    let sc_len = 1usize << subclasses;
                    let mut subclass_books = Vec::with_capacity(sc_len);
                    for _ in 0..sc_len {
                        let sb = (r.read_bits(8).ok_or(OV_EBADHEADER)? as i32) - 1;
                        if sb >= (num_books as i32) {
                            return Err(OV_EBADHEADER);
                        }
                        subclass_books.push(sb);
                    }
                    classes.push(Floor1Class {
                        dimensions,
                        subclasses,
                        masterbook,
                        subclass_books,
                    });
                }
                let multiplier = (r.read_bits(2).ok_or(OV_EBADHEADER)? as i32) + 1;
                let rangebits = r.read_bits(4).ok_or(OV_EBADHEADER)?;
                let mut x_list = Vec::new();
                x_list.push(0);
                x_list.push(1i32 << rangebits);
                for &cidx in &partition_classes {
                    for _ in 0..classes[cidx].dimensions {
                        let xv = r.read_bits(rangebits).ok_or(OV_EBADHEADER)? as i32;
                        x_list.push(xv);
                    }
                }
                if x_list.len() > 65 {
                    return Err(OV_EBADHEADER);
                }
                let mut low_neighbors = vec![0usize; x_list.len()];
                let mut high_neighbors = vec![0usize; x_list.len()];
                for i in 2..x_list.len() {
                    let target = x_list[i];
                    let mut lo_idx = 0usize;
                    let mut lo_val = -1i32;
                    let mut hi_idx = 1usize;
                    let mut hi_val = i32::MAX;
                    for j in 0..i {
                        let v = x_list[j];
                        if v < target && v > lo_val {
                            lo_val = v;
                            lo_idx = j;
                        }
                        if v > target && v < hi_val {
                            hi_val = v;
                            hi_idx = j;
                        }
                    }
                    low_neighbors[i] = lo_idx;
                    high_neighbors[i] = hi_idx;
                }
                let mut sorted_indices: Vec<usize> = (0..x_list.len()).collect();
                sorted_indices.sort_by_key(|&idx| x_list[idx]);

                Ok(Self::Type1(Floor1Config {
                    partition_classes,
                    classes,
                    multiplier,
                    rangebits,
                    x_list,
                    low_neighbors,
                    high_neighbors,
                    sorted_indices,
                }))
            }
            _ => Err(OV_EBADHEADER),
        }
    }
}

fn render_point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let ady = dy.abs();
    let err = ady * (x - x0);
    let off = err / adx;
    if dy < 0 {
        y0 - off
    } else {
        y0 + off
    }
}

fn render_line_db(x0: i32, y0: i32, x1: i32, y1: i32, n: usize, out: &mut [f32]) {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let ady = dy.abs();
    let base = dy / adx;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady_rem = ady - base.abs() * adx;
    let mut y = y0;
    let mut err = 0i32;

    if x0 >= 0 && (x0 as usize) < n {
        out[x0 as usize] = FLOOR1_INVERSE_DB_TABLE[y.clamp(0, 255) as usize];
    }
    let end_x = x1.min(n as i32);
    for x in (x0 + 1)..end_x {
        err += ady_rem;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        if x >= 0 {
            out[x as usize] = FLOOR1_INVERSE_DB_TABLE[y.clamp(0, 255) as usize];
        }
    }
}

fn decode_floor(
    fc: &FloorConfig,
    books: &[Codebook],
    r: &mut LsbReader<'_>,
    half_block: usize,
    out: &mut [f32],
) -> Option<bool> {
    out[..half_block].fill(0.0);
    match fc {
        FloorConfig::Type1(f1) => {
            let nonzero = r.read_bool()?;
            if !nonzero {
                return Some(false);
            }
            let range = [256i32, 128, 86, 64][(f1.multiplier - 1) as usize];
            let ybits = vorbis_ilog(range - 1);
            let mut y_raw = vec![0i32; f1.x_list.len()];
            y_raw[0] = r.read_bits(ybits)? as i32;
            y_raw[1] = r.read_bits(ybits)? as i32;
            let mut offset = 2usize;
            for &cls_idx in &f1.partition_classes {
                let cls = &f1.classes[cls_idx];
                let cdim = cls.dimensions;
                let cbits = cls.subclasses;
                let csub = (1u32 << cbits) - 1;
                let mut cval = if cbits > 0 {
                    books.get(cls.masterbook)?.decode_scalar(r)?
                } else {
                    0
                };
                for _ in 0..cdim {
                    let book_num = cls.subclass_books[(cval & csub) as usize];
                    cval >>= cbits;
                    if book_num >= 0 {
                        y_raw[offset] = books.get(book_num as usize)?.decode_scalar(r)? as i32;
                    } else {
                        y_raw[offset] = 0;
                    }
                    offset += 1;
                }
            }

            // Step 1: unwrap Y predictions & step2_flag
            let npts = f1.x_list.len();
            let mut final_y = vec![0i32; npts];
            let mut step2 = vec![false; npts];
            final_y[0] = y_raw[0];
            final_y[1] = y_raw[1];
            step2[0] = true;
            step2[1] = true;

            for i in 2..npts {
                let lo = f1.low_neighbors[i];
                let hi = f1.high_neighbors[i];
                let predicted = render_point(
                    f1.x_list[lo],
                    final_y[lo],
                    f1.x_list[hi],
                    final_y[hi],
                    f1.x_list[i],
                );
                let val = y_raw[i];
                let highroom = range - predicted;
                let lowroom = predicted;
                let room = if highroom < lowroom {
                    highroom * 2
                } else {
                    lowroom * 2
                };
                if val != 0 {
                    step2[lo] = true;
                    step2[hi] = true;
                    step2[i] = true;
                    if val >= room {
                        if highroom > lowroom {
                            final_y[i] = val - lowroom + predicted;
                        } else {
                            final_y[i] = predicted - val + highroom - 1;
                        }
                    } else if (val & 1) != 0 {
                        final_y[i] = predicted - ((val + 1) >> 1);
                    } else {
                        final_y[i] = predicted + (val >> 1);
                    }
                } else {
                    step2[i] = false;
                    final_y[i] = predicted;
                }
            }

            // Step 2: curve synthesis across sorted active X points
            let mut hx = 0i32;
            let mut lx = 0i32;
            let mut ly = final_y[f1.sorted_indices[0]] * f1.multiplier;
            for &idx in &f1.sorted_indices[1..] {
                if step2[idx] {
                    hx = f1.x_list[idx];
                    let hy = final_y[idx] * f1.multiplier;
                    if lx < hx {
                        render_line_db(lx, ly, hx, hy, half_block, out);
                    }
                    lx = hx;
                    ly = hy;
                }
            }
            if (hx as usize) < half_block {
                render_line_db(hx, ly, half_block as i32, ly, half_block, out);
            }
            Some(true)
        }
        FloorConfig::Type0(f0) => {
            let amp = r.read_bits(f0.amplitude_bits)?;
            if amp == 0 {
                return Some(false);
            }
            let bidx = r.read_bits(vorbis_ilog(f0.books.len() as i32))? as usize;
            let book_id = *f0.books.get(bidx)?;
            let book = books.get(book_id)?;
            let mut coeff = Vec::with_capacity(f0.order + book.dimensions);
            let mut last = 0.0f32;
            while coeff.len() < f0.order {
                let vq = book.decode_vq(r)?;
                for &v in vq {
                    coeff.push(v + last);
                }
                last = *coeff.last().unwrap_or(&0.0);
            }
            coeff.truncate(f0.order);
            let amp_scale = (amp as f32)
                / (((1u64 << f0.amplitude_bits) - 1) as f32)
                * (f0.amplitude_offset as f32);
            for (k, slot) in out[..half_block].iter_mut().enumerate() {
                let w = PI * (k as f32) / (half_block as f32);
                let cw = cos_f32(w);
                let mut p = 1.0f32;
                let mut q = 1.0f32;
                for j in (0..f0.order).step_by(2) {
                    if j + 1 < f0.order {
                        q *= 2.0 * (cos_f32(coeff[j]) - cw);
                        p *= 2.0 * (cos_f32(coeff[j + 1]) - cw);
                    } else {
                        q *= 2.0 * (cos_f32(coeff[j]) - cw);
                    }
                }
                let denom = sqrt_f32((p * p * (1.0 - cw) + q * q * (1.0 + cw)).max(1e-12));
                // `exp((amp / denom - offset) * 0.11512925)` approximated cleanly via base-2 ldexp/poly
                let db = amp_scale / denom - (f0.amplitude_offset as f32);
                let idx = ((db + 140.0) * (255.0 / 140.0)).clamp(0.0, 255.0) as usize;
                *slot = FLOOR1_INVERSE_DB_TABLE[idx];
            }
            Some(true)
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResidueConfig {
    pub rtype: u16,
    pub begin: usize,
    pub end: usize,
    pub partition_size: usize,
    pub classifications: usize,
    pub classbook: usize,
    pub books: Vec<[i32; 8]>,
}

impl ResidueConfig {
    pub fn parse(r: &mut LsbReader<'_>, num_books: usize) -> Result<Self, i32> {
        let rtype = r.read_bits(16).ok_or(OV_EBADHEADER)? as u16;
        if rtype > 2 {
            return Err(OV_EBADHEADER);
        }
        let begin = r.read_bits(24).ok_or(OV_EBADHEADER)? as usize;
        let end = r.read_bits(24).ok_or(OV_EBADHEADER)? as usize;
        let partition_size = (r.read_bits(24).ok_or(OV_EBADHEADER)? as usize) + 1;
        let classifications = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        let classbook = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
        if classbook >= num_books || classifications > 64 {
            return Err(OV_EBADHEADER);
        }
        let mut cascade = Vec::with_capacity(classifications);
        for _ in 0..classifications {
            let low = r.read_bits(3).ok_or(OV_EBADHEADER)?;
            let high = if r.read_bool().ok_or(OV_EBADHEADER)? {
                r.read_bits(5).ok_or(OV_EBADHEADER)?
            } else {
                0
            };
            cascade.push((high << 3) | low);
        }
        let mut books = vec![[-1i32; 8]; classifications];
        for c in 0..classifications {
            for b in 0..8 {
                if ((cascade[c] >> b) & 1) != 0 {
                    let bid = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                    if bid >= num_books {
                        return Err(OV_EBADHEADER);
                    }
                    books[c][b] = bid as i32;
                }
            }
        }
        Ok(Self {
            rtype,
            begin,
            end,
            partition_size,
            classifications,
            classbook,
            books,
        })
    }

    pub fn decode(
        &self,
        codebooks: &[Codebook],
        r: &mut LsbReader<'_>,
        ch_vecs: &mut [Vec<f32>],
        do_not_decode: &[bool],
        half_block: usize,
    ) {
        let ch = ch_vecs.len();
        if ch == 0 {
            return;
        }
        if self.rtype == 2 {
            if do_not_decode.iter().all(|&d| d) {
                return;
            }
            let total_len = ch * half_block;
            let mut merged = vec![0.0f32; total_len];
            let mut single = [merged];
            self.decode_inner(codebooks, r, &mut single, &[false], total_len, 1);
            merged = core::mem::take(&mut single[0]);
            for i in 0..half_block {
                for j in 0..ch {
                    ch_vecs[j][i] += merged[i * ch + j];
                }
            }
        } else {
            self.decode_inner(codebooks, r, ch_vecs, do_not_decode, half_block, self.rtype);
        }
    }

    fn decode_inner(
        &self,
        codebooks: &[Codebook],
        r: &mut LsbReader<'_>,
        vecs: &mut [Vec<f32>],
        do_not_decode: &[bool],
        vec_limit: usize,
        fmt_type: u16,
    ) {
        let actual_end = self.end.min(vec_limit);
        if actual_end <= self.begin {
            return;
        }
        let n_to_read = actual_end - self.begin;
        let parts_to_read = n_to_read / self.partition_size;
        if parts_to_read == 0 {
            return;
        }
        let Some(cls_book) = codebooks.get(self.classbook) else {
            return;
        };
        let classwords = cls_book.dimensions;
        if classwords == 0 {
            return;
        }
        let ch = vecs.len();
        let mut classifications = vec![vec![0usize; parts_to_read + classwords]; ch];

        for pass in 0..8usize {
            let mut part_count = 0usize;
            while part_count < parts_to_read {
                if pass == 0 {
                    for j in 0..ch {
                        if !do_not_decode[j] {
                            let Some(mut temp) = cls_book.decode_scalar(r) else {
                                return;
                            };
                            for wi in (0..classwords).rev() {
                                classifications[j][part_count + wi] =
                                    (temp as usize) % self.classifications;
                                temp /= self.classifications as u32;
                            }
                        }
                    }
                }
                for _ in 0..classwords {
                    if part_count >= parts_to_read {
                        break;
                    }
                    let offset = self.begin + part_count * self.partition_size;
                    for j in 0..ch {
                        if !do_not_decode[j] {
                            let vqclass = classifications[j][part_count];
                            let vqbook_id = self.books[vqclass][pass];
                            if vqbook_id >= 0 {
                                let Some(vqbook) = codebooks.get(vqbook_id as usize) else {
                                    return;
                                };
                                let dim = vqbook.dimensions;
                                if dim == 0 {
                                    continue;
                                }
                                if fmt_type == 0 {
                                    let step = self.partition_size / dim;
                                    for s in 0..step {
                                        let Some(vq) = vqbook.decode_vq(r) else {
                                            return;
                                        };
                                        for (d, &val) in vq.iter().enumerate() {
                                            if let Some(slot) = vecs[j].get_mut(offset + s + d * step) {
                                                *slot += val;
                                            }
                                        }
                                    }
                                } else {
                                    let mut k = 0usize;
                                    while k < self.partition_size {
                                        let Some(vq) = vqbook.decode_vq(r) else {
                                            return;
                                        };
                                        for (d, &val) in vq.iter().enumerate() {
                                            if k + d < self.partition_size {
                                                if let Some(slot) = vecs[j].get_mut(offset + k + d) {
                                                    *slot += val;
                                                }
                                            }
                                        }
                                        k += dim;
                                    }
                                }
                            }
                        }
                    }
                    part_count += 1;
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct MappingConfig {
    pub coupling: Vec<(usize, usize)>,
    pub mux: Vec<usize>,
    pub submap_floor: Vec<usize>,
    pub submap_residue: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct ModeConfig {
    pub blockflag: bool,
    pub mapping: usize,
}

// ============================================================================
// `O(N log N)` Radix-2 FFT IMDCT + Vorbis Slope Windows
// ============================================================================

fn radix2_ifft_unnormalized(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    if n <= 1 {
        return;
    }
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    // Cooley-Tukey butterflies (`exp(+i * 2*pi * k / len)`) with `f64` twiddle recurrence
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = 2.0 * core::f64::consts::PI / (len as f64);
        let (s_step, c_step) = sin_cos_f64_to_f32(ang);
        let wlen_re = c_step as f64;
        let wlen_im = s_step as f64;
        let mut base = 0usize;
        while base < n {
            let mut w_re = 1.0f64;
            let mut w_im = 0.0f64;
            for k in 0..half {
                let wr = w_re as f32;
                let wi = w_im as f32;
                let u_re = re[base + k];
                let u_im = im[base + k];
                let v_re = re[base + k + half] * wr - im[base + k + half] * wi;
                let v_im = re[base + k + half] * wi + im[base + k + half] * wr;
                re[base + k] = u_re + v_re;
                im[base + k] = u_im + v_im;
                re[base + k + half] = u_re - v_re;
                im[base + k + half] = u_im - v_im;
                let nw_re = w_re * wlen_re - w_im * wlen_im;
                let nw_im = w_re * wlen_im + w_im * wlen_re;
                w_re = nw_re;
                w_im = nw_im;
            }
            base += len;
        }
        len <<= 1;
    }
}

/// Vorbis I §4.3.6 `N`-point Inverse MDCT from `N/2` spectral coefficients `spec` into `out` (`len == N`).
pub fn imdct_vorbis(spec: &[f32], out: &mut [f32]) {
    let n = out.len();
    let m = n / 2;
    let q = n / 4;
    debug_assert_eq!(spec.len(), m);
    debug_assert!(n >= 16 && n.is_power_of_two());

    let mut re = vec![0.0f32; q];
    let mut im = vec![0.0f32; q];
    let scale_ang = core::f64::consts::PI / (2.0 * (n as f64));
    let mp1 = (m + 1) as f64;

    for idx in 0..q {
        let a = spec[2 * idx];
        let b = spec[m - 1 - 2 * idx];
        let theta = scale_ang * mp1 * ((4 * idx + 1) as f64);
        let (s, c) = sin_cos_f64_to_f32(theta);
        // `(a - i*b) * (c + i*s) = (a*c + b*s) + i*(a*s - b*c)`
        re[idx] = a * c + b * s;
        im[idx] = a * s - b * c;
    }

    radix2_ifft_unnormalized(&mut re, &mut im);

    let post_step = 2.0 * core::f64::consts::PI / (n as f64);
    for r in 0..q {
        let phi = post_step * (r as f64);
        let (s, c) = sin_cos_f64_to_f32(phi);
        let w_re = re[r] * c - im[r] * s;
        let w_im = re[r] * s + im[r] * c;

        out[2 * r] = w_re;
        out[m - 1 - 2 * r] = -w_re;
        out[m + 2 * r] = -w_im;
        out[n - 1 - 2 * r] = -w_im;
    }
}

/// Forward MDCT (`N` windowed samples -> `N/2` spectral coefficients, satisfying `IMDCT(MDCT(w*x))` TDAC).
pub fn mdct_forward_reference(samples: &[f32], out: &mut [f32]) {
    let n = samples.len();
    let m = n / 2;
    let scale = 2.0 / (n as f32);
    let ang_base = PI / (2.0 * (n as f32));
    for k in 0..m {
        let kf = (2 * k + 1) as f32;
        let mut sum = 0.0f32;
        for (i, &s) in samples.iter().enumerate() {
            let nf = (2 * i + 1 + m) as f32;
            sum += s * cos_f32(ang_base * nf * kf);
        }
        out[k] = sum * scale;
    }
}

pub fn build_vorbis_half_window(half_n: usize) -> Vec<f32> {
    let mut w = Vec::with_capacity(half_n);
    for i in 0..half_n {
        let s = sin_f32(((i as f32) + 0.5) / (half_n as f32) * FRAC_PI_2);
        w.push(sin_f32(FRAC_PI_2 * s * s));
    }
    w
}

// ============================================================================
// Codec Setup & DSP Synthesis State
// ============================================================================

#[derive(Clone, Debug)]
pub struct VorbisSetup {
    pub channels: usize,
    pub rate: u32,
    pub bitrate_upper: i32,
    pub bitrate_nominal: i32,
    pub bitrate_lower: i32,
    pub blocksize: [usize; 2],
    pub half_window: [Vec<f32>; 2],
    pub header_stage: u8, // 0=empty, 1=got id, 2=got comment, 3=ready
    pub codebooks: Vec<Codebook>,
    pub floors: Vec<FloorConfig>,
    pub residues: Vec<ResidueConfig>,
    pub mappings: Vec<MappingConfig>,
    pub modes: Vec<ModeConfig>,
}

impl VorbisSetup {
    pub fn parse_id_header(pkt: &[u8]) -> Result<Self, i32> {
        if pkt.len() < 30 || pkt[0] != 1 || &pkt[1..7] != b"vorbis" {
            return Err(OV_ENOTVORBIS);
        }
        let ver = u32::from_le_bytes([pkt[7], pkt[8], pkt[9], pkt[10]]);
        if ver != 0 {
            return Err(OV_EVERSION);
        }
        let channels = pkt[11] as usize;
        let rate = u32::from_le_bytes([pkt[12], pkt[13], pkt[14], pkt[15]]);
        if !(1..=8).contains(&channels) || rate == 0 {
            return Err(OV_EBADHEADER);
        }
        let bitrate_upper = i32::from_le_bytes([pkt[16], pkt[17], pkt[18], pkt[19]]);
        let bitrate_nominal = i32::from_le_bytes([pkt[20], pkt[21], pkt[22], pkt[23]]);
        let bitrate_lower = i32::from_le_bytes([pkt[24], pkt[25], pkt[26], pkt[27]]);
        let bs_byte = pkt[28];
        let bs0 = 1usize << (bs_byte & 0x0F);
        let bs1 = 1usize << (bs_byte >> 4);
        if bs0 < 64 || bs1 > 8192 || bs0 > bs1 || (pkt[29] & 1) == 0 {
            return Err(OV_EBADHEADER);
        }
        Ok(Self {
            channels,
            rate,
            bitrate_upper,
            bitrate_nominal,
            bitrate_lower,
            blocksize: [bs0, bs1],
            half_window: [
                build_vorbis_half_window(bs0 / 2),
                build_vorbis_half_window(bs1 / 2),
            ],
            header_stage: 1,
            codebooks: Vec::new(),
            floors: Vec::new(),
            residues: Vec::new(),
            mappings: Vec::new(),
            modes: Vec::new(),
        })
    }

    pub fn parse_comment_header(pkt: &[u8]) -> Result<(String, Vec<String>), i32> {
        if pkt.len() < 16 || pkt[0] != 3 || &pkt[1..7] != b"vorbis" {
            return Err(OV_EBADHEADER);
        }
        let mut r = LsbReader::new(&pkt[7..]);
        let vlen = r.read_bits(32).ok_or(OV_EBADHEADER)? as usize;
        if vlen > pkt.len() {
            return Err(OV_EBADHEADER);
        }
        let mut vbytes = vec![0u8; vlen];
        r.read_bytes(&mut vbytes).ok_or(OV_EBADHEADER)?;
        let vendor = String::from_utf8(vbytes).unwrap_or_default();

        let count = r.read_bits(32).ok_or(OV_EBADHEADER)? as usize;
        if count > 4096 {
            return Err(OV_EBADHEADER);
        }
        let mut comments = Vec::with_capacity(count);
        for _ in 0..count {
            let clen = r.read_bits(32).ok_or(OV_EBADHEADER)? as usize;
            if clen > pkt.len() {
                return Err(OV_EBADHEADER);
            }
            let mut cbytes = vec![0u8; clen];
            r.read_bytes(&mut cbytes).ok_or(OV_EBADHEADER)?;
            comments.push(String::from_utf8(cbytes).unwrap_or_default());
        }
        if !r.read_bool().ok_or(OV_EBADHEADER)? {
            return Err(OV_EBADHEADER);
        }
        Ok((vendor, comments))
    }

    pub fn parse_setup_header(&mut self, pkt: &[u8]) -> Result<(), i32> {
        if pkt.len() < 8 || pkt[0] != 5 || &pkt[1..7] != b"vorbis" {
            return Err(OV_EBADHEADER);
        }
        let mut r = LsbReader::new(&pkt[7..]);

        // 1. Codebooks
        let book_count = (r.read_bits(8).ok_or(OV_EBADHEADER)? as usize) + 1;
        self.codebooks.clear();
        self.codebooks.reserve(book_count);
        for _ in 0..book_count {
            self.codebooks.push(Codebook::parse(&mut r)?);
        }

        // 2. Time domain transforms (must all be 0 in Vorbis I)
        let time_count = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        for _ in 0..time_count {
            if r.read_bits(16) != Some(0) {
                return Err(OV_EBADHEADER);
            }
        }

        // 3. Floors
        let floor_count = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        self.floors.clear();
        for _ in 0..floor_count {
            self.floors.push(FloorConfig::parse(&mut r, book_count)?);
        }

        // 4. Residues
        let res_count = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        self.residues.clear();
        for _ in 0..res_count {
            self.residues.push(ResidueConfig::parse(&mut r, book_count)?);
        }

        // 5. Mappings
        let map_count = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        self.mappings.clear();
        for _ in 0..map_count {
            if r.read_bits(16) != Some(0) {
                return Err(OV_EBADHEADER);
            }
            let submaps = if r.read_bool().ok_or(OV_EBADHEADER)? {
                (r.read_bits(4).ok_or(OV_EBADHEADER)? as usize) + 1
            } else {
                1
            };
            let mut coupling = Vec::new();
            if r.read_bool().ok_or(OV_EBADHEADER)? {
                let csteps = (r.read_bits(8).ok_or(OV_EBADHEADER)? as usize) + 1;
                let ch_bits = vorbis_ilog((self.channels as i32) - 1);
                for _ in 0..csteps {
                    let mag = r.read_bits(ch_bits).ok_or(OV_EBADHEADER)? as usize;
                    let ang = r.read_bits(ch_bits).ok_or(OV_EBADHEADER)? as usize;
                    if mag == ang || mag >= self.channels || ang >= self.channels {
                        return Err(OV_EBADHEADER);
                    }
                    coupling.push((mag, ang));
                }
            }
            if r.read_bits(2) != Some(0) {
                return Err(OV_EBADHEADER);
            }
            let mut mux = vec![0usize; self.channels];
            if submaps > 1 {
                for slot in &mut mux {
                    let mv = r.read_bits(4).ok_or(OV_EBADHEADER)? as usize;
                    if mv >= submaps {
                        return Err(OV_EBADHEADER);
                    }
                    *slot = mv;
                }
            }
            let mut submap_floor = Vec::with_capacity(submaps);
            let mut submap_residue = Vec::with_capacity(submaps);
            for _ in 0..submaps {
                let _unused_time = r.read_bits(8).ok_or(OV_EBADHEADER)?;
                let fl = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                let rs = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
                if fl >= self.floors.len() || rs >= self.residues.len() {
                    return Err(OV_EBADHEADER);
                }
                submap_floor.push(fl);
                submap_residue.push(rs);
            }
            self.mappings.push(MappingConfig {
                coupling,
                mux,
                submap_floor,
                submap_residue,
            });
        }

        // 6. Modes + framing bit
        let mode_count = (r.read_bits(6).ok_or(OV_EBADHEADER)? as usize) + 1;
        self.modes.clear();
        for _ in 0..mode_count {
            let blockflag = r.read_bool().ok_or(OV_EBADHEADER)?;
            let wtype = r.read_bits(16).ok_or(OV_EBADHEADER)?;
            let ttype = r.read_bits(16).ok_or(OV_EBADHEADER)?;
            let mapping = r.read_bits(8).ok_or(OV_EBADHEADER)? as usize;
            if wtype != 0 || ttype != 0 || mapping >= self.mappings.len() {
                return Err(OV_EBADHEADER);
            }
            self.modes.push(ModeConfig { blockflag, mapping });
        }
        if !r.read_bool().ok_or(OV_EBADHEADER)? {
            return Err(OV_EBADHEADER);
        }
        self.header_stage = 3;
        Ok(())
    }

    pub fn decode_audio_packet(&self, pkt: &[u8]) -> Result<(usize, Vec<Vec<f32>>), i32> {
        if self.header_stage < 3 || pkt.is_empty() {
            return Err(OV_EINVAL);
        }
        let mut r = LsbReader::new(pkt);
        if r.read_bit() != Some(0) {
            return Err(OV_ENOTAUDIO);
        }
        let mode_bits = vorbis_ilog((self.modes.len() as i32) - 1);
        let mode_idx = r.read_bits(mode_bits).ok_or(OV_EBADPACKET)? as usize;
        let mode = *self.modes.get(mode_idx).ok_or(OV_EBADPACKET)?;
        let w_idx = usize::from(mode.blockflag);
        let n = self.blocksize[w_idx];
        let half_n = n / 2;

        let mut prev_w_flag = false;
        let mut _next_w_flag = false;
        if mode.blockflag {
            prev_w_flag = r.read_bool().ok_or(OV_EBADPACKET)?;
            _next_w_flag = r.read_bool().ok_or(OV_EBADPACKET)?;
        }

        let map = &self.mappings[mode.mapping];
        let mut floor_curves = vec![vec![0.0f32; half_n]; self.channels];
        let mut no_residue = vec![true; self.channels];

        for ch in 0..self.channels {
            let sub = map.mux[ch];
            let fl_cfg = &self.floors[map.submap_floor[sub]];
            let active = decode_floor(
                fl_cfg,
                &self.codebooks,
                &mut r,
                half_n,
                &mut floor_curves[ch],
            )
            .ok_or(OV_EBADPACKET)?;
            no_residue[ch] = !active;
        }

        // Nonzero vector propagation across coupled magnitude/angle channels (§4.3.3)
        for &(mag, ang) in &map.coupling {
            if !no_residue[mag] || !no_residue[ang] {
                no_residue[mag] = false;
                no_residue[ang] = false;
            }
        }

        // Residue decode per submap
        let mut residues = vec![vec![0.0f32; half_n]; self.channels];
        for sub in 0..map.submap_floor.len() {
            let mut sub_vecs = Vec::new();
            let mut sub_dnd = Vec::new();
            let mut ch_indices = Vec::new();
            for ch in 0..self.channels {
                if map.mux[ch] == sub {
                    ch_indices.push(ch);
                    sub_vecs.push(core::mem::take(&mut residues[ch]));
                    sub_dnd.push(no_residue[ch]);
                }
            }
            let res_cfg = &self.residues[map.submap_residue[sub]];
            res_cfg.decode(&self.codebooks, &mut r, &mut sub_vecs, &sub_dnd, half_n);
            for (slot_i, ch) in ch_indices.into_iter().enumerate() {
                residues[ch] = core::mem::take(&mut sub_vecs[slot_i]);
            }
        }

        // Inverse square-polar channel coupling (§4.3.4, reverse order)
        for &(mag, ang) in map.coupling.iter().rev() {
            for k in 0..half_n {
                let m_val = residues[mag][k];
                let a_val = residues[ang][k];
                let (new_m, new_a) = if m_val > 0.0 {
                    if a_val > 0.0 {
                        (m_val, m_val - a_val)
                    } else {
                        (m_val + a_val, m_val)
                    }
                } else if a_val > 0.0 {
                    (m_val, m_val + a_val)
                } else {
                    (m_val - a_val, m_val)
                };
                residues[mag][k] = new_m;
                residues[ang][k] = new_a;
            }
        }

        // Dot product `floor * residue` -> IMDCT -> Vorbis windowing
        let win_w = usize::from(mode.blockflag && prev_w_flag);
        let _ = win_w;
        let mut time_blocks = vec![vec![0.0f32; n]; self.channels];
        for ch in 0..self.channels {
            for k in 0..half_n {
                residues[ch][k] *= floor_curves[ch][k];
            }
            imdct_vorbis(&residues[ch], &mut time_blocks[ch]);
        }

        Ok((w_idx, time_blocks))
    }
}

pub struct SynthesisDsp {
    pub setup: VorbisSetup,
    prev_w_idx: Option<usize>,
    prev_right: Vec<Vec<f32>>,
    pub pcm_out: Vec<Vec<f32>>,
    pub pcm_read_pos: usize,
}

impl SynthesisDsp {
    pub fn new(setup: VorbisSetup) -> Self {
        let ch = setup.channels;
        Self {
            setup,
            prev_w_idx: None,
            prev_right: vec![Vec::new(); ch],
            pcm_out: vec![Vec::new(); ch],
            pcm_read_pos: 0,
        }
    }

    pub fn restart(&mut self) {
        self.prev_w_idx = None;
        for v in &mut self.prev_right {
            v.clear();
        }
        for v in &mut self.pcm_out {
            v.clear();
        }
        self.pcm_read_pos = 0;
    }

    pub fn blockin(&mut self, w_idx: usize, mut block: Vec<Vec<f32>>) {
        let n = self.setup.blocksize[w_idx];
        let half_n = n / 2;
        let ch_count = self.setup.channels;

        // Compact already-consumed PCM samples
        if self.pcm_read_pos > 0 {
            for ch in 0..ch_count {
                if self.pcm_read_pos >= self.pcm_out[ch].len() {
                    self.pcm_out[ch].clear();
                } else {
                    self.pcm_out[ch].drain(..self.pcm_read_pos);
                }
            }
            self.pcm_read_pos = 0;
        }

        if let Some(prev_w) = self.prev_w_idx {
            let prev_n = self.setup.blocksize[prev_w];
            let prev_half = prev_n / 2;
            let overlap_w = prev_w.min(w_idx);
            let overlap_half = self.setup.blocksize[overlap_w] / 2;
            let win = &self.setup.half_window[overlap_w];

            // Overlap geometry per Vorbis I §1.3.2.3 (handles equal, long->short, and short->long transitions!)
            let prev_lead = (prev_half - overlap_half) / 2;
            let cur_lead = (half_n - overlap_half) / 2;

            for ch in 0..ch_count {
                // Unwindowed flat segment from previous right half (when `prev` was long and `cur` is short)
                for k in 0..prev_lead {
                    self.pcm_out[ch].push(self.prev_right[ch][k]);
                }
                // Windowed overlap-add region of length `overlap_half`
                for k in 0..overlap_half {
                    let w_prev = win[overlap_half - 1 - k];
                    let w_cur = win[k];
                    let sample = self.prev_right[ch][prev_lead + k] * w_prev
                        + block[ch][cur_lead + k] * w_cur;
                    self.pcm_out[ch].push(sample);
                }
                // Unwindowed flat segment in current left half (when `prev` was short and `cur` is long)
                for k in (cur_lead + overlap_half)..half_n {
                    self.pcm_out[ch].push(block[ch][k]);
                }
            }
        }

        // Save current right half `[half_n .. n]` for the next block's overlap-add
        for ch in 0..ch_count {
            self.prev_right[ch].clear();
            self.prev_right[ch].extend_from_slice(&block[ch][half_n..n]);
            block[ch].clear();
        }
        self.prev_w_idx = Some(w_idx);
    }

    pub fn available_samples(&self) -> usize {
        self.pcm_out
            .first()
            .map_or(0, |v| v.len().saturating_sub(self.pcm_read_pos))
    }

    pub fn consume(&mut self, samples: usize) {
        let avail = self.available_samples();
        self.pcm_read_pos += samples.min(avail);
    }
}

// ============================================================================
// Pure Safe Vorbis I Test Bitstream Generator (for Host & QEMU Guest Verification)
// ============================================================================

struct LsbWriter {
    bytes: Vec<u8>,
    bit_pos: usize,
}

impl LsbWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            bit_pos: 0,
        }
    }

    fn write_bits(&mut self, val: u32, count: u32) {
        for k in 0..count {
            let byte_idx = self.bit_pos >> 3;
            if byte_idx >= self.bytes.len() {
                self.bytes.push(0);
            }
            if ((val >> k) & 1) != 0 {
                self.bytes[byte_idx] |= 1u8 << (self.bit_pos & 7);
            }
            self.bit_pos += 1;
        }
    }

    fn write_bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.write_bits(b as u32, 8);
        }
    }

    fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Pack a small integer mantissa & power-of-two exponent into Vorbis `float32_unpack` format (`mant * 2^(exp)`).
fn float32_pack_simple(mantissa: u32, exp_pow2: i32, negative: bool) -> u32 {
    let sign_bit = if negative { 0x8000_0000 } else { 0 };
    let biased = ((exp_pow2 + 788) as u32) & 0x3FF;
    sign_bit | (biased << 21) | (mantissa & 0x001F_FFFF)
}

/// Build the 3 Vorbis I header packets + `num_blocks` 256-sample mono 440 Hz audio packets (`rate = 16000`).
/// Caller can mux these packets through `ogg_stream_packetin`/`ogg_stream_flush` into a standard `.ogg` stream!
pub fn generate_vorbis_test_packets(num_blocks: usize) -> Vec<(Vec<u8>, i64, bool)> {
    const RATE: u32 = 16_000;
    const N: usize = 256;
    const HALF_N: usize = N / 2; // 128

    let mut pkts = Vec::with_capacity(3 + num_blocks);

    // 1. Identification header (`0x01 + "vorbis"`)
    let mut id = Vec::with_capacity(30);
    id.push(1);
    id.extend_from_slice(b"vorbis");
    id.extend_from_slice(&0u32.to_le_bytes()); // vorbis_version = 0
    id.push(1); // 1 channel (mono)
    id.extend_from_slice(&RATE.to_le_bytes());
    id.extend_from_slice(&0i32.to_le_bytes());
    id.extend_from_slice(&64_000i32.to_le_bytes());
    id.extend_from_slice(&0i32.to_le_bytes());
    id.push(0x88); // blocksize_0 = 2^8 = 256, blocksize_1 = 2^8 = 256
    id.push(1); // framing_flag = 1
    pkts.push((id, 0, false));

    // 2. Comment header (`0x03 + "vorbis"`)
    let mut cw = LsbWriter::new();
    cw.write_bits(3, 8);
    cw.write_bytes(b"vorbis");
    let vendor = b"MIND Core ports/libvorbis 1.3.7";
    cw.write_bits(vendor.len() as u32, 32);
    cw.write_bytes(vendor);
    cw.write_bits(2, 32); // 2 user comments
    for tag in [&b"TITLE=MIND Core 440Hz Tone"[..], &b"ARTIST=MIND-DEV"[..]] {
        cw.write_bits(tag.len() as u32, 32);
        cw.write_bytes(tag);
    }
    cw.write_bits(1, 1); // framing bit
    pkts.push((cw.finish(), 0, false));

    // 3. Setup header (`0x05 + "vorbis"`)
    // Book 0: 1-entry scalar classbook (length=1, dim=1, lookup=0)
    // Book 1: 16-entry 1D uniform VQ codebook (all lengths=4 -> exact 4-bit codeword per bin!,
    //         min=-0.75, delta=0.10 -> values `-0.75, -0.65, ..., +0.75`)
    let mut sw = LsbWriter::new();
    sw.write_bits(5, 8);
    sw.write_bytes(b"vorbis");
    sw.write_bits(1, 8); // 2 codebooks (`book_count - 1 = 1`)

    // Book 0:
    sw.write_bits(0x564342, 24);
    sw.write_bits(1, 16); // dim = 1
    sw.write_bits(1, 24); // entries = 1
    sw.write_bits(0, 1); // unordered
    sw.write_bits(0, 1); // non-sparse
    sw.write_bits(0, 5); // length = 1
    sw.write_bits(0, 4); // lookup_type = 0

    // Book 1:
    sw.write_bits(0x564342, 24);
    sw.write_bits(1, 16); // dim = 1
    sw.write_bits(16, 24); // entries = 16
    sw.write_bits(0, 1); // unordered
    sw.write_bits(0, 1); // non-sparse
    for _ in 0..16 {
        sw.write_bits(3, 5); // length = 4 (`3 + 1`)
    }
    sw.write_bits(1, 4); // lookup_type = 1 (lattice 1D VQ, `lookup1_values(16, 1) = 16`)
    // min_val = -0.75 (`-3 * 2^-2`), delta_val = +0.125 (`1 * 2^-3`) -> range `[-0.75 .. +1.125]`
    sw.write_bits(float32_pack_simple(3, -2, true), 32);
    sw.write_bits(float32_pack_simple(1, -3, false), 32);
    sw.write_bits(3, 4); // value_bits = 4 (`3 + 1`)
    sw.write_bits(0, 1); // sequence_p = 0
    for m in 0..16u32 {
        sw.write_bits(m, 4);
    }

    // Time domain transforms: 1 entry = 0
    sw.write_bits(0, 6);
    sw.write_bits(0, 16);

    // Floors: 1 Floor Type 1 with `partitions = 0` (flat 0 dB = 1.0 unity gain when `Y0=255, Y1=255, mult=1`!)
    sw.write_bits(0, 6); // floor_count - 1 = 0
    sw.write_bits(1, 16); // floor type = 1
    sw.write_bits(0, 5); // partitions = 0 -> max_class = 0 (reads 1 class description)
    sw.write_bits(0, 3); // class 0 dim = 1
    sw.write_bits(0, 2); // class 0 subclasses = 0
    sw.write_bits(0, 8); // subclass_books[0] = -1 (`0 - 1`)
    sw.write_bits(0, 2); // multiplier = 1 (`0 + 1` -> range 256, `FLOOR1_INVERSE_DB_TABLE[255] == 1.0`!)
    sw.write_bits(7, 4); // rangebits = 7 (`1 << 7 = 128 == HALF_N`)

    // Residues: 1 Residue Type 1 covering bins `0..16` (contains 440 Hz bin `440 * 256 / 16000 = 7`!),
    //           `partition_size = 16`, `classifications = 1`, `classbook = 0`, `cascade[0] = 1 -> book 1`
    sw.write_bits(0, 6); // residue_count - 1 = 0
    sw.write_bits(1, 16); // residue_type = 1
    sw.write_bits(0, 24); // begin = 0
    sw.write_bits(16, 24); // end = 16
    sw.write_bits(15, 24); // partition_size - 1 = 15 (`partition_size = 16`)
    sw.write_bits(0, 6); // classifications - 1 = 0 (`1`)
    sw.write_bits(0, 8); // classbook = 0
    sw.write_bits(1, 3); // cascade[0] low = 1
    sw.write_bits(0, 1); // cascade[0] no high bits
    sw.write_bits(1, 8); // books[0][0] = 1

    // Mappings: 1 Mapping Type 0 (1 submap -> floor 0, residue 0)
    sw.write_bits(0, 6);
    sw.write_bits(0, 16); // mapping type 0
    sw.write_bits(0, 1); // 1 submap
    sw.write_bits(0, 1); // no channel coupling
    sw.write_bits(0, 2); // reserved = 0
    sw.write_bits(0, 8); // time = 0
    sw.write_bits(0, 8); // floor = 0
    sw.write_bits(0, 8); // residue = 0

    // Modes: 1 Mode (`blockflag = 0`, `mapping = 0`) + framing bit = 1
    sw.write_bits(0, 6);
    sw.write_bits(0, 1); // blockflag = 0
    sw.write_bits(0, 16); // windowtype = 0
    sw.write_bits(0, 16); // transformtype = 0
    sw.write_bits(0, 8); // mapping = 0
    sw.write_bits(1, 1); // framing_flag = 1
    pkts.push((sw.finish(), 0, false));

    // 4. Audio packets: window each `N = 256` hop (`HALF_N = 128`) of a 0.5-amplitude 440 Hz sine wave,
    //    compute its forward MDCT, and quantize bins `0..16` into Book 1 (`val = -0.75 + idx * 0.125`)!
    //    Note: canonical 4-bit codeword for entry `idx` (`0..16`) in an all-length-4 Vorbis codebook is `idx` MSB-first!
    let half_win = build_vorbis_half_window(HALF_N);
    let mut full_win = vec![0.0f32; N];
    for i in 0..HALF_N {
        full_win[i] = half_win[i];
        full_win[N - 1 - i] = half_win[i];
    }

    let mut granule: i64 = 0;
    for blk in 0..num_blocks {
        let start_sample = blk * HALF_N;
        let mut frame = vec![0.0f32; N];
        for i in 0..N {
            let t = ((start_sample + i) as f32) / (RATE as f32);
            frame[i] = 0.55 * sin_f32(2.0 * PI * 440.0 * t) * full_win[i];
        }
        let mut spec = vec![0.0f32; HALF_N];
        mdct_forward_reference(&frame, &mut spec);

        let mut aw = LsbWriter::new();
        aw.write_bits(0, 1); // audio packet marker bit = 0 (`ilog(1-1)=0` mode bits!)
        // Floor 1: `nonzero = 1`, `Y[0] = 255` (8 bits), `Y[1] = 255` (8 bits) -> flat unity gain 1.0
        aw.write_bits(1, 1);
        aw.write_bits(255, 8);
        aw.write_bits(255, 8);
        // Residue 1: classbook 0 single-entry consumes 1 bit (`0`), then 16 4-bit MSB-first codewords from Book 1
        aw.write_bits(0, 1);
        for k in 0..16 {
            let q = (((spec[k] + 0.75) / 0.125) + 0.5).clamp(0.0, 15.0) as u32;
            // Vorbis trie walks MSB-first: write bits `(q >> 3)&1`, `(q >> 2)&1`, `(q >> 1)&1`, `q&1`
            for shift in (0..4).rev() {
                aw.write_bits((q >> shift) & 1, 1);
            }
        }
        if blk > 0 {
            granule += HALF_N as i64;
        }
        let is_last = blk + 1 == num_blocks;
        pkts.push((aw.finish(), granule, is_last));
    }
    pkts
}
