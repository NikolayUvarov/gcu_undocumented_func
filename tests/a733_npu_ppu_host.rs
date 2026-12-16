//! The A733 NPU's shader cores (178-DRV-0158): the instruction encoder against Mesa's own disassembler vectors, the
//! end-of-block marks and the dispatch against galcore's words, the half-float arithmetic, and the shader-core check on a
//! model core that runs the dispatch with the semantics the check predicts.
#![allow(dead_code)]
#[path = "../a733_npu/src/fe.rs"] mod fe;
#[path = "../a733_npu/src/job.rs"] mod job;
#[path = "../a733_npu/src/first.rs"] mod first;
#[path = "../a733_npu/src/ppu.rs"] mod ppu;
#[path = "../a733_npu/src/ppu_check.rs"] mod ppu_check;
use ppu::*;
use std::collections::HashMap;

fn base(op: u8, ty: u8) -> Inst { Inst { op, ty, ..NOP } }

// Mesa 5ebfd870's src/etnaviv/isa/tests/disasm.cpp (MIT): words and the text Mesa's disassembler prints for them.
#[test]
fn the_encoder_writes_mesas_disassembler_vectors() {
    let x = X; let xyzw = X | Y | Z | W;
    let cases: Vec<([u32; 4], &str, Inst)> = vec![
        ([0, 0, 0, 0], "nop", Inst { pack: true, ..NOP }),
        ([0x00800033, 0x00000c14, 0x00000050, 0x00154008], "store.denorm.ls2 mem.x___, u0.xxxx, t0.xxxx, t0.yyyy",
            Inst { mem_mask: x, denorm: true, left_shift: 2, src: [u(0, XXXX), t(0, XXXX), t(0, YYYY)], ..base(op::STORE, ty::F32) }),
        ([0x07800033, 0x00200c34, 0x80000050, 0x00390018], "store.denorm.u32.ls6 mem, u0.xxxx, t0.xxxx, t1.xyzw",
            Inst { mem_mask: xyzw, denorm: true, left_shift: 6, src: [u(0, XXXX), t(0, XXXX), t(1, XYZW)], ..base(op::STORE, ty::U32) }),
        ([0x01001032, 0x15400c14, 0x00000050, 0x00000000], "load.denorm.ls2 t0._y__, u0.yyyy, t0.xxxx, void",
            Inst { dst: Some((0, Y)), denorm: true, left_shift: 2, src: [u(0, YYYY), t(0, XXXX), VOID], ..base(op::LOAD, ty::F32) }),
        ([0x00801032, 0x00000c04, 0x10000050, 0x00000007], "load.denorm t0.x___, u0.xxxx, 0:s20, void",
            Inst { dst: Some((0, x)), denorm: true, src: [u(0, XXXX), s20(0), VOID], ..base(op::LOAD, ty::F32) }),
        ([0x07801002, 0x39002805, 0x01c800c0, 0x00390038], "mad.rtz t0, t2.xyzw, t1.xyzw, t3.xyzw",
            Inst { dst: Some((0, xyzw)), rounding: RTZ, src: [t(2, XYZW), t(1, XYZW), t(3, XYZW)], ..base(op::MAD, ty::F32) }),
        ([0x00801003, 0x00001804, 0x00000040, 0x00000000], "mul t0.x___, t1.xxxx, t0.xxxx, void", mul(0, x, t(1, XXXX), t(0, XXXX))),
        ([0x01021001, 0x3fc00800, 0x00000010, 0x00554018], "add.pack t2._y__, u0.wwww, void, -t1.yyyy",
            Inst { pack: true, ..add(2, Y, u(0, swz(3, 3, 3, 3)), t(1, YYYY).neg()) }),
        ([0x00801001, 0x7e000805, 0x00000038, 0x00800008], "add.rtz t0.x___, 0.5:f20, void, |t0.xxxx|",
            Inst { rounding: RTZ, ..add(0, x, f20(0.5), t(0, XXXX).abs()) }),
        ([0x07011009, 0x00000004, 0x00000000, 0x20390018], "mov t1._yzw, void, void, u1.xyzw", mov(1, Y | Z | W, u(1, XYZW))),
        ([0x0082101d, 0x00001804, 0x40010000, 0x00000008], "and.s32 t2.x___, t1.xxxx, void, t0.xxxx", Inst { ty: ty::S32, ..and(2, x, t(1, XXXX), t(0, XXXX)) }),
        ([0x0082101c, 0x00001804, 0x40010000, 0x00000008], "or.s32 t2.x___, t1.xxxx, void, t0.xxxx", Inst { ty: ty::S32, ..or(2, x, t(1, XXXX), t(0, XXXX)) }),
        ([0x00801019, 0x15400804, 0x40010000, 0x74000028], "lshift.s32 t0.x___, t0.yyyy, void, 2:s20", lshift(0, x, t(0, YYYY), s20(2))),
        ([0x0080101a, 0x00001804, 0x40010000, 0x78000018], "rshift.s32 t0.x___, t1.xxxx, void, 1:u20", Inst { ty: ty::S32, ..rshift(0, x, t(1, XXXX), u20(1)) }),
        ([0x01001032, 0x15600800, 0x10010040, 0x00000007], "conv.f16.pack t0._y__, t0.yyyy, 0:s20, void", Inst { pack: true, ..f32_to_f16(0, Y, t(0, YYYY)) }),
        ([0x01001032, 0x15400800, 0x100100c0, 0x00000007], "conv.pack t0._y__, t0.yyyy, 1:s20, void", Inst { pack: true, ..f16_to_f32(0, Y, t(0, YYYY)) }),
        ([0x0780003a, 0x39000c00, 0x00a90050, 0x00390018], "img_store.denorm.pack mem, u0.xyzw, t0.xyyy, t1.xyzw",
            Inst { mem_mask: xyzw, denorm: true, pack: true, src: [u(0, XYZW), t(0, XYYY), t(1, XYZW)], ..base(op::IMG_STORE, ty::F32) }),
        ([0x07801039, 0x39004c00, 0x00a90050, 0x00000000], "img_load.denorm.pack t0, u4.xyzw, t0.xyyy, void",
            Inst { dst: Some((0, xyzw)), denorm: true, pack: true, src: [u(4, XYZW), t(0, XYYY), VOID], ..base(op::IMG_LOAD, ty::F32) }),
        ([0x0201102d, 0x00000800, 0x40000010, 0x00000000], "i2f.s32.pack t1.__z_, u0.xxxx, void, void",
            Inst { dst: Some((1, Z)), pack: true, src: [u(0, XXXX), VOID, VOID], ..base(op::I2F, ty::S32) }),
        ([0x00801005, 0x09000802, 0x00000040, 0x00000002], "dp3.pack.rtne t0.x___, t0.xyzx, u0.xxxx, void",
            Inst { dst: Some((0, x)), pack: true, rounding: RTNE, src: [t(0, swz(0, 1, 2, 0)), u(0, XXXX), VOID], ..base(op::DP3, ty::F32) }),
        ([0x01821009, 0x00200000, 0x00000000, 0x00150028], "mov.f16.pack t2.xy__, void, void, t2.xyyy", Inst { pack: true, ty: ty::F16, ..mov(2, X | Y, t(2, XYYY)) }),
        ([0x0080103c, 0x00001804, 0x40000140, 0x00000000], "imullo0.s32 t0.x___, t1.xxxx, t2.xxxx, void",
            Inst { dst: Some((0, x)), src: [t(1, XXXX), t(2, XXXX), VOID], ..base(op::IMULLO0, ty::S32) }),
    ];
    for (words, text, inst) in &cases { assert_eq!(&encode(inst), words, "{}", text); }
}

fn hexes(line: &str) -> Vec<u32> { line.split_whitespace().map(|h| u32::from_str_radix(h, 16).unwrap()).collect() }
// tests/data/a733_npu_galcore_ppu.txt: tools/npu_shader_golden/galcore.sh's output.
fn galcore() -> (Vec<[u32; 4]>, Vec<u32>, Vec<[u32; 4]>) {
    let text = include_str!("data/a733_npu_galcore_ppu.txt");
    let mut lines = text.lines();
    let read4 = |lines: &mut std::str::Lines| -> Vec<[u32; 4]> { (0..4).map(|_| { let v = hexes(lines.next().unwrap()); [v[0], v[1], v[2], v[3]] }).collect() };
    assert!(lines.next().unwrap().starts_with("instructions end_of_bb=1 words=16"));
    let marked = read4(&mut lines);
    assert!(lines.next().unwrap().starts_with("commands words=118 input=40000000 output=40001000 shader=40002000"));
    let mut commands = vec![];
    while commands.len() < 118 { commands.extend(hexes(lines.next().unwrap())); }
    assert!(lines.next().unwrap().starts_with("instructions end_of_bb=0 words=16"));
    (marked, commands, read4(&mut lines))
}

#[test]
fn the_end_of_block_marks_are_galcores() {
    let (marked, _, plain) = galcore();
    for (k, (m, p)) in marked.iter().zip(&plain).enumerate() {
        let opcode = (p[0] & 0x3f) as u8 | (((p[2] >> 16) & 1) as u8) << 6;
        let mut w = *p;
        end_of_block(&mut w, opcode);
        assert_eq!(&w, m, "instruction {} (opcode {:#x})", k, opcode);
    }
    assert_eq!(marked, ppu_check::GALCORE_PPU.to_vec());
    // A move gets bit 35; Mesa's store gets bits 6..10 = 0x13 | 4.
    assert_eq!(word(&mov(1, X, t(0, XXXX)), true)[1] & 8, 8);
    assert_eq!((word(&store(X, u(0, XXXX), t(1, XXXX), t(0, XXXX)), true)[0] >> 6) & 0x1f, 0x17);
}

#[test]
fn the_dispatch_is_galcores_flop_reset_word_for_word() {
    let (_, golden, _) = galcore();
    let (input, output) = (0x4000_0000u32, 0x4000_1000u32);
    let image = |a: u32| [a, 64, 6 << 16 | 64, IMAGE_U8];
    let (i, o) = (image(input), image(output));
    let d = Dispatch { shader: 0x4000_2000, instructions: 4, temps: 3, uniforms: &[(0, &i), (4, &o), (8, &ppu_check::GALCORE_EVIS)],
        groups: [16, 6], local: [1, 1], scale: [4, 1, 0] };
    let mut out = [0u32; 200];
    let n = dispatch_words(&d, &mut out).unwrap();
    assert_eq!(out[..n].to_vec(), golden);
    let m = commands(&d, &mut out).unwrap();
    assert_eq!(&out[n..m], &fe::TAIL);
    assert_eq!(m % 2, 0);
    assert_eq!(dispatch_words(&Dispatch { shader: 0x4000_2010, ..d }, &mut out), Err(Refused::Shader));
    assert_eq!(dispatch_words(&Dispatch { groups: [0, 1], ..d }, &mut out), Err(Refused::Size));
    assert_eq!(dispatch_words(&d, &mut out[..50]), Err(Refused::Room));
    assert_eq!(thread_allocation([16, 1], 1), 4);
}

// The nearest half of `v`'s sign to `v`, by search over every finite pattern, ties to the even pattern.
fn nearest_half(v: f32) -> u16 {
    let v = v as f64;
    let mut best: (f64, u16) = (f64::MAX, 0);
    let s = if v.is_sign_negative() { 0x8000u16 } else { 0 };
    for h in 0..0x7c00u16 {
        let d = (f16_value(h | s) as f64 - v).abs();
        if d < best.0 || (d == best.0 && h & 1 == 0 && best.1 & 1 == 1) { best = (d, h | s); }
    }
    best.1
}

#[test]
fn half_floats_round_to_nearest_even_both_ways() {
    for h in 0..=0xffffu16 {
        let e = (h >> 10) & 0x1f;
        if e == 31 && h & 0x3ff != 0 { continue; }
        assert_eq!(f16_bits(f16_value(h)), h, "{:#x}", h);
    }
    assert_eq!(f16_value(0x3c00), 1.0);
    assert_eq!(f16_value(0x0001), 2f32.powi(-24));
    assert_eq!(f16_bits(65520.0), 0x7c00);
    assert_eq!(f16_bits(65519.0), 0x7bff);
    assert_eq!(f16_bits(1.000_488_3), 0x3c00);
    assert_eq!(f16_bits(1.001_464_8), 0x3c02);
    assert_eq!(f16_bits(2f32.powi(-25)), 0);
    let mut x = 0x1234_5678u32;
    for _ in 0..300 {
        x ^= x << 13; x ^= x >> 17; x ^= x << 5;
        let v = f32::from_bits((x & 0x807f_ffff) | ((x >> 23) % 40 + 100) << 23);
        if v.abs() < 65504.0 { assert_eq!(f16_bits(v), nearest_half(v), "{}", v); }
    }
}

// --- A model core: the front end's stream, the thread walker and the subset of the shader the check uses ---

#[derive(Clone, Copy, Debug)]
struct Decoded { op: u8, ty: u8, dst: u8, mask: u8, src: [Option<Src>; 3] }
fn bits(w: &[u32; 4], pos: u32, width: u32) -> u32 { (0..width).fold(0, |v, b| v | ((w[((pos + b) / 32) as usize] >> ((pos + b) % 32)) & 1) << b) }
fn decode(w: &[u32; 4]) -> Decoded {
    let op = (bits(w, 0, 6) | bits(w, 80, 1) << 6) as u8;
    let ty = (bits(w, 53, 1) << 2 | bits(w, 94, 2)) as u8;
    let slots = [[43, 44, 54, 62, 63, 64, 67], [70, 71, 81, 89, 90, 91, 96], [99, 100, 110, 118, 119, 121, 124]];
    let src = slots.map(|f| {
        if bits(w, f[0], 1) == 0 { return None; }
        let (reg, swiz, neg, abs, amode, group) = (bits(w, f[1], 9), bits(w, f[2], 8), bits(w, f[3], 1), bits(w, f[4], 1), bits(w, f[5], 3), bits(w, f[6], 3));
        Some(match group {
            0 => Src { neg: neg == 1, abs: abs == 1, ..t(reg as u16, swiz as u8) },
            2 => Src { neg: neg == 1, abs: abs == 1, ..u(reg as u16, swiz as u8) },
            7 => Src { kind: Kind::Imm, imm: (amode >> 1) as u8, value: reg | swiz << 9 | neg << 17 | abs << 18 | (amode & 1) << 19, ..VOID },
            g => panic!("register group {}", g),
        })
    });
    Decoded { op, ty, dst: bits(w, 16, 7) as u8, mask: bits(w, 23, 4) as u8, src }
}

struct Model { regs: HashMap<usize, u32>, pool: *mut u8, base: u64, len: usize, pending: u32, clock: u64, states: HashMap<u32, u32>, dispatches: u32 }
impl Model {
    fn byte(&self, a: u32) -> &mut u8 { let o = (a as u64 - self.base) as usize; assert!(o < self.len, "address {:#x} outside the pool", a); unsafe { &mut *self.pool.add(o) } }
    fn word(&self, a: u32) -> u32 { u32::from_le_bytes(std::array::from_fn(|b| *self.byte(a + b as u32))) }
    fn put(&self, a: u32, v: u32) { for (b, x) in v.to_le_bytes().into_iter().enumerate() { *self.byte(a + b as u32) = x; } }
    fn start(&mut self) {
        let mut at = self.regs[&fe::CMD_ADDRESS];
        loop {
            let h = self.word(at);
            match h >> 27 {
                1 => {
                    let (count, state) = ((h >> 16) & 0x3ff, (h & 0xffff) << 2);
                    for k in 0..count { self.states.insert(state + 4 * k, self.word(at + 4 + 4 * k)); }
                    if state == CL_KICKER { self.kick(); }
                    at += 4 * (1 + count) + if count % 2 == 0 { 4 } else { 0 };
                }
                9 => at += 8, // stall
                2 => break,   // end
                op => panic!("front-end opcode {} at {:#x}", op, at),
            }
        }
        self.pending |= 1 << fe::EVENT_ID;
    }
    fn uniform(&self, i: u32) -> u32 { self.states.get(&(SH_UNIFORMS + 4 * i)).copied().unwrap_or(0) }
    fn kick(&mut self) {
        self.dispatches += 1;
        let s = |a: u32| self.states[&a];
        let (shader, n) = (s(PS_INST_ADDR), s(0x1090));
        let prog: Vec<[u32; 4]> = (0..n).map(|i| std::array::from_fn(|k| self.word(shader + 16 * i + 4 * k as u32))).collect();
        let groups = [s(0x940) + 1, s(0x944) + 1];
        let local = [s(0x94c) + 1, s(0x950) + 1];
        let scale = [s(0x958), s(0x95c)];
        assert_eq!(s(CL_CONFIG), 0x0300_0002);
        assert_eq!(s(CL_THREAD_ALLOCATION), thread_allocation(local, 1));
        if prog == ppu_check::GALCORE_PPU { return self.galcore(); }
        for gy in 0..groups[1] * local[1] { for gx in 0..groups[0] * local[0] { self.thread(&prog, [gx * scale[0], gy * scale[1]]); } }
    }
    // galcore's program: each output pixel the sum of the input's (the dp2x8's uniform), within the image.
    fn galcore(&mut self) {
        let (src, dst) = (self.uniform(0), self.uniform(4));
        let (w, h) = (self.uniform(2) & 0xffff, self.uniform(2) >> 16);
        for y in 0..h { for x in 0..w { let v = *self.byte(src + y * self.uniform(1) + x); *self.byte(dst + y * self.uniform(5) + x) = v.wrapping_add(v); } }
    }
    fn thread(&mut self, prog: &[[u32; 4]], id: [u32; 2]) {
        let mut t = [[0u32; 4]; 64];
        t[0] = [id[0], id[1], 0, 0];
        for w in prog {
            let d = decode(w);
            let read = |t: &[[u32; 4]; 64], s: Option<Src>, c: usize| -> u32 {
                let s = s.expect("a source");
                let v = match s.kind {
                    Kind::Temp => t[s.reg as usize][((s.swiz >> (2 * c)) & 3) as usize],
                    Kind::Uniform => self.uniform(4 * s.reg as u32 + ((s.swiz >> (2 * c)) & 3) as u32),
                    Kind::Imm => match s.imm { 0 => s.value << 12, 1 => ((s.value << 12) as i32 >> 12) as u32, 2 => s.value, _ => panic!("f16 immediate") },
                    Kind::Void => unreachable!(),
                };
                if s.kind == Kind::Imm { return v; }
                let v = if s.abs { v & 0x7fff_ffff } else { v };
                if s.neg { v ^ 0x8000_0000 } else { v }
            };
            let f = |v: u32| f32::from_bits(v);
            match d.op {
                op::LOAD => { let a = read(&t, d.src[0], 0).wrapping_add(read(&t, d.src[1], 0)); let mut k = 0; for c in 0..4 { if d.mask >> c & 1 == 1 { t[d.dst as usize][c] = self.word(a + 4 * k); k += 1; } } }
                op::STORE => { let a = read(&t, d.src[0], 0).wrapping_add(read(&t, d.src[1], 0)); let mut k = 0; for c in 0..4 { if d.mask >> c & 1 == 1 { self.put(a + 4 * k, read(&t, d.src[2], c)); k += 1; } } }
                _ => {
                    let mut out = t[d.dst as usize];
                    for c in 0..4 {
                        if d.mask >> c & 1 == 0 { continue; }
                        out[c] = match (d.op, d.ty) {
                            (op::MOV, _) => read(&t, d.src[2], c),
                            (op::ADD, ty::F32) => (f(read(&t, d.src[0], c)) + f(read(&t, d.src[2], c))).to_bits(),
                            (op::ADD, ty::S32 | ty::U32) => read(&t, d.src[0], c).wrapping_add(read(&t, d.src[2], c)),
                            (op::MUL, ty::F32) => (f(read(&t, d.src[0], c)) * f(read(&t, d.src[1], c))).to_bits(),
                            (op::MAD, ty::F32) => (f(read(&t, d.src[0], c)) * f(read(&t, d.src[1], c)) + f(read(&t, d.src[2], c))).to_bits(),
                            (op::AND, _) => read(&t, d.src[0], c) & read(&t, d.src[2], c),
                            (op::OR, _) => read(&t, d.src[0], c) | read(&t, d.src[2], c),
                            (op::LSHIFT, _) => read(&t, d.src[0], c) << (read(&t, d.src[2], c) & 31),
                            (op::RSHIFT, ty::U32) => read(&t, d.src[0], c) >> (read(&t, d.src[2], c) & 31),
                            (op::CONV, ty::F32) => { assert_eq!(read(&t, d.src[1], c), 1); f16_value(read(&t, d.src[0], c) as u16).to_bits() }
                            (op::CONV, ty::F16) => { assert_eq!(read(&t, d.src[1], c), 0); f16_bits(f(read(&t, d.src[0], c))) as u32 }
                            (o, ty) => panic!("the model has no opcode {:#x} of type {}", o, ty),
                        };
                    }
                    t[d.dst as usize] = out;
                }
            }
        }
    }
}
impl fe::Registers for Model {
    fn read(&mut self, offset: usize) -> u32 {
        match offset {
            0x20 => 0x9000, 0x24 => 0x9202, 0x30 => 0x1000_003b,
            fe::IDLE => fe::IDLE_ALL,
            fe::CLOCK => self.regs.get(&fe::CLOCK).copied().unwrap_or(0) | 0x3_0000,
            fe::IRQ_ACK => std::mem::take(&mut self.pending),
            o => self.regs.get(&o).copied().unwrap_or(0),
        }
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.regs.insert(offset, value);
        if offset == fe::CMD_CONTROL { self.start(); }
    }
    fn delay_us(&mut self, _us: u32) {}
}
impl first::Device for Model {
    fn now_ns(&mut self) -> u64 { self.clock += 1000; self.clock }
    fn wait_event(&mut self, _ms: u32) {}
    fn acknowledge(&mut self) {}
}

#[test]
fn the_shader_check_passes_on_a_core_that_does_what_it_predicts() {
    let len = ppu_check::POOL_NEEDED;
    let mut pool = vec![0u8; len];
    let base = 0x4000_0000u64;
    let mut m = Model { regs: HashMap::new(), pool: pool.as_mut_ptr(), base, len, pending: 0, clock: 0, states: HashMap::new(), dispatches: 0 };
    let mut lines = vec![];
    let r = ppu_check::run(&mut m, pool.as_mut_ptr(), len, base, |a| lines.push(a.to_string()));
    for l in &lines { println!("{}", l); }
    assert_eq!((r.galcore, r.index, r.index_unmarked, r.index_groups, r.fma), (Some(true), Some(true), Some(true), Some(true), Some(true)));
    assert_eq!((r.marks, r.local), (true, 16));
    assert_eq!((r.to_single, r.to_half), (Some(16), Some(16)));
    assert!(r.affine_hw.passed && r.affine_hw.exact == 3 * 1024, "{:?}", r.affine_hw);
    assert!(r.affine_sw.passed && r.affine_sw.exact >= 3 * 1024 - 8, "{:?}", r.affine_sw);
    assert!(r.affine_hw.max_float64 < 0.003, "{}", r.affine_hw.max_float64);
    assert_eq!((r.outside, r.resets, r.quarantined), (0, 0, false));
    assert!(r.complete());
    assert_eq!(m.dispatches, 9);
    assert!(lines.len() < 30, "{} lines", lines.len());
}
