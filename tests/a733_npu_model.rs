// The A733 NPU model core of the host tests (178-DRV-0154): included by tests/a733_npu_first_host.rs and
// tests/a733_npu_serve_host.rs, which declare the `fe`, `job` and `first` modules it uses.
// How the model reads the descriptor's y strides: as the fourth and fifth board runs (2026-12-16) showed this core doing
// (the distance between channels in bytes; the default), or as Mesa's code means them (rows per plane). Bytes outside
// the pool are neither read (0) nor written.
#[derive(Clone, Copy, PartialEq)]
enum Kind { Mesa, Bytes }

// The jobs the board check builds, so the model knows the weights of the coefficient stream it finds.
fn conv_stream(c: &job::Conv) -> Vec<u8> {
    let mut buf = vec![0u8; job::coefficient_room(&job::A733, c)];
    let n = job::coefficients(&job::A733, c, &mut buf).unwrap();
    buf.truncate(n);
    buf
}
fn known() -> Vec<(Vec<u8>, Vec<u8>)> {
    let a = job::affine();
    let c = a.conv();
    let mut list = vec![(conv_stream(&c), c.weights.to_vec())];
    let zeros = first::zero_weights(&c);
    list.push((conv_stream(&job::Conv { weights: &zeros, bias: &first::PROBE_BIAS, ..c }), zeros.to_vec()));
    let one = first::one_weight(&c);
    list.push((conv_stream(&job::Conv { weights: &one, bias: &[0, 0, 0], ..c }), one.to_vec()));
    let four = first::four_channels(&c);
    list.push((conv_stream(&job::Conv { in_ch: 4, weights: &four, ..c }), four.to_vec()));
    let layers: Vec<(first::Shape, usize)> = first::SHAPES.iter().map(|s| (*s, 0)).chain(first::TWO_LAYERS.iter().enumerate().map(|(l, s)| (*s, l))).collect();
    for (s, l) in layers {
        let n = (s.out_ch * if s.depthwise { 1 } else { s.in_ch } * s.kernel * s.kernel) as usize;
        let w: Vec<u8> = (0..n).map(|i| first::shape_weight(i, i / (n / s.out_ch as usize))).collect();
        let b: Vec<i32> = (0..s.out_ch as usize).map(first::shape_bias).collect();
        let q = first::shape_quant(l);
        let user = job::Conv { width: s.side, height: s.side, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: s.depthwise, fc: false,
            input: q[0], weight: q[1], output: q[2], weights: &w, bias: &b };
        let mut lowered = vec![0u8; 4 * n];
        let (mut rw, mut rb) = (vec![0u8; n], vec![0i32; s.out_ch as usize]);
        let c = if s.stride == 2 { job::lower_stride2(&user, &mut lowered).unwrap() } else if s.per_channel {
            let scales: Vec<f32> = (0..s.out_ch as usize).map(first::shape_scale).collect();
            let zeros: Vec<u8> = (0..s.out_ch as usize).map(first::shape_zero).collect();
            let wq = job::requantize(&user, &job::PerChannel { scales: &scales, zeros: &zeros }, &mut rw, &mut rb).unwrap();
            job::Conv { weight: wq, weights: &rw, bias: &rb, ..user }
        } else { user };
        list.push((conv_stream(&c), c.weights.to_vec()));
    }
    // The addition and the probes' identity on two channels.
    let (mut aw, mut ab) = (vec![0u8; 32], vec![0i32; 4]);
    let add = job::lower_add(16, 16, 4, first::SHAPE_QUANT[0], job::Quant { scale: 1.0 / 32.0, zero: 100 }, job::Quant { scale: 1.0 / 16.0, zero: 90 }, &mut aw, &mut ab).unwrap();
    list.push((conv_stream(&add), add.weights.to_vec()));
    // The int16 probes' identities with diagonal weights 1 and 0.
    for d in [1u8, 0] {
        let w = [d, 0, 0, d];
        let q = [job::Quant { scale: 1.0, zero: 0 }, job::Quant { scale: 0.5, zero: 0 }, job::Quant { scale: 1.0, zero: 0 }];
        list.push((conv_stream(&job::Conv::pointwise(16, 16, 2, 2, q, &w, &[0, 0])), w.to_vec()));
    }
    // The fully connected layer and the bands' job.
    let fw: Vec<u8> = (0..4096).map(|i| first::shape_weight(i, i / 256)).collect();
    let fb: Vec<i32> = (0..16).map(first::shape_bias).collect();
    let fc = job::Conv { width: 256, height: 1, in_ch: 1, out_ch: 16, kernel: 1, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: true,
        input: first::SHAPE_QUANT[0], weight: first::SHAPE_QUANT[1], output: first::SHAPE_QUANT[2], weights: &fw, bias: &fb };
    list.push((conv_stream(&fc), fw.clone()));
    let bw: Vec<u8> = (0..2304).map(|i| first::shape_weight(i, i / 144)).collect();
    let band = job::Conv { width: 50, height: 10, in_ch: 16, out_ch: 16, kernel: 3, pad: false, relu: false, tiling_stride: 1, depthwise: false, fc: false,
        input: first::SHAPE_QUANT[0], weight: first::SHAPE_QUANT[1], output: first::SHAPE_QUANT[2], weights: &bw, bias: &fb };
    list.push((conv_stream(&band), bw.clone()));
    let probe = [2u8, 0, 0, 2];
    let q = [job::Quant { scale: 1.0, zero: 0 }, job::Quant { scale: 0.5, zero: 0 }, job::Quant { scale: 1.0, zero: 0 }];
    list.push((conv_stream(&job::Conv::pointwise(16, 16, 2, 2, q, &probe, &[0, 0])), probe.to_vec()));
    list
}

// A core that, when started, reads its commands from the pool: a WAIT first means a stream that never ends; otherwise
// it runs each NN job the commands name, in order, with the arithmetic Mesa's encoding implies, then raises event 4.
struct Exec { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, clock: u64, pending: u32, left: Option<u32>, kind: Kind, known: Vec<(Vec<u8>, Vec<u8>)>,
    transpose_kernel: bool, identity: [u32; 3], skew: i32, never: bool, stuck_reset: bool, starts: u32, resets: u32 }
impl Exec {
    fn new(pool: *mut u8, base: u64) -> Self {
        Exec { regs: HashMap::new(), pool, base, clock: 0, pending: 0, left: None, kind: Kind::Bytes, known: known(), transpose_kernel: false,
            identity: [0x9000, 0x9202, 0x1000_003b], skew: 0, never: false, stuck_reset: false, starts: 0, resets: 0 }
    }
    fn inside(&self, address: u64) -> bool { address >= self.base && address < self.base + first::POOL_NEEDED as u64 }
    fn byte(&self, address: u64) -> u8 { if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) } } else { 0 } }
    fn put(&self, address: u64, v: u8) { if self.inside(address) { unsafe { *self.pool.add((address - self.base) as usize) = v; } } }
    fn word(&self, address: u64) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| self.byte(address + b as u64))) }
    fn start(&mut self) {
        self.starts += 1;
        let at = self.regs[&fe::CMD_ADDRESS] as u64;
        if self.word(at) >> 27 == 7 || self.never { return; } // WAIT: never ends
        let descriptors: Vec<u64> = (0..job::command_words(job::MAX_OPS) as u64 / 2).map(|i| (self.word(at + 8 * i), self.word(at + 8 * i + 4)))
            .filter(|&(h, _)| h == 0x0801_0428).map(|(_, v)| v as u64).collect();
        for descriptor in descriptors { self.run_job(descriptor); }
        self.left = Some(2);
    }
    fn run_job(&mut self, descriptor: u64) {
        let d: [u32; job::DESCRIPTOR_WORDS] = std::array::from_fn(|i| self.word(descriptor + 4 * i as u64));
        let (coef, input, output) = (((d[5] & 0x3ff_ffff) as u64) << 6, d[6] as u64, d[7] as u64);
        // The model cannot decode the stream: it finds the job whose stream it is.
        // Its weights' part, that is: the bias words at its end may be a probe's own.
        let biases = 4 * (d[4] & 0x3fff) as usize;
        let (s, weights) = self.known.iter().find(|(s, _)| s.len() > biases && s[..s.len() - biases].iter().enumerate().all(|(i, &b)| self.byte(coef + i as u64) == b))
            .expect("a job the model knows").clone();
        let field = |w: usize, shift: u32, width: u32| ((d[w] >> shift) & ((1u32 << width) - 1)) as i64;
        // The kernel's width (word 0) and height (word 8): square but for a fully connected job's view.
        let (k, kyn, nz, out_ch) = (field(0, 2, 4), field(8, 12, 4), field(0, 6, 14), field(4, 0, 14));
        let (w, h, ow, oh) = (field(1, 6, 13), field(1, 19, 13), field(3, 6, 13), field(3, 19, 13));
        let pad = if field(4, 16, 1) == 1 { 8 - field(2, 0, 3) } else { 0 };
        let (relu, border, depthwise) = (field(2, 24, 1) == 1, field(15, 2, 16), field(22, 17, 1) == 1);
        let kz = if depthwise { 1 } else { nz };
        let bias: Vec<i64> = (0..out_ch).map(|oc| self.word(coef + s.len() as u64 - 4 * out_ch as u64 + 4 * oc as u64) as i32 as i64).collect();
        let (wz, oz) = (field(22, 0, 8), field(22, 8, 8) + self.skew as i64);
        let scale = job::descriptor_scale(&d);
        let f = first::Fields::read(&d);
        let (ix, iy, ox, oy) = (f.in_x_stride as u64, f.in_y_stride as u64, f.out_x_stride as u64, f.out_y_stride as u64);
        let in_at = |x: u64, y: u64, z: u64| match self.kind { Kind::Mesa => input + x + ix * y + ix * iy * z, Kind::Bytes => input + x + ix * y + iy * z };
        let out_at = |x: u64, y: u64, c: u64| match self.kind { Kind::Mesa => output + x + ox * y + ox * oy * c, Kind::Bytes => output + x + ox * y + oy * c };
        for oc in 0..out_ch { for y in 0..oh { for x in 0..ow {
            let mut acc = bias[oc as usize];
            for z in 0..kz { for ky in 0..kyn { for kx in 0..k {
                let (sy, sx) = (y + ky - pad, x + kx - pad);
                let zc = if depthwise { oc } else { z };
                let v = if sy >= 0 && sx >= 0 && sy < h && sx < w { self.byte(in_at(sx as u64, sy as u64, zc as u64)) as i64 } else { border };
                let (a, b) = if self.transpose_kernel && k == kyn { (kx, ky) } else { (ky, kx) };
                acc += (weights[(((oc * kz + z) * kyn + a) * k + b) as usize] as i64 - wz) * (v - 128);
            } } }
            // This core rounds a half step to even (the seventh board run).
            let mut q = job::round_half_even(acc as f64 * scale) + oz as f64;
            if relu { q = q.max(oz as f64); }
            self.put(out_at(x as u64, y as u64, oc as u64), q.clamp(0.0, 255.0) as u8);
        } } }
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
            o => self.regs.get(&o).copied().unwrap_or(0),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.regs.insert(offset, value);
        if offset == fe::CMD_CONTROL && value & 0x1_0000 != 0 { self.start(); }
        if offset == fe::SOFT_RESET && value == 0 && !self.stuck_reset { self.resets += 1; self.left = None; self.pending = 0; }
    }
    fn delay_us(&mut self, us: u32) { self.clock += us as u64 * 1000; }
}
impl first::Device for Exec {
    fn now_ns(&mut self) -> u64 { self.clock += 1000; self.clock }
    fn wait_event(&mut self, ms: u32) { self.clock += ms as u64 * 1_000_000; }
    fn acknowledge(&mut self) {}
}

