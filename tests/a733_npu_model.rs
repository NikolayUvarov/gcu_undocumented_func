// The A733 NPU model core of the host tests (178-DRV-0154): included by tests/a733_npu_first_host.rs,
// tests/a733_npu_serve_host.rs and tests/a733_npu_large_host.rs, which declare the `fe`, `job` and `first` modules it uses.
// How the model reads the descriptor's y strides: as the fourth and fifth board runs (2026-12-16) showed this core doing
// (the distance between channels in bytes; the default), or as Mesa's code means them (rows per plane). Bytes outside
// the pool are neither read (0) nor written.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Mesa, Bytes }

// The v8 decoder as Mesa's comment describes it: pairs of 3-bit codes, then the 2-bit codes of the pair before, then the
// values of the pair before that; a symbol's map entry is its value's bit length, the leading 1 implied. `raw`: each
// value's own bits begin with 8 raw low bits, its coded part being the high byte (the 16-bit form). None: it ran out.
fn decode(stream: &[u8], map: [u8; 8], count: usize, raw: bool) -> Option<Vec<i32>> {
    let mut at = 0usize;
    let mut take = |n: u32| -> Option<u32> { let mut v = 0; for k in 0..n { v |= ((*stream.get(at / 8)? >> (at % 8)) as u32 & 1) << k; at += 1; } Some(v) };
    let (mut p0, mut p1) = (Vec::new(), Vec::new());
    let mut out = Vec::new();
    let mut pair = 0;
    while out.len() < count {
        p0.push(take(3)?); p0.push(take(3)?);
        if pair >= 1 { for k in [2 * pair - 2, 2 * pair - 1] { p1.push(if p0[k] == 2 { take(2)? } else { 0 }); } }
        if pair >= 2 { for k in [2 * pair - 4, 2 * pair - 3] {
            let (a, b) = (p0[k], p1[k]);
            let (sym, free) = match (a & 3, a, b) {
                (0, _, _) => (0, Some(a >> 2)), (1, _, _) => (1, Some(a >> 2)), (_, 7, _) => (2, None), (_, 3, _) => (3, None), (_, 6, _) => (4, None),
                (_, 2, b) if b & 1 == 1 => (5, Some(b >> 1)), (_, 2, 2) => (6, None), _ => (7, None),
            };
            let lo = if raw { take(8)? as i32 } else { 0 };
            let len = map[sym] as u32;
            let n = len.max(1);
            let (sign, payload) = match free { Some(s) => (s, take(n - 1)?), None => { let v = take(n)?; (v & 1, v >> 1) } };
            let m = if len == 0 { 0 } else { (1 << (len - 1)) | payload };
            let v = if sign == 1 { !(m as i32) } else { m as i32 };
            out.push(if raw { (v << 8) | lo } else { v });
        } }
        pair += 1;
    }
    out.truncate(count);
    Some(out)
}

// The weights (less the zero point) of the job of shape `c` in the coefficients `byte` reads, and where its biases start;
// none where a core's stream does not begin with its kernels' count.
fn stream_weights(c: &job::Conv, byte: &dyn Fn(u64) -> u8) -> Option<(Vec<i64>, u64)> {
    let word = |at: u64| u32::from_le_bytes(std::array::from_fn(|b| byte(at + b as u64)));
    if byte(0) >> 4 != 1 { return None; }
    let wide = byte(0) & 2 != 0;
    let map: [u8; 8] = std::array::from_fn(|i| ((word(20) >> (4 * i)) & 15) as u8);
    let cores = c.out_ch.min(job::A733.nn_cores);
    let mut weights = vec![0i64; (c.out_ch * c.kernel_size()) as usize];
    let mut at = job::HEADER_BYTES as u64;
    for core in 0..cores {
        let bytes = (word(28 + 4 * core as u64) as u64).div_ceil(512) * 64;
        if bytes > 1 << 20 { return None; }
        let stream: Vec<u8> = (at..at + bytes).map(byte).collect();
        let mut places = Vec::new();
        job::order(&job::A733, c, core, |place| { places.push(place); Ok(()) }).unwrap();
        let head = if wide { 1 } else { 2 };
        let values = decode(&stream, map, places.len() + head, wide)?;
        let count = if wide { values[0] } else { (values[0] & 0xff) | (values[1] & 0xff) << 8 };
        if count as u32 != c.out_ch / cores + u32::from(core < c.out_ch % cores) { return None; }
        for (v, place) in values[head..].iter().zip(places) {
            // An 8-bit weight is its byte: the difference wraps.
            if let Some((oc, i)) = place { weights[(oc * c.kernel_size() + i) as usize] = if wide { *v as i64 } else { ((*v + c.weight.zero as i32) & 0xff) as i64 - c.weight.zero as i64 }; }
        }
        at += bytes;
    }
    Some((weights, at))
}

// A core that, when started, reads its commands from the pool: a WAIT first means a stream that never ends; otherwise
// it runs each NN job the commands name, in order, with the arithmetic Mesa's encoding implies, then raises event 4.
struct Exec { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, clock: u64, pending: u32, left: Option<u32>, kind: Kind,
    // `w16`: it reads 16-bit streams; without, their jobs hang, as every bit16 stream of the thirteenth and fourteenth board
    // runs did. `hangs`: the start whose jobs never end.
    w16: bool, hangs: Option<u32>,
    transpose_kernel: bool, identity: [u32; 3], skew: i32, never: bool, stuck_reset: bool, starts: u32, resets: u32,
    // The page tables: the last refused access (status, address), the flushes run, and a core that does not take them.
    refused: std::cell::Cell<Option<(u32, u32)>>, flushes: u32, open: bool, size: u64 }
impl Exec {
    fn new(pool: *mut u8, base: u64) -> Self {
        Exec { regs: HashMap::new(), pool, base, clock: 0, pending: 0, left: None, kind: Kind::Bytes, w16: true, hangs: None, transpose_kernel: false,
            identity: [0x9000, 0x9202, 0x1000_003b], skew: 0, never: false, stuck_reset: false, starts: 0, resets: 0,
            refused: std::cell::Cell::new(None), flushes: 0, open: false, size: first::POOL_BYTES as u64 }
    }
    // A word of the tables, read as the core's walker does: by its physical address, which must lie in the pool.
    fn physical(&self, address: u64) -> u32 {
        assert!(address >= self.base && address + 4 <= self.base + self.size, "the walker left the pool: {address:#x}");
        u32::from_le_bytes(std::array::from_fn(|b| unsafe { *self.pool.add((address - self.base) as usize + b) }))
    }
    // The physical address of a device address, by vipcore's formats; none, and the fault kept, where it is refused.
    fn translate(&self, address: u64, write: bool) -> Option<u64> {
        if self.regs.get(&fe::MMU_CONTROL).copied().unwrap_or(0) & 1 == 0 { return Some(address); }
        let refuse = |why: u32| { if self.refused.get().is_none() { self.refused.set(Some((why, address as u32))); } None };
        let descriptor = self.regs[&fe::MMU_DESCRIPTOR];
        assert_eq!(descriptor & 0xf, 1, "a directory of 256 entries");
        let entry = self.physical(((descriptor >> 4) as u64) << 12 | (address >> 24) << 2);
        if entry & 1 == 0 { assert_eq!(entry, 2, "an absent section is a fault"); return refuse(1); }
        assert_eq!(entry & 0x3e, 0, "4 KiB pages");
        let page = self.physical((entry & !0x3f) as u64 | (address >> 12 & 0xfff) << 2);
        if page & 1 == 0 { assert_eq!(page, 2, "an absent page is a fault"); return refuse(2); }
        if write && page & 4 == 0 { return refuse(3); }
        Some((page & !0xfff) as u64 | ((page >> 4 & 0xff) as u64) << 32 | address & 0xfff)
    }
    fn inside(&self, address: u64) -> bool { address >= self.base && address < self.base + self.size }
    fn byte(&self, address: u64) -> u8 { let Some(address) = self.translate(address, false) else { return 0 }; if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) } } else { 0 } }
    fn put(&self, address: u64, v: u8) { let Some(address) = self.translate(address, true) else { return }; if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) = v; } } }
    fn word(&self, address: u64) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| self.byte(address + b as u64))) }
    fn start(&mut self) {
        let at = self.regs[&fe::CMD_ADDRESS] as u64;
        if self.word(at) == mmu::FLUSH[0] {
            assert!((0..8).all(|i| self.word(at + 4 * i as u64) == mmu::FLUSH[i]) && self.refused.get().is_none());
            self.flushes += 1;
            return; // no event: its end is the idle front end
        }
        self.starts += 1;
        if self.word(at) >> 27 == 7 || self.never || self.hangs == Some(self.starts) { return; } // WAIT: never ends
        let descriptors: Vec<u64> = (0..job::command_words(job::MAX_OPS) as u64 / 2).map(|i| (self.word(at + 8 * i), self.word(at + 8 * i + 4)))
            .filter(|&(h, _)| h == 0x0801_0428).map(|(_, v)| v as u64).collect();
        // A stream the core cannot read hangs its job.
        for descriptor in descriptors {
            let known = self.run_job(descriptor);
            if self.refused.get().is_some() { self.pending |= fe::MMU_FAULT; return; } // a refused access stops the core
            if !known { return; }
        }
        self.left = Some(2);
    }
    fn run_job(&mut self, descriptor: u64) -> bool {
        let d: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| self.word(descriptor + 4 * i as u64));
        let (coef, input, output) = (((d[5] & 0x3ff_ffff) as u64) << 6, d[6] as u64, d[7] as u64);
        let field = |w: usize, shift: u32, width: u32| ((d[w] >> shift) & ((1u32 << width) - 1)) as i64;
        // Data types (2 bits in word 1, the third in word 15): 4 is int16 (the boards' runs), with six-byte biases, all 48
        // bits read with kernel type 4 and the low 32 with others (the twelfth run; the 48 a guess).
        let (kernel_type, in_type, out_type) = (field(1, 0, 2) | field(15, 19, 1) << 2, field(1, 2, 2) | field(15, 20, 1) << 2, field(1, 4, 2) | field(15, 21, 1) << 2);
        let (in16, out16) = (in_type == 4, out_type == 4);
        // The kernel's width (word 0) and height (word 8): square but for a fully connected job's view.
        let (k, kyn, nz, out_ch) = (field(0, 2, 4), field(8, 12, 4), field(0, 6, 14), field(4, 0, 14));
        // Word 20's bit 30: the output's sizes are those before the step by 2, its strides those after (178-DRV-0183).
        let step = 1 + field(20, 30, 1);
        let (w, h, ow, oh) = (field(1, 6, 13), field(1, 19, 13), field(3, 6, 13) / step, field(3, 19, 13) / step);
        let (pad_x, pad_y) = (-(field(2, 0, 3) | field(4, 16, 1) << 3) & 15, -(field(2, 3, 3) | field(4, 17, 1) << 3) & 15);
        let (relu, border, depthwise) = (field(2, 24, 1) == 1, field(15, 2, 16), field(22, 17, 1) == 1);
        let kz = if depthwise { 1 } else { nz };
        // The job's shape as the encoder had it: a fully connected one's kernel is over the builder's 7; the tiling's stride
        // is the one that gives the descriptor's tiles.
        let fc = k > 7;
        let q = |zero: i64| job::Quant { scale: 1.0, zero: zero as u8 };
        let shape = |tiling_stride: u32| job::Conv { width: if fc { k * kyn * kz } else { w } as u32, height: if fc { 1 } else { h } as u32, in_ch: if fc { 1 } else { nz } as u32, out_ch: out_ch as u32,
            kernel: if fc { 1 } else { k } as u32, pad: !fc && if step == 2 { ow == (w + 1) / 2 } else { ow == w && k > 1 }, relu, tiling_stride, depthwise, fc,
            input: q(border), weight: q(field(22, 0, 8)), output: q(0), weights: &[], bias: &[] };
        let Some(shape) = [step as u32, 2].map(shape).into_iter().find(|c| { let (x, y, blocks) = job::tiling(&job::A733, c);
            (x as i64, y as i64) == (field(4, 18, 7), field(4, 25, 7)) && (out_ch as u32).div_ceil(8).div_ceil(blocks) as i64 == field(0, 20, 7) }) else { return false };
        if self.byte(coef) & 2 != 0 && !self.w16 { return false; }
        let Some((weights, bias_start)) = stream_weights(&shape, &|at| self.byte(coef + at)) else { return false };
        let bias: Vec<i64> = (0..out_ch).map(|oc| if in16 || kernel_type == 4 {
            let raw = (0..6).fold(0i64, |acc, k| acc | (self.byte(coef + bias_start + 6 * oc as u64 + k) as i64) << (8 * k));
            if kernel_type == 4 { raw << 16 >> 16 } else { raw as i32 as i64 }
        } else { self.word(coef + bias_start + 4 * oc as u64) as i32 as i64 }).collect();
        let oz = field(22, 8, 8) + self.skew as i64;
        let scale = job::descriptor_scale(&d);
        let f = first::Fields::read(&d);
        let (ix, iy, ox, oy) = (f.in_x_stride as u64, f.in_y_stride as u64, f.out_x_stride as u64, f.out_y_stride as u64);
        let (ie, oe) = (if in16 { 2 } else { 1 }, if out16 { 2 } else { 1 });
        let in_at = |x: u64, y: u64, z: u64| match self.kind { Kind::Mesa => input + ie * x + ix * y + ix * iy * z, Kind::Bytes => input + ie * x + ix * y + iy * z };
        let out_at = |x: u64, y: u64, c: u64| match self.kind { Kind::Mesa => output + oe * x + ox * y + ox * oy * c, Kind::Bytes => output + oe * x + ox * y + oy * c };
        let read = |at: u64| if in16 { i16::from_le_bytes([self.byte(at), self.byte(at + 1)]) as i64 } else { self.byte(at) as i64 };
        // The input read once, so a layer of 64 x 64 takes a test's time.
        let image: Vec<i64> = (0..if depthwise { out_ch } else { nz } * h * w).map(|i| read(in_at((i % w) as u64, (i / w % h) as u64, (i / (w * h)) as u64))).collect();
        for oc in 0..out_ch { for y in 0..oh { for x in 0..ow {
            let mut acc = bias[oc as usize];
            for z in 0..kz { for ky in 0..kyn { for kx in 0..k {
                let (sy, sx) = (step * y + ky - pad_y, step * x + kx - pad_x);
                let zc = if depthwise { oc } else { z };
                let v = if sy >= 0 && sx >= 0 && sy < h && sx < w { image[((zc * h + sy) * w + sx) as usize] } else { border };
                let (a, b) = if self.transpose_kernel && k == kyn { (kx, ky) } else { (ky, kx) };
                acc += weights[(((oc * kz + z) * kyn + a) * k + b) as usize] * (v - 128);
            } } }
            // This core rounds a half step to even (the seventh board run).
            let mut q = job::round_half_even(acc as f64 * scale) + oz as f64;
            if relu { q = q.max(oz as f64); }
            if out16 {
                let v = (q.clamp(-32768.0, 32767.0) as i16).to_le_bytes();
                let at = out_at(x as u64, y as u64, oc as u64);
                self.put(at, v[0]); self.put(at + 1, v[1]);
            } else { self.put(out_at(x as u64, y as u64, oc as u64), q.clamp(0.0, 255.0) as u8); }
        } } }
        true
    }
}

impl fe::Registers for Exec {
    fn read(&mut self, offset: usize) -> u32 {
        match offset {
            0x20 => self.identity[0], 0x24 => self.identity[1], 0x30 => self.identity[2],
            fe::IRQ_ACK => {
                if let Some(n) = self.left { if n == 0 { self.left = None; self.pending |= 1 << fe::EVENT_ID; } else { self.left = Some(n - 1); } }
                std::mem::take(&mut self.pending)
            }
            fe::IDLE => if self.stuck_reset { 0x7fff_fffe } else { fe::IDLE_ALL },
            fe::CLOCK => self.regs.get(&fe::CLOCK).copied().unwrap_or(first::START_CLOCK) | if self.stuck_reset { 0 } else { 0x3_0000 },
            fe::MMU_STATUS => self.refused.get().map_or(0, |f| f.0),
            fe::MMU_ADDRESS => self.refused.get().map_or(0, |f| f.1),
            fe::MMU_CONTROL if self.open => 0,
            o => self.regs.get(&o).copied().unwrap_or(0),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.regs.insert(offset, value);
        if offset == fe::CMD_CONTROL && value & 0x1_0000 != 0 { self.start(); }
        if offset == fe::SOFT_RESET && value == 0 && !self.stuck_reset { self.resets += 1; self.left = None; self.pending = 0; self.refused.set(None);
            self.regs.remove(&fe::MMU_CONTROL); self.regs.remove(&fe::MMU_DESCRIPTOR); }
    }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64 * 1000; }
}
impl first::Device for Exec {
    fn now_ns(&mut self) -> u64 { self.clock += 1000; self.clock }
    // The model's line fires within a millisecond of a wait.
    fn wait_event(&mut self, ms: u32) { self.clock += ms.min(1) as u64 * 1_000_000; }
    fn acknowledge(&mut self) {}
}

