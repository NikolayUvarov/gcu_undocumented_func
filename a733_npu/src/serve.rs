// The NPU service's jobs for its client (idl/npu.wit 3.0): one described job of up to 64 layers, whose tensors lie where
// the client planned them in the job's arena, and one run kept at a time. It serves one badge, and each job and run
// answers only the badge that made it (KRN's review of 2026-12-16). A client's bytes are read once, into memory of the
// service's own. Generic over the device: a host model runs it too.
use crate::{fe, first, job, large, mmu, words};

pub const MAX_LAYERS: usize = job::MAX_OPS;
/// One layer's weights: the service's own copy, which the client cannot change while the layer is built.
pub const MAX_WEIGHTS: usize = 0x2_0000;
/// The most memory a client lends for one call.
pub const MAX_LENT: usize = 0x10_0000;
const CHANNELS: usize = job::MAX_CHANNELS as usize;
/// A tensor's place in the arena is a multiple of this: the core writes and reads whole lines of it.
pub const LINE: usize = 64;
/// The pool: the commands, the descriptors and the job's coefficients, which the core reads; at its end the arena of the
/// job's tensors, which it writes too. The core reaches no other page; its page tables follow the pool (large.rs).
const DESCRIPTORS: usize = 0x1000;
const DESCRIPTOR_STEP: usize = 0x100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, TooLarge, NotFound, Busy, Pending, Reset, Fault, Quarantined, Unavailable, Denied }

/// One layer as a client describes it (idl/npu.wit `layer`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layer { pub width: u32, pub height: u32, pub in_ch: u32, pub out_ch: u32, pub kernel: u32, pub stride: u32, pub pad: bool, pub relu: bool, pub depthwise: bool, pub wide: bool,
    pub input_at: u32, pub output_at: u32, pub quant: [job::Quant; 3] }
impl Layer {
    // Its numbers within the interface's: no product of them overflows. The job builder checks the shape itself.
    fn bounded(&self) -> bool {
        [self.width, self.height].iter().all(|n| (1..=job::MAX_SIDE).contains(n)) && [self.in_ch, self.out_ch].iter().all(|n| (1..=job::MAX_CHANNELS).contains(n))
            && (1..=7).contains(&self.kernel) && (1..=2).contains(&self.stride)
    }
    fn weight_bytes(&self) -> usize { (self.out_ch * if self.depthwise { 1 } else { self.in_ch } * self.kernel * self.kernel) as usize * if self.wide { 2 } else { 1 } }
    /// Its weights, filled up to a whole word, then its biases.
    pub fn parameter_bytes(&self) -> usize { self.weight_bytes().next_multiple_of(4) + 4 * self.out_ch as usize }
    // The layer for the job builder, its weights and biases at the start of `weights` and `bias`.
    fn conv<'a>(&self, weights: &'a [u8], bias: &'a [i32]) -> job::Conv<'a> {
        let weights = &weights[..self.weight_bytes()];
        job::Conv { width: self.width, height: self.height, in_ch: self.in_ch, out_ch: self.out_ch, kernel: self.kernel, pad: self.pad, relu: self.relu, stride: self.stride, depthwise: self.depthwise, fc: false,
            input: self.quant[0], weight: self.quant[1], output: self.quant[2], weights: if self.wide { job::Weights::Bits16(weights) } else { job::Weights::Bits8(weights) }, bias: &bias[..self.out_ch as usize] }
    }
}

/// What a job takes and gives, in bytes (idl/npu.wit `sizes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes { pub parameters: u32, pub input: u32, pub output: u32 }

// A described job: its layers, and its arena's bytes and place in the pool.
#[derive(Clone, Copy)]
struct Plan { layers: [Layer; MAX_LAYERS], count: usize, sizes: Sizes, arena: usize, arena_at: usize }

pub struct Service<'a> {
    engine: fe::Engine, ready: bool, identity: [u32; 3], client: Option<u64>, owner: u64, weights: &'a mut [u8; MAX_WEIGHTS], biases: [i32; CHANNELS],
    plan: Option<Plan>, commands: Option<u32>, // the command bytes of the job built from the plan
    run: u32, in_flight: Option<(u32, u64, u64)>, finished: Option<(u32, u32, u64)>, pub runs: u64, pub resets: u32, pub faults: u32,
}

impl<'a> Service<'a> {
    /// A service for the core behind `dev`, serving the badge `client` (none: it refuses every call): the core reset and
    /// initialised behind page tables that give it nothing (device address `base`), or unavailable when that fails.
    pub fn new(dev: &mut impl first::Device, pool: *mut u8, base: u64, client: Option<u64>, weights: &'a mut [u8; MAX_WEIGHTS]) -> Service<'a> {
        let identity = first::IDENTITY.map(|(offset, _)| dev.read(offset));
        let mut service = Service { engine: fe::Engine::new(mmu::Tables { descriptor: 0, flush: 0 }), ready: false, identity, client, owner: 0, weights, biases: [0; CHANNELS],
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

    /// Checks the next job's layers and their tensors' places; the loaded job and the run kept are dropped.
    pub fn describe(&mut self, badge: u64, dev: &mut impl first::Device, layers: &[Layer]) -> Result<Sizes, Error> {
        self.idle(badge, dev)?;
        (self.plan, self.commands, self.finished) = (None, None, None);
        let count = layers.len();
        if !(1..=MAX_LAYERS).contains(&count) || !layers.iter().all(Layer::bounded) { return Err(Error::Malformed); }
        let (mut parameters, mut arena, mut sizes) = (0, 0, Sizes::default());
        for (l, layer) in layers.iter().enumerate() {
            if layer.weight_bytes() > MAX_WEIGHTS { return Err(Error::TooLarge); }
            // The builder's checks do not depend on the weights: they run on what the buffer holds.
            let c = layer.conv(&self.weights[..], &self.biases);
            c.check().map_err(|_| Error::Malformed)?;
            let (from, to, read, written) = (layer.input_at as usize, layer.output_at as usize, c.tensor_bytes(c.in_ch), c.out_bytes());
            if from % LINE != 0 || to % LINE != 0 { return Err(Error::Malformed); }
            // The core reads its input while it writes its output: they share no line.
            if from < (to + written).next_multiple_of(LINE) && to < (from + read).next_multiple_of(LINE) { return Err(Error::Malformed); }
            arena = arena.max(from + read).max(to + written);
            parameters += layer.parameter_bytes();
            if l == 0 { sizes.input = read as u32; }
            sizes.output = written as u32;
        }
        // The arena ends the pool; the commands, the descriptors and the coefficients must fit before it.
        if parameters > MAX_LENT || arena > large::POOL_NEEDED - (DESCRIPTORS + DESCRIPTOR_STEP * count).next_multiple_of(mmu::PAGE) { return Err(Error::TooLarge); }
        sizes.parameters = parameters as u32;
        let mut plan = Plan { layers: [Layer::default(); MAX_LAYERS], count, sizes, arena, arena_at: large::POOL_NEEDED - arena.next_multiple_of(mmu::PAGE) };
        plan.layers[..count].copy_from_slice(layers);
        self.plan = Some(plan);
        self.owner = badge;
        Ok(sizes)
    }

    /// Builds the described job from `parameters`, read once, into the pool (device address `base`), its arena zeroed, and
    /// gives the core that job's pages alone.
    pub fn load(&mut self, badge: u64, dev: &mut impl first::Device, pool: *mut u8, base: u64, parameters: &[u8]) -> Result<(), Error> {
        self.idle(badge, dev)?;
        let plan = self.plan.filter(|_| self.owner == badge).ok_or(Error::NotFound)?;
        if parameters.len() != plan.sizes.parameters as usize { return Err(Error::Malformed); }
        (self.commands, self.finished) = (None, None);
        // The core is idle: nothing reads the pool while the next job is written.
        unsafe { core::slice::from_raw_parts_mut(pool, large::POOL_NEEDED) }.fill(0);
        let head = unsafe { core::slice::from_raw_parts_mut(pool, plan.arena_at) };
        let refused = |e| if matches!(e, job::Refused::Room | job::Refused::Address) { Error::TooLarge } else { Error::Malformed };
        let (mut descriptors, mut at, mut coefficients) = ([0usize; MAX_LAYERS], 0, DESCRIPTORS + DESCRIPTOR_STEP * plan.count);
        for (l, (layer, slot)) in plan.layers[..plan.count].iter().zip(&mut descriptors).enumerate() {
            let (weights, biases) = parameters[at..at + layer.parameter_bytes()].split_at(layer.weight_bytes().next_multiple_of(4));
            at += layer.parameter_bytes();
            self.weights[..layer.weight_bytes()].copy_from_slice(&weights[..layer.weight_bytes()]);
            for (bias, w) in self.biases.iter_mut().zip(biases.chunks_exact(4)) { *bias = i32::from_le_bytes([w[0], w[1], w[2], w[3]]); }
            *slot = DESCRIPTORS + DESCRIPTOR_STEP * l;
            let layout = job::Layout { descriptor: *slot, coefficients, input: plan.arena_at + layer.input_at as usize, output: plan.arena_at + layer.output_at as usize };
            let op = job::Op { conv: layer.conv(&self.weights[..], &self.biases), layout };
            coefficients = job::write_op(&job::A733, &op, base, large::POOL_NEEDED, head).map_err(refused)?.next_multiple_of(LINE);
        }
        let commands = job::write_commands(&descriptors[..plan.count], base, head).map_err(refused)?;
        let reach = [mmu::Reach { from: 0, to: coefficients.next_multiple_of(mmu::PAGE), writable: false }, mmu::Reach { from: plan.arena_at, to: large::POOL_NEEDED, writable: true }];
        if !self.confine(dev, pool, base, &reach) { self.ready = false; return Err(if self.quarantined() { Error::Quarantined } else { Error::Unavailable }); }
        self.commands = Some(commands);
        Ok(())
    }

    /// Starts the loaded job on `input` (the first layer's input tensor), each byte read once; its run's number.
    pub fn submit(&mut self, badge: u64, dev: &mut impl first::Device, pool: *mut u8, base: u64, input: &[u8]) -> Result<u32, Error> {
        self.idle(badge, dev)?;
        let (Some(plan), Some(commands)) = (self.plan.filter(|_| self.owner == badge), self.commands) else { return Err(Error::NotFound) };
        if input.len() != plan.sizes.input as usize { return Err(Error::Malformed); }
        self.finished = None;
        unsafe { core::ptr::copy_nonoverlapping(input.as_ptr(), pool.add(plan.arena_at + plan.layers[0].input_at as usize), input.len()); }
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
    fn poll(&mut self, dev: &mut impl first::Device) -> Option<Result<u32, Error>> {
        let (run, start, by) = self.in_flight?;
        let now = dev.now_ns();
        let outcome = self.engine.check(dev, (now - start) / 1_000_000);
        dev.acknowledge();
        let ended = match outcome {
            fe::Outcome::Pending | fe::Outcome::Stale(_) => return None,
            fe::Outcome::Done(_) => {
                let micros = ((now - start) / 1000) as u32;
                self.finished = Some((run, micros, by));
                self.runs += 1;
                Ok(micros)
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

    /// Waits up to `timeout_ms` (at most the job's deadline) for run `run`: the microseconds from its submit to the core's
    /// event.
    pub fn wait(&mut self, badge: u64, dev: &mut impl first::Device, run: u32, timeout_ms: u32) -> Result<u32, Error> {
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

    /// The finished run's arena from `offset`, at most `out.len()` bytes; how many.
    pub fn read(&self, badge: u64, pool: *mut u8, run: u32, offset: usize, out: &mut [u8]) -> Result<usize, Error> {
        self.serves(badge)?;
        let (Some((done, _, by)), Some(plan)) = (self.finished, self.plan) else { return Err(Error::NotFound) };
        if done != run || by != badge { return Err(Error::NotFound); }
        if offset >= plan.arena { return Err(Error::Malformed); }
        let n = (plan.arena - offset).min(out.len());
        // The pool is uncached: up to a boundary of 32, then by wide loads (words.rs, 205-DRV-0167).
        let from = unsafe { core::slice::from_raw_parts(pool.add(plan.arena_at + offset), n) };
        let head = from.as_ptr().align_offset(32).min(n);
        out[..head].copy_from_slice(&from[..head]);
        words::copy(&mut out[head..n], &from[head..]);
        Ok(n)
    }
}
