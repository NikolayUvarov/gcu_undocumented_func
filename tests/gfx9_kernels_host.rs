// The Ryzen GPU's first kernels as rustc's AMDGPU target builds them for gfx90c (178-DRV-0128): scripts/host_tests.sh
// builds gfx9_compute/kernels with scripts/gpu_kernels.sh and runs these with MIND_GPU_KERNELS naming the directory.
// gfx9_compute's loader reads the code object, lays its image out, and builds each kernel's arguments and dispatch,
// run through a model of the CP's SH registers. No GPU runs here: phase 2 runs them on the Ryzen.
#![allow(dead_code)]
extern crate alloc;
#[path = "../gfx9_compute/src/code_object.rs"] mod code_object;
#[path = "../gfx9_compute/src/dispatch.rs"] mod dispatch;
#[path = "../gfx9_compute/src/msgpack.rs"] mod msgpack;
#[path = "../gfx9_compute/src/pm4.rs"] mod pm4;
#[path = "../gfx9_compute/src/regs.rs"] mod regs;

use std::collections::HashMap;

/// The kernels' workgroup shapes, as gfx9_compute/kernels/src/lib.rs fixes them.
const VADD_GROUP: u32 = 64;
const MATMUL_GROUP: u32 = 8;

fn code() -> Vec<u8> {
    let dir = std::env::var("MIND_GPU_KERNELS").expect("MIND_GPU_KERNELS: the target directory scripts/gpu_kernels.sh built the kernels in");
    std::fs::read(std::path::Path::new(&dir).join("amdgcn-amd-amdhsa/release/gfx9_kernels.elf")).expect("gfx9_kernels.elf")
}

#[test]
fn the_kernels_are_a_gfx90c_code_object_with_both_descriptors() {
    let bytes = code();
    let co = code_object::parse(&bytes).unwrap();
    assert_eq!(co.processor, code_object::MACH_GFX90C);
    assert!((code_object::ABI_V4..=code_object::ABI_V6).contains(&co.abi_version));
    assert_eq!(co.kernels.len(), 2);
    for (name, args) in [("vadd", vec![(0, 8, "global_buffer"), (8, 8, "global_buffer"), (16, 8, "global_buffer"), (24, 4, "by_value")]),
                         ("matmul", vec![(0, 8, "global_buffer"), (8, 8, "global_buffer"), (16, 8, "global_buffer"), (24, 4, "by_value"), (28, 4, "by_value"), (32, 4, "by_value")])] {
        let k = co.kernel(name).unwrap();
        let d = &k.descriptor;
        // Nothing this driver does not give: no scratch, no LDS, no dispatch or queue pointer, wave64.
        assert_eq!((d.private_segment_fixed_size, d.group_segment_fixed_size, d.kernarg_preload), (0, 0, 0), "{name}");
        assert_eq!(d.properties, code_object::props::PRIVATE_SEGMENT_BUFFER | code_object::props::KERNARG_SEGMENT_PTR, "{name}");
        assert_eq!(regs::field::COMPUTE_PGM_RSRC2_USER_SGPR.get(d.rsrc2), 6, "{name}");
        // FP32 denormals kept and IEEE mode on: the CPU's arithmetic (float mode bits 19:12 = 0xF0, IEEE bit 23).
        assert_eq!((d.rsrc1 >> 12) & 0xFF, 0xF0, "{name}");
        assert_eq!((d.rsrc1 >> 23) & 1, 1, "{name}");
        let m = k.meta.as_ref().unwrap();
        assert_eq!(m.symbol, format!("{name}.kd"));
        assert_eq!(m.wavefront_size, 64);
        assert_eq!(m.kernarg_segment_size, d.kernarg_size);
        let got: Vec<(u32, u32, &str)> = m.args.iter().map(|a| (a.offset, a.size, a.value_kind)).collect();
        assert_eq!(got, args, "{name}");
    }
    // matmul reads the y IDs: the y workgroup ID and two thread ID components; vadd only x.
    let rsrc2 = |n| co.kernel(n).unwrap().descriptor.rsrc2;
    assert_eq!((regs::field::COMPUTE_PGM_RSRC2_TGID_Y_EN.get(rsrc2("matmul")), regs::field::COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT.get(rsrc2("matmul"))), (1, 1));
    assert_eq!((regs::field::COMPUTE_PGM_RSRC2_TGID_Y_EN.get(rsrc2("vadd")), regs::field::COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT.get(rsrc2("vadd"))), (0, 0));
}

#[test]
fn the_image_holds_the_descriptors_and_the_code_where_the_symbols_say() {
    let bytes = code();
    let co = code_object::parse(&bytes).unwrap();
    assert_eq!(co.image_bytes % 4096, 0);
    let mut image = vec![0u8; co.image_bytes as usize];
    co.load_into(&mut image).unwrap();
    for k in &co.kernels {
        let kd = &image[k.kd_vaddr as usize..k.kd_vaddr as usize + 64];
        assert_eq!(code_object::Descriptor::parse(kd), Some(k.descriptor));
        assert_eq!(k.entry_vaddr % 256, 0);
        assert!(image[k.entry_vaddr as usize..k.entry_vaddr as usize + 16].iter().any(|&b| b != 0), "{}: code at its entry", k.name);
    }
    // The last instruction of each kernel is s_endpgm (SOPP opcode 1: 0xBF810000).
    let ends = image.chunks(4).filter(|w| *w == 0xBF81_0000u32.to_le_bytes()).count();
    assert!(ends >= 2);
}

// SH registers and dispatches, as in tests/gfx9_compute_host.rs.
fn run(dw: &[u32]) -> (HashMap<u32, u32>, [u32; 3], Vec<(u64, u32)>) {
    let (mut sh, mut groups, mut fences) = (HashMap::new(), [0; 3], Vec::new());
    for p in pm4::read(dw).unwrap() {
        let b = p.body;
        match p.opcode {
            pm4::op::SET_SH_REG => for (i, v) in b[1..].iter().enumerate() { sh.insert(0x2C00 + b[0] + i as u32, *v); },
            pm4::op::DISPATCH_DIRECT => groups = [b[0], b[1], b[2]],
            pm4::op::RELEASE_MEM => fences.push((b[2] as u64 | (b[3] as u64) << 32, b[4])),
            _ => {}
        }
    }
    (sh, groups, fences)
}

#[test]
fn both_kernels_dispatch_with_their_arguments() {
    let bytes = code();
    let co = code_object::parse(&bytes).unwrap();
    // Phase 2's layout in the carve-out (GPU address 0xF4_0000_0000 + BAR 0 offset): the image, then the arguments.
    let image = 0xF4_0400_0000u64;
    let args = 0xF4_0401_0000u64;
    let (a, b, c) = (0xF4_0410_0000u64, 0xF4_0420_0000u64, 0xF4_0430_0000u64);
    use dispatch::Value::*;

    let n = 1000u32;
    let vadd = co.kernel("vadd").unwrap();
    let kernargs = dispatch::kernargs(vadd.meta.as_ref().unwrap(), &[Pointer(a), Pointer(b), Pointer(c), U32(n)]).unwrap();
    assert_eq!(&kernargs[16..24], &c.to_le_bytes());
    let launch = dispatch::Launch { image, kernargs: args, groups: [n.div_ceil(VADD_GROUP), 1, 1], threads: [VADD_GROUP, 1, 1],
                                    dynamic_lds: 0, fence: 0xF4_0380_2010, fence_value: 1, hdp_flush: None };
    let (sh, groups, fences) = run(&dispatch::program(vadd, &launch).unwrap().dw);
    let entry = image + vadd.entry_vaddr;
    assert_eq!((sh[&0x2E0C], sh[&0x2E0D]), ((entry >> 8) as u32, (entry >> 40) as u32));
    assert_eq!((sh[&0x2E44], sh[&0x2E45]), (args as u32, (args >> 32) as u32));
    assert_eq!(groups, [16, 1, 1]);
    assert_eq!(fences, [(0xF4_0380_2010, 1)]);

    let (m, n, k) = (48u32, 64u32, 32u32);
    let matmul = co.kernel("matmul").unwrap();
    let kernargs = dispatch::kernargs(matmul.meta.as_ref().unwrap(), &[Pointer(a), Pointer(b), Pointer(c), U32(m), U32(n), U32(k)]).unwrap();
    assert_eq!(kernargs.len(), 36);
    assert_eq!(&kernargs[24..36], &[48, 0, 0, 0, 64, 0, 0, 0, 32, 0, 0, 0]);
    let launch = dispatch::Launch { groups: [n / MATMUL_GROUP, m / MATMUL_GROUP, 1], threads: [MATMUL_GROUP, MATMUL_GROUP, 1], fence_value: 2, ..launch };
    let (sh, groups, _) = run(&dispatch::program(matmul, &launch).unwrap().dw);
    assert_eq!((sh[&0x2E07], sh[&0x2E08], sh[&0x2E09]), (8, 8, 1));
    assert_eq!(groups, [8, 6, 1]);
    // vadd's descriptor would not see the y thread IDs: refused for a 2-D group.
    assert_eq!(dispatch::program(vadd, &launch).err(), Some(dispatch::DispatchError::Workgroup));
}
