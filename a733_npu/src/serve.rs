// The NPU service's jobs for its client (idl/npu.wit 1.0): one loaded job of one or two layers, built at the board
// check's shape layout, and one run kept at a time. It serves one badge, and each job and run answers only the badge
// that made it (KRN's review of 2026-12-16). Generic over the device: a host model runs it too.
use crate::{fe, first, job, mmu};

pub const MAX_LAYERS: usize = 2;
pub const MAX_TENSOR: usize = 8192;
pub const MAX_PARAMETERS: usize = 12288;
/// The weights of a layer as the core runs it (a stride-2 layer's lowered ones included), and its output channels.
const MAX_WEIGHTS: usize = 4608;
const MAX_CHANNELS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, TooLarge, NotFound, Busy, Pending, Reset, Fault, Quarantined, Unavailable, Denied }

/// One layer as a client describes it (idl/npu.wit `layer`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer { pub width: u32, pub height: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool, pub quant: [job::Quant; 3] }
impl Layer {
    fn weights(&self) -> usize { (self.in_ch * self.out_ch * self.kernel * self.kernel) as usize }
    fn out_side(&self) -> (u32, u32) {
        let f = |n: u32| if self.stride == 2 { if self.pad { n.div_ceil(2) } else { (n.saturating_sub(self.kernel)) / 2 + 1 } } else if self.pad { n } else { (n + 1).saturating_sub(self.kernel) };
        (f(self.width), f(self.height))
    }
    fn out_bytes(&self) -> usize { let (w, h) = self.out_side(); (w * h * self.out_ch) as usize }
    fn in_bytes(&self) -> usize { (self.width * self.height * self.in_ch) as usize }
}

/// A finished run: microseconds from the submit to the core's event, and the output's bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run { pub micros: u32, pub bytes: u32 }

pub struct Service {
    engine: fe::Engine, ready: bool, identity: [u32; 3], client: Option<u64>, owner: u64,
    layers: [Option<Layer>; MAX_LAYERS], parameters: [u8; MAX_PARAMETERS], biases: [[i32; MAX_CHANNELS]; MAX_LAYERS], command_bytes: u32,
    run: u32, in_flight: Option<(u32, u64, u64)>, finished: Option<(u32, Run, u64)>, pub runs: u64, pub resets: u32, pub faults: u32,
}

fn rd(pool: *mut u8, at: usize) -> u8 { unsafe { core::ptr::read_volatile(pool.add(at)) } }
fn wr(pool: *mut u8, at: usize, v: u8) { unsafe { core::ptr::write_volatile(pool.add(at), v) } }

impl Service {
    /// A service for the core behind `dev`, serving the badge `client` (none: it refuses every call): its page tables
    /// written past the job's part of the pool (`first::POOL_BYTES`, device address `base`), reset and initialised, or
    /// unavailable when that fails.
    pub fn new(dev: &mut impl first::Device, pool: *mut u8, base: u64, client: Option<u64>) -> Service {
        let tables = mmu::build(pool, base, first::POOL_NEEDED, &first::REACH);
        let mut engine = fe::Engine::new(tables.unwrap_or(mmu::Tables { descriptor: 0, flush: 0 }));
        let identity = first::IDENTITY.map(|(offset, _)| dev.read(offset));
        let ready = tables.is_ok() && identity.iter().zip(first::IDENTITY).all(|(&v, (_, want))| v == want) && engine.reset(dev).is_ok() && engine.init(dev).is_ok();
        Service { engine, ready, identity, client, owner: 0, layers: [None; MAX_LAYERS], parameters: [0; MAX_PARAMETERS], biases: [[0; MAX_CHANNELS]; MAX_LAYERS], command_bytes: 0,
            run: 0, in_flight: None, finished: None, runs: 0, resets: 0, faults: 0 }
    }
    pub fn status(&self) -> ([u32; 3], bool) { (self.identity, self.layers[0].is_some()) }
    pub fn quarantined(&self) -> bool { matches!(self.engine.state, fe::State::Quarantined(_)) }
    /// Whether `badge` is the client served.
    pub fn serves(&self, badge: u64) -> Result<(), Error> { if self.client == Some(badge) { Ok(()) } else { Err(Error::Denied) } }

    // Layer `l` as the core runs it (a stride-2 first layer lowered, its weights into `lowered`).
    fn conv<'a>(&'a self, l: usize, lowered: &'a mut [u8]) -> Result<job::Conv<'a>, Error> {
        let s = self.layers[l].ok_or(Error::NotFound)?;
        let w_at: usize = self.layers.iter().flatten().take(l).map(|x| x.weights()).sum();
        let bias = &self.biases[l][..s.out_ch as usize];
        let user = job::Conv { width: s.width, height: s.height, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: false, fc: false,
            input: s.quant[0], weight: s.quant[1], output: s.quant[2], weights: &self.parameters[w_at..w_at + s.weights()], bias };
        if s.stride == 2 { job::lower_stride2(&user, lowered).map_err(|_| Error::Malformed) } else { Ok(user) }
    }

    /// Builds the job into the pool (device address `base`, `first::POOL_NEEDED` bytes), replacing the loaded one.
    pub fn load(&mut self, badge: u64, pool: *mut u8, base: u64, layers: &[Layer], parameters: &[u8]) -> Result<(), Error> {
        self.serves(badge)?;
        if self.in_flight.is_some() { return Err(Error::Busy); }
        self.owner = badge;
        if layers.is_empty() { return Err(Error::Malformed); }
        if layers.len() > MAX_LAYERS || parameters.len() > MAX_PARAMETERS || layers.iter().any(|l| l.weights() > MAX_WEIGHTS || l.out_ch as usize > MAX_CHANNELS) { return Err(Error::TooLarge); }
        let weights: usize = layers.iter().map(|l| l.weights()).sum();
        if parameters.len() != weights + layers.iter().map(|l| 4 * l.out_ch as usize).sum::<usize>() { return Err(Error::Malformed); }
        // Only the first layer may have stride 2: its input is reshuffled before the run. A second layer reads the first's output.
        if layers.iter().skip(1).any(|l| l.stride != 1) || layers.iter().any(|l| l.stride != 1 && l.stride != 2) { return Err(Error::Malformed); }
        if let [a, b] = layers {
            let (w, h) = a.out_side();
            if (b.width, b.height, b.in_ch) != (w, h, a.out_ch) || b.quant[0] != a.quant[2] { return Err(Error::Malformed); }
        }
        if layers.iter().any(|l| l.in_bytes() > MAX_TENSOR || l.out_bytes() > MAX_TENSOR) { return Err(Error::TooLarge); }
        self.layers = [None; MAX_LAYERS];
        self.finished = None;
        for (slot, l) in self.layers.iter_mut().zip(layers) { *slot = Some(*l); }
        self.parameters[..parameters.len()].copy_from_slice(parameters);
        let mut at = weights;
        for (l, layer) in layers.iter().enumerate() {
            for o in 0..layer.out_ch as usize { self.biases[l][o] = i32::from_le_bytes([parameters[at], parameters[at + 1], parameters[at + 2], parameters[at + 3]]); at += 4; }
        }
        let built = {
            let mut lowered = [0u8; MAX_WEIGHTS];
            let mut none = [0u8; 0];
            match self.conv(0, &mut lowered) {
                Err(e) => Err(e),
                Ok(c0) if c0.tensor_bytes(c0.in_ch) > MAX_TENSOR => Err(Error::TooLarge),
                Ok(c0) => {
                    let op0 = job::Op { conv: c0, layout: job::Layout { descriptor: first::SHAPE_DESCRIPTORS[0], coefficients: first::SHAPE_COEFFICIENTS[0], input: first::SHAPE_INPUT, output: first::SHAPE_OUTPUTS[0] } };
                    let head = unsafe { core::slice::from_raw_parts_mut(pool, first::SHAPE_HEAD) };
                    head.fill(0);
                    let ops = if layers.len() == 2 {
                        match self.conv(1, &mut none) {
                            Ok(c1) => Ok(job::build_ops(&job::A733, &[op0, job::Op { conv: c1, layout: job::Layout { descriptor: first::SHAPE_DESCRIPTORS[1],
                                coefficients: first::SHAPE_COEFFICIENTS[1], input: first::SHAPE_OUTPUTS[0], output: first::SHAPE_OUTPUTS[1] } }], base, first::POOL_NEEDED, head)),
                            Err(e) => Err(e),
                        }
                    } else { Ok(job::build_ops(&job::A733, &[op0], base, first::POOL_NEEDED, head)) };
                    match ops {
                        Ok(Ok(bytes)) => Ok(bytes),
                        Ok(Err(job::Refused::Room | job::Refused::Address)) => Err(Error::TooLarge),
                        Ok(Err(_)) => Err(Error::Malformed),
                        Err(e) => Err(e),
                    }
                }
            }
        };
        match built { Ok(bytes) => { self.command_bytes = bytes; Ok(()) } Err(e) => self.refuse(e) }
    }
    fn refuse(&mut self, e: Error) -> Result<(), Error> { self.layers = [None; MAX_LAYERS]; Err(e) }

    /// Starts the loaded job on `input` (the first layer's input tensor); its run's number.
    pub fn submit(&mut self, badge: u64, dev: &mut impl first::Device, pool: *mut u8, base: u64, input: &[u8]) -> Result<u32, Error> {
        self.serves(badge)?;
        if !self.ready { return Err(Error::Unavailable); }
        if matches!(self.engine.state, fe::State::Quarantined(_)) { return Err(Error::Quarantined); }
        if self.in_flight.is_some() { return Err(Error::Busy); }
        let first_layer = self.layers[0].filter(|_| self.owner == badge).ok_or(Error::NotFound)?;
        if input.len() != first_layer.in_bytes() { return Err(Error::Malformed); }
        if first_layer.stride == 2 {
            let mut lowered = [0u8; MAX_WEIGHTS];
            let c = self.conv(0, &mut lowered)?;
            let (w, h) = (first_layer.width as usize, first_layer.height as usize);
            job::reshuffle2(&c, |z, y, x| (y < h && x < w).then(|| input[(z * h + y) * w + x]), |i, v| wr(pool, first::SHAPE_INPUT + i, v));
        } else {
            for (i, &v) in input.iter().enumerate() { wr(pool, first::SHAPE_INPUT + i, v); }
        }
        match self.engine.submit(dev, base, self.command_bytes, 0, first::JOB_TIMEOUT_MS) {
            Ok(_) => {}
            Err(fe::Refused::Busy) => return Err(Error::Busy),
            Err(fe::Refused::Quarantined(_)) => return Err(Error::Quarantined),
            Err(_) => return Err(Error::Unavailable),
        }
        self.run = self.run.wrapping_add(1);
        self.in_flight = Some((self.run, dev.now_ns(), badge));
        self.finished = None;
        Ok(self.run)
    }

    /// Waits up to `timeout_ms` (at most the job's deadline) for run `run`.
    pub fn wait(&mut self, badge: u64, dev: &mut impl first::Device, run: u32, timeout_ms: u32) -> Result<Run, Error> {
        self.serves(badge)?;
        if let Some((done, r, by)) = self.finished { if done == run && by == badge { return Ok(r); } }
        let Some((current, start, by)) = self.in_flight else { return Err(Error::NotFound) };
        if current != run || by != badge { return Err(Error::NotFound); }
        let waited = dev.now_ns();
        loop {
            let now = dev.now_ns();
            let outcome = self.engine.check(dev, (now - start) / 1_000_000);
            dev.acknowledge();
            match outcome {
                fe::Outcome::Done(_) => {
                    let last = self.layers.iter().flatten().last().copied().ok_or(Error::NotFound)?;
                    let r = Run { micros: ((now - start) / 1000) as u32, bytes: last.out_bytes() as u32 };
                    self.in_flight = None;
                    self.finished = Some((run, r, badge));
                    self.runs += 1;
                    return Ok(r);
                }
                fe::Outcome::Reset { faults, .. } => {
                    self.in_flight = None;
                    self.resets += 1;
                    self.ready = self.engine.init(dev).is_ok();
                    if faults != 0 { self.faults += 1; return Err(Error::Fault); }
                    return Err(Error::Reset);
                }
                fe::Outcome::Quarantined(_) => { self.in_flight = None; return Err(Error::Quarantined); }
                fe::Outcome::Pending | fe::Outcome::Stale(_) => {
                    if (dev.now_ns() - waited) / 1_000_000 >= timeout_ms.min(first::JOB_TIMEOUT_MS as u32 + 10) as u64 { return Err(Error::Pending); }
                    let left = (first::JOB_TIMEOUT_MS as u32).saturating_sub(((dev.now_ns() - start) / 1_000_000) as u32).max(1);
                    dev.wait_event(left);
                }
            }
        }
    }

    /// The finished run's output from `offset`, at most `out.len()` bytes; how many.
    pub fn read(&self, badge: u64, pool: *mut u8, run: u32, offset: usize, out: &mut [u8]) -> Result<usize, Error> {
        self.serves(badge)?;
        let Some((done, r, by)) = self.finished else { return Err(Error::NotFound) };
        if done != run || by != badge { return Err(Error::NotFound); }
        if offset >= r.bytes as usize { return Err(Error::Malformed); }
        let at = if self.layers[1].is_some() { first::SHAPE_OUTPUTS[1] } else { first::SHAPE_OUTPUTS[0] };
        let n = (r.bytes as usize).saturating_sub(offset).min(out.len());
        for (i, slot) in out[..n].iter_mut().enumerate() { *slot = rd(pool, at + offset + i); }
        Ok(n)
    }
}
