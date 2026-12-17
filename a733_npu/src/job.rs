// The A733 NPU's jobs: k x k convolutions with bias, per-tensor uint8, planar tensors, as Mesa's etnaviv builds them (178-DRV-0155).
// Ported from Mesa main 5ebfd870b9c3fd5b1abe573ad9e7e99df1d08346 (MIT): etnaviv_ml_nn.c's NN descriptor and
// etnaviv_ml_nn_v8.c's tiling and coefficient stream; the command words from etnaviv_ml.c, state.xml.h and vipcore. See THIRD_PARTY.md.
// One change for this core: its y strides are channel distances in bytes (`Core::y_strides_in_bytes`, 178-DRV-0154).

/// The core's numbers Mesa's hwdb row `vip9000nano-di+` (customer 0x1000003b) gives, and how it reads the descriptor's
/// y strides: Mesa writes rows per plane; the A733's core took them as the distance between channels in bytes on the
/// fourth and fifth board runs (2026-12-16, 178-DRV-0154), so its descriptor carries whole planes there.
#[derive(Clone, Copy, Debug)]
pub struct Core { pub nn_cores: u32, pub input_depth: u32, pub accum_depth: u32, pub sram: u32, pub float_post_mult: bool, pub y_strides_in_bytes: bool }
pub const A733: Core = Core { nn_cores: 8, input_depth: 9, accum_depth: 32, sram: 0x80000, float_post_mult: true, y_strides_in_bytes: true };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quant { pub scale: f32, pub zero: u8 }

/// One convolution as the NN core runs it, stride 1: `weights[((oc * in_ch + ic) * kernel + ky) * kernel + kx]`, tensors
/// planar (x fastest, then y, then channel). `pad` keeps the size ("same", odd kernels from 3); without it the output
/// is `kernel - 1` smaller. `relu` clamps below the output zero point. `tiling_stride` is 2 for the job a stride-2
/// convolution becomes (`lower_stride2`), which Mesa tiles for its stride. `depthwise`: each output channel convolves its
/// own input channel (in_ch == out_ch), `weights[(oc * kernel + ky) * kernel + kx]`.
#[derive(Clone, Copy, Debug)]
pub struct Conv<'a> {
    pub width: u32, pub height: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub pad: bool, pub relu: bool, pub tiling_stride: u32, pub depthwise: bool,
    /// Fully connected (Mesa's etna_ml_lower_fully_connected): `width` inputs (height 1, one channel) to `out_ch`
    /// outputs, `weights[oc * width + i]`; the descriptor views the inputs as at most 15 x 15 x c, as Mesa does.
    pub fc: bool,
    pub input: Quant, pub weight: Quant, pub output: Quant, pub weights: &'a [u8], pub bias: &'a [i32],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Shape, Weights, Bias, Scale, Room, Address }

impl Conv<'_> {
    /// What this builder takes: the shapes it was checked on, scales Mesa's float post-multiplier can carry.
    pub fn check(&self) -> Result<(), Refused> {
        if !(1..=64).contains(&self.in_ch) || !(1..=64).contains(&self.out_ch) || (!self.fc && !(1..=64).contains(&self.width)) || !(1..=64).contains(&self.height) { return Err(Refused::Shape); }
        // Kernels up to 7 (the descriptor's 4-bit sizes); "same" padding for 3 and 5, as Mesa offsets them; Mesa turns a 1x1 kernel on
        // one input channel into 2x2, which this builder does not.
        if self.fc && (self.height != 1 || self.in_ch != 1 || self.depthwise || self.pad || self.width < 2 || self.width > 8191) { return Err(Refused::Shape); }
        if !self.fc && (!(1..=7).contains(&self.kernel) || self.kernel > self.width || self.kernel > self.height || (self.pad && self.kernel != 3 && self.kernel != 5)
            || (self.kernel == 1 && self.in_ch == 1) || !(1..=2).contains(&self.tiling_stride) ) { return Err(Refused::Shape); }
        if self.depthwise && self.in_ch != self.out_ch { return Err(Refused::Shape); }
        if self.weights.len() != (self.out_ch * self.kernel_size()) as usize { return Err(Refused::Weights); }
        if self.bias.len() != self.out_ch as usize { return Err(Refused::Bias); }
        let s = self.conv_scale();
        if !(s.is_finite() && s > 0.0 && s < 1.0) || [self.input, self.weight, self.output].iter().any(|q| !(q.scale.is_finite() && q.scale > 0.0)) { return Err(Refused::Scale); }
        Ok(())
    }
    /// Mesa's float arithmetic: (input scale x weight scale) / output scale, in f32.
    pub fn conv_scale(&self) -> f32 { (self.input.scale * self.weight.scale) / self.output.scale }
    pub fn tensor_bytes(&self, channels: u32) -> usize { (self.width * self.height * channels) as usize }
    /// Weights per output channel: a depthwise kernel reads one input channel.
    pub fn kernel_size(&self) -> u32 { if self.fc { self.width } else { (if self.depthwise { 1 } else { self.in_ch }) * self.kernel * self.kernel } }
    /// The kernel's width and height as Mesa's operation has them (a fully connected one is `width` x 1).
    fn kernel_wh(&self) -> (u32, u32) { if self.fc { (self.width, 1) } else { (self.kernel, self.kernel) } }
    pub fn out_width(&self) -> u32 { if self.fc { 1 } else if self.pad { self.width } else { self.width + 1 - self.kernel } }
    pub fn out_height(&self) -> u32 { if self.fc { 1 } else if self.pad { self.height } else { self.height + 1 - self.kernel } }
    pub fn out_bytes(&self) -> usize { (self.out_width() * self.out_height() * self.out_ch) as usize }
    /// A 1x1 convolution of a `width` x `height` image.
    pub fn pointwise<'a>(width: u32, height: u32, in_ch: u32, out_ch: u32, q: [Quant; 3], weights: &'a [u8], bias: &'a [i32]) -> Conv<'a> {
        Conv { width, height, in_ch, out_ch, kernel: 1, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: false, input: q[0], weight: q[1], output: q[2], weights, bias }
    }
}

fn div_up(a: u32, b: u32) -> u32 { a.div_ceil(b) }
fn align(v: u32, a: u32) -> u32 { div_up(v, a) * a }
fn log2(v: u32) -> u32 { if v == 0 { 0 } else { 31 - v.leading_zeros() } }

/// etna_ml_calculate_tiling_v8 (calc_interleave_mode, calc_superblocks): tile width, tile height, superblocks.
pub fn tiling(core: &Core, c: &Conv) -> (u32, u32, u32) {
    const MAX_TILE_WIDTH: u32 = 64;
    let (output_width, output_height) = (c.out_height(), c.out_width()); // Mesa's operation width is TFLite's H
    let (kw, k) = c.kernel_wh(); // Mesa's weight_width and weight_height
    let tile_width = div_up(output_width, div_up(output_width, 64));
    let interleave = {
        let wh = k;
        if wh - 1 + tile_width > (MAX_TILE_WIDTH + 8) / 2 { 1 } else {
            let mode = if tile_width <= MAX_TILE_WIDTH / 2 { if MAX_TILE_WIDTH / 4 < tile_width { 2 } else { 4 } } else { 1 };
            if wh - 1 + tile_width > (MAX_TILE_WIDTH + 8) / 4 { if mode >= 2 { 2 } else if tile_width <= MAX_TILE_WIDTH / 2 { if MAX_TILE_WIDTH / 4 < tile_width { 2 } else { 4 } } else { 1 } }
            else if mode >= 4 { 4 } else if tile_width <= MAX_TILE_WIDTH / 2 { if MAX_TILE_WIDTH / 4 < tile_width { 2 } else { 4 } } else { 1 }
        }
    };
    let mut tile_height = (core.input_depth * interleave + 1).saturating_sub(k).min(interleave * core.accum_depth).min(output_height).min(4);
    if c.tiling_stride > 1 && tile_height % 2 > 0 { tile_height -= 1; }
    let tile_height = tile_height.max(1);
    let kernels = div_up(c.out_ch, core.nn_cores);
    let per_tile = if kw == 1 { core.accum_depth / div_up(tile_height, interleave) } else {
        let tile_size = div_up(div_up(tile_height * tile_width, c.tiling_stride), 64);
        core.accum_depth / (tile_size * c.tiling_stride)
    };
    let tiles = per_tile.min(core.accum_depth * 6 / 9).min(kernels).min(127);
    let kernels_per_core = div_up(c.out_ch, core.nn_cores * tiles);
    let num_kernels = div_up(c.out_ch, kernels_per_core * core.nn_cores);
    (tile_width, tile_height, div_up(div_up(c.out_ch, core.nn_cores), num_kernels))
}

// Mesa's bit writer: little-endian 32-bit words, values appended from the low bit.
struct Bits<'a> { out: &'a mut [u8], word: usize, buffer: u64, held: u32 }
impl Bits<'_> {
    fn put(&mut self, value: u32, size: u32) -> Result<(), Refused> {
        if size == 0 { return Ok(()); }
        self.buffer |= (value as u64) << self.held;
        self.held += size;
        if self.held >= 32 {
            let at = self.word * 4;
            self.out.get_mut(at..at + 4).ok_or(Refused::Room)?.copy_from_slice(&(self.buffer as u32).to_le_bytes());
            self.word += 1; self.buffer >>= 32; self.held -= 32;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Code { part0: u8, part1: u8, part2: u16, len: u8 }

fn huffman(sym: u8, value: u16, bits: u8) -> Code {
    let c = |part0, part1, part2, len| Code { part0, part1, part2, len };
    match sym {
        0 => c(((value & 1) << 2) as u8, 0, value >> 1, bits.wrapping_sub(1)),
        1 => c(1 | ((value & 1) << 2) as u8, 0, value >> 1, bits.wrapping_sub(1)),
        2 => c(7, 0, value, bits),
        3 => c(3, 0, value, bits),
        4 => c(6, 0, value, bits),
        5 => c(2, 1 | ((value & 1) << 1) as u8, value >> 1, bits.wrapping_sub(1)),
        6 => c(2, 2, value, bits),
        7 => c(2, 0, value, bits),
        _ => Code::default(),
    }
}

// The v8 Huffman encoder in Mesa's non-ZRL mode (this core is not customer 0x99).
struct Encoder<'a> { map: [u8; 16], code: [Code; 6], read: usize, bits: Bits<'a>, start: usize }
impl Encoder<'_> {
    fn emit_pair(&mut self) -> Result<(), Refused> {
        let i = (self.read - 2) % 6;
        let (a, b) = (self.code[i], self.code[i + 1]);
        self.bits.put(a.part0 as u32, 3)?; self.bits.put(b.part0 as u32, 3)?;
        if self.read > 2 {
            let i = (self.read - 4) % 6; let (a, b) = (self.code[i], self.code[i + 1]);
            self.bits.put(a.part1 as u32, if a.part0 == 2 { 2 } else { 0 })?; self.bits.put(b.part1 as u32, if b.part0 == 2 { 2 } else { 0 })?;
        }
        if self.read > 4 {
            let i = (self.read - 6) % 6; let (a, b) = (self.code[i], self.code[i + 1]);
            self.bits.put(a.part2 as u32, a.len as u32)?; self.bits.put(b.part2 as u32, b.len as u32)?;
        }
        Ok(())
    }
    fn byte(&mut self, byte: u8) -> Result<(), Refused> {
        let sign = byte >> 7;
        let mut value = if sign != 0 { byte ^ 0xff } else { byte };
        let msb = log2(value as u32) as u8;
        let mut bits = if value != 0 { msb + 1 } else { 0 };
        value &= !(1u8 << msb);
        let mut sym = self.map[bits as usize];
        if bits == 0 { bits = 1; }
        if sym == 255 { sym = self.map[7]; value = byte; bits = 8; } else { value = (value << 1) | sign; }
        self.code[self.read % 6] = huffman(sym, value as u16, bits);
        self.read += 1;
        if self.read & 1 == 0 { self.emit_pair()?; }
        Ok(())
    }
    // One 16-bit value as the byte coder codes a byte: ones' complement magnitude (up to 15 bits, the leading 1 implied)
    // and sign, its bit length's symbol from the map; no verbatim form.
    fn value(&mut self, v: i16) -> Result<(), Refused> {
        let sign = (v < 0) as u16;
        let m = if v < 0 { !v as u16 } else { v as u16 };
        let msb = log2(m as u32) as u8;
        let mut bits = if m != 0 { msb + 1 } else { 0 };
        let sym = self.map[bits as usize];
        if sym == 255 { return Err(Refused::Weights); }
        if bits == 0 { bits = 1; }
        let payload = if m != 0 { m & !(1u16 << msb) } else { 0 };
        self.code[self.read % 6] = huffman(sym, (payload << 1) | sign, bits);
        self.read += 1;
        if self.read & 1 == 0 { self.emit_pair()?; }
        Ok(())
    }
    fn reset(&mut self) { self.start = self.bits.word; self.bits.buffer = 0; self.bits.held = 0; self.read = 0; self.code = [Code::default(); 6]; }
    // Remaining pairs and bits out, padded to 512 bits; the stream's length in bits before the padding.
    fn flush(&mut self) -> Result<u32, Refused> {
        let flush = (self.read & 1) as u8 + 4;
        if self.read & 1 != 0 { self.byte(0)?; }
        let code = Code { part0: (flush & 1) << 2, ..Code::default() };
        for _ in 0..2 { self.code[self.read % 6] = code; self.read += 1; self.code[self.read % 6] = code; self.read += 1; self.emit_pair()?; }
        let total = ((self.bits.word - self.start) * 32) as u32 + self.bits.held;
        let mut padding = if total % 512 > 0 { 512 - total % 512 } else { 0 };
        while padding > 0 { let n = padding.min(32); self.bits.put(0, n)?; padding -= n; }
        Ok(total)
    }
}

// Mesa's sorting network over bit lengths, by how often each occurs among the raw weights.
fn symbol_map(c: &Conv) -> [u8; 8] {
    let mut histogram = [0usize; 9];
    for &w in c.weights {
        let bits = if w == 0 { 0 } else { let v = if w >> 7 != 0 { w ^ 0xff } else { w }; log2(v as u32) as usize + 1 };
        histogram[bits] += 1;
    }
    let mut map = [0, 1, 2, 3, 4, 5, 6, 7];
    const NETWORK: [(usize, usize); 19] = [(0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7), (0, 1), (2, 3), (4, 5), (6, 7), (2, 4), (3, 5), (1, 4), (3, 6), (1, 2), (3, 4), (5, 6)];
    for (a, b) in NETWORK { if histogram[map[a] as usize] < histogram[map[b] as usize] { map.swap(a, b); } }
    map
}

pub const HEADER_BYTES: usize = 64;
/// Bytes Mesa reserves for the coefficients: header, two copies of each core's padded body, a tail.
pub fn coefficient_room(core: &Core, c: &Conv) -> usize {
    let cores = c.out_ch.min(core.nn_cores);
    (64 + cores * align(div_up(c.out_ch, cores) * (c.kernel_size() + 8), 64) * 2 + 64) as usize
}

/// etna_ml_create_coeffs_v8: header, one weight stream per core, then each channel's bias with the zero-point
/// correction. `out` must be zeroed and `coefficient_room` long; returns the bytes the SRAM cache takes.
pub fn coefficients(core: &Core, c: &Conv, out: &mut [u8]) -> Result<usize, Refused> {
    c.check()?;
    if out.len() < coefficient_room(core, c) { return Err(Refused::Room); }
    let symbols = symbol_map(c);
    let packed = symbols.iter().enumerate().fold(0u32, |acc, (i, &s)| acc | (s as u32) << (4 * i));
    out[0] = 1 << 4; // version 1
    out[20..24].copy_from_slice(&packed.to_le_bytes());
    let (header, body) = out.split_at_mut(HEADER_BYTES);
    let mut map = [255u8; 16];
    for (i, &s) in symbols.iter().enumerate() { map[s as usize] = i as u8; }
    let mut e = Encoder { map, code: [Code::default(); 6], read: 0, bits: Bits { out: body, word: 0, buffer: 0, held: 0 }, start: 0 };
    let cores = c.out_ch.min(core.nn_cores);
    let superblocks = tiling(core, c).2;
    let full = div_up(c.out_ch, core.nn_cores * superblocks);
    let mut first = [0u32; 64];
    for (s, slot) in first.iter_mut().enumerate().take(superblocks as usize) { *slot = s as u32 * full * cores; }
    let wz = c.weight.zero;
    for core_index in 0..cores {
        let kernels = c.out_ch / cores + u32::from(core_index < c.out_ch % cores);
        e.reset();
        e.byte(kernels as u8)?; e.byte((kernels >> 8) as u8)?;
        for s in 0..superblocks {
            let in_block = if s == superblocks - 1 {
                let remaining = c.out_ch - cores * (superblocks - 1) * full;
                remaining / cores + u32::from(core_index < remaining % cores)
            } else { full };
            // encode_superblock: blocks of 9 weights (a depthwise kernel whole, padded to 9), kernels in turn; a depthwise
            // core takes every nn_cores-th channel, from the last core's first.
            let kernel_size = c.kernel_size();
            let block_size = if c.depthwise { (c.kernel * c.kernel).max(9) } else { 9 };
            let blocks = div_up(kernel_size, block_size);
            let first_channel = if c.depthwise { cores - core_index - 1 + cores * full * s } else { first[s as usize] };
            for block in 0..blocks {
                for kernel in 0..in_block {
                    let oc = if c.depthwise {
                        let n = core.nn_cores;
                        let oc = first_channel + kernel * n;
                        if c.out_ch > 1 && oc >= c.out_ch - c.out_ch % n { oc - (n - c.out_ch % n) } else { oc }
                    } else { first_channel + kernel };
                    for k in 0..block_size {
                        let i = k + block * block_size;
                        let w = if i >= kernel_size { wz } else { c.weights[(oc * kernel_size + i) as usize] };
                        e.byte(w.wrapping_sub(wz))?;
                    }
                    if c.depthwise && block_size % 9 != 0 { for _ in 0..9 - block_size % 9 { e.byte(0)?; } }
                }
            }
            first[s as usize] += in_block;
        }
        let bits = e.flush()?;
        header[28 + 4 * core_index as usize..32 + 4 * core_index as usize].copy_from_slice(&bits.to_le_bytes());
    }
    let mut at = e.bits.word * 4;
    let correction = 128i32 - c.input.zero as i32;
    for oc in 0..c.out_ch {
        let size = c.kernel_size();
        let corr = (0..size).fold(0i32, |acc, i| acc.wrapping_add((c.weights[(oc * size + i) as usize] as i32 - wz as i32).wrapping_mul(correction)));
        e.bits.out.get_mut(at..at + 4).ok_or(Refused::Room)?.copy_from_slice(&c.bias[oc as usize].wrapping_add(corr).to_le_bytes());
        at += 4;
    }
    Ok(HEADER_BYTES + at)
}

/// Bytes Mesa would reserve for a stream of 16-bit weights: two a weight, six a bias.
pub fn coefficient_room16(core: &Core, c: &Conv) -> usize {
    let cores = c.out_ch.min(core.nn_cores);
    (64 + cores * align(div_up(c.out_ch, cores) * (2 * align(c.kernel_size(), 9) + 8), 64) * 2 + 64 + 6 * c.out_ch) as usize
}

fn length(v: i16) -> usize { let m = if v < 0 { !v as u16 } else { v as u16 }; if m == 0 { 0 } else { log2(m as u32) as usize + 1 } }

/// A coefficient stream of 16-bit weights as the thirteenth board run left the guess (178-DRV-0154): the header's bit16
/// flag (Mesa's etna_nn_header_v8 names it and never sets it) set and each weight one value of the byte coder's kind, its
/// magnitude up to 15 bits, the map's 4-bit entries naming lengths up to 15 (two bytes a weight hung the core in every
/// order). Weights `weights[oc * kernel_size + i]`, zero point 0, not depthwise. `count_one`: each core's kernel count as
/// one value, not Mesa's two bytes. The biases with the core's 128 x sum(w) as six bytes (48 bits), the twelfth run's
/// step. For weights under 128 and two-byte counts this is `coefficients`' stream with the flag. `out` zeroed; returns
/// the bytes the SRAM cache takes.
pub fn coefficients_wide(core: &Core, c: &Conv, weights: &[i16], bias: &[i64], count_one: bool, out: &mut [u8]) -> Result<usize, Refused> {
    let ks = c.kernel_size();
    if c.depthwise || weights.len() != (c.out_ch * ks) as usize || bias.len() != c.out_ch as usize { return Err(Refused::Weights); }
    if out.len() < coefficient_room16(core, c) { return Err(Refused::Room); }
    // Mesa's histogram of bit lengths over the weights; the map's eight entries are the lengths any value uses (the
    // counts and padding too), then the shortest unused, sorted by Mesa's network.
    let mut histogram = [0usize; 16];
    let mut used = [false; 16];
    for &w in weights { histogram[length(w)] += 1; used[length(w)] = true; }
    used[0] = true;
    let cores = c.out_ch.min(core.nn_cores);
    for k in 0..cores { let n = c.out_ch / cores + u32::from(k < c.out_ch % cores); if count_one { used[length(n as i16)] = true; } else { used[length((n & 0xff) as u8 as i8 as i16)] = true; used[length((n >> 8) as u8 as i8 as i16)] = true; } }
    let mut symbols = [0u8; 8];
    let mut n = 0;
    for (len, &u) in used.iter().enumerate() { if u { if n == 8 { return Err(Refused::Weights); } symbols[n] = len as u8; n += 1; } }
    for (len, &u) in used.iter().enumerate() { if n < 8 && !u { symbols[n] = len as u8; n += 1; } }
    symbols.sort_unstable();
    const NETWORK: [(usize, usize); 19] = [(0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7), (0, 1), (2, 3), (4, 5), (6, 7), (2, 4), (3, 5), (1, 4), (3, 6), (1, 2), (3, 4), (5, 6)];
    for (a, b) in NETWORK { if histogram[symbols[a] as usize] < histogram[symbols[b] as usize] { symbols.swap(a, b); } }
    let packed = symbols.iter().enumerate().fold(0u32, |acc, (i, &s)| acc | (s as u32) << (4 * i));
    out[0] = 1 << 4 | 1 << 1; // version 1, bit16
    out[20..24].copy_from_slice(&packed.to_le_bytes());
    let (header, body) = out.split_at_mut(HEADER_BYTES);
    let mut map = [255u8; 16];
    for (i, &s) in symbols.iter().enumerate() { map[s as usize] = i as u8; }
    let mut e = Encoder { map, code: [Code::default(); 6], read: 0, bits: Bits { out: body, word: 0, buffer: 0, held: 0 }, start: 0 };
    let superblocks = tiling(core, c).2;
    let full = div_up(c.out_ch, core.nn_cores * superblocks);
    let mut first = [0u32; 64];
    for (s, slot) in first.iter_mut().enumerate().take(superblocks as usize) { *slot = s as u32 * full * cores; }
    let blocks = div_up(ks, 9);
    for core_index in 0..cores {
        let kernels = c.out_ch / cores + u32::from(core_index < c.out_ch % cores);
        e.reset();
        if count_one { e.value(kernels as i16)?; } else { e.byte(kernels as u8)?; e.byte((kernels >> 8) as u8)?; }
        for s in 0..superblocks {
            let in_block = if s == superblocks - 1 {
                let remaining = c.out_ch - cores * (superblocks - 1) * full;
                remaining / cores + u32::from(core_index < remaining % cores)
            } else { full };
            for b in 0..blocks { for kernel in 0..in_block {
                let oc = first[s as usize] + kernel;
                for k in 0..9 { let i = b * 9 + k; e.value(if i < ks { weights[(oc * ks + i) as usize] } else { 0 })?; }
            } }
            first[s as usize] += in_block;
        }
        let bits = e.flush()?;
        header[28 + 4 * core_index as usize..32 + 4 * core_index as usize].copy_from_slice(&bits.to_le_bytes());
    }
    let mut at = e.bits.word * 4;
    for oc in 0..c.out_ch {
        let sum = (0..ks).fold(0i64, |acc, i| acc + weights[(oc * ks + i) as usize] as i64);
        let b = bias[oc as usize] + 128 * sum;
        e.bits.out.get_mut(at..at + 6).ok_or(Refused::Room)?.copy_from_slice(&b.to_le_bytes()[..6]);
        at += 6;
    }
    Ok(HEADER_BYTES + at)
}

/// An 8-bit stream's biases (`coefficients`' last 4 x out_ch bytes before `end`) rewritten as the six-byte entries an
/// int16 job reads (sign-extended); returns the new end.
pub fn widen_biases(out: &mut [u8], end: usize, out_ch: u32) -> Result<usize, Refused> {
    let n = out_ch as usize;
    if end < HEADER_BYTES + 4 * n || out.len() < end + 2 * n { return Err(Refused::Room); }
    let start = end - 4 * n;
    let mut b = [0i32; 64];
    for (i, slot) in b.iter_mut().enumerate().take(n) { *slot = i32::from_le_bytes(core::array::from_fn(|k| out[start + 4 * i + k])); }
    for (i, &v) in b.iter().enumerate().take(n) { out[start + 6 * i..start + 6 * i + 6].copy_from_slice(&(v as i64).to_le_bytes()[..6]); }
    Ok(end + 2 * n)
}

pub const DESCRIPTOR_WORDS: usize = 34;
/// Device addresses of the job's buffers in the pool.
#[derive(Clone, Copy, Debug)]
pub struct Addresses { pub descriptor: u32, pub coefficients: u32, pub input: u32, pub output: u32 }

/// create_nn_config for this convolution: Mesa's etna_nn_params as 34 little-endian words.
pub fn descriptor(core: &Core, c: &Conv, at: &Addresses, coef_cache: u32) -> Result<[u32; DESCRIPTOR_WORDS], Refused> {
    c.check()?;
    if at.coefficients % 64 != 0 { return Err(Refused::Address); }
    let mut d = [0u32; DESCRIPTOR_WORDS];
    let mut set = |word: usize, shift: u32, width: u32, value: u32| { let mask = if width == 32 { !0 } else { (1 << width) - 1 }; d[word] |= (value & mask) << shift; };
    // Mesa's fully connected view (create_nn_config): the inputs as iw x ih x z, iw and ih the largest factors up to 15,
    // the kernel iw x ih over z channels.
    let (in_x, in_y, kz, k, ky) = if c.fc {
        let n = c.width;
        let mut iw = 15; while n % iw != 0 { iw -= 1; }
        let h = n / iw;
        let mut ih = 15; while h % ih != 0 { ih -= 1; }
        (iw, ih, h / ih, iw, ih)
    } else { (c.width, c.height, c.in_ch, c.kernel, c.kernel) };
    let (out_x, out_y) = (c.out_width(), c.out_height());
    let (tile_x, tile_y, superblocks) = tiling(core, c);
    // word 0: conv, no z offset (v8), k x k kernel, z, kernels per core, no pooling (xy size 1), layer flush
    set(0, 1, 1, 1); set(0, 2, 4, k); set(0, 6, 14, kz); set(0, 20, 7, div_up(div_up(c.out_ch, core.nn_cores), superblocks));
    set(0, 27, 2, 0); set(0, 29, 1, 1); set(0, 31, 1, 1);
    // word 1: int8 kinds (Mesa's 0), input size
    set(1, 6, 13, in_x); set(1, 19, 13, in_y);
    // word 2: the input's offset for "same" padding (Mesa's 7, or 6 from a 5x5 kernel; bit 3 in word 4), relu, the
    // multiplier's bit 0 and the shift's low bits
    let offset = if c.pad { if k < 5 { 7 } else { 6 } } else { 0 };
    let bits = c.conv_scale().to_bits();
    let shift = if core.float_post_mult { (bits >> 23) & 0x7f } else { (127 + 31 - 32 - (bits >> 23)) + 1 };
    set(2, 0, 3, offset); set(2, 3, 3, offset); set(2, 24, 1, c.relu as u32); set(2, 26, 1, bits & 1); set(2, 27, 5, shift & 0x1f);
    // word 3: no flush (v8), output size
    set(3, 3, 1, 1); set(3, 6, 13, out_x); set(3, 19, 13, out_y);
    // word 4: output channels, rounding mode 1, tiles
    set(4, 0, 14, c.out_ch); set(4, 14, 2, 1); set(4, 16, 1, c.pad as u32); set(4, 17, 1, c.pad as u32); set(4, 18, 7, tile_x); set(4, 25, 7, tile_y);
    set(5, 0, 26, at.coefficients >> 6);
    set(6, 0, 32, at.input); set(7, 0, 32, at.output);
    // caches: image tiles first, the kernels in the rest of the 512 KiB SRAM (both full here)
    let image_cache = align(align((tile_x + k - 1) * (tile_y + k - 1), 16) * kz, 128);
    let kernel_start = 0x800u32;
    if kernel_start + coef_cache + image_cache >= core.sram { return Err(Refused::Room); }
    let kernel_end = align(kernel_start + coef_cache, 128).min(core.sram).max(0xa00);
    let (image_start, image_end) = if image_cache >= kernel_start { (kernel_end, (kernel_end + image_cache).min(core.sram)) } else { (0, 0x800) };
    // The y strides: Mesa's rows per plane, or on this core a whole plane of uint8 in bytes (at most 64 x 64 here).
    let (in_y_stride, out_y_stride) = if core.y_strides_in_bytes { (in_x * in_y, out_x * out_y) } else { (in_y, out_y) };
    set(8, 0, 2, 1); set(8, 2, 2, 1); set(8, 12, 4, ky); set(8, 16, 16, out_y_stride);
    set(11, 0, 32, kernel_start); set(12, 0, 32, kernel_end); set(13, 0, 32, image_start); set(14, 0, 32, image_end);
    // word 15: border constant (input zero point), the multiplier's bits 1..6, the shift's bits 5..6
    set(15, 2, 16, c.input.zero as u32); set(15, 22, 6, (bits >> 1) & 0x3f); set(15, 28, 2, (shift >> 5) & 3);
    set(16, 0, 16, in_x); set(16, 16, 16, in_y_stride);
    set(17, 0, 16, out_x); set(17, 24, 8, (bits >> 7) & 0xff);
    // word 18: Mesa's v8 marks for an offset input (unused7_2 and unused7_3)
    set(18, 0, 26, 0); set(18, 29, 1, c.pad as u32); set(18, 30, 2, c.pad as u32); set(19, 0, 26, 0xffff_ffff >> 6); set(20, 0, 26, 0); set(21, 0, 26, 0xffff_ffff >> 6);
    set(22, 0, 8, c.weight.zero as u32); set(22, 8, 8, c.output.zero as u32); set(22, 17, 1, c.depthwise as u32); set(22, 18, 8, (bits >> 15) & 0xff);
    // further1..8
    set(28, 0, 32, 0x3ff_ffff); set(29, 0, 32, 0x7f80_0000); set(30, 0, 32, 0xff80_0000);
    Ok(d)
}

/// The scale the descriptor carries (float post-multiplier: mantissa and a 7-bit exponent), as the model reads it back.
pub fn descriptor_scale(d: &[u32; DESCRIPTOR_WORDS]) -> f64 {
    let field = |word: usize, shift: u32, width: u32| (d[word] >> shift) & ((1 << width) - 1);
    let mantissa = field(2, 26, 1) | field(15, 22, 6) << 1 | field(17, 24, 8) << 7 | field(22, 18, 8) << 15;
    let exponent = field(2, 27, 5) | field(15, 28, 2) << 5;
    f32::from_bits(exponent << 23 | mantissa) as f64
}

// Front-end LOAD_STATE of one register: opcode 1, one value, the state's word address.
pub const fn load_state(address: u32, value: u32) -> [u32; 2] { [0x0801_0000 | (address >> 2), value] }
const PA_SYSTEM_MODE: u32 = 0x0a28;
const GL_API_MODE: u32 = 0x384c;
const GL_FLUSH_CACHE: u32 = 0x380c;
const GL_NN_CONFIG: u32 = 0x3930;
const GL_OCB_REMAP_START: u32 = 0x393c;
const GL_OCB_REMAP_END: u32 = 0x3940;
const PS_NN_INST_ADDR: u32 = 0x10a0;
const PS_UNK10A4: u32 = 0x10a4;
pub const COMMAND_WORDS: usize = command_words(1);

/// Mesa's init_npu, emit_operation_nn (one NN job, small batch) and close_batch, then the service's tail.
#[allow(dead_code)] // one job's words: the host tests compare them with Mesa's
pub fn commands(descriptor: u32) -> [u32; COMMAND_WORDS] {
    let mut out = [0u32; COMMAND_WORDS];
    let _ = commands_for(&[descriptor], &mut out);
    out
}
/// Command words for `n` jobs in one submit.
pub const fn command_words(n: usize) -> usize { 4 + 10 * n + 4 + crate::fe::TAIL.len() }
/// Mesa's batch of several jobs: init_npu, emit_operation_nn for each (small batch: each job waits for the one before,
/// and each descriptor flushes its layer), one close_batch, then the tail. Returns the words written.
pub fn commands_for(descriptors: &[u32], out: &mut [u32]) -> Option<usize> {
    let n = command_words(descriptors.len());
    if out.len() < n || descriptors.is_empty() { return None; }
    let mut at = 0;
    let mut put = |a: u32, v: u32| { out[at..at + 2].copy_from_slice(&load_state(a, v)); at += 2; };
    put(PA_SYSTEM_MODE, 0x11); put(GL_API_MODE, 2);
    for &d in descriptors { put(GL_OCB_REMAP_START, 0); put(GL_OCB_REMAP_END, 0); put(GL_NN_CONFIG, 0x10); put(PS_NN_INST_ADDR, d); put(PS_UNK10A4, 0); }
    put(GL_FLUSH_CACHE, 0xc23); put(GL_FLUSH_CACHE, 0xc23);
    out[at..n].copy_from_slice(&crate::fe::TAIL);
    Some(n)
}

/// The commands lead the pool; the other parts lie where a `Layout` puts them.
pub const COMMANDS_AT: usize = 0x0000;
/// Where a job's parts lie in its pool, as offsets from its device address: descriptor, coefficients, input, output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout { pub descriptor: usize, pub coefficients: usize, pub input: usize, pub output: usize }

/// The job written into `head`, the pool's first `l.input` bytes (zeroed; device address `base`), for tensors at `l`'s
/// offsets in a pool of `pool_bytes`: its command bytes. The tensors' bytes are the caller's.
pub fn build(core: &Core, c: &Conv, base: u64, l: &Layout, pool_bytes: usize, head: &mut [u8]) -> Result<u32, Refused> {
    if head.len() < l.input { return Err(Refused::Address); }
    if l.input + c.tensor_bytes(c.in_ch) > l.output || l.output + c.out_bytes() > pool_bytes { return Err(Refused::Room); }
    build_ops(core, &[Op { conv: *c, layout: *l }], base, pool_bytes, &mut head[..l.input])
}

/// One job of a submit: its convolution and where its parts lie in the pool.
#[derive(Clone, Copy, Debug)]
pub struct Op<'a> { pub conv: Conv<'a>, pub layout: Layout }
pub const MAX_OPS: usize = 4;

/// Several jobs in one submit, each written at its layout into `head` (zeroed, the pool's first bytes up to every
/// descriptor's and coefficients' end; device address `base`); a job's input may be the one before's output. Returns
/// the command bytes. The tensors' bytes are the caller's; a tensor must lie in the pool and clear of the head's parts.
pub fn build_ops(core: &Core, ops: &[Op], base: u64, pool_bytes: usize, head: &mut [u8]) -> Result<u32, Refused> {
    if ops.is_empty() || ops.len() > MAX_OPS { return Err(Refused::Shape); }
    if base % 0x1000 != 0 || base + pool_bytes as u64 > 1 << 32 { return Err(Refused::Address); }
    let words = command_words(ops.len());
    let mut descriptors = [0u32; MAX_OPS];
    for (n, op) in ops.iter().enumerate() {
        let (c, l) = (&op.conv, &op.layout);
        c.check()?;
        let room = coefficient_room(core, c);
        if l.descriptor % 64 != 0 || l.coefficients % 64 != 0 || l.descriptor < words * 4 || l.descriptor + DESCRIPTOR_WORDS * 4 > head.len()
            || l.coefficients + room > head.len() { return Err(Refused::Address); }
        if l.input + c.tensor_bytes(c.in_ch) > pool_bytes || l.output + c.out_bytes() > pool_bytes || l.input < head.len() || l.output < head.len() { return Err(Refused::Room); }
        let b = base as u32;
        let at = Addresses { descriptor: b + l.descriptor as u32, coefficients: b + l.coefficients as u32, input: b + l.input as u32, output: b + l.output as u32 };
        let cache = coefficients(core, c, &mut head[l.coefficients..l.coefficients + room])?;
        for (i, w) in descriptor(core, c, &at, cache as u32)?.iter().enumerate() { head[l.descriptor + 4 * i..l.descriptor + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
        descriptors[n] = at.descriptor;
    }
    let mut cmd = [0u32; command_words(MAX_OPS)];
    let n = commands_for(&descriptors[..ops.len()], &mut cmd).ok_or(Refused::Room)?;
    for (i, w) in cmd[..n].iter().enumerate() { head[COMMANDS_AT + 4 * i..COMMANDS_AT + 4 * i + 4].copy_from_slice(&w.to_le_bytes()); }
    Ok((n * 4) as u32)
}

/// Mesa's strided_to_normal for stride 2: the stride-1 job a stride-2 k x k convolution `c` becomes, its weights written
/// into `weights` (4 * in_ch input channels of ceil(k/2) kernels). Its input is `reshuffle2`'s; with `c.pad` ("same", as
/// TFLite pads stride 2: after the image) the input grows by k/2. This core has no TP unit, so the CPU reshuffles.
pub fn lower_stride2<'a>(c: &Conv<'a>, weights: &'a mut [u8]) -> Result<Conv<'a>, Refused> {
    c.check()?;
    let (k, k2, ic) = (c.kernel as usize, c.kernel.div_ceil(2) as usize, c.in_ch as usize);
    let n = c.out_ch as usize * 4 * ic * k2 * k2;
    if weights.len() < n { return Err(Refused::Room); }
    for oc in 0..c.out_ch as usize { for z in 0..ic { for p in 0..4 { for ky in 0..k2 { for kx in 0..k2 {
        let (y, x) = (2 * ky + p / 2, 2 * kx + p % 2);
        let w = if y < k && x < k { c.weights[((oc * ic + z) * k + y) * k + x] } else { c.weight.zero };
        weights[(((oc * 4 * ic) + 4 * z + p) * k2 + ky) * k2 + kx] = w;
    } } } } }
    let grow = if c.pad { c.kernel / 2 } else { 0 };
    if c.depthwise { return Err(Refused::Shape); }
    let lowered = Conv { width: c.width.div_ceil(2) + grow, height: c.height.div_ceil(2) + grow, in_ch: 4 * c.in_ch, kernel: k2 as u32, pad: false, tiling_stride: 2, weights: &weights[..n], ..*c };
    lowered.check()?;
    Ok(lowered)
}
/// Per-channel weight quantization, as TFLite gives it: a scale and a zero point per output channel; the biases are then
/// in units of the input scale times the channel's weight scale.
pub struct PerChannel<'a> { pub scales: &'a [f32], pub zeros: &'a [u8] }
/// Mesa's calc_quantization, requantize_weights and requantize_bias: this core has no per-channel scales, so the weights
/// are requantized to one scale over all channels (lossy), into `weights` and `bias`. Returns that scale and zero point.
pub fn requantize(c: &Conv, pc: &PerChannel, weights: &mut [u8], bias: &mut [i32]) -> Result<Quant, Refused> {
    let (n, per) = (c.out_ch as usize, c.kernel_size() as usize);
    if pc.scales.len() != n || pc.zeros.len() != n || c.weights.len() != n * per || c.bias.len() != n || weights.len() < n * per || bias.len() < n { return Err(Refused::Weights); }
    let deq = |oc: usize, v: u8| pc.scales[oc] * (v as i32 - pc.zeros[oc] as i32) as f32; // float times int, in single precision
    let (mut max, mut min) = (0.0f32, f32::MAX);
    for oc in 0..n { for &v in &c.weights[oc * per..(oc + 1) * per] { let d = deq(oc, v); if d > max { max = d; } if d < min { min = d; } } }
    // calc_quant_params
    if max < min { core::mem::swap(&mut max, &mut min); }
    let diff = max - if min < 0.0 { min } else { 0.0 };
    let scale = diff / 255.0f32;
    if !(scale > 0.0) { return Err(Refused::Scale); }
    let zero = to_u8(libm_round(-(min / scale) as f64));
    for oc in 0..n { for i in 0..per {
        // C's (uint8_t) of the rounded double, then the zero point added in 8 bits, as Mesa's code does on aarch64 and x86.
        let r = libm_round(deq(oc, c.weights[oc * per + i]) as f64 / scale as f64) as i64;
        weights[oc * per + i] = (r as u8).wrapping_add(zero);
    } }
    let bias_scale = scale * c.input.scale;
    for oc in 0..n { bias[oc] = libm_round(((c.input.scale * pc.scales[oc]) * c.bias[oc] as f32) as f64 / bias_scale as f64) as i32; }
    Ok(Quant { scale, zero })
}

/// C's conversion of a double to uint8_t as Mesa's code meets it on aarch64, where this core's drivers run: saturated.
fn to_u8(v: f64) -> u8 { if v <= 0.0 { 0 } else if v >= 255.0 { 255 } else { v as u8 } }

/// Mesa's etna_ml_lower_add_v8 in its plain form: out = a + b as a 1x1 job over both inputs' channels, a's planes then
/// b's in one tensor (`a` gives the job's input quantization; b's zero point is corrected in the bias). Its weights
/// (2 * ch * ch) go into `weights` and its biases (ch) into `bias`. Subtraction is left out: Mesa's conversion of a
/// negative weight to uint8 differs between the machines it builds on.
#[allow(clippy::too_many_arguments)]
pub fn lower_add<'a>(width: u32, height: u32, ch: u32, a: Quant, b: Quant, out: Quant, weights: &'a mut [u8], bias: &'a mut [i32]) -> Result<Conv<'a>, Refused> {
    let n = (2 * ch * ch) as usize;
    if weights.len() < n || bias.len() < ch as usize || ch == 0 { return Err(Refused::Weights); }
    // calc_quant_params(min, max) with min = 1 * (b's scale / a's scale), max = 1, in single precision
    let (mut min, mut max) = (b.scale / a.scale, 1.0f32);
    if max < min { core::mem::swap(&mut max, &mut min); }
    let scale = (max - if min < 0.0 { min } else { 0.0 }) / 255.0f32;
    if !(scale > 0.0) { return Err(Refused::Scale); }
    let zero = to_u8(libm_round(-(min / scale) as f64));
    let (lo, hi) = (b.scale / a.scale, 1.0f32); // Mesa's min and max before calc_quant_params ordered them
    let first = to_u8(libm_round(hi as f64 / scale as f64) + zero as f64);
    let second = to_u8(libm_round(lo as f64 / scale as f64));
    for i in 0..n {
        let m = i % (2 * ch as usize + 1);
        weights[i] = if m == 0 { first } else if m == ch as usize { second } else { zero };
    }
    let factor = (a.scale * scale) as f64; // a float product, widened
    let b_scale = b.scale as f64 / factor;
    let value = ((a.zero as i32 - b.zero as i32) as f64 * libm_round(b_scale)) as i32;
    for slot in bias[..ch as usize].iter_mut() { *slot = value; }
    let c = Conv { width, height, in_ch: 2 * ch, out_ch: ch, kernel: 1, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: false,
        input: a, weight: Quant { scale, zero }, output: out, weights: &weights[..n], bias: &bias[..ch as usize] };
    c.check()?;
    Ok(c)
}

/// The input `lower_stride2`'s job reads: channel 4z + p at (y, x) is input channel z at (2y + p/2, 2x + p%2), the input
/// zero point past the image. `input(z, y, x)` reads the original image.
pub fn reshuffle2(lowered: &Conv, input: impl Fn(usize, usize, usize) -> Option<u8>, mut out: impl FnMut(usize, u8)) {
    let (w, h) = (lowered.width as usize, lowered.height as usize);
    for c in 0..lowered.in_ch as usize { for y in 0..h { for x in 0..w {
        let (z, p) = (c / 4, c % 4);
        out((c * h + y) * w + x, input(z, 2 * y + p / 2, 2 * x + p % 2).unwrap_or(lowered.input.zero));
    } } }
}

// --- The first job's data: the affine transform of the aquarium's points as this convolution (178-MOB-0024) ---

/// The fixed transform of 2026-12-10's graphs: out = M x + b, three coordinates.
pub const MATRIX: [[f64; 3]; 3] = [[0.7458618879318237, -0.07648960500955582, 0.1704517900943756], [0.0, 1.0998446941375732, 0.09065227210521698], [-0.2892923355102539, -0.19720770418643951, 0.43946370482444763]];
pub const BIAS: [f64; 3] = [0.20000000298023224, -0.3499999940395355, 5.0];
pub const POINTS: usize = 1024;
pub const SIDE: u32 = 32;

/// The 12-10 data's ranges (178-MOB-0024): input -1.1315 to 0.4992, output -0.6747 to 5.3185, so the job's
/// quantization is the one the 8-bit bound was derived for.
pub const INPUT_RANGE: (f64, f64) = (-1.131528615951538, 0.4992428123950958);
pub const OUTPUT_RANGE: (f64, f64) = (-0.6746888422964257, 5.31847987555423);

fn halton(mut n: usize, base: usize) -> f64 { let (mut f, mut r) = (1.0, 0.0); n += 1; while n > 0 { f /= base as f64; r += f * (n % base) as f64; n /= base; } r }
/// The job's points: the first 1024 of a 3-D Halton sequence over the input range whose transformed coordinates stay
/// in the output range. Deterministic, no file.
pub fn points() -> impl Iterator<Item = [f64; 3]> + Clone {
    let (lo, hi) = INPUT_RANGE;
    (0..).map(move |i| [lo + (hi - lo) * halton(i, 2), lo + (hi - lo) * halton(i, 3), lo + (hi - lo) * halton(i, 5)])
        .filter(|p| reference(*p).iter().all(|&v| v >= OUTPUT_RANGE.0 && v <= OUTPUT_RANGE.1)).take(POINTS)
}
pub fn reference(p: [f64; 3]) -> [f64; 3] { core::array::from_fn(|r| MATRIX[r][0] * p[0] + MATRIX[r][1] * p[1] + MATRIX[r][2] * p[2] + BIAS[r]) }

/// Mesa's calc_quant_params: float bounds, the range widened to hold 0, divided by 255 in double, the zero point rounded.
pub fn quant(lo: f32, hi: f32) -> Quant {
    let (lo, hi) = if hi < lo { (hi, lo) } else { (lo, hi) };
    let scale = ((hi as f64 - (lo as f64).min(0.0)) / 255.0) as f32;
    Quant { scale, zero: libm_round(-(lo / scale) as f64).clamp(0.0, 255.0) as u8 }
}
pub fn quantize(v: f64, q: Quant) -> u8 { (libm_round(v / q.scale as f64) + q.zero as f64).clamp(0.0, 255.0) as u8 }
pub fn dequantize(v: u8, q: Quant) -> f64 { (v as f64 - q.zero as f64) * q.scale as f64 }
/// C's round: half away from zero.
/// How this core rounds a requantized value halfway between two steps with Mesa's rounding field (1): to even. The
/// seventh board run (2026-12-16) matched it at every output of nine shapes; the field's 0 rounds away from zero.
pub fn round_half_even(v: f64) -> f64 {
    let r = libm_round(v);
    let t = v as i64 as f64;
    let frac = if v >= 0.0 { v - t } else { t - v };
    if frac == 0.5 && (r as i64) % 2 != 0 { r - if v > 0.0 { 1.0 } else { -1.0 } } else { r }
}
pub fn libm_round(v: f64) -> f64 {
    if !(v.abs() < 9.0e15) { return v; } // no fraction left, or not finite
    let t = v as i64 as f64; // truncates toward zero
    if (v - t).abs() >= 0.5 { t + if v < 0.0 { -1.0 } else { 1.0 } } else { t }
}

/// The affine job's per-tensor quantization over the 12-10 ranges, as 178-MOB-0024 predeclared its bound for.
pub struct Affine { pub input: Quant, pub weight: Quant, pub output: Quant, pub weights: [u8; 9], pub bias: [i32; 3] }
pub fn affine() -> Affine {
    let (wlo, whi) = MATRIX.iter().flatten().fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let input = quant(INPUT_RANGE.0 as f32, INPUT_RANGE.1 as f32);
    let (weight, output) = (quant(wlo as f32, whi as f32), quant(OUTPUT_RANGE.0 as f32, OUTPUT_RANGE.1 as f32));
    let weights = core::array::from_fn(|i| quantize(MATRIX[i / 3][i % 3], weight));
    let bias = core::array::from_fn(|r| libm_round(BIAS[r] / (input.scale as f64 * weight.scale as f64)) as i32);
    Affine { input, weight, output, weights, bias }
}
impl Affine {
    pub fn conv(&self) -> Conv<'_> { Conv::pointwise(SIDE, SIDE, 3, 3, [self.input, self.weight, self.output], &self.weights, &self.bias) }
}
