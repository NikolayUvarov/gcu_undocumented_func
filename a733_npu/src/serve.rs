// The NPU service's jobs for its client (idl/npu.wit 2.0): one described job of up to four layers, laid out in the pool
// by its sizes, and one run kept at a time. It serves one badge, and each job and run answers only the badge that made it
// (KRN's review of 2026-12-16). A client's bytes are read once, into memory of the service's own. Generic over the
// device: a host model runs it too.
use crate::{fe, first, job, large, mmu, words};

pub const MAX_LAYERS: usize = job::MAX_OPS;
/// A job's weights and biases: the service's own copy, which the client cannot change while the job is built.
pub const MAX_PARAMETERS: usize = 0x2_0000;
/// The weights a stride-2 layer becomes: 64 to 64 channels of 4 x 4.
pub const LOWERED: usize = 64 * 64 * 16;
/// The most memory a client lends for one call.
pub const MAX_LENT: usize = 0x10_0000;
const CHANNELS: usize = 64;
/// The pool: the commands, the descriptors, then a job's coefficients and its input, which the core reads; from the next
/// page its outputs, which it writes. The core reaches no page past them; its page tables end the pool (large.rs).
const DESCRIPTORS: usize = 0x1000;
const COEFFICIENTS: usize = 0x2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, TooLarge, NotFound, Busy, Pending, Reset, Fault, Quarantined, Unavailable, Denied }

/// One layer as a client describes it (idl/npu.wit `layer`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer { pub width: u32, pub height: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool, pub depthwise: bool, pub quant: [job::Quant; 3] }
impl Layer {
    // Its numbers within the interface's: no product of them overflows. The job builder checks the shape itself.
    fn bounded(&self) -> bool {
        [self.width, self.height, self.in_ch, self.out_ch].iter().all(|n| (1..=64).contains(n)) && (1..=7).contains(&self.kernel)
            && (self.stride == 1 || (self.stride == 2 && !self.depthwise && self.in_ch <= 16))
    }
    fn weights(&self) -> usize { (self.out_ch * if self.depthwise { 1 } else { self.in_ch } * self.kernel * self.kernel) as usize }
    fn out_side(&self) -> (u32, u32) {
        let f = |n: u32| if self.stride == 2 { if self.pad { n.div_ceil(2) } else { (n.saturating_sub(self.kernel)) / 2 + 1 } } else if self.pad { n } else { (n + 1).saturating_sub(self.kernel) };
        (f(self.width), f(self.height))
    }
    fn out_bytes(&self) -> usize { let (w, h) = self.out_side(); (w * h * self.out_ch) as usize }
    fn in_bytes(&self) -> usize { (self.width * self.height * self.in_ch) as usize }
}

/// What a job takes and gives, in bytes (idl/npu.wit `sizes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes { pub parameters: u32, pub input: u32, pub output: u32 }
/// A finished run: microseconds from the submit to the core's event, and the output's bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run { pub micros: u32, pub bytes: u32 }

/// The service's own memory for a job's parameters and for the weights a stride-2 layer becomes.
pub struct Buffers<'a> { pub parameters: &'a mut [u8; MAX_PARAMETERS], pub lowered: &'a mut [u8] }

// A described job: its layers and where its parts lie in the pool; the outputs begin at `writable` and end at `end`.
#[derive(Clone, Copy)]
struct Plan { layers: [Layer; MAX_LAYERS], count: usize, sizes: Sizes, coefficients: [usize; MAX_LAYERS], input: usize, writable: usize, outputs: [usize; MAX_LAYERS], end: usize }

pub struct Service<'a> {
    engine: fe::Engine, ready: bool, identity: [u32; 3], client: Option<u64>, owner: u64, buffers: Buffers<'a>, biases: [[i32; CHANNELS]; MAX_LAYERS],
    plan: Option<Plan>, commands: Option<u32>, // the command bytes of the job built from the plan
    run: u32, in_flight: Option<(u32, u64, u64)>, finished: Option<(u32, Run, u64)>, pub runs: u64, pub resets: u32, pub faults: u32,
}

// Layer `l` as the core runs it: a stride-2 one lowered, its weights into `lowered`.
fn conv<'a>(layers: &[Layer], l: usize, parameters: &'a [u8], biases: &'a [[i32; CHANNELS]; MAX_LAYERS], lowered: &'a mut [u8]) -> Result<job::Conv<'a>, Error> {
    let s = &layers[l];
    let at: usize = layers[..l].iter().map(|x| x.weights()).sum();
    let user = job::Conv { width: s.width, height: s.height, in_ch: s.in_ch, out_ch: s.out_ch, kernel: s.kernel, pad: s.pad, relu: s.relu, tiling_stride: 1, depthwise: s.depthwise, fc: false,
        input: s.quant[0], weight: s.quant[1], output: s.quant[2], weights: &parameters[at..at + s.weights()], bias: &biases[l][..s.out_ch as usize] };
    user.check().map_err(|_| Error::Malformed)?;
    if s.stride == 2 { job::lower_stride2(&user, lowered).map_err(|_| Error::Malformed) } else { Ok(user) }
}

impl<'a> Service<'a> {
    /// A service for the core behind `dev`, serving the badge `client` (none: it refuses every call): the core reset and
    /// initialised behind page tables that give it nothing (device address `base`), or unavailable when that fails.
    pub fn new(dev: &mut impl first::Device, pool: *mut u8, base: u64, client: Option<u64>, buffers: Buffers<'a>) -> Service<'a> {
        let identity = first::IDENTITY.map(|(offset, _)| dev.read(offset));
        let mut service = Service { engine: fe::Engine::new(mmu::Tables { descriptor: 0, flush: 0 }), ready: false, identity, client, owner: 0, buffers, biases: [[0; CHANNELS]; MAX_LAYERS],
            plan: None, commands: None, run: 0, in_flight: None, finished: None, runs: 0, resets: 0, faults: 0 };
        service.ready = identity.iter().zip(first::IDENTITY).all(|(&v, (_, want))| v == want) && service.confine(dev, pool, base, &[]);
        service
    }
    pub fn status(&self) -> ([u32; 3], bool) { (self.identity, self.commands.is_some()) }
    pub fn ready(&self) -> bool { self.ready }
    pub fn quarantined(&self) -> bool { matches!(self.engine.state, fe::State::Quarantined(_)) }
    /// Whether `badge` is the client served.
    pub fn serves(&self, badge: u64) -> Result<(), Error> { if self.client == Some(badge) { Ok(()) } else { Err(Error::Denied) } }

    // The core reset, then its page tables written to give it `reach` alone, then the core started behind them.
    fn confine(&mut self, dev: &mut impl first::Device, pool: *mut u8, base: u64, reach: &[mmu::Reach]) -> bool {
        if self.engine.reset(dev).is_err() { return false; }
        let Ok(tables) = mmu::build(pool, base, large::POOL_NEEDED, reach) else { return false };
        self.engine.tables(tables);
        self.engine.init(dev).is_ok()
    }

    // The caller is the client served, and no run is in flight: one whose client went without waiting for it ends here.
    fn idle(&mut self, badge: u64, dev: &mut impl first::Device) -> Result<(), Error> {
        self.serves(badge)?;
        if self.in_flight.is_some() && self.poll(dev).is_none() { return Err(Error::Busy); }
        if self.quarantined() { return Err(Error::Quarantined); }
        if self.ready { Ok(()) } else { Err(Error::Unavailable) }
    }

    /// Checks the next job's layers and lays its parts out; the loaded job and the run kept are dropped.
    pub fn describe(&mut self, badge: u64, dev: &mut impl first::Device, layers: &[Layer]) -> Result<Sizes, Error> {
        self.idle(badge, dev)?;
        (self.plan, self.commands, self.finished) = (None, None, None);
        let count = layers.len();
        if !(1..=MAX_LAYERS).contains(&count) || !layers.iter().all(Layer::bounded) || layers[1..].iter().any(|l| l.stride != 1) { return Err(Error::Malformed); }
        // Each layer reads the output of the one before.
        if layers.windows(2).any(|p| (p[1].width, p[1].height, p[1].in_ch) != (p[0].out_side().0, p[0].out_side().1, p[0].out_ch) || p[1].quant[0] != p[0].quant[2]) { return Err(Error::Malformed); }
        let parameters: usize = layers.iter().map(|l| l.weights() + 4 * l.out_ch as usize).sum();
        if parameters > MAX_PARAMETERS { return Err(Error::TooLarge); }
        let mut plan = Plan { layers: [layers[0]; MAX_LAYERS], count, sizes: Sizes { parameters: parameters as u32, input: layers[0].in_bytes() as u32, output: layers[count - 1].out_bytes() as u32 },
            coefficients: [0; MAX_LAYERS], input: 0, writable: 0, outputs: [0; MAX_LAYERS], end: 0 };
        plan.layers[..count].copy_from_slice(layers);
        // The builder's checks and sizes do not depend on the weights: they run on what the buffer holds.
        let (mut at, mut input) = (COEFFICIENTS, 0);
        for l in 0..count {
            let c = conv(layers, l, &self.buffers.parameters[..], &self.biases, &mut *self.buffers.lowered)?;
            plan.coefficients[l] = at;
            at = (at + job::coefficient_room(&job::A733, &c)).next_multiple_of(64);
            if l == 0 { input = c.tensor_bytes(c.in_ch); }
        }
        plan.input = at.next_multiple_of(mmu::PAGE);
        plan.writable = (plan.input + input).next_multiple_of(mmu::PAGE);
        at = plan.writable;
        for (slot, l) in plan.outputs.iter_mut().zip(layers) { *slot = at; at = (at + l.out_bytes()).next_multiple_of(mmu::PAGE); }
        plan.end = at;
        if at > large::POOL_NEEDED { return Err(Error::TooLarge); }
        self.plan = Some(plan);
        self.owner = badge;
        Ok(plan.sizes)
    }

    /// Builds the described job from `parameters`, read once, into the pool (device address `base`), and gives the core
    /// that job's pages alone.
    pub fn load(&mut self, badge: u64, dev: &mut impl first::Device, pool: *mut u8, base: u64, parameters: &[u8]) -> Result<(), Error> {
        self.idle(badge, dev)?;
        let plan = self.plan.filter(|_| self.owner == badge).ok_or(Error::NotFound)?;
        if parameters.len() != plan.sizes.parameters as usize { return Err(Error::Malformed); }
        (self.commands, self.finished) = (None, None);
        self.buffers.parameters[..parameters.len()].copy_from_slice(parameters);
        let layers = &plan.layers[..plan.count];
        let mut words = self.buffers.parameters[layers.iter().map(|l| l.weights()).sum()..parameters.len()].chunks_exact(4);
        for (l, layer) in layers.iter().enumerate() {
            for (bias, w) in self.biases[l][..layer.out_ch as usize].iter_mut().zip(&mut words) { *bias = i32::from_le_bytes([w[0], w[1], w[2], w[3]]); }
        }
        let reach = [mmu::Reach { from: 0, to: plan.writable, writable: false }, mmu::Reach { from: plan.writable, to: plan.end, writable: true }];
        if !self.confine(dev, pool, base, &reach) { self.ready = false; return Err(if self.quarantined() { Error::Quarantined } else { Error::Unavailable }); }
        let head = unsafe { core::slice::from_raw_parts_mut(pool, plan.input) };
        head.fill(0);
        let layout = |l: usize| job::Layout { descriptor: DESCRIPTORS + 0x100 * l, coefficients: plan.coefficients[l], input: if l == 0 { plan.input } else { plan.outputs[l - 1] }, output: plan.outputs[l] };
        let parameters = &self.buffers.parameters[..];
        let mut ops = [job::Op { conv: conv(layers, 0, parameters, &self.biases, &mut *self.buffers.lowered)?, layout: layout(0) }; MAX_LAYERS];
        for (l, op) in ops.iter_mut().enumerate().take(plan.count).skip(1) { *op = job::Op { conv: conv(layers, l, parameters, &self.biases, &mut [])?, layout: layout(l) }; }
        self.commands = Some(job::build_ops(&job::A733, &ops[..plan.count], base, plan.end, head)
            .map_err(|e| if matches!(e, job::Refused::Room | job::Refused::Address) { Error::TooLarge } else { Error::Malformed })?);
        Ok(())
    }

    /// Starts the loaded job on `input` (the first layer's input tensor), each byte read once; its run's number.
    pub fn submit(&mut self, badge: u64, dev: &mut impl first::Device, pool: *mut u8, base: u64, input: &[u8]) -> Result<u32, Error> {
        self.idle(badge, dev)?;
        let (Some(plan), Some(commands)) = (self.plan.filter(|_| self.owner == badge), self.commands) else { return Err(Error::NotFound) };
        if input.len() != plan.sizes.input as usize { return Err(Error::Malformed); }
        self.finished = None;
        if plan.layers[0].stride == 2 {
            let c = conv(&plan.layers, 0, &self.buffers.parameters[..], &self.biases, &mut *self.buffers.lowered)?;
            let first = plan.layers[0];
            let (w, h) = (first.width as usize, first.height as usize);
            let before = |n: u32| if first.pad { job::before_stride2(n, first.kernel) as usize } else { 0 };
            job::reshuffle2(&c, (before(first.height), before(first.width)), |z, y, x| (y < h && x < w).then(|| input[(z * h + y) * w + x]), |i, v| unsafe { core::ptr::write_volatile(pool.add(plan.input + i), v) });
        } else {
            unsafe { core::ptr::copy_nonoverlapping(input.as_ptr(), pool.add(plan.input), input.len()); }
        }
        match self.engine.submit(dev, base, commands, 0, first::JOB_TIMEOUT_MS) {
            Ok(_) => {}
            Err(fe::Refused::Busy) => return Err(Error::Busy),
            Err(fe::Refused::Quarantined(_)) => return Err(Error::Quarantined),
            Err(_) => return Err(Error::Unavailable),
        }
        self.run = self.run.wrapping_add(1);
        self.in_flight = Some((self.run, dev.now_ns(), badge));
        Ok(self.run)
    }

    // The run in flight looked at once: how it ended, or none while it goes on.
    fn poll(&mut self, dev: &mut impl first::Device) -> Option<Result<Run, Error>> {
        let (run, start, by) = self.in_flight?;
        let now = dev.now_ns();
        let outcome = self.engine.check(dev, (now - start) / 1_000_000);
        dev.acknowledge();
        let ended = match outcome {
            fe::Outcome::Pending | fe::Outcome::Stale(_) => return None,
            fe::Outcome::Done(_) => {
                let r = Run { micros: ((now - start) / 1000) as u32, bytes: self.plan.map_or(0, |p| p.sizes.output) };
                self.finished = Some((run, r, by));
                self.runs += 1;
                Ok(r)
            }
            fe::Outcome::Reset { faults, .. } => {
                self.resets += 1;
                self.ready = self.engine.init(dev).is_ok();
                if faults != 0 { self.faults += 1; Err(Error::Fault) } else { Err(Error::Reset) }
            }
            fe::Outcome::Quarantined(_) => Err(Error::Quarantined),
        };
        self.in_flight = None;
        Some(ended)
    }

    /// Waits up to `timeout_ms` (at most the job's deadline) for run `run`.
    pub fn wait(&mut self, badge: u64, dev: &mut impl first::Device, run: u32, timeout_ms: u32) -> Result<Run, Error> {
        self.serves(badge)?;
        if let Some((done, r, by)) = self.finished { if done == run && by == badge { return Ok(r); } }
        let Some((current, start, by)) = self.in_flight else { return Err(Error::NotFound) };
        if current != run || by != badge { return Err(Error::NotFound); }
        let waited = dev.now_ns();
        loop {
            if let Some(ended) = self.poll(dev) { return ended; }
            if (dev.now_ns() - waited) / 1_000_000 >= timeout_ms.min(first::JOB_TIMEOUT_MS as u32 + 10) as u64 { return Err(Error::Pending); }
            let left = (first::JOB_TIMEOUT_MS as u32).saturating_sub(((dev.now_ns() - start) / 1_000_000) as u32).max(1);
            dev.wait_event(left);
        }
    }

    /// The finished run's output from `offset`, at most `out.len()` bytes; how many.
    pub fn read(&self, badge: u64, pool: *mut u8, run: u32, offset: usize, out: &mut [u8]) -> Result<usize, Error> {
        self.serves(badge)?;
        let (Some((done, r, by)), Some(plan)) = (self.finished, self.plan) else { return Err(Error::NotFound) };
        if done != run || by != badge { return Err(Error::NotFound); }
        if offset >= r.bytes as usize { return Err(Error::Malformed); }
        let n = (r.bytes as usize - offset).min(out.len());
        // The pool is uncached: up to a boundary of 32, then by wide loads (words.rs, 205-DRV-0167).
        let from = unsafe { core::slice::from_raw_parts(pool.add(plan.outputs[plan.count - 1] + offset), n) };
        let head = from.as_ptr().align_offset(32).min(n);
        out[..head].copy_from_slice(&from[..head]);
        words::copy(&mut out[head..n], &from[head..]);
        Ok(n)
    }
}
