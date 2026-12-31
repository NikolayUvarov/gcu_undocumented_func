// From a TFLite image network to a job of the A733's NPU service (idl/npu.wit 3.0), and the same arithmetic on the CPU
// (178-DRV-0183). The convolutions up to the average pooling become one job, a layer each; the pooling, the last 1x1 layer
// and the softmax stay on the CPU. Tensors become uint8 (int8 plus 128), planar.
// The core has one weight scale a layer, the file one a channel: the weights are written anew in 16 bits at the scale
// that takes the layer's largest weight to 32767, so the channel with the smallest scale keeps the file's 8 bits and more
// where the scales differ by less than 256. What that changes was measured against TFLite's kernels: the issue has it.
use super::job::{self, Quant};
use super::tflite::{self, Kind, Model, Tensor};
use alloc::vec::Vec;

/// Why operator `op` of the file is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused { pub op: usize, pub why: &'static str }

/// One convolution: the numbers of idl/npu.wit's `layer`, `weights` ([out][in][ky][kx], a depthwise layer's [out][ky][kx]) and biases.
pub struct Layer {
    pub width: u32, pub height: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool, pub depthwise: bool,
    pub input_at: u32, pub output_at: u32, pub input: Quant, pub weight: Quant, pub output: Quant, pub weights: Vec<i16>, pub biases: Vec<i32>,
}
/// What runs on the CPU after the last layer: the mean of each plane, a 1x1 layer with the file's own weights and scales, a softmax.
pub struct Tail { points: i32, weights: Vec<i8>, biases: Vec<i32>, factors: Vec<f64>, zero_in: i32, zero_out: i32, lowest: i32, beta: f64 }
pub struct Net { pub layers: Vec<Layer>, pub tail: Tail, pub arena: u32 }

/// A sum times a float scale below 1, to the nearest, a half to the even: the core's arithmetic, in integers. The same as
/// `job::requantize_sum` for sums of 32 bits, without its 128-bit products.
#[derive(Clone, Copy)]
pub struct Factor { mantissa: i64, shift: u32 }
impl Factor {
    pub fn new(scale: f32) -> Factor {
        let bits = scale.to_bits();
        Factor { mantissa: (bits & 0x7f_ffff | 0x80_0000) as i64, shift: 150 - (bits >> 23 & 0xff) }
    }
    pub fn apply(&self, sum: i32) -> i32 {
        if self.shift > 57 { return 0; } // below a half: 2^31 * 2^24 / 2^58 is an eighth
        let product = sum as i64 * self.mantissa;
        let (whole, rest, half) = (product >> self.shift, product & ((1 << self.shift) - 1), 1i64 << (self.shift - 1));
        (whole + (rest > half || (rest == half && whole & 1 == 1)) as i64) as i32
    }
}

impl Layer {
    fn out_side(&self, n: u32) -> u32 { if self.pad { n.div_ceil(self.stride) } else { (n - self.kernel) / self.stride + 1 } }
    pub fn out_width(&self) -> u32 { self.out_side(self.width) }
    pub fn out_height(&self) -> u32 { self.out_side(self.height) }
    pub fn in_bytes(&self) -> u32 { self.width * self.height * self.in_ch }
    pub fn out_bytes(&self) -> u32 { self.out_width() * self.out_height() * self.out_ch }
    pub fn multiplications(&self) -> u64 { self.weights.len() as u64 * (self.out_width() * self.out_height()) as u64 }
    /// Its parameters as `load` takes them, after those in `out`: the weights, filled up to 4 bytes, then the biases.
    pub fn parameters(&self, out: &mut Vec<u8>) {
        out.extend(self.weights.iter().flat_map(|w| w.to_le_bytes()));
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend(self.biases.iter().flat_map(|b| b.to_le_bytes()));
    }
    /// The layer on the CPU: `input` planar, `sums` room of its own, the output into `out`.
    pub fn run(&self, input: &[u8], sums: &mut Vec<i32>, out: &mut Vec<u8>) {
        let (w, h, kernel, stride) = (self.width as usize, self.height as usize, self.kernel as usize, self.stride as usize);
        let (ow, oh, each) = (self.out_width() as usize, self.out_height() as usize, if self.depthwise { 1 } else { self.in_ch as usize });
        let before = |n: u32| if !self.pad { 0 } else if self.stride == 2 { job::before_stride2(n, self.kernel) as usize } else { kernel / 2 };
        let (top, left) = (before(self.height), before(self.width));
        // The output points whose kernel column or row `k` lies in an image of `n`.
        let within = |k: usize, before: usize, n: usize, points: usize| before.saturating_sub(k).div_ceil(stride)..points.min((n + before - k).div_ceil(stride));
        let (factor, zero, lowest) = (Factor::new((self.input.scale * self.weight.scale) / self.output.scale), self.input.zero as i32, if self.relu { self.output.zero as i32 } else { 0 });
        out.clear();
        for (o, weights) in self.weights.chunks_exact(each * kernel * kernel).enumerate() {
            sums.clear();
            sums.resize(ow * oh, self.biases[o]);
            for (i, square) in weights.chunks_exact(kernel * kernel).enumerate() {
                let plane = &input[(if self.depthwise { o } else { i }) * w * h..][..w * h];
                for (k, &weight) in square.iter().enumerate() {
                    let (ky, kx, weight) = (k / kernel, k % kernel, weight as i32);
                    let columns = within(kx, left, w, ow);
                    for y in within(ky, top, h, oh) {
                        let from = (y * stride + ky - top) * w + columns.start * stride + kx - left;
                        for (sum, &v) in sums[y * ow..][columns.clone()].iter_mut().zip(plane[from..].iter().step_by(stride)) { *sum += weight * (v as i32 - zero); }
                    }
                }
            }
            out.extend(sums.iter().map(|&sum| (factor.apply(sum) + self.output.zero as i32).clamp(lowest, 255) as u8));
        }
    }
}

impl Tail {
    /// The last layer's outputs and the softmax's, int8 as the file's, from the job's output.
    pub fn run(&self, last: &[u8]) -> (Vec<i8>, Vec<i8>) {
        // The mean of a plane in int8, a half away from zero.
        let means: Vec<i32> = last.chunks_exact(self.points as usize).map(|p| { let sum: i32 = p.iter().map(|&v| v as i32 - 128).sum(); (sum + if sum > 0 { self.points / 2 } else { -(self.points / 2) }) / self.points }).collect();
        let outputs: Vec<i8> = self.weights.chunks_exact(means.len()).enumerate().map(|(o, w)| {
            let sum = self.biases[o] + w.iter().zip(&means).map(|(&w, &m)| w as i32 * (m - self.zero_in)).sum::<i32>();
            (job::libm_round(sum as f64 * self.factors[o]) as i32 + self.zero_out).clamp(self.lowest, 127) as i8
        }).collect();
        let highest = outputs.iter().copied().max().unwrap_or(0);
        let powers: Vec<f64> = outputs.iter().map(|&v| exp((v as i32 - highest as i32) as f64 * self.beta)).collect();
        let whole: f64 = powers.iter().sum();
        let scores = powers.iter().map(|p| (job::libm_round(p / whole * 256.0) as i32 - 128).clamp(-128, 127) as i8).collect();
        (outputs, scores)
    }
}
// e to a power of 0 or below: the halvings of 2 taken out, then the series.
fn exp(x: f64) -> f64 {
    let halvings = (-x / core::f64::consts::LN_2) as i32;
    if halvings > 60 { return 0.0; }
    let rest = x + halvings as f64 * core::f64::consts::LN_2;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..20 { term *= rest / n as f64; sum += term; }
    sum / (1u64 << halvings) as f64
}

// A tensor of the file as an int8 image of at most 1 MiB, the service's pool: height, width, channels, its scale, and its
// zero point as uint8.
fn image(t: &Tensor) -> Option<(u32, u32, u32, Quant)> {
    let (&[1, h, w, ch], &[scale], &[zero]) = (&t.shape[..], &t.scales[..], &t.zeros[..]) else { return None };
    (t.kind == tflite::INT8 && scale.is_finite() && scale > 0.0 && (-128..=127).contains(&zero) && [h, w, ch].iter().all(|n| (1..=8192).contains(n)) && h as u64 * w as u64 * ch as u64 <= 1 << 20).then_some((h, w, ch, Quant { scale, zero: (zero + 128) as u8 }))
}
// A layer's constants: weights, a scale each output channel (one for all repeated), biases.
fn constants<'a>(weights: &Tensor<'a>, bias: &Tensor<'a>, count: usize, channels: usize) -> Option<(&'a [u8], Vec<f64>, Vec<i32>)> {
    if weights.kind != tflite::INT8 || bias.kind != tflite::INT32 || weights.data.len() != count || bias.data.len() != 4 * channels || weights.zeros.iter().any(|&z| z != 0) { return None; }
    if weights.scales.iter().any(|s| !(s.is_finite() && *s > 0.0)) || ![1, channels].contains(&weights.scales.len()) { return None; }
    let scales = (0..channels).map(|o| weights.scales[if weights.scales.len() == 1 { 0 } else { o }] as f64).collect();
    Some((weights.data, scales, bias.data.chunks_exact(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()))
}

/// The layers' weights at one scale in 16 bits and the biases in units of it, or none where a sum of the layer could pass
/// 32 bits: `weight(o, i)` is the file's, `each` a kernel's number of them, `far` the input's farthest value from its zero.
fn widened(weight: impl Fn(usize, usize) -> i8, each: usize, scales: &[f64], biases: &[i32], far: i64) -> Option<(f32, Vec<i16>, Vec<i32>)> {
    let largest = |o: usize| (0..each).map(|i| (weight(o, i) as i32).abs()).max().unwrap_or(0) as f64;
    let most = scales.iter().enumerate().map(|(o, s)| s * largest(o)).fold(0.0, |a: f64, b| if b > a { b } else { a });
    let scale = (most / 32767.0) as f32;
    if !(scale.is_finite() && scale > 0.0) { return None; }
    let (mut weights, mut sums) = (Vec::with_capacity(each * scales.len()), Vec::with_capacity(scales.len()));
    for (o, s) in scales.iter().enumerate() {
        let to = s / scale as f64;
        weights.extend((0..each).map(|i| job::libm_round(weight(o, i) as f64 * to) as i16));
        let bias = job::libm_round(biases[o] as f64 * to);
        let reach = weights[o * each..].iter().map(|&w| (w as i64).abs()).sum::<i64>() * far;
        if !(bias.abs() + reach as f64 <= i32::MAX as f64) { return None; }
        sums.push(bias as i32);
    }
    Some((scale, weights, sums))
}

impl Net {
    /// The network in `model`. With `reuse` each tensor takes the place of the last but one, else every tensor is kept.
    pub fn convert(model: &Model, reuse: bool) -> Result<Net, Refused> {
        let (mut layers, mut at) = (Vec::new(), model.input);
        let mut ops = model.ops.iter().enumerate().peekable();
        while let Some((n, op)) = ops.next_if(|(_, op)| matches!(op.kind, Kind::Conv | Kind::DepthwiseConv)) {
            let no = |why| Refused { op: n, why };
            let &[input, weights, bias] = &op.inputs[..] else { return Err(no("NOT THREE INPUTS")) };
            if input != at { return Err(no("NOT ONE LAYER AFTER ANOTHER")); }
            let (weights, t) = (&model.tensors[weights], &model.tensors);
            let (Some((height, width, in_ch, from)), Some((out_h, out_w, out_ch, to))) = (image(&t[input]), image(&t[op.output])) else { return Err(no("NOT AN INT8 IMAGE")) };
            let &[first, kernel, across, last] = &weights.shape[..] else { return Err(no("THE WEIGHTS' SHAPE")) };
            let split = op.kind == Kind::DepthwiseConv;
            // One channel that every output reads is an ordinary convolution, whatever the file calls it.
            let depthwise = split && in_ch != 1;
            if kernel != across || !(1..=7).contains(&kernel) || op.stride.0 != op.stride.1 || (first, last) != if split { (1, out_ch) } else { (out_ch, in_ch) } || (depthwise && in_ch != out_ch) { return Err(no("THE WEIGHTS' SHAPE")); }
            let (each, channels) = ((kernel * kernel * if split { 1 } else { in_ch }) as usize, out_ch as usize);
            let Some((data, scales, biases)) = constants(weights, &t[bias], each * channels, channels) else { return Err(no("THE WEIGHTS OR BIASES")) };
            // The core clamps at 255 and, with `relu`, at the output's zero: a limit of 6 must be the first.
            if op.activation == tflite::RELU6 && to.zero as f64 + 6.0 / (to.scale as f64) < 254.5 || ![0, tflite::RELU, tflite::RELU6].contains(&op.activation) { return Err(no("THE ACTIVATION")); }
            // The file's order is [o][ky][kx][i], of depthwise weights [ky][kx][o].
            let (squares, inputs) = ((kernel * kernel) as usize, if split { 1 } else { in_ch as usize });
            let weight = |o: usize, i: usize| data[if split { (i % squares) * channels + o } else { (o * squares + i % squares) * inputs + i / squares }] as i8;
            let Some((scale, weights, biases)) = widened(weight, each, &scales, &biases, (from.zero as i64).max(255 - from.zero as i64)) else { return Err(no("A SUM PAST 32 BITS")) };
            let whole = (from.scale * scale) / to.scale;
            if !(whole >= f32::MIN_POSITIVE && whole < 1.0) { return Err(no("A SCALE OF 1 OR MORE")); }
            let layer = Layer { width, height, in_ch, out_ch, kernel, stride: op.stride.0, pad: op.same && kernel > 1, relu: op.activation != 0, depthwise, input_at: 0, output_at: 0,
                input: from, weight: Quant { scale, zero: 0 }, output: to, weights, biases };
            if !(1..=2).contains(&layer.stride) || (!layer.pad && kernel > width.min(height)) || (layer.out_width(), layer.out_height()) != (out_w, out_h) { return Err(no("THE OUTPUT'S SHAPE")); }
            layers.push(layer);
            at = op.output;
        }
        let end = |why| Refused { op: layers.len(), why };
        let rest: Vec<&tflite::Op> = ops.map(|(_, op)| op).collect();
        let &[pool, dense, reshape, softmax] = &rest[..] else { return Err(end("NOT A POOLING, A LAYER, A RESHAPE AND A SOFTMAX AT THE END")) };
        if layers.is_empty() || [pool.kind, dense.kind, reshape.kind, softmax.kind] != [Kind::AveragePool, Kind::Conv, Kind::Reshape, Kind::Softmax] { return Err(end("NOT A POOLING, A LAYER, A RESHAPE AND A SOFTMAX AT THE END")); }
        if [pool.inputs.first(), dense.inputs.first(), reshape.inputs.first(), softmax.inputs.first()] != [Some(&at), Some(&pool.output), Some(&dense.output), Some(&reshape.output)] || softmax.output != model.output { return Err(end("NOT ONE LAYER AFTER ANOTHER")); }
        let t = &model.tensors;
        let (Some((height, width, channels, last)), Some((1, 1, pooled, mean)), Some((1, 1, outputs, to))) = (image(&t[at]), image(&t[pool.output]), image(&t[dense.output])) else { return Err(end("THE LAST LAYERS' SHAPES")) };
        if pooled != channels || mean != last || pool.filter != (width, height) || pool.activation != 0 || ![0, tflite::RELU6, tflite::RELU].contains(&dense.activation) { return Err(end("THE POOLING")); }
        let &[_, weights, bias] = &dense.inputs[..] else { return Err(end("NOT THREE INPUTS")) };
        if t[weights].shape != [outputs, 1, 1, channels] || dense.activation != 0 { return Err(end("THE LAST LAYER")); }
        let Some((data, scales, biases)) = constants(&t[weights], &t[bias], (outputs * channels) as usize, outputs as usize) else { return Err(end("THE LAST LAYER'S WEIGHTS")) };
        let tail = Tail { points: (width * height) as i32, weights: data.iter().map(|&w| w as i8).collect(), biases, factors: scales.iter().map(|s| mean.scale as f64 * s / to.scale as f64).collect(),
            zero_in: mean.zero as i32 - 128, zero_out: to.zero as i32 - 128, lowest: -128, beta: softmax.beta as f64 * to.scale as f64 };
        let mut net = Net { layers, tail, arena: 0 };
        net.place(reuse);
        Ok(net)
    }

    // Where each tensor lies, on lines of 64 bytes: one after another, or in turn at the arena's two ends.
    fn place(&mut self, reuse: bool) {
        let sizes: Vec<u32> = self.layers.iter().take(1).map(|l| l.in_bytes()).chain(self.layers.iter().map(|l| l.out_bytes())).map(|n| n.next_multiple_of(64)).collect();
        self.arena = if reuse { sizes.windows(2).map(|p| p[0] + p[1]).max().unwrap_or(0) } else { sizes.iter().sum() };
        let mut next = 0;
        let places: Vec<u32> = sizes.iter().enumerate().map(|(n, size)| if reuse { if n % 2 == 0 { 0 } else { self.arena - size } } else { next += size; next - size }).collect();
        for (layer, p) in self.layers.iter_mut().zip(places.windows(2)) { (layer.input_at, layer.output_at) = (p[0], p[1]); }
    }

    /// The parameters `load` takes, layer after layer.
    pub fn parameters(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for l in &self.layers { l.parameters(&mut out); }
        out
    }
    /// The layers on the CPU, `each` given every layer's output; the last one's.
    pub fn run(&self, input: &[u8], mut each: impl FnMut(usize, &[u8])) -> Vec<u8> {
        let (mut sums, mut from, mut to) = (Vec::new(), input.to_vec(), Vec::new());
        for (l, layer) in self.layers.iter().enumerate() {
            layer.run(&from, &mut sums, &mut to);
            each(l, &to);
            core::mem::swap(&mut from, &mut to);
        }
        from
    }
}

/// The tests' own pictures, 96 x 96 grey: drawn figures, blocks, stripes, noise and a plain one. The logits TFLite's
/// reference kernels give for them are `PICTURE_LOGITS` (tests/data/person_detect/logits.py).
pub const PICTURES: usize = 8;
pub const PICTURE_LOGITS: [[i8; 2]; PICTURES] = [[87, -88], [91, -93], [46, -47], [65, -67], [-65, 62], [90, -88], [51, -51], [38, -41]];
pub fn picture(n: usize) -> Vec<u8> {
    let noise = |v: usize| ((v as u32).wrapping_mul(2_654_435_761).wrapping_add(n as u32 * 97) ^ (v as u32) << 7).wrapping_mul(1_103_515_245) >> 24;
    // A head, a body and two legs, `size` 48 for the picture's whole height.
    let figure = |x: i32, y: i32, size: i32| {
        let (x, y) = ((x - 48) * 48 / size, (y - 48) * 48 / size);
        x * x + (y + 32) * (y + 32) < 81 || (x * x * 4 + y * y < 484) || ((8..44).contains(&y) && (3..9).contains(&x.abs()))
    };
    (0..96 * 96).map(|i: usize| {
        let (x, y) = ((i % 96) as i32, (i / 96) as i32);
        (match n {
            0 => if figure(x, y, 44) { 50 } else { 190 + x / 4 },
            1 => if figure(x, y, 44) { 210 } else { 40 + y / 3 },
            2 => 40 + x + y / 2,
            3 => noise((y / 12 * 8 + x / 12) as usize) as i32,
            4 => if (x + y) / 8 % 2 == 0 { 60 } else { 180 },
            5 => noise(i) as i32,
            6 => 128,
            _ => if figure(x, y, 30) { 70 } else { 100 + noise((y / 6 * 16 + x / 6) as usize) as i32 / 2 },
        }) as u8
    }).collect()
}
