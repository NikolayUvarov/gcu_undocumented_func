// Deterministic position-independent aarch64 native machine-code emitter with Cortex-A53 843419 guard (650-DEV-0022).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use super::elf::{align_up_u64, RODATA_POOL_OFFSET};
use super::ir::*;

const X0: u32 = 0;
const X1: u32 = 1;
const X9: u32 = 9;
const X10: u32 = 10;
const X11: u32 = 11;
const X12: u32 = 12;
const X13: u32 = 13;
const X16: u32 = 16;
const X29: u32 = 29;
const SP: u32 = 31;
const XZR: u32 = 31;

enum FixupKind {
    BlFn(usize),
    BTarget(usize), // patched later to panic stubs
    AdrpAddRodata { rd: u32, ro_off: u32 },
    AdrpAddBss { rd: u32, bss_off: u32 },
}

enum TargetSym {
    PanicOob,
    PanicDiv,
}

struct SymBranchFixup {
    at: usize,
    sym: TargetSym,
}

struct Fixup {
    at: usize,
    kind: FixupKind,
}

pub fn emit_program(ir: &IrProgram, text_vaddr: u64) -> (Vec<u8>, u64) {
    let mut code = Vec::new();
    let mut fixups: Vec<Fixup> = Vec::new();
    let mut sym_branches: Vec<SymBranchFixup> = Vec::new();
    let mut fn_offsets: Vec<usize> = vec_zeros(ir.functions.len());

    // 1. `_start(info: x0, mailbox: x1)` at offset 0 (`e_entry = text_vaddr`).
    emit_u32(&mut code, 0xA9BF_7BFD); // stp x29, x30, [sp, #-16]!
    emit_u32(&mut code, 0x9100_03FD); // mov x29, sp
    emit_adrp_add_bss(&mut code, &mut fixups, text_vaddr, X9, 0); // x9 = &BOOT_INFO_PTR
    emit_u32(&mut code, enc_str64_uimm(X0, X9, 0)); // str x0, [x9]
    emit_u32(&mut code, enc_str64_uimm(X1, X9, 1)); // str x1, [x9, #8]

    if let Some(check_fn) = ir.check_abi_fn {
        emit_bl_fn(&mut code, &mut fixups, check_fn);
    }

    // Optional `--help` / `-h` handler for `mind::about!`.
    if let Some((about_off, about_len)) = ir.about_ro {
        emit_adrp_add_bss(&mut code, &mut fixups, text_vaddr, X9, 0);
        emit_u32(&mut code, enc_ldr64_uimm(X9, X9, 0)); // x9 = BootInfo*
        emit_mov_imm64(&mut code, X10, 2048);
        emit_u32(&mut code, enc_add_reg(X10, X9, X10)); // x10 = info + 2048
        emit_u32(&mut code, enc_ldrh(X11, X10)); // w11 = args_len
        let mut jump_run_main = Vec::new();
        // Check `args_len == 2 && args == "-h"`
        emit_mov_imm64(&mut code, X12, 2);
        emit_u32(&mut code, enc_cmp_reg(X11, X12));
        let b_check6 = emit_bcond_placeholder(&mut code, COND_NE);
        emit_u32(&mut code, enc_add_imm12(X12, X10, 2)); // info + 2050
        emit_u32(&mut code, enc_ldrh(X12, X12));
        emit_mov_imm64(&mut code, X13, 0x682D); // "-h"
        emit_u32(&mut code, enc_cmp_reg(X12, X13));
        let b_print_from_2 = emit_bcond_placeholder(&mut code, COND_EQ);
        // check_6:
        let check6_pos = code.len();
        patch_bcond(&mut code, b_check6, check6_pos);
        emit_mov_imm64(&mut code, X12, 6);
        emit_u32(&mut code, enc_cmp_reg(X11, X12));
        jump_run_main.push(emit_bcond_placeholder(&mut code, COND_NE));
        emit_u32(&mut code, enc_add_imm12(X12, X10, 2));
        emit_u32(&mut code, enc_ldr32(X13, X12));
        emit_mov_imm64(&mut code, X11, 0x6568_2D2D); // "--he"
        emit_u32(&mut code, enc_cmp_reg(X13, X11));
        jump_run_main.push(emit_bcond_placeholder(&mut code, COND_NE));
        emit_u32(&mut code, enc_add_imm12(X12, X10, 6));
        emit_u32(&mut code, enc_ldrh(X13, X12));
        emit_mov_imm64(&mut code, X11, 0x706C); // "lp"
        emit_u32(&mut code, enc_cmp_reg(X13, X11));
        jump_run_main.push(emit_bcond_placeholder(&mut code, COND_NE));
        // print_about:
        let print_pos = code.len();
        patch_bcond(&mut code, b_print_from_2, print_pos);
        emit_log_and_exit(&mut code, &mut fixups, text_vaddr, about_off, about_len, 0);
        let run_main_pos = code.len();
        for jat in jump_run_main {
            patch_bcond(&mut code, jat, run_main_pos);
        }
    }

    emit_bl_fn(&mut code, &mut fixups, ir.main_fn);
    if ir.main_returns_code {
        emit_mov_imm64(&mut code, X10, 0x00FF_FFFF);
        emit_u32(&mut code, enc_and_reg(X10, X0, X10));
    } else {
        emit_mov_imm64(&mut code, X10, 0);
    }
    emit_adrp_add_bss(&mut code, &mut fixups, text_vaddr, X9, 8); // x9 = &MAILBOX_PTR
    emit_u32(&mut code, enc_ldr64_uimm(X9, X9, 0)); // x9 = mailbox*
    emit_mov_imm64(&mut code, X11, 7); // SYSCALL_EXIT
    emit_u32(&mut code, enc_str64_uimm(X11, X9, 0));
    emit_u32(&mut code, enc_str64_uimm(X10, X9, 1));
    emit_u32(&mut code, enc_str64_uimm(XZR, X9, 2));
    emit_u32(&mut code, 0xD400_0001); // svc #0
    emit_u32(&mut code, 0x0000_0000); // udf #0

    // 2. Emit every compiled function.
    for func in &ir.functions {
        while code.len() % 16 != 0 {
            emit_u32(&mut code, 0xD503_201F); // nop
        }
        fn_offsets[func.id] = code.len();
        emit_function(&mut code, &mut fixups, &mut sym_branches, text_vaddr, func);
    }

    // 3. Emit shared runtime panic stubs.
    let panic_oob_offset = code.len();
    emit_log_and_exit(&mut code, &mut fixups, text_vaddr, ir.panic_oob_ro.0, ir.panic_oob_ro.1, 101);
    let panic_div_offset = code.len();
    emit_log_and_exit(&mut code, &mut fixups, text_vaddr, ir.panic_div_ro.0, ir.panic_div_ro.1, 101);

    for sb in sym_branches {
        let dst_off = match sb.sym {
            TargetSym::PanicOob => panic_oob_offset,
            TargetSym::PanicDiv => panic_div_offset,
        };
        fixups.push(Fixup { at: sb.at, kind: FixupKind::BTarget(dst_off) });
    }

    // 4. Compute exact `.bss` segment page virtual address and resolve all ADRP+ADD / BL / B fixups.
    let rw_vaddr = align_up_u64(text_vaddr + (code.len().max(1) as u64), 4096);
    for fx in fixups {
        let pc_vaddr = text_vaddr + (fx.at as u64);
        match fx.kind {
            FixupKind::BlFn(fid) => {
                let target_vaddr = text_vaddr + (fn_offsets[fid] as u64);
                let delta_words = ((target_vaddr as i64) - (pc_vaddr as i64)) / 4;
                let word = 0x9400_0000u32 | ((delta_words as u32) & 0x03FF_FFFF);
                code[fx.at..fx.at + 4].copy_from_slice(&word.to_le_bytes());
            }
            FixupKind::BTarget(target_off) => {
                let target_vaddr = text_vaddr + (target_off as u64);
                let delta_words = ((target_vaddr as i64) - (pc_vaddr as i64)) / 4;
                let word = 0x1400_0000u32 | ((delta_words as u32) & 0x03FF_FFFF);
                code[fx.at..fx.at + 4].copy_from_slice(&word.to_le_bytes());
            }
            FixupKind::AdrpAddRodata { rd, ro_off } => {
                let target_vaddr = (RODATA_POOL_OFFSET as u64) + (ro_off as u64);
                patch_adrp_add(&mut code, fx.at, pc_vaddr, target_vaddr, rd);
            }
            FixupKind::AdrpAddBss { rd, bss_off } => {
                let target_vaddr = rw_vaddr + (bss_off as u64);
                patch_adrp_add(&mut code, fx.at, pc_vaddr, target_vaddr, rd);
            }
        }
    }

    (code, rw_vaddr)
}

fn emit_function(
    code: &mut Vec<u8>,
    fixups: &mut Vec<Fixup>,
    sym_branches: &mut Vec<SymBranchFixup>,
    text_vaddr: u64,
    func: &IrFunction,
) {
    let stack_args_bytes = (func.max_call_args.saturating_sub(6) * 8) as u32;
    let body_frame = ((func.locals_bytes + stack_args_bytes + 15) & !15).max(16);

    // Prologue: `stp x29, x30, [sp, #-16]!; mov x29, sp; sub sp, sp, body_frame`
    emit_u32(code, 0xA9BF_7BFD);
    emit_u32(code, 0x9100_03FD);
    emit_sub_sp(code, body_frame);

    // Spill incoming argument registers `x0..x5` and stack args `[x29 + 16 + (i - 6)*8]`.
    for (i, &slot) in func.param_slots.iter().enumerate() {
        if i < 6 {
            emit_store_slot(code, slot, i as u32);
        } else {
            let caller_off = 16 + ((i - 6) * 8) as u64;
            emit_mov_imm64(code, X16, caller_off);
            emit_u32(code, enc_add_reg(X16, X29, X16));
            emit_u32(code, enc_ldr64_uimm(X9, X16, 0));
            emit_store_slot(code, slot, X9);
        }
    }

    let mut label_offsets: BTreeMap<u32, usize> = BTreeMap::new();
    let mut local_b: Vec<(usize, u32)> = Vec::new();
    let mut local_bcond: Vec<(usize, u32)> = Vec::new();

    for inst in &func.insts {
        match inst {
            IrInst::Const64 { dst, val } => {
                emit_mov_imm64(code, X9, *val);
                emit_store_slot(code, *dst, X9);
            }
            IrInst::SlotAddr { dst, slot_off } => {
                emit_slot_addr(code, X9, *slot_off);
                emit_store_slot(code, *dst, X9);
            }
            IrInst::RodataAddr { dst, ro_offset } => {
                emit_adrp_add_rodata(code, fixups, text_vaddr, X9, *ro_offset);
                emit_store_slot(code, *dst, X9);
            }
            IrInst::CopyWord { dst, src } => {
                emit_load_slot(code, X9, *src);
                emit_store_slot(code, *dst, X9);
            }
            IrInst::MemCopy { dst_addr, src_addr, bytes } => {
                if *bytes > 0 {
                    emit_load_slot(code, X9, *dst_addr);
                    emit_load_slot(code, X10, *src_addr);
                    emit_mov_imm64(code, X11, *bytes as u64);
                    // Loop: `cbz x11, done; ldrb w12, [x10]; strb w12, [x9]; add x10, x10, #1; add x9, x9, #1; sub x11, x11, #1; b loop`
                    let loop_at = code.len();
                    emit_u32(code, enc_cmp_reg(X11, XZR));
                    let b_done = emit_bcond_placeholder(code, COND_EQ);
                    emit_u32(code, enc_ldrb(X12, X10));
                    emit_u32(code, enc_strb(X12, X9));
                    emit_u32(code, enc_add_imm12(X10, X10, 1));
                    emit_u32(code, enc_add_imm12(X9, X9, 1));
                    emit_u32(code, enc_sub_imm12(X11, X11, 1));
                    let back_words = ((loop_at as isize - code.len() as isize) / 4) as i32;
                    emit_u32(code, 0x1400_0000 | ((back_words as u32) & 0x03FF_FFFF));
                    let done_at = code.len();
                    patch_bcond(code, b_done, done_at);
                }
            }
            IrInst::MemZero { dst_addr, bytes } => {
                if *bytes > 0 {
                    emit_load_slot(code, X9, *dst_addr);
                    emit_mov_imm64(code, X11, *bytes as u64);
                    let loop_at = code.len();
                    emit_u32(code, enc_cmp_reg(X11, XZR));
                    let b_done = emit_bcond_placeholder(code, COND_EQ);
                    emit_u32(code, enc_strb(XZR, X9));
                    emit_u32(code, enc_add_imm12(X9, X9, 1));
                    emit_u32(code, enc_sub_imm12(X11, X11, 1));
                    let back_words = ((loop_at as isize - code.len() as isize) / 4) as i32;
                    emit_u32(code, 0x1400_0000 | ((back_words as u32) & 0x03FF_FFFF));
                    let done_at = code.len();
                    patch_bcond(code, b_done, done_at);
                }
            }
            IrInst::Load { dst, addr, width } => {
                emit_load_slot(code, X10, *addr);
                match width {
                    MemWidth::U8 => emit_u32(code, enc_ldrb(X9, X10)),
                    MemWidth::U16 => emit_u32(code, enc_ldrh(X9, X10)),
                    MemWidth::U32 => emit_u32(code, enc_ldr32(X9, X10)),
                    MemWidth::I32 => emit_u32(code, enc_ldrsw(X9, X10)),
                    MemWidth::U64 => emit_u32(code, enc_ldr64_uimm(X9, X10, 0)),
                }
                emit_store_slot(code, *dst, X9);
            }
            IrInst::Store { addr, val, width } => {
                emit_load_slot(code, X10, *addr);
                emit_load_slot(code, X9, *val);
                match width {
                    MemWidth::U8 => emit_u32(code, enc_strb(X9, X10)),
                    MemWidth::U16 => emit_u32(code, enc_strh(X9, X10)),
                    MemWidth::U32 | MemWidth::I32 => emit_u32(code, enc_str32(X9, X10)),
                    MemWidth::U64 => emit_u32(code, enc_str64_uimm(X9, X10, 0)),
                }
            }
            IrInst::Unary { dst, op, src } => {
                emit_load_slot(code, X9, *src);
                match op {
                    IrUnOp::Neg64 => emit_u32(code, enc_sub_reg(X9, XZR, X9)),
                    IrUnOp::BitNot64 => emit_u32(code, 0xAA20_03E0 | (X9 << 16) | X9), // orn x9, xzr, x9
                    IrUnOp::BoolNot => {
                        emit_u32(code, enc_cmp_reg(X9, XZR));
                        emit_u32(code, enc_cset(X9, COND_EQ));
                    }
                    IrUnOp::MaskU8 => emit_u32(code, 0x5300_1C00 | (X9 << 5) | X9), // uxtb w9, w9
                    IrUnOp::MaskU16 => emit_u32(code, 0x5300_3C00 | (X9 << 5) | X9), // uxth w9, w9
                    IrUnOp::MaskU32 => emit_u32(code, 0x2A00_03E0 | (X9 << 16) | X9), // mov w9, w9
                    IrUnOp::SextI32 => emit_u32(code, 0x9340_7C00 | (X9 << 5) | X9), // sxtw x9, w9
                }
                emit_store_slot(code, *dst, X9);
            }
            IrInst::Binary { dst, op, lhs, rhs } => {
                emit_load_slot(code, X9, *lhs);
                emit_load_slot(code, X10, *rhs);
                match op {
                    IrBinOp::Add => emit_u32(code, enc_add_reg(X9, X9, X10)),
                    IrBinOp::Sub => emit_u32(code, enc_sub_reg(X9, X9, X10)),
                    IrBinOp::Mul => emit_u32(code, 0x9B00_7C00 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::BitAnd => emit_u32(code, enc_and_reg(X9, X9, X10)),
                    IrBinOp::BitOr => emit_u32(code, 0xAA00_0000 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::BitXor => emit_u32(code, 0xCA00_0000 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::Shl => emit_u32(code, 0x9AC0_2000 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::LShr => emit_u32(code, 0x9AC0_2400 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::AShr => emit_u32(code, 0x9AC0_2800 | (X10 << 16) | (X9 << 5) | X9),
                    IrBinOp::UDiv | IrBinOp::URem => {
                        emit_u32(code, enc_cmp_reg(X10, XZR));
                        emit_branch_sym_on_cond(code, sym_branches, COND_EQ, TargetSym::PanicDiv);
                        emit_u32(code, 0x9AC0_0800 | (X10 << 16) | (X9 << 5) | X11); // udiv x11, x9, x10
                        if *op == IrBinOp::URem {
                            // msub x9, x11, x10, x9
                            emit_u32(code, 0x9B00_8000 | (X10 << 16) | (X9 << 10) | (X11 << 5) | X9);
                        } else {
                            emit_u32(code, enc_mov_reg(X9, X11));
                        }
                    }
                    IrBinOp::SDiv | IrBinOp::SRem => {
                        emit_u32(code, enc_cmp_reg(X10, XZR));
                        emit_branch_sym_on_cond(code, sym_branches, COND_EQ, TargetSym::PanicDiv);
                        emit_u32(code, 0x9AC0_0C00 | (X10 << 16) | (X9 << 5) | X11); // sdiv x11, x9, x10
                        if *op == IrBinOp::SRem {
                            emit_u32(code, 0x9B00_8000 | (X10 << 16) | (X9 << 10) | (X11 << 5) | X9);
                        } else {
                            emit_u32(code, enc_mov_reg(X9, X11));
                        }
                    }
                    IrBinOp::Eq
                    | IrBinOp::Ne
                    | IrBinOp::ULt
                    | IrBinOp::ULe
                    | IrBinOp::UGt
                    | IrBinOp::UGe
                    | IrBinOp::SLt
                    | IrBinOp::SLe
                    | IrBinOp::SGt
                    | IrBinOp::SGe => {
                        let cond = match op {
                            IrBinOp::Eq => COND_EQ,
                            IrBinOp::Ne => COND_NE,
                            IrBinOp::UGe => COND_CS,
                            IrBinOp::ULt => COND_CC,
                            IrBinOp::UGt => COND_HI,
                            IrBinOp::ULe => COND_LS,
                            IrBinOp::SGe => COND_GE,
                            IrBinOp::SLt => COND_LT,
                            IrBinOp::SGt => COND_GT,
                            IrBinOp::SLe => COND_LE,
                            _ => unreachable!(),
                        };
                        emit_u32(code, enc_cmp_reg(X9, X10));
                        emit_u32(code, enc_cset(X9, cond));
                    }
                }
                emit_store_slot(code, *dst, X9);
            }
            IrInst::BoundsCheck { index, len } => {
                emit_load_slot(code, X9, *index);
                emit_load_slot(code, X10, *len);
                emit_u32(code, enc_cmp_reg(X9, X10));
                emit_branch_sym_on_cond(code, sym_branches, COND_CS, TargetSym::PanicOob); // >= unsigned
            }
            IrInst::SliceRangeCheck { start, end, len } => {
                emit_load_slot(code, X9, *start);
                emit_load_slot(code, X10, *end);
                emit_u32(code, enc_cmp_reg(X9, X10));
                emit_branch_sym_on_cond(code, sym_branches, COND_HI, TargetSym::PanicOob); // start > end
                emit_load_slot(code, X11, *len);
                emit_u32(code, enc_cmp_reg(X10, X11));
                emit_branch_sym_on_cond(code, sym_branches, COND_HI, TargetSym::PanicOob); // end > len
            }
            IrInst::Label(id) => {
                label_offsets.insert(*id, code.len());
            }
            IrInst::Jump(target) => {
                let at = code.len();
                emit_u32(code, 0x1400_0000);
                local_b.push((at, *target));
            }
            IrInst::BranchZero { cond, target } => {
                emit_load_slot(code, X9, *cond);
                emit_u32(code, enc_cmp_reg(X9, XZR));
                // Use `b.ne +8; b target` so target reach is +-128 MiB!
                emit_u32(code, enc_bcond(COND_NE, 2));
                let at = code.len();
                emit_u32(code, 0x1400_0000);
                local_bcond.push((at, *target));
            }
            IrInst::BranchNonZero { cond, target } => {
                emit_load_slot(code, X9, *cond);
                emit_u32(code, enc_cmp_reg(X9, XZR));
                emit_u32(code, enc_bcond(COND_EQ, 2));
                let at = code.len();
                emit_u32(code, 0x1400_0000);
                local_bcond.push((at, *target));
            }
            IrInst::Call { dst, fn_id, args } => {
                for (i, &aslot) in args.iter().enumerate().skip(6) {
                    emit_load_slot(code, X9, aslot);
                    let sp_off = ((i - 6) * 8) as u64;
                    if (sp_off / 8) < 4096 {
                        emit_u32(code, enc_str64_uimm(X9, SP, (sp_off / 8) as u32));
                    } else {
                        emit_mov_imm64(code, X16, sp_off);
                        emit_u32(code, 0x8B20_63FF | (X16 << 16) | (SP << 5) | X16); // add x16, sp, x16
                        emit_u32(code, enc_str64_uimm(X9, X16, 0));
                    }
                }
                for (i, &aslot) in args.iter().enumerate().take(6) {
                    emit_load_slot(code, i as u32, aslot);
                }
                emit_bl_fn(code, fixups, *fn_id);
                if let Some(d) = dst {
                    emit_store_slot(code, *d, X0);
                }
            }
            IrInst::Return { val } => {
                if let Some(v) = val {
                    emit_load_slot(code, X0, *v);
                } else {
                    emit_mov_imm64(code, X0, 0);
                }
                emit_u32(code, 0x9100_03BF); // mov sp, x29
                emit_u32(code, 0xA8C1_7BFD); // ldp x29, x30, [sp], #16
                emit_u32(code, 0xD65F_03C0); // ret
            }
            IrInst::BootAbiVersion { dst } => {
                emit_adrp_add_bss(code, fixups, text_vaddr, X9, 0);
                emit_u32(code, enc_ldr64_uimm(X9, X9, 0)); // x9 = BootInfo*
                emit_u32(code, enc_add_imm12(X9, X9, 720));
                emit_u32(code, enc_ldr32(X9, X9));
                emit_store_slot(code, *dst, X9);
            }
            IrInst::ArgsLen { dst } => {
                emit_adrp_add_bss(code, fixups, text_vaddr, X9, 0);
                emit_u32(code, enc_ldr64_uimm(X9, X9, 0));
                emit_u32(code, enc_add_imm12(X9, X9, 2048));
                emit_u32(code, enc_ldrh(X9, X9));
                emit_mov_imm64(code, X10, 1024);
                emit_u32(code, enc_cmp_reg(X9, X10));
                emit_u32(code, enc_bcond(COND_LS, 2));
                emit_u32(code, enc_mov_reg(X9, X10));
                emit_store_slot(code, *dst, X9);
            }
            IrInst::ArgsByte { dst, index } => {
                emit_adrp_add_bss(code, fixups, text_vaddr, X9, 0);
                emit_u32(code, enc_ldr64_uimm(X9, X9, 0)); // BootInfo*
                emit_u32(code, enc_add_imm12(X10, X9, 2048));
                emit_u32(code, enc_ldrh(X10, X10));
                emit_mov_imm64(code, X11, 1024);
                emit_u32(code, enc_cmp_reg(X10, X11));
                emit_u32(code, enc_bcond(COND_LS, 2));
                emit_u32(code, enc_mov_reg(X10, X11));
                emit_load_slot(code, X11, *index);
                emit_u32(code, enc_cmp_reg(X11, X10));
                emit_u32(code, enc_bcond(COND_CC, 3)); // if index < len, skip zeroing
                emit_mov_imm64(code, X9, 0);
                emit_u32(code, 0x1400_0000 | 4); // b +16 (skip load)
                emit_u32(code, enc_add_imm12(X9, X9, 2050));
                emit_u32(code, enc_add_reg(X9, X9, X11));
                emit_u32(code, enc_ldrb(X9, X9));
                emit_store_slot(code, *dst, X9);
            }
            IrInst::Syscall { sret_addr, args } => {
                emit_adrp_add_bss(code, fixups, text_vaddr, X10, 8);
                emit_u32(code, enc_ldr64_uimm(X10, X10, 0)); // x10 = mailbox*
                let mb_uimm: [u32; 7] = [0, 1, 2, 4, 5, 6, 7];
                for (k, &idx_w) in mb_uimm.iter().enumerate() {
                    emit_load_slot(code, X9, args[k]);
                    emit_u32(code, enc_str64_uimm(X9, X10, idx_w));
                }
                emit_u32(code, enc_str64_uimm(XZR, X10, 3)); // result = 0
                emit_u32(code, 0xD400_0001); // svc #0
                emit_adrp_add_bss(code, fixups, text_vaddr, X10, 8);
                emit_u32(code, enc_ldr64_uimm(X10, X10, 0));
                emit_load_slot(code, X11, *sret_addr);
                let reply_uimm: [(u32, u32); 7] = [(3, 0), (1, 1), (2, 2), (4, 3), (5, 4), (6, 5), (7, 6)];
                for (src_w, dst_w) in reply_uimm {
                    emit_u32(code, enc_ldr64_uimm(X9, X10, src_w));
                    emit_u32(code, enc_str64_uimm(X9, X11, dst_w));
                }
            }
        }
    }

    for (at, label_id) in local_b.into_iter().chain(local_bcond) {
        let target_off = label_offsets[&label_id];
        let delta_words = ((target_off as isize - at as isize) / 4) as i32;
        let word = 0x1400_0000u32 | ((delta_words as u32) & 0x03FF_FFFF);
        code[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}

fn emit_log_and_exit(
    code: &mut Vec<u8>,
    fixups: &mut Vec<Fixup>,
    text_vaddr: u64,
    ro_off: u32,
    ro_len: u32,
    exit_code: u32,
) {
    emit_adrp_add_rodata(code, fixups, text_vaddr, X9, ro_off); // x9 = msg_ptr
    emit_adrp_add_bss(code, fixups, text_vaddr, X10, 8);
    emit_u32(code, enc_ldr64_uimm(X10, X10, 0)); // x10 = mailbox*
    emit_mov_imm64(code, X11, 3); // SYSCALL_LOG
    emit_u32(code, enc_str64_uimm(X11, X10, 0));
    emit_u32(code, enc_str64_uimm(X9, X10, 1));
    emit_mov_imm64(code, X11, ro_len as u64);
    emit_u32(code, enc_str64_uimm(X11, X10, 2));
    emit_u32(code, 0xD400_0001); // svc #0
    emit_mov_imm64(code, X11, 7); // SYSCALL_EXIT
    emit_u32(code, enc_str64_uimm(X11, X10, 0));
    emit_mov_imm64(code, X11, exit_code as u64);
    emit_u32(code, enc_str64_uimm(X11, X10, 1));
    emit_u32(code, enc_str64_uimm(XZR, X10, 2));
    emit_u32(code, 0xD400_0001); // svc #0
    emit_u32(code, 0x0000_0000); // udf #0
}

// Guards against Cortex-A53 erratum 843419 (`000-KRN-0454`): never place an ADRP in the last two words (`0xFF8`, `0xFFC`) of a 4 KiB page.
fn avoid_a53_843419_page_tail(code: &mut Vec<u8>, text_vaddr: u64) {
    while ((text_vaddr + code.len() as u64) & 0xFFF) >= 0xFF8 {
        emit_u32(code, 0xD503_201F); // nop
    }
}

fn emit_adrp_add_rodata(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, text_vaddr: u64, rd: u32, ro_off: u32) {
    avoid_a53_843419_page_tail(code, text_vaddr);
    let at = code.len();
    emit_u32(code, 0x9000_0000 | rd);
    emit_u32(code, 0x9100_0000 | (rd << 5) | rd);
    fixups.push(Fixup { at, kind: FixupKind::AdrpAddRodata { rd, ro_off } });
}

fn emit_adrp_add_bss(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, text_vaddr: u64, rd: u32, bss_off: u32) {
    avoid_a53_843419_page_tail(code, text_vaddr);
    let at = code.len();
    emit_u32(code, 0x9000_0000 | rd);
    emit_u32(code, 0x9100_0000 | (rd << 5) | rd);
    fixups.push(Fixup { at, kind: FixupKind::AdrpAddBss { rd, bss_off } });
}

fn patch_adrp_add(code: &mut [u8], at: usize, pc_vaddr: u64, target_vaddr: u64, rd: u32) {
    let pc_page = (pc_vaddr & !0xFFF) as i64;
    let target_page = (target_vaddr & !0xFFF) as i64;
    let page_delta = ((target_page - pc_page) >> 12) as i32;
    let immlo = ((page_delta as u32) & 0x3) << 29;
    let immhi = (((page_delta as u32) >> 2) & 0x7FFFF) << 5;
    let adrp = 0x9000_0000u32 | immlo | immhi | rd;
    let lo12 = (target_vaddr & 0xFFF) as u32;
    let add = enc_add_imm12(rd, rd, lo12);
    code[at..at + 4].copy_from_slice(&adrp.to_le_bytes());
    code[at + 4..at + 8].copy_from_slice(&add.to_le_bytes());
}

fn emit_bl_fn(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, fn_id: usize) {
    let at = code.len();
    emit_u32(code, 0x9400_0000);
    fixups.push(Fixup { at, kind: FixupKind::BlFn(fn_id) });
}

fn emit_branch_sym_on_cond(
    code: &mut Vec<u8>,
    sym_branches: &mut Vec<SymBranchFixup>,
    cond: u32,
    sym: TargetSym,
) {
    // Invert condition to skip 1 word, then unconditional `b sym` (`+-128 MiB` range).
    emit_u32(code, enc_bcond(cond ^ 1, 2));
    let at = code.len();
    emit_u32(code, 0x1400_0000);
    sym_branches.push(SymBranchFixup { at, sym });
}

fn emit_sub_sp(code: &mut Vec<u8>, bytes: u32) {
    if bytes < 4096 {
        emit_u32(code, enc_sub_imm12(SP, SP, bytes));
    } else {
        emit_mov_imm64(code, X16, bytes as u64);
        // `sub sp, sp, x16` (extended register UXTX #0: 0xCB20_63FF)
        emit_u32(code, 0xCB20_6000 | (X16 << 16) | (0b011 << 13) | (SP << 5) | SP);
    }
}

fn emit_slot_addr(code: &mut Vec<u8>, rd: u32, slot_off: u32) {
    if slot_off < 4096 {
        emit_u32(code, enc_sub_imm12(rd, X29, slot_off));
    } else {
        emit_mov_imm64(code, X16, slot_off as u64);
        emit_u32(code, enc_sub_reg(rd, X29, X16));
    }
}

fn emit_load_slot(code: &mut Vec<u8>, rd: u32, slot_off: u32) {
    emit_slot_addr(code, X16, slot_off);
    emit_u32(code, enc_ldr64_uimm(rd, X16, 0));
}

fn emit_store_slot(code: &mut Vec<u8>, slot_off: u32, rs: u32) {
    emit_slot_addr(code, X16, slot_off);
    emit_u32(code, enc_str64_uimm(rs, X16, 0));
}

fn emit_mov_imm64(code: &mut Vec<u8>, rd: u32, val: u64) {
    emit_u32(code, 0xD280_0000 | (((val & 0xFFFF) as u32) << 5) | rd); // movz rd, #imm0
    for hw in 1..4u32 {
        let part = ((val >> (hw * 16)) & 0xFFFF) as u32;
        if part != 0 {
            emit_u32(code, 0xF280_0000 | (hw << 21) | (part << 5) | rd); // movk
        }
    }
}

const COND_EQ: u32 = 0x0;
const COND_NE: u32 = 0x1;
const COND_CS: u32 = 0x2; // HS / unsigned >=
const COND_CC: u32 = 0x3; // LO / unsigned <
const COND_HI: u32 = 0x8; // unsigned >
const COND_LS: u32 = 0x9; // unsigned <=
const COND_GE: u32 = 0xA;
const COND_LT: u32 = 0xB;
const COND_GT: u32 = 0xC;
const COND_LE: u32 = 0xD;

fn enc_add_imm12(rd: u32, rn: u32, imm12: u32) -> u32 {
    0x9100_0000 | ((imm12 & 0xFFF) << 10) | (rn << 5) | rd
}
fn enc_sub_imm12(rd: u32, rn: u32, imm12: u32) -> u32 {
    0xD100_0000 | ((imm12 & 0xFFF) << 10) | (rn << 5) | rd
}
fn enc_add_reg(rd: u32, rn: u32, rm: u32) -> u32 {
    0x8B00_0000 | (rm << 16) | (rn << 5) | rd
}
fn enc_sub_reg(rd: u32, rn: u32, rm: u32) -> u32 {
    0xCB00_0000 | (rm << 16) | (rn << 5) | rd
}
fn enc_and_reg(rd: u32, rn: u32, rm: u32) -> u32 {
    0x8A00_0000 | (rm << 16) | (rn << 5) | rd
}
fn enc_mov_reg(rd: u32, rm: u32) -> u32 {
    0xAA00_03E0 | (rm << 16) | rd
}
fn enc_cmp_reg(rn: u32, rm: u32) -> u32 {
    0xEB00_001F | (rm << 16) | (rn << 5)
}
fn enc_cset(rd: u32, cond: u32) -> u32 {
    0x9A9F_07E0 | ((cond ^ 1) << 12) | rd
}
fn enc_ldr64_uimm(rt: u32, rn: u32, idx8: u32) -> u32 {
    0xF940_0000 | ((idx8 & 0xFFF) << 10) | (rn << 5) | rt
}
fn enc_str64_uimm(rt: u32, rn: u32, idx8: u32) -> u32 {
    0xF900_0000 | ((idx8 & 0xFFF) << 10) | (rn << 5) | rt
}
fn enc_ldr32(rt: u32, rn: u32) -> u32 {
    0xB940_0000 | (rn << 5) | rt
}
fn enc_ldrsw(rt: u32, rn: u32) -> u32 {
    0xB980_0000 | (rn << 5) | rt
}
fn enc_str32(rt: u32, rn: u32) -> u32 {
    0xB900_0000 | (rn << 5) | rt
}
fn enc_ldrh(rt: u32, rn: u32) -> u32 {
    0x7940_0000 | (rn << 5) | rt
}
fn enc_strh(rt: u32, rn: u32) -> u32 {
    0x7900_0000 | (rn << 5) | rt
}
fn enc_ldrb(rt: u32, rn: u32) -> u32 {
    0x3940_0000 | (rn << 5) | rt
}
fn enc_strb(rt: u32, rn: u32) -> u32 {
    0x3900_0000 | (rn << 5) | rt
}
fn enc_bcond(cond: u32, offset_words: i32) -> u32 {
    0x5400_0000 | (((offset_words as u32) & 0x7FFFF) << 5) | (cond & 0xF)
}

fn emit_bcond_placeholder(code: &mut Vec<u8>, cond: u32) -> (usize, u32) {
    let at = code.len();
    emit_u32(code, enc_bcond(cond, 0));
    (at, cond)
}

fn patch_bcond(code: &mut [u8], slot: (usize, u32), target_off: usize) {
    let (at, cond) = slot;
    let delta_words = ((target_off as isize - at as isize) / 4) as i32;
    let w = enc_bcond(cond, delta_words);
    code[at..at + 4].copy_from_slice(&w.to_le_bytes());
}

fn emit_u32(code: &mut Vec<u8>, word: u32) {
    code.extend_from_slice(&word.to_le_bytes());
}

fn vec_zeros(n: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(n);
    v.resize(n, 0);
    v
}
