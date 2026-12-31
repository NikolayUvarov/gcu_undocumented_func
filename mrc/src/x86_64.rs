// Deterministic position-independent x86_64 native machine-code emitter (650-DEV-0022).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use super::elf::{align_up_u64, RODATA_POOL_OFFSET};
use super::ir::*;

const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
const RSI: u8 = 6;
const RDI: u8 = 7;
const R8: u8 = 8;
const R9: u8 = 9;

const ARG_REGS: [u8; 6] = [RDI, RSI, RDX, RCX, R8, R9];

enum FixupKind {
    FnCall(usize),
    Rodata(u32),
    Bss(u32),
    PanicOob,
    PanicDiv,
}

struct Fixup {
    disp_at: usize,
    kind: FixupKind,
}

pub fn emit_program(ir: &IrProgram, text_vaddr: u64) -> (Vec<u8>, u64) {
    let mut code = Vec::new();
    let mut fixups: Vec<Fixup> = Vec::new();
    let mut fn_offsets: Vec<usize> = vec_zeros(ir.functions.len());

    // 1. `_start(info: rdi, mailbox: rsi)` at offset 0 (`e_entry = text_vaddr`).
    // Save `info` (`rdi`) to `BSS + 0` and `mailbox` (`rsi`) to `BSS + 8`.
    // `push rbp; mov rbp, rsp` so stack stays 16-byte aligned before `call`.
    code.push(0x55);
    code.extend_from_slice(&[0x48, 0x89, 0xE5]);
    emit_lea_rip_bss(&mut code, &mut fixups, 0); // rax = &BOOT_INFO_PTR
    code.extend_from_slice(&[0x48, 0x89, 0x38]); // mov [rax], rdi
    code.extend_from_slice(&[0x48, 0x89, 0x70, 0x08]); // mov [rax + 8], rsi

    if let Some(check_fn) = ir.check_abi_fn {
        emit_call_fn(&mut code, &mut fixups, check_fn);
    }

    // Optional `--help` / `-h` handler for `mind::about!`.
    if let Some((about_off, about_len)) = ir.about_ro {
        // Read `args_len = *(u16*)(rdi_saved + 2048)`
        emit_lea_rip_bss(&mut code, &mut fixups, 0);
        code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, [rax] (info)
        code.extend_from_slice(&[0x0F, 0xB7, 0x88, 0x00, 0x08, 0x00, 0x00]); // movzx ecx, word ptr [rax + 2048]
        // Check `ecx == 2` and `"-h"` (0x682d), OR `ecx == 6` and `"--help"`.
        let mut jump_run_main = Vec::new();
        code.extend_from_slice(&[0x83, 0xF9, 0x02]); // cmp ecx, 2
        code.extend_from_slice(&[0x75, 0x0D]); // jne check_6 (+13)
        code.extend_from_slice(&[0x0F, 0xB7, 0x90, 0x02, 0x08, 0x00, 0x00]); // movzx edx, word ptr [rax + 2050]
        code.extend_from_slice(&[0x81, 0xFA, 0x2D, 0x68, 0x00, 0x00]); // cmp edx, 0x682d ("-h")
        let j_print_from_2_at = code.len() + 1;
        code.extend_from_slice(&[0x74, 0x00]); // je print_about (patched below)
        // check_6:
        let check_6_pos = code.len();
        let _ = check_6_pos;
        code.extend_from_slice(&[0x83, 0xF9, 0x06]); // cmp ecx, 6
        jump_run_main.push(emit_jcc_rel32_placeholder(&mut code, 0x85)); // jne run_main
        code.extend_from_slice(&[0x8B, 0x90, 0x02, 0x08, 0x00, 0x00]); // mov edx, [rax + 2050]
        code.extend_from_slice(&[0x81, 0xFA, 0x2D, 0x2D, 0x68, 0x65]); // cmp edx, "--he"
        jump_run_main.push(emit_jcc_rel32_placeholder(&mut code, 0x85)); // jne run_main
        code.extend_from_slice(&[0x0F, 0xB7, 0x90, 0x06, 0x08, 0x00, 0x00]); // movzx edx, word ptr [rax + 2054]
        code.extend_from_slice(&[0x81, 0xFA, 0x6C, 0x70, 0x00, 0x00]); // cmp edx, "lp"
        jump_run_main.push(emit_jcc_rel32_placeholder(&mut code, 0x85)); // jne run_main
        // print_about:
        let print_pos = code.len();
        code[j_print_from_2_at] = (print_pos - (j_print_from_2_at + 1)) as u8;
        emit_log_and_exit(&mut code, &mut fixups, about_off, about_len, 0);
        let run_main_pos = code.len();
        for jat in jump_run_main {
            patch_rel32(&mut code, jat, run_main_pos);
        }
    }

    emit_call_fn(&mut code, &mut fixups, ir.main_fn);
    if ir.main_returns_code {
        code.extend_from_slice(&[0x25, 0xFF, 0xFF, 0xFF, 0x00]); // and eax, 0x00FF_FFFF
        code.extend_from_slice(&[0x48, 0x89, 0xC1]); // mov rcx, rax
    } else {
        code.extend_from_slice(&[0x31, 0xC9]); // xor ecx, ecx
    }
    // SYSCALL_EXIT (7) with arg1 = rcx
    emit_lea_rip_bss(&mut code, &mut fixups, 8); // rax = &MAILBOX_PTR
    code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, [rax]
    code.extend_from_slice(&[0x48, 0xC7, 0x00, 0x07, 0x00, 0x00, 0x00]); // mov qword [rax], 7
    code.extend_from_slice(&[0x48, 0x89, 0x48, 0x08]); // mov [rax + 8], rcx
    code.extend_from_slice(&[0x48, 0xC7, 0x40, 0x10, 0x00, 0x00, 0x00, 0x00]); // mov qword [rax + 16], 0
    code.extend_from_slice(&[0xCD, 0x80, 0x0F, 0x0B]); // int 0x80; ud2

    // 2. Emit every compiled function.
    for func in &ir.functions {
        while code.len() % 16 != 0 {
            code.push(0x90); // nop
        }
        fn_offsets[func.id] = code.len();
        emit_function(&mut code, &mut fixups, func);
    }

    // 3. Emit shared runtime panic stubs (bounds-check and division-by-zero -> log + exit 101).
    let panic_oob_offset = code.len();
    emit_log_and_exit(&mut code, &mut fixups, ir.panic_oob_ro.0, ir.panic_oob_ro.1, 101);
    let panic_div_offset = code.len();
    emit_log_and_exit(&mut code, &mut fixups, ir.panic_div_ro.0, ir.panic_div_ro.1, 101);

    // 4. Compute exact `.bss` segment page virtual address and resolve all RIP-relative / call fixups.
    let rw_vaddr = align_up_u64(text_vaddr + (code.len().max(1) as u64), 4096);
    for fx in fixups {
        let next_vaddr = text_vaddr + (fx.disp_at as u64) + 4;
        let target_vaddr = match fx.kind {
            FixupKind::FnCall(fid) => text_vaddr + (fn_offsets[fid] as u64),
            FixupKind::Rodata(ro_off) => (RODATA_POOL_OFFSET as u64) + (ro_off as u64),
            FixupKind::Bss(bss_off) => rw_vaddr + (bss_off as u64),
            FixupKind::PanicOob => text_vaddr + (panic_oob_offset as u64),
            FixupKind::PanicDiv => text_vaddr + (panic_div_offset as u64),
        };
        let rel = (target_vaddr as i64) - (next_vaddr as i64);
        let rel32 = rel as i32;
        code[fx.disp_at..fx.disp_at + 4].copy_from_slice(&rel32.to_le_bytes());
    }

    (code, rw_vaddr)
}

fn emit_function(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, func: &IrFunction) {
    let stack_args_bytes = (func.max_call_args.saturating_sub(6) * 8) as u32;
    let body_frame = ((func.locals_bytes + stack_args_bytes + 15) & !15).max(16);

    // Prologue: `push rbp; mov rbp, rsp; sub rsp, body_frame`
    code.push(0x55);
    code.extend_from_slice(&[0x48, 0x89, 0xE5]);
    code.extend_from_slice(&[0x48, 0x81, 0xEC]);
    code.extend_from_slice(&body_frame.to_le_bytes());

    // Spill incoming argument registers / stack args into their frame slots.
    for (i, &slot) in func.param_slots.iter().enumerate() {
        if i < 6 {
            emit_store_slot_reg(code, slot, ARG_REGS[i]);
        } else {
            let caller_off = 16 + ((i - 6) * 8) as i32;
            code.extend_from_slice(&[0x48, 0x8B, 0x85]); // mov rax, [rbp + caller_off]
            code.extend_from_slice(&caller_off.to_le_bytes());
            emit_store_slot_reg(code, slot, RAX);
        }
    }

    let mut label_offsets: BTreeMap<u32, usize> = BTreeMap::new();
    let mut local_jumps: Vec<(usize, u32)> = Vec::new();

    for inst in &func.insts {
        match inst {
            IrInst::Const64 { dst, val } => {
                emit_mov_rax_imm64(code, *val);
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::SlotAddr { dst, slot_off } => {
                emit_lea_rax_slot(code, *slot_off);
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::RodataAddr { dst, ro_offset } => {
                emit_lea_rip_rodata(code, fixups, *ro_offset);
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::CopyWord { dst, src } => {
                emit_load_slot_reg(code, RAX, *src);
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::MemCopy { dst_addr, src_addr, bytes } => {
                if *bytes > 0 {
                    emit_load_slot_reg(code, RDI, *dst_addr);
                    emit_load_slot_reg(code, RSI, *src_addr);
                    emit_mov_rcx_imm32(code, *bytes);
                    code.extend_from_slice(&[0xFC, 0xF3, 0xA4]); // cld; rep movsb
                }
            }
            IrInst::MemZero { dst_addr, bytes } => {
                if *bytes > 0 {
                    emit_load_slot_reg(code, RDI, *dst_addr);
                    code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
                    emit_mov_rcx_imm32(code, *bytes);
                    code.extend_from_slice(&[0xFC, 0xF3, 0xAA]); // cld; rep stosb
                }
            }
            IrInst::Load { dst, addr, width } => {
                emit_load_slot_reg(code, RAX, *addr);
                match width {
                    MemWidth::U8 => code.extend_from_slice(&[0x0F, 0xB6, 0x00]),
                    MemWidth::U16 => code.extend_from_slice(&[0x0F, 0xB7, 0x00]),
                    MemWidth::U32 => code.extend_from_slice(&[0x8B, 0x00]),
                    MemWidth::I32 => code.extend_from_slice(&[0x48, 0x63, 0x00]),
                    MemWidth::U64 => code.extend_from_slice(&[0x48, 0x8B, 0x00]),
                }
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::Store { addr, val, width } => {
                emit_load_slot_reg(code, RAX, *addr);
                emit_load_slot_reg(code, RCX, *val);
                match width {
                    MemWidth::U8 => code.extend_from_slice(&[0x88, 0x08]),
                    MemWidth::U16 => code.extend_from_slice(&[0x66, 0x89, 0x08]),
                    MemWidth::U32 | MemWidth::I32 => code.extend_from_slice(&[0x89, 0x08]),
                    MemWidth::U64 => code.extend_from_slice(&[0x48, 0x89, 0x08]),
                }
            }
            IrInst::Unary { dst, op, src } => {
                emit_load_slot_reg(code, RAX, *src);
                match op {
                    IrUnOp::Neg64 => code.extend_from_slice(&[0x48, 0xF7, 0xD8]),
                    IrUnOp::BitNot64 => code.extend_from_slice(&[0x48, 0xF7, 0xD0]),
                    IrUnOp::BoolNot => {
                        code.extend_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
                        code.extend_from_slice(&[0x0F, 0x94, 0xC0]); // sete al
                        code.extend_from_slice(&[0x0F, 0xB6, 0xC0]); // movzx eax, al
                    }
                    IrUnOp::MaskU8 => code.extend_from_slice(&[0x0F, 0xB6, 0xC0]),
                    IrUnOp::MaskU16 => code.extend_from_slice(&[0x0F, 0xB7, 0xC0]),
                    IrUnOp::MaskU32 => code.extend_from_slice(&[0x89, 0xC0]), // mov eax, eax
                    IrUnOp::SextI32 => code.extend_from_slice(&[0x48, 0x63, 0xC0]), // movsxd rax, eax
                }
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::Binary { dst, op, lhs, rhs } => {
                emit_load_slot_reg(code, RAX, *lhs);
                emit_load_slot_reg(code, RCX, *rhs);
                match op {
                    IrBinOp::Add => code.extend_from_slice(&[0x48, 0x01, 0xC8]),
                    IrBinOp::Sub => code.extend_from_slice(&[0x48, 0x29, 0xC8]),
                    IrBinOp::Mul => code.extend_from_slice(&[0x48, 0x0F, 0xAF, 0xC1]),
                    IrBinOp::BitAnd => code.extend_from_slice(&[0x48, 0x21, 0xC8]),
                    IrBinOp::BitOr => code.extend_from_slice(&[0x48, 0x09, 0xC8]),
                    IrBinOp::BitXor => code.extend_from_slice(&[0x48, 0x31, 0xC8]),
                    IrBinOp::Shl => code.extend_from_slice(&[0x48, 0xD3, 0xE0]),
                    IrBinOp::LShr => code.extend_from_slice(&[0x48, 0xD3, 0xE8]),
                    IrBinOp::AShr => code.extend_from_slice(&[0x48, 0xD3, 0xF8]),
                    IrBinOp::UDiv | IrBinOp::URem => {
                        code.extend_from_slice(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                        emit_jcc_fixup(code, fixups, 0x84, FixupKind::PanicDiv); // je panic_div
                        code.extend_from_slice(&[0x31, 0xD2]); // xor edx, edx
                        code.extend_from_slice(&[0x48, 0xF7, 0xF1]); // div rcx
                        if *op == IrBinOp::URem {
                            code.extend_from_slice(&[0x48, 0x89, 0xD0]); // mov rax, rdx
                        }
                    }
                    IrBinOp::SDiv => {
                        code.extend_from_slice(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                        emit_jcc_fixup(code, fixups, 0x84, FixupKind::PanicDiv);
                        code.extend_from_slice(&[0x48, 0x83, 0xF9, 0xFF]); // cmp rcx, -1
                        code.extend_from_slice(&[0x75, 0x05]); // jne +5
                        code.extend_from_slice(&[0x48, 0xF7, 0xD8]); // neg rax
                        code.extend_from_slice(&[0xEB, 0x05]); // jmp +5
                        code.extend_from_slice(&[0x48, 0x99]); // cqo
                        code.extend_from_slice(&[0x48, 0xF7, 0xF9]); // idiv rcx
                    }
                    IrBinOp::SRem => {
                        code.extend_from_slice(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                        emit_jcc_fixup(code, fixups, 0x84, FixupKind::PanicDiv);
                        code.extend_from_slice(&[0x48, 0x83, 0xF9, 0xFF]); // cmp rcx, -1
                        code.extend_from_slice(&[0x75, 0x04]); // jne +4
                        code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
                        code.extend_from_slice(&[0xEB, 0x08]); // jmp +8
                        code.extend_from_slice(&[0x48, 0x99]); // cqo
                        code.extend_from_slice(&[0x48, 0xF7, 0xF9]); // idiv rcx
                        code.extend_from_slice(&[0x48, 0x89, 0xD0]); // mov rax, rdx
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
                        let set_cc = match op {
                            IrBinOp::Eq => 0x94,
                            IrBinOp::Ne => 0x95,
                            IrBinOp::ULt => 0x92,
                            IrBinOp::ULe => 0x96,
                            IrBinOp::UGt => 0x97,
                            IrBinOp::UGe => 0x93,
                            IrBinOp::SLt => 0x9C,
                            IrBinOp::SLe => 0x9E,
                            IrBinOp::SGt => 0x9F,
                            IrBinOp::SGe => 0x9D,
                            _ => unreachable!(),
                        };
                        code.extend_from_slice(&[0x48, 0x39, 0xC8]); // cmp rax, rcx
                        code.extend_from_slice(&[0x0F, set_cc, 0xC0]); // setCC al
                        code.extend_from_slice(&[0x0F, 0xB6, 0xC0]); // movzx eax, al
                    }
                }
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::BoundsCheck { index, len } => {
                emit_load_slot_reg(code, RAX, *index);
                emit_load_slot_reg(code, RCX, *len);
                code.extend_from_slice(&[0x48, 0x39, 0xC8]); // cmp rax, rcx
                emit_jcc_fixup(code, fixups, 0x83, FixupKind::PanicOob); // jae panic_oob
            }
            IrInst::SliceRangeCheck { start, end, len } => {
                emit_load_slot_reg(code, RAX, *start);
                emit_load_slot_reg(code, RCX, *end);
                code.extend_from_slice(&[0x48, 0x39, 0xC8]); // cmp rax, rcx
                emit_jcc_fixup(code, fixups, 0x87, FixupKind::PanicOob); // ja panic_oob
                emit_load_slot_reg(code, RDX, *len);
                code.extend_from_slice(&[0x48, 0x39, 0xD1]); // cmp rcx, rdx
                emit_jcc_fixup(code, fixups, 0x87, FixupKind::PanicOob); // ja panic_oob
            }
            IrInst::Label(id) => {
                label_offsets.insert(*id, code.len());
            }
            IrInst::Jump(target) => {
                code.push(0xE9);
                let disp_at = code.len();
                code.extend_from_slice(&[0, 0, 0, 0]);
                local_jumps.push((disp_at, *target));
            }
            IrInst::BranchZero { cond, target } => {
                emit_load_slot_reg(code, RAX, *cond);
                code.extend_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
                let disp_at = emit_jcc_rel32_placeholder(code, 0x84); // je
                local_jumps.push((disp_at, *target));
            }
            IrInst::BranchNonZero { cond, target } => {
                emit_load_slot_reg(code, RAX, *cond);
                code.extend_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
                let disp_at = emit_jcc_rel32_placeholder(code, 0x85); // jne
                local_jumps.push((disp_at, *target));
            }
            IrInst::Call { dst, fn_id, args } => {
                // Place stack args >= 6 first so `rax` stays free.
                for (i, &aslot) in args.iter().enumerate().skip(6) {
                    emit_load_slot_reg(code, RAX, aslot);
                    let sp_off = ((i - 6) * 8) as i32;
                    code.extend_from_slice(&[0x48, 0x89, 0x84, 0x24]); // mov [rsp + sp_off], rax
                    code.extend_from_slice(&sp_off.to_le_bytes());
                }
                for (i, &aslot) in args.iter().enumerate().take(6) {
                    emit_load_slot_reg(code, ARG_REGS[i], aslot);
                }
                emit_call_fn(code, fixups, *fn_id);
                if let Some(d) = dst {
                    emit_store_slot_reg(code, *d, RAX);
                }
            }
            IrInst::Return { val } => {
                if let Some(v) = val {
                    emit_load_slot_reg(code, RAX, *v);
                } else {
                    code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
                }
                code.extend_from_slice(&[0x48, 0x89, 0xEC]); // mov rsp, rbp
                code.push(0x5D); // pop rbp
                code.push(0xC3); // ret
            }
            IrInst::BootAbiVersion { dst } => {
                emit_lea_rip_bss(code, fixups, 0);
                code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, [rax] (BootInfo*)
                code.extend_from_slice(&[0x8B, 0x80, 0xD0, 0x02, 0x00, 0x00]); // mov eax, [rax + 720]
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::ArgsLen { dst } => {
                emit_lea_rip_bss(code, fixups, 0);
                code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, [rax] (BootInfo*)
                code.extend_from_slice(&[0x0F, 0xB7, 0x80, 0x00, 0x08, 0x00, 0x00]); // movzx eax, word ptr [rax + 2048]
                code.extend_from_slice(&[0x48, 0x3D, 0x00, 0x04, 0x00, 0x00]); // cmp rax, 1024
                code.extend_from_slice(&[0x76, 0x05]); // jbe +5
                code.extend_from_slice(&[0xB8, 0x00, 0x04, 0x00, 0x00]); // mov eax, 1024
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::ArgsByte { dst, index } => {
                emit_lea_rip_bss(code, fixups, 0);
                code.extend_from_slice(&[0x48, 0x8B, 0x00]); // mov rax, [rax] (BootInfo*)
                code.extend_from_slice(&[0x0F, 0xB7, 0x90, 0x00, 0x08, 0x00, 0x00]); // movzx edx, word ptr [rax + 2048]
                code.extend_from_slice(&[0x48, 0x81, 0xFA, 0x00, 0x04, 0x00, 0x00]); // cmp rdx, 1024
                code.extend_from_slice(&[0x76, 0x05]); // jbe +5
                code.extend_from_slice(&[0xBA, 0x00, 0x04, 0x00, 0x00]); // mov edx, 1024
                emit_load_slot_reg(code, RCX, *index);
                code.extend_from_slice(&[0x48, 0x39, 0xD1]); // cmp rcx, rdx
                code.extend_from_slice(&[0x72, 0x04]); // jb +4
                code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
                code.extend_from_slice(&[0xEB, 0x08]); // jmp +8
                code.extend_from_slice(&[0x0F, 0xB6, 0x84, 0x08, 0x02, 0x08, 0x00, 0x00]); // movzx eax, byte ptr [rax + rcx + 2050]
                emit_store_slot_reg(code, *dst, RAX);
            }
            IrInst::Syscall { sret_addr, args } => {
                emit_lea_rip_bss(code, fixups, 8);
                code.extend_from_slice(&[0x48, 0x8B, 0x10]); // mov rdx, [rax] (mailbox*)
                // Mailbox offsets for args[0..7]: num=0, arg1=8, arg2=16, (result=24=0), msg[0..4]=32,40,48,56
                let mb_offs: [u8; 7] = [0, 8, 16, 32, 40, 48, 56];
                for (k, &mb_off) in mb_offs.iter().enumerate() {
                    emit_load_slot_reg(code, RAX, args[k]);
                    code.extend_from_slice(&[0x48, 0x89, 0x42, mb_off]); // mov [rdx + mb_off], rax
                }
                code.extend_from_slice(&[0x48, 0xC7, 0x42, 24, 0, 0, 0, 0]); // mov qword [rdx + 24], 0
                code.extend_from_slice(&[0xCD, 0x80]); // int 0x80
                // Reload mailbox and copy RawReply { result, arg1, arg2, msg0, msg1, msg2, msg3 } to *[sret_addr]
                emit_lea_rip_bss(code, fixups, 8);
                code.extend_from_slice(&[0x48, 0x8B, 0x10]); // mov rdx, [rax]
                emit_load_slot_reg(code, RCX, *sret_addr);
                let reply_pairs: [(u8, u8); 7] = [(24, 0), (8, 8), (16, 16), (32, 24), (40, 32), (48, 40), (56, 48)];
                for (mb_off, dst_off) in reply_pairs {
                    code.extend_from_slice(&[0x48, 0x8B, 0x42, mb_off]); // mov rax, [rdx + mb_off]
                    code.extend_from_slice(&[0x48, 0x89, 0x41, dst_off]); // mov [rcx + dst_off], rax
                }
            }
        }
    }

    for (disp_at, label_id) in local_jumps {
        let target_off = label_offsets[&label_id];
        patch_rel32(code, disp_at, target_off);
    }
}

fn emit_log_and_exit(
    code: &mut Vec<u8>,
    fixups: &mut Vec<Fixup>,
    ro_off: u32,
    ro_len: u32,
    exit_code: u32,
) {
    emit_lea_rip_rodata(code, fixups, ro_off); // rax = msg_ptr
    code.extend_from_slice(&[0x48, 0x89, 0xC1]); // mov rcx, rax
    emit_lea_rip_bss(code, fixups, 8); // rax = &MAILBOX_PTR
    code.extend_from_slice(&[0x48, 0x8B, 0x10]); // mov rdx, [rax]
    code.extend_from_slice(&[0x48, 0xC7, 0x02, 0x03, 0x00, 0x00, 0x00]); // mov qword [rdx], 3 (SYSCALL_LOG)
    code.extend_from_slice(&[0x48, 0x89, 0x4A, 0x08]); // mov [rdx + 8], rcx
    code.extend_from_slice(&[0x48, 0xC7, 0x42, 0x10]); // mov qword [rdx + 16], ro_len
    code.extend_from_slice(&ro_len.to_le_bytes());
    code.extend_from_slice(&[0xCD, 0x80]); // int 0x80
    code.extend_from_slice(&[0x48, 0xC7, 0x02, 0x07, 0x00, 0x00, 0x00]); // mov qword [rdx], 7 (SYSCALL_EXIT)
    code.extend_from_slice(&[0x48, 0xC7, 0x42, 0x08]); // mov qword [rdx + 8], exit_code
    code.extend_from_slice(&exit_code.to_le_bytes());
    code.extend_from_slice(&[0x48, 0xC7, 0x42, 0x10, 0x00, 0x00, 0x00, 0x00]);
    code.extend_from_slice(&[0xCD, 0x80, 0x0F, 0x0B]); // int 0x80; ud2
}

fn emit_load_slot_reg(code: &mut Vec<u8>, reg: u8, slot: u32) {
    let rex = 0x48 | ((reg >> 3) << 2);
    let modrm = 0x85 | ((reg & 7) << 3);
    let disp = -(slot as i32);
    code.extend_from_slice(&[rex, 0x8B, modrm]);
    code.extend_from_slice(&disp.to_le_bytes());
}

fn emit_store_slot_reg(code: &mut Vec<u8>, slot: u32, reg: u8) {
    let rex = 0x48 | ((reg >> 3) << 2);
    let modrm = 0x85 | ((reg & 7) << 3);
    let disp = -(slot as i32);
    code.extend_from_slice(&[rex, 0x89, modrm]);
    code.extend_from_slice(&disp.to_le_bytes());
}

fn emit_lea_rax_slot(code: &mut Vec<u8>, slot: u32) {
    let disp = -(slot as i32);
    code.extend_from_slice(&[0x48, 0x8D, 0x85]);
    code.extend_from_slice(&disp.to_le_bytes());
}

fn emit_mov_rax_imm64(code: &mut Vec<u8>, val: u64) {
    if val == 0 {
        code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
    } else if val <= u32::MAX as u64 {
        code.push(0xB8); // mov eax, imm32
        code.extend_from_slice(&(val as u32).to_le_bytes());
    } else {
        code.extend_from_slice(&[0x48, 0xB8]); // movabs rax, imm64
        code.extend_from_slice(&val.to_le_bytes());
    }
}

fn emit_mov_rcx_imm32(code: &mut Vec<u8>, val: u32) {
    code.push(0xB9); // mov ecx, imm32
    code.extend_from_slice(&val.to_le_bytes());
}

fn emit_lea_rip_rodata(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, ro_off: u32) {
    code.extend_from_slice(&[0x48, 0x8D, 0x05]); // lea rax, [rip + disp32]
    let disp_at = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    fixups.push(Fixup { disp_at, kind: FixupKind::Rodata(ro_off) });
}

fn emit_lea_rip_bss(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, bss_off: u32) {
    code.extend_from_slice(&[0x48, 0x8D, 0x05]); // lea rax, [rip + disp32]
    let disp_at = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    fixups.push(Fixup { disp_at, kind: FixupKind::Bss(bss_off) });
}

fn emit_call_fn(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, fn_id: usize) {
    code.push(0xE8); // call rel32
    let disp_at = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    fixups.push(Fixup { disp_at, kind: FixupKind::FnCall(fn_id) });
}

fn emit_jcc_fixup(code: &mut Vec<u8>, fixups: &mut Vec<Fixup>, cc_byte2: u8, kind: FixupKind) {
    code.extend_from_slice(&[0x0F, cc_byte2]);
    let disp_at = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    fixups.push(Fixup { disp_at, kind });
}

fn emit_jcc_rel32_placeholder(code: &mut Vec<u8>, cc_byte2: u8) -> usize {
    code.extend_from_slice(&[0x0F, cc_byte2]);
    let disp_at = code.len();
    code.extend_from_slice(&[0, 0, 0, 0]);
    disp_at
}

fn patch_rel32(code: &mut [u8], disp_at: usize, target_off: usize) {
    let rel = (target_off as isize - (disp_at as isize + 4)) as i32;
    code[disp_at..disp_at + 4].copy_from_slice(&rel.to_le_bytes());
}

fn vec_zeros(n: usize) -> Vec<usize> {
    let mut v = Vec::with_capacity(n);
    v.resize(n, 0);
    v
}
