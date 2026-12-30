//! Single-pass deterministic `aarch64` (ARMv8.0-A) baseline machine-code emitter
//! (`100%` `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).
//! Uses AAPCS64 integer/pointer calling convention (`x0..x7 -> x0`, callee-saved `x19..x24, x29, x30`,
//! 16-byte hardware-aligned `sp` at all instants) across MIND Core and Unix/macOS ARM64 hosts.

use alloc::vec;
use alloc::vec::Vec;

use crate::aot::{
    AotError, AotFuncMeta, CTX_CALL_DEPTH, CTX_FN_CALL_INDIRECT, CTX_FN_FP_BINARY,
    CTX_FN_FP_CONVERT, CTX_FN_FP_UNARY, CTX_FN_HOST_CALL, CTX_FN_MEMORY_COPY, CTX_FN_MEMORY_FILL,
    CTX_FN_MEMORY_GROW, CTX_FUEL_LEFT, CTX_GLOBALS_PTR, CTX_LOCALS_LIMIT, CTX_MAX_CALL_DEPTH,
    CTX_MEM_LEN, CTX_MEM_PAGES, CTX_MEM_PTR, CTX_NEXT_LP, CTX_RET_VAL, CTX_STEPS, CTX_TRAP_CODE,
    CTX_VAL_STACK_LIMIT, CTX_VSP_SYNC, TRAP_DIV_BY_ZERO, TRAP_INT_OVERFLOW, TRAP_MEM_OOB,
    TRAP_OUT_OF_FUEL, TRAP_STACK_OVERFLOW, TRAP_UNREACHABLE,
};
use crate::float::{CANON_F32_NAN, CANON_F64_NAN};
use crate::wasm_ir::{ir, CompiledFunc, PredecodedModule};

// ARM64 general-purpose registers
const X0: u8 = 0;
const X1: u8 = 1;
const X2: u8 = 2;
const X3: u8 = 3;
const X4: u8 = 4;
const X9: u8 = 9;
const X10: u8 = 10;
const X11: u8 = 11;
const X19: u8 = 19; // pinned: `ctx: *mut AotExecContext`
const X20: u8 = 20; // pinned: `vsp: *mut u64`
const X21: u8 = 21; // pinned: `lp: *mut u64`
const X22: u8 = 22; // pinned: `vsp_base: *mut u64`
const X23: u8 = 23; // pinned: `fuel_left: u64`
const X24: u8 = 24; // pinned: `steps: u64`
const X29: u8 = 29; // FP
const X30: u8 = 30; // LR
const XZR: u8 = 31;

// ARM64 condition codes
const COND_EQ: u8 = 0x0;
const COND_NE: u8 = 0x1;
const COND_HS: u8 = 0x2; // >= unsigned
const COND_LO: u8 = 0x3; // < unsigned
const COND_MI: u8 = 0x4; // IEEE < (N == 1)
const COND_HI: u8 = 0x8; // > unsigned
const COND_LS: u8 = 0x9; // <= unsigned (and IEEE <=)
const COND_GE: u8 = 0xA; // >= signed (and IEEE >=)
const COND_LT: u8 = 0xB; // < signed
const COND_GT: u8 = 0xC; // > signed (and IEEE >)
const COND_LE: u8 = 0xD; // <= signed

#[derive(Clone, Copy)]
enum TrapStub {
    OutOfFuel,
    Unreachable,
    DivByZero,
    IntOverflow,
    MemOob,
    StackOverflow,
    TrapExit,
}

struct PcPatch {
    inst_pos: usize,
    target_pc: usize,
}

struct TrapPatch {
    inst_pos: usize,
    stub: TrapStub,
}

struct CallPatch {
    inst_pos: usize,
    callee_def_idx: usize,
}

/// Emits position-independent `aarch64` code for all defined functions in `module`.
/// Returns `(entry_trampoline_offset, func_metadata, code_bytes)`.
pub fn emit_aarch64_module(
    module: &PredecodedModule,
) -> Result<(u32, Vec<AotFuncMeta>, Vec<u8>), AotError> {
    let mut asm = Arm64Emitter {
        code: Vec::with_capacity(module.funcs.len() * 256 + 128),
    };

    let entry_trampoline_offset = asm.pos() as u32;
    emit_entry_trampoline(&mut asm);

    let mut funcs_meta = Vec::with_capacity(module.funcs.len());
    let mut call_patches: Vec<CallPatch> = Vec::new();

    for func in &module.funcs {
        let fn_offset = asm.pos() as u32;
        funcs_meta.push(AotFuncMeta {
            code_offset: fn_offset,
            num_params: func.num_params,
            num_locals: func.num_locals,
            type_idx: func.type_idx,
            has_result: func.has_result,
        });
        emit_defined_func(&mut asm, module, func, &mut call_patches)?;
    }

    for cp in call_patches {
        let target = funcs_meta
            .get(cp.callee_def_idx)
            .ok_or(AotError::InvalidMetadata("callee index out of bounds"))?
            .code_offset as usize;
        asm.patch_bl26(cp.inst_pos, target)?;
    }

    Ok((entry_trampoline_offset, funcs_meta, asm.code))
}

/// `extern "C" fn(ctx: *mut AotExecContext, target_fn: u64, init_vsp: *mut u64, init_lp: *mut u64) -> u64`
fn emit_entry_trampoline(asm: &mut Arm64Emitter) {
    asm.stp_push(X29, X30);
    asm.stp_push(X19, X20);
    asm.stp_push(X21, X22);
    asm.stp_push(X23, X24);

    asm.mov_r64(X19, X0); // ctx
    asm.mov_r64(X20, X2); // vsp
    asm.mov_r64(X21, X3); // lp
    asm.mov_r64(X22, X2); // vsp_base
    asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
    asm.ldr_ctx64(X24, CTX_STEPS);

    asm.blr(X1);

    asm.str_ctx64(X23, CTX_FUEL_LEFT);
    asm.str_ctx64(X24, CTX_STEPS);
    asm.str_ctx64(X20, CTX_VSP_SYNC);

    asm.ldp_pop(X23, X24);
    asm.ldp_pop(X21, X22);
    asm.ldp_pop(X19, X20);
    asm.ldp_pop(X29, X30);
    asm.ret();
}

fn emit_defined_func(
    asm: &mut Arm64Emitter,
    module: &PredecodedModule,
    func: &CompiledFunc,
    call_patches: &mut Vec<CallPatch>,
) -> Result<(), AotError> {
    asm.stp_push(X29, X30);

    let mut pc_offsets = vec![0usize; func.ops.len() + 1];
    let mut pc_patches: Vec<PcPatch> = Vec::new();
    let mut trap_patches: Vec<TrapPatch> = Vec::new();
    let num_imports = module.imports.len();

    for (pc, instr) in func.ops.iter().enumerate() {
        pc_offsets[pc] = asm.pos();

        // Deterministic per-instruction fuel & step accounting (`MC-5.1`).
        asm.cbnz64_skip1(X23);
        asm.b_trap(TrapStub::OutOfFuel, &mut trap_patches);
        asm.sub_imm12_64(X23, X23, 1);
        asm.add_imm12_64(X24, X24, 1);

        match instr.op {
            ir::UNREACHABLE => {
                asm.b_trap(TrapStub::Unreachable, &mut trap_patches);
            }
            ir::JUMP_IF_ZERO => {
                asm.vpop64(X0);
                asm.cbnz32_skip1(X0);
                asm.b_pc(instr.imm as usize, &mut pc_patches);
            }
            ir::BR => {
                let arity = (instr.aux >> 15) as usize;
                let target_bytes = ((instr.aux & 0x7fff) as u64) * 8;
                if arity == 1 {
                    asm.vpop64(X0);
                    asm.add_off64(X20, X22, target_bytes);
                    asm.vpush64(X0);
                } else {
                    asm.add_off64(X20, X22, target_bytes);
                }
                asm.b_pc(instr.imm as usize, &mut pc_patches);
            }
            ir::BR_IF => {
                let arity = (instr.aux >> 15) as usize;
                let target_bytes = ((instr.aux & 0x7fff) as u64) * 8;
                asm.vpop64(X1);
                let skip = asm.cbz32_placeholder(X1);
                if arity == 1 {
                    asm.vpop64(X0);
                    asm.add_off64(X20, X22, target_bytes);
                    asm.vpush64(X0);
                } else {
                    asm.add_off64(X20, X22, target_bytes);
                }
                asm.b_pc(instr.imm as usize, &mut pc_patches);
                asm.patch_cond_here(skip)?;
            }
            ir::BR_TABLE => {
                let bt = module
                    .br_tables
                    .get(instr.imm as usize)
                    .ok_or(AotError::InvalidMetadata("br_table index out of bounds"))?;
                let arity = bt.default.arity as usize;
                asm.vpop32_zext(X1); // idx in w1 -> x1 zero-extended
                if arity == 1 {
                    asm.vpop64(X2); // kept value
                }
                if bt.targets.is_empty() {
                    asm.add_off64(X20, X22, (bt.default.target_height as u64) * 8);
                    if arity == 1 {
                        asm.vpush64(X2);
                    }
                    asm.b_pc(bt.default.target_pc as usize, &mut pc_patches);
                } else {
                    asm.mov_imm64(X9, bt.targets.len() as u64);
                    asm.cmp_r64(X1, X9);
                    let to_default = asm.b_Placeholder_far_if(COND_HS);

                    // 5-instruction PC-relative table dispatch:
                    // +0:  adr x9, #20      (table_pos)
                    // +4:  add x10, x9, x1, lsl #2
                    // +8:  ldrsw x10, [x10, #0]
                    // +12: add x9, x9, x10
                    // +16: br x9
                    // +20: i32 offsets[0..n]
                    asm.adr(X9, 20);
                    asm.add_lsl64(X10, X9, X1, 2);
                    asm.ldrsw_uoff0(X10, X10);
                    asm.add_r64(X9, X9, X10);
                    asm.br(X9);

                    let table_pos = asm.pos();
                    for _ in 0..bt.targets.len() {
                        asm.emit_u32(0);
                    }

                    for (k, tgt) in bt.targets.iter().enumerate() {
                        let stub_pos = asm.pos();
                        let rel = (stub_pos as isize) - (table_pos as isize);
                        let rel32 = i32::try_from(rel)
                            .map_err(|_| AotError::CodegenLimit("aarch64 br_table overflow"))?;
                        let slot = table_pos + k * 4;
                        asm.code[slot..slot + 4].copy_from_slice(&rel32.to_le_bytes());

                        asm.add_off64(X20, X22, (tgt.target_height as u64) * 8);
                        if arity == 1 {
                            asm.vpush64(X2);
                        }
                        asm.b_pc(tgt.target_pc as usize, &mut pc_patches);
                    }

                    asm.patch_b26_here(to_default)?;
                    asm.add_off64(X20, X22, (bt.default.target_height as u64) * 8);
                    if arity == 1 {
                        asm.vpush64(X2);
                    }
                    asm.b_pc(bt.default.target_pc as usize, &mut pc_patches);
                }
            }
            ir::RETURN => {
                if instr.flags != 0 {
                    asm.vpop64(X0);
                    asm.mov_r64(X20, X22);
                    asm.vpush64(X0);
                } else {
                    asm.mov_r64(X20, X22);
                }
                asm.mov_imm64(X0, 0);
                asm.ldp_pop(X29, X30);
                asm.ret();
            }
            ir::CALL => {
                let fidx = instr.imm as usize;
                if fidx < num_imports {
                    let tidx = module.imports[fidx].type_idx as usize;
                    let nparams = module.types[tidx].params.len() as u64;
                    let has_res = !module.types[tidx].results.is_empty();
                    if nparams > 0 {
                        asm.sub_off64(X20, X20, nparams * 8);
                    }
                    asm.str_ctx64(X23, CTX_FUEL_LEFT);
                    asm.str_ctx64(X24, CTX_STEPS);
                    asm.mov_r64(X0, X19);
                    asm.mov_imm64(X1, fidx as u64);
                    asm.mov_r64(X2, X20);
                    asm.ldr_ctx64(X9, CTX_FN_HOST_CALL);
                    asm.blr(X9);
                    asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
                    asm.cbz64_skip1(X0);
                    asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
                    if has_res {
                        asm.ldr_ctx64(X0, CTX_RET_VAL);
                        asm.vpush64(X0);
                    }
                } else {
                    let callee_def = fidx - num_imports;
                    let callee = &module.funcs[callee_def];
                    let nparams = callee.num_params as usize;
                    let nlocals = callee.num_locals as usize;

                    // Check `call_depth + 1 < max_call_depth`
                    asm.ldr_ctx64(X0, CTX_CALL_DEPTH);
                    asm.add_imm12_64(X0, X0, 1);
                    asm.ldr_ctx64(X1, CTX_MAX_CALL_DEPTH);
                    asm.cmp_r64(X0, X1);
                    asm.b_cond_trap(COND_HS, TrapStub::StackOverflow, &mut trap_patches);

                    // `x2 = new_lp = x21 + cur_func.num_locals * 8`
                    asm.add_off64(X2, X21, (func.num_locals as u64) * 8);
                    asm.add_off64(X3, X2, (nlocals as u64) * 8);
                    asm.ldr_ctx64(X1, CTX_LOCALS_LIMIT);
                    asm.cmp_r64(X3, X1);
                    asm.b_cond_trap(COND_HI, TrapStub::StackOverflow, &mut trap_patches);

                    if nparams > 0 {
                        asm.sub_off64(X20, X20, (nparams as u64) * 8);
                        for k in 0..nparams {
                            asm.ldr_slot64(X3, X20, k);
                            asm.str_slot64(X3, X2, k);
                        }
                    }
                    let extra = nlocals - nparams;
                    if extra > 0 {
                        if extra <= 16 {
                            for k in nparams..nlocals {
                                asm.str_slot64(XZR, X2, k);
                            }
                        } else {
                            asm.add_off64(X3, X2, (nparams as u64) * 8);
                            asm.mov_imm64(X4, extra as u64);
                            let loop_top = asm.pos();
                            asm.emit_u32(0xF800_8400 | ((X3 as u32) << 5) | (XZR as u32)); // str xzr, [x3], #8
                            asm.sub_imm12_64(X4, X4, 1);
                            let back_words = ((loop_top as isize) - (asm.pos() as isize)) / 4;
                            asm.emit_cbnz64(X4, back_words as i32);
                        }
                    }

                    asm.str_ctx64(X0, CTX_CALL_DEPTH);
                    asm.stp_push(X21, X22);
                    asm.mov_r64(X21, X2);
                    asm.mov_r64(X22, X20);
                    asm.bl_callee(callee_def, call_patches);
                    asm.ldp_pop(X21, X22);
                    asm.cbz64_skip1(X0);
                    asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
                    asm.ldr_ctx64(X9, CTX_CALL_DEPTH);
                    asm.sub_imm12_64(X9, X9, 1);
                    asm.str_ctx64(X9, CTX_CALL_DEPTH);
                }
            }
            ir::CALL_INDIRECT => {
                asm.vpop32_zext(X2); // elem_idx
                asm.str_ctx64(X20, CTX_VSP_SYNC);
                asm.add_off64(X9, X21, (func.num_locals as u64) * 8);
                asm.str_ctx64(X9, CTX_NEXT_LP);
                asm.str_ctx64(X23, CTX_FUEL_LEFT);
                asm.str_ctx64(X24, CTX_STEPS);

                asm.mov_r64(X0, X19);
                asm.mov_imm64(X1, instr.imm as u64);
                asm.ldr_ctx64(X9, CTX_FN_CALL_INDIRECT);
                asm.blr(X9);

                asm.ldr_ctx64(X20, CTX_VSP_SYNC);
                asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
                asm.cbnz64_skip1(X0);
                asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
                asm.cmp_imm12_64(X0, 1);
                let done_host = asm.b_Placeholder_far_if(COND_EQ);

                asm.stp_push(X21, X22);
                asm.ldr_ctx64(X21, CTX_NEXT_LP);
                asm.mov_r64(X22, X20);
                asm.blr(X0);
                asm.ldp_pop(X21, X22);
                asm.cbz64_skip1(X0);
                asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
                asm.ldr_ctx64(X9, CTX_CALL_DEPTH);
                asm.sub_imm12_64(X9, X9, 1);
                asm.str_ctx64(X9, CTX_CALL_DEPTH);
                asm.patch_b26_here(done_host)?;
            }
            ir::DROP => {
                asm.sub_imm12_64(X20, X20, 8);
            }
            ir::SELECT => {
                asm.vpop64(X2); // cond
                asm.vpop64(X1); // v2
                asm.vpop64(X0); // v1
                asm.cmp_imm12_32(X2, 0);
                asm.csel64(X0, X0, X1, COND_NE);
                asm.vpush64(X0);
            }
            ir::LOCAL_GET => {
                asm.check_vstack_push(&mut trap_patches);
                asm.ldr_slot64(X0, X21, instr.imm as usize);
                asm.vpush64(X0);
            }
            ir::LOCAL_SET => {
                asm.vpop64(X0);
                asm.str_slot64(X0, X21, instr.imm as usize);
            }
            ir::LOCAL_TEE => {
                asm.emit_u32(0xF85F_8000 | ((X20 as u32) << 5) | (X0 as u32)); // ldur x0, [x20, #-8]
                asm.str_slot64(X0, X21, instr.imm as usize);
            }
            ir::GLOBAL_GET => {
                asm.check_vstack_push(&mut trap_patches);
                asm.ldr_ctx64(X9, CTX_GLOBALS_PTR);
                asm.ldr_slot64(X0, X9, instr.imm as usize);
                asm.vpush64(X0);
            }
            ir::GLOBAL_SET => {
                asm.vpop64(X0);
                asm.ldr_ctx64(X9, CTX_GLOBALS_PTR);
                asm.str_slot64(X0, X9, instr.imm as usize);
            }
            ir::I32_LOAD | ir::F32_LOAD | ir::I64_LOAD32_U => {
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.emit_u32(0xB940_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldr w0, [x9]
                asm.vpush64(X0);
            }
            ir::I64_LOAD | ir::F64_LOAD => {
                asm.emit_mem_addr_check(instr.imm, 8, &mut trap_patches);
                asm.emit_u32(0xF940_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldr x0, [x9]
                asm.vpush64(X0);
            }
            ir::I32_LOAD8_S => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.emit_u32(0x39C0_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrsb w0, [x9]
                asm.vpush64(X0);
            }
            ir::I32_LOAD8_U | ir::I64_LOAD8_U => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.emit_u32(0x3940_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrb w0, [x9]
                asm.vpush64(X0);
            }
            ir::I32_LOAD16_S => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.emit_u32(0x79C0_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrsh w0, [x9]
                asm.vpush64(X0);
            }
            ir::I32_LOAD16_U | ir::I64_LOAD16_U => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.emit_u32(0x7940_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrh w0, [x9]
                asm.vpush64(X0);
            }
            ir::I64_LOAD8_S => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.emit_u32(0x3980_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrsb x0, [x9]
                asm.vpush64(X0);
            }
            ir::I64_LOAD16_S => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.emit_u32(0x7980_0000 | ((X9 as u32) << 5) | (X0 as u32)); // ldrsh x0, [x9]
                asm.vpush64(X0);
            }
            ir::I64_LOAD32_S => {
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.ldrsw_uoff0(X0, X9); // ldrsw x0, [x9]
                asm.vpush64(X0);
            }
            ir::I32_STORE | ir::F32_STORE | ir::I64_STORE32 => {
                asm.vpop64(X1);
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.emit_u32(0xB900_0000 | ((X9 as u32) << 5) | (X1 as u32)); // str w1, [x9]
            }
            ir::I64_STORE | ir::F64_STORE => {
                asm.vpop64(X1);
                asm.emit_mem_addr_check(instr.imm, 8, &mut trap_patches);
                asm.emit_u32(0xF900_0000 | ((X9 as u32) << 5) | (X1 as u32)); // str x1, [x9]
            }
            ir::I32_STORE8 | ir::I64_STORE8 => {
                asm.vpop64(X1);
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.emit_u32(0x3900_0000 | ((X9 as u32) << 5) | (X1 as u32)); // strb w1, [x9]
            }
            ir::I32_STORE16 | ir::I64_STORE16 => {
                asm.vpop64(X1);
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.emit_u32(0x7900_0000 | ((X9 as u32) << 5) | (X1 as u32)); // strh w1, [x9]
            }
            ir::MEMORY_SIZE => {
                asm.ldr_ctx64(X0, CTX_MEM_PAGES);
                asm.vpush64(X0);
            }
            ir::MEMORY_GROW => {
                asm.vpop32_zext(X1);
                asm.str_ctx64(X23, CTX_FUEL_LEFT);
                asm.str_ctx64(X24, CTX_STEPS);
                asm.mov_r64(X0, X19);
                asm.ldr_ctx64(X9, CTX_FN_MEMORY_GROW);
                asm.blr(X9);
                asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
                // Trap sentinel is `u64::MAX` (`x0 + 1 == 0`)
                asm.add_imm12_64(X1, X0, 1);
                asm.cbnz64_skip1(X1);
                asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
                asm.vpush64(X0);
            }
            ir::MEMORY_COPY => {
                asm.vpop32_zext(X3); // n
                asm.vpop32_zext(X2); // src
                asm.vpop32_zext(X1); // dst
                asm.str_ctx64(X23, CTX_FUEL_LEFT);
                asm.str_ctx64(X24, CTX_STEPS);
                asm.mov_r64(X0, X19);
                asm.ldr_ctx64(X9, CTX_FN_MEMORY_COPY);
                asm.blr(X9);
                asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
                asm.cbz64_skip1(X0);
                asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
            }
            ir::MEMORY_FILL => {
                asm.vpop32_zext(X3); // n
                asm.vpop32_zext(X2); // val
                asm.vpop32_zext(X1); // dst
                asm.str_ctx64(X23, CTX_FUEL_LEFT);
                asm.str_ctx64(X24, CTX_STEPS);
                asm.mov_r64(X0, X19);
                asm.ldr_ctx64(X9, CTX_FN_MEMORY_FILL);
                asm.blr(X9);
                asm.ldr_ctx64(X23, CTX_FUEL_LEFT);
                asm.cbz64_skip1(X0);
                asm.b_trap(TrapStub::TrapExit, &mut trap_patches);
            }
            ir::I32_CONST | ir::F32_CONST => {
                asm.check_vstack_push(&mut trap_patches);
                asm.mov_imm64(X0, instr.imm as u64);
                asm.vpush64(X0);
            }
            ir::I64_CONST | ir::F64_CONST => {
                let val = *module
                    .const64_pool
                    .get(instr.imm as usize)
                    .ok_or(AotError::InvalidMetadata("const64 index out of bounds"))?;
                asm.check_vstack_push(&mut trap_patches);
                asm.mov_imm64(X0, val);
                asm.vpush64(X0);
            }
            other => emit_alu_or_fp(asm, other, &mut trap_patches)?,
        }
    }
    pc_offsets[func.ops.len()] = asm.pos();

    for p in pc_patches {
        let target = *pc_offsets
            .get(p.target_pc)
            .ok_or(AotError::InvalidMetadata("branch PC out of bounds"))?;
        asm.patch_b26(p.inst_pos, target)?;
    }

    // Shared per-function trap stubs
    let pos_fuel = asm.pos();
    asm.mov_imm64(X9, TRAP_OUT_OF_FUEL);
    asm.str_ctx64(X9, CTX_TRAP_CODE);
    let j_fuel = asm.b26_placeholder();

    let pos_unreach = asm.pos();
    asm.mov_imm64(X9, TRAP_UNREACHABLE);
    asm.str_ctx64(X9, CTX_TRAP_CODE);
    let j_unreach = asm.b26_placeholder();

    let pos_div0 = asm.pos();
    asm.mov_imm64(X9, TRAP_DIV_BY_ZERO);
    asm.str_ctx64(X9, CTX_TRAP_CODE);
    let j_div0 = asm.b26_placeholder();

    let pos_ovf = asm.pos();
    asm.mov_imm64(X9, TRAP_INT_OVERFLOW);
    asm.str_ctx64(X9, CTX_TRAP_CODE);
    let j_ovf = asm.b26_placeholder();

    let pos_oob = asm.pos();
    asm.mov_imm64(X9, TRAP_MEM_OOB);
    asm.str_ctx64(X9, CTX_TRAP_CODE);
    let j_oob = asm.b26_placeholder();

    let pos_stk = asm.pos();
    asm.mov_imm64(X9, TRAP_STACK_OVERFLOW);
    asm.str_ctx64(X9, CTX_TRAP_CODE);

    let pos_exit = asm.pos();
    asm.patch_b26(j_fuel, pos_exit)?;
    asm.patch_b26(j_unreach, pos_exit)?;
    asm.patch_b26(j_div0, pos_exit)?;
    asm.patch_b26(j_ovf, pos_exit)?;
    asm.patch_b26(j_oob, pos_exit)?;

    asm.mov_imm64(X0, 1);
    asm.ldp_pop(X29, X30);
    asm.ret();

    for tp in trap_patches {
        let target = match tp.stub {
            TrapStub::OutOfFuel => pos_fuel,
            TrapStub::Unreachable => pos_unreach,
            TrapStub::DivByZero => pos_div0,
            TrapStub::IntOverflow => pos_ovf,
            TrapStub::MemOob => pos_oob,
            TrapStub::StackOverflow => pos_stk,
            TrapStub::TrapExit => pos_exit,
        };
        asm.patch_b26(tp.inst_pos, target)?;
    }

    Ok(())
}

fn emit_alu_or_fp(
    asm: &mut Arm64Emitter,
    op: u8,
    trap_patches: &mut Vec<TrapPatch>,
) -> Result<(), AotError> {
    match op {
        ir::I32_EQZ => {
            asm.vpop64(X1);
            asm.cmp_imm12_32(X1, 0);
            asm.cset(X0, COND_EQ);
            asm.vpush64(X0);
        }
        ir::I32_EQ
        | ir::I32_NE
        | ir::I32_LT_S
        | ir::I32_LT_U
        | ir::I32_GT_S
        | ir::I32_GT_U
        | ir::I32_LE_S
        | ir::I32_LE_U
        | ir::I32_GE_S
        | ir::I32_GE_U => {
            let cond = match op {
                ir::I32_EQ => COND_EQ,
                ir::I32_NE => COND_NE,
                ir::I32_LT_S => COND_LT,
                ir::I32_LT_U => COND_LO,
                ir::I32_GT_S => COND_GT,
                ir::I32_GT_U => COND_HI,
                ir::I32_LE_S => COND_LE,
                ir::I32_LE_U => COND_LS,
                ir::I32_GE_S => COND_GE,
                ir::I32_GE_U => COND_HS,
                _ => unreachable!(),
            };
            asm.vpop64(X1); // b
            asm.vpop64(X0); // a
            asm.cmp_r32(X0, X1);
            asm.cset(X0, cond);
            asm.vpush64(X0);
        }
        ir::I64_EQZ => {
            asm.vpop64(X1);
            asm.cmp_imm12_64(X1, 0);
            asm.cset(X0, COND_EQ);
            asm.vpush64(X0);
        }
        ir::I64_EQ
        | ir::I64_NE
        | ir::I64_LT_S
        | ir::I64_LT_U
        | ir::I64_GT_S
        | ir::I64_GT_U
        | ir::I64_LE_S
        | ir::I64_LE_U
        | ir::I64_GE_S
        | ir::I64_GE_U => {
            let cond = match op {
                ir::I64_EQ => COND_EQ,
                ir::I64_NE => COND_NE,
                ir::I64_LT_S => COND_LT,
                ir::I64_LT_U => COND_LO,
                ir::I64_GT_S => COND_GT,
                ir::I64_GT_U => COND_HI,
                ir::I64_LE_S => COND_LE,
                ir::I64_LE_U => COND_LS,
                ir::I64_GE_S => COND_GE,
                ir::I64_GE_U => COND_HS,
                _ => unreachable!(),
            };
            asm.vpop64(X1); // b
            asm.vpop64(X0); // a
            asm.cmp_r64(X0, X1);
            asm.cset(X0, cond);
            asm.vpush64(X0);
        }
        ir::I32_CLZ => {
            asm.vpop32_zext(X0);
            asm.emit_u32(0x5AC0_1000 | ((X0 as u32) << 5) | (X0 as u32)); // clz w0, w0
            asm.vpush64(X0);
        }
        ir::I32_CTZ => {
            asm.vpop32_zext(X0);
            asm.emit_u32(0x5AC0_0000 | ((X0 as u32) << 5) | (X0 as u32)); // rbit w0, w0
            asm.emit_u32(0x5AC0_1000 | ((X0 as u32) << 5) | (X0 as u32)); // clz w0, w0
            asm.vpush64(X0);
        }
        ir::I64_CLZ => {
            asm.vpop64(X0);
            asm.emit_u32(0xDAC0_1000 | ((X0 as u32) << 5) | (X0 as u32)); // clz x0, x0
            asm.vpush64(X0);
        }
        ir::I64_CTZ => {
            asm.vpop64(X0);
            asm.emit_u32(0xDAC0_0000 | ((X0 as u32) << 5) | (X0 as u32)); // rbit x0, x0
            asm.emit_u32(0xDAC0_1000 | ((X0 as u32) << 5) | (X0 as u32)); // clz x0, x0
            asm.vpush64(X0);
        }
        ir::I32_POPCNT | ir::I64_POPCNT => {
            if op == ir::I32_POPCNT {
                asm.vpop32_zext(X0);
            } else {
                asm.vpop64(X0);
            }
            asm.emit_swar_popcnt64();
            asm.vpush64(X0);
        }
        ir::I32_ADD => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.add_r32(X0, X0, X1);
            asm.vpush64(X0);
        }
        ir::I32_SUB => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.sub_r32(X0, X0, X1);
            asm.vpush64(X0);
        }
        ir::I32_MUL => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x1B00_7C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I32_AND => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x0A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I32_OR => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x2A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I32_XOR => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x4A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I32_SHL | ir::I32_SHR_U | ir::I32_SHR_S | ir::I32_ROTR => {
            let base = match op {
                ir::I32_SHL => 0x1AC0_2000,
                ir::I32_SHR_U => 0x1AC0_2400,
                ir::I32_SHR_S => 0x1AC0_2800,
                ir::I32_ROTR => 0x1AC0_2C00,
                _ => unreachable!(),
            };
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(base | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I32_ROTL => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.sub_r32(X2, XZR, X1); // neg w2, w1
            asm.emit_u32(0x1AC0_2C00 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32)); // ror w0, w0, w2
            asm.vpush64(X0);
        }
        ir::I32_DIV_S => {
            asm.vpop64(X1); // b
            asm.vpop64(X0); // a
            asm.cbnz32_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(X2, 0x8000_0000);
            asm.cmp_r32(X0, X2);
            let ok = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X3, 0xffff_ffff);
            asm.cmp_r32(X1, X3);
            asm.b_cond_trap(COND_EQ, TrapStub::IntOverflow, trap_patches);
            asm.patch_b26_here(ok)?;
            asm.emit_u32(0x1AC0_0C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32)); // sdiv w0, w0, w1
            asm.vpush64(X0);
        }
        ir::I32_REM_S => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.cbnz32_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(X2, 0x8000_0000);
            asm.cmp_r32(X0, X2);
            let do_rem1 = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X3, 0xffff_ffff);
            asm.cmp_r32(X1, X3);
            let do_rem2 = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X0, 0);
            let done = asm.b26_placeholder();
            asm.patch_b26_here(do_rem1)?;
            asm.patch_b26_here(do_rem2)?;
            asm.emit_u32(0x1AC0_0C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X2 as u32)); // sdiv w2, w0, w1
            asm.emit_u32(
                0x1B00_8000
                    | ((X1 as u32) << 16)
                    | ((X0 as u32) << 10)
                    | ((X2 as u32) << 5)
                    | (X0 as u32),
            ); // msub w0, w2, w1, w0
            asm.patch_b26_here(done)?;
            asm.vpush64(X0);
        }
        ir::I32_DIV_U | ir::I32_REM_U => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.cbnz32_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            if op == ir::I32_DIV_U {
                asm.emit_u32(0x1AC0_0800 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            } else {
                asm.emit_u32(0x1AC0_0800 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X2 as u32));
                asm.emit_u32(
                    0x1B00_8000
                        | ((X1 as u32) << 16)
                        | ((X0 as u32) << 10)
                        | ((X2 as u32) << 5)
                        | (X0 as u32),
                );
            }
            asm.vpush64(X0);
        }
        ir::I64_ADD => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.add_r64(X0, X0, X1);
            asm.vpush64(X0);
        }
        ir::I64_SUB => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.sub_r64(X0, X0, X1);
            asm.vpush64(X0);
        }
        ir::I64_MUL => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x9B00_7C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_AND => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x8A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_OR => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0xAA00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_XOR => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0xCA00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_SHL | ir::I64_SHR_U | ir::I64_SHR_S | ir::I64_ROTR => {
            let base = match op {
                ir::I64_SHL => 0x9AC0_2000,
                ir::I64_SHR_U => 0x9AC0_2400,
                ir::I64_SHR_S => 0x9AC0_2800,
                ir::I64_ROTR => 0x9AC0_2C00,
                _ => unreachable!(),
            };
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(base | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_ROTL => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.sub_r64(X2, XZR, X1); // neg x2, x1
            asm.emit_u32(0x9AC0_2C00 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32)); // ror x0, x0, x2
            asm.vpush64(X0);
        }
        ir::I64_DIV_S => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.cbnz64_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(X2, i64::MIN as u64);
            asm.cmp_r64(X0, X2);
            let ok = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X3, u64::MAX);
            asm.cmp_r64(X1, X3);
            asm.b_cond_trap(COND_EQ, TrapStub::IntOverflow, trap_patches);
            asm.patch_b26_here(ok)?;
            asm.emit_u32(0x9AC0_0C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.vpush64(X0);
        }
        ir::I64_REM_S => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.cbnz64_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(X2, i64::MIN as u64);
            asm.cmp_r64(X0, X2);
            let do_rem1 = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X3, u64::MAX);
            asm.cmp_r64(X1, X3);
            let do_rem2 = asm.b_Placeholder_far_if(COND_NE);
            asm.mov_imm64(X0, 0);
            let done = asm.b26_placeholder();
            asm.patch_b26_here(do_rem1)?;
            asm.patch_b26_here(do_rem2)?;
            asm.emit_u32(0x9AC0_0C00 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X2 as u32));
            asm.emit_u32(
                0x9B00_8000
                    | ((X1 as u32) << 16)
                    | ((X0 as u32) << 10)
                    | ((X2 as u32) << 5)
                    | (X0 as u32),
            );
            asm.patch_b26_here(done)?;
            asm.vpush64(X0);
        }
        ir::I64_DIV_U | ir::I64_REM_U => {
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.cbnz64_skip1(X1);
            asm.b_trap(TrapStub::DivByZero, trap_patches);
            if op == ir::I64_DIV_U {
                asm.emit_u32(0x9AC0_0800 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            } else {
                asm.emit_u32(0x9AC0_0800 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X2 as u32));
                asm.emit_u32(
                    0x9B00_8000
                        | ((X1 as u32) << 16)
                        | ((X0 as u32) << 10)
                        | ((X2 as u32) << 5)
                        | (X0 as u32),
                );
            }
            asm.vpush64(X0);
        }
        ir::I32_WRAP_I64
        | ir::I64_EXTEND_I32_U
        | ir::I32_REINTERPRET_F32
        | ir::F32_REINTERPRET_I32 => {
            asm.vpop32_zext(X0);
            asm.vpush64(X0);
        }
        ir::I64_REINTERPRET_F64 | ir::F64_REINTERPRET_I64 => {}
        ir::I64_EXTEND_I32_S | ir::I64_EXTEND32_S => {
            asm.vpop64(X0);
            asm.emit_u32(0x9340_7C00 | ((X0 as u32) << 5) | (X0 as u32)); // sxtw x0, w0
            asm.vpush64(X0);
        }
        ir::I32_EXTEND8_S => {
            asm.vpop64(X0);
            asm.emit_u32(0x1300_1C00 | ((X0 as u32) << 5) | (X0 as u32)); // sxtb w0, w0
            asm.vpush64(X0);
        }
        ir::I32_EXTEND16_S => {
            asm.vpop64(X0);
            asm.emit_u32(0x1300_3C00 | ((X0 as u32) << 5) | (X0 as u32)); // sxth w0, w0
            asm.vpush64(X0);
        }
        ir::I64_EXTEND8_S => {
            asm.vpop64(X0);
            asm.emit_u32(0x9340_1C00 | ((X0 as u32) << 5) | (X0 as u32)); // sxtb x0, w0
            asm.vpush64(X0);
        }
        ir::I64_EXTEND16_S => {
            asm.vpop64(X0);
            asm.emit_u32(0x9340_3C00 | ((X0 as u32) << 5) | (X0 as u32)); // sxth x0, w0
            asm.vpush64(X0);
        }

        // Inline ARMv8 GPR/FP + branchless canonical quiet-NaN normalization
        ir::F32_ABS => {
            asm.vpop32_zext(X0);
            asm.mov_imm64(X1, 0x7fff_ffff);
            asm.emit_u32(0x0A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f32_x0();
            asm.vpush64(X0);
        }
        ir::F32_NEG => {
            asm.vpop32_zext(X0);
            asm.mov_imm64(X1, 0x8000_0000);
            asm.emit_u32(0x4A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f32_x0();
            asm.vpush64(X0);
        }
        ir::F32_COPYSIGN => {
            asm.vpop32_zext(X1); // b
            asm.vpop32_zext(X0); // a
            asm.mov_imm64(X2, 0x7fff_ffff);
            asm.emit_u32(0x0A00_0000 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.mov_imm64(X2, 0x8000_0000);
            asm.emit_u32(0x0A00_0000 | ((X2 as u32) << 16) | ((X1 as u32) << 5) | (X1 as u32));
            asm.emit_u32(0x2A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f32_x0();
            asm.vpush64(X0);
        }
        ir::F64_ABS => {
            asm.vpop64(X0);
            asm.mov_imm64(X1, 0x7fff_ffff_ffff_ffff);
            asm.emit_u32(0x8A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f64_x0();
            asm.vpush64(X0);
        }
        ir::F64_NEG => {
            asm.vpop64(X0);
            asm.mov_imm64(X1, 0x8000_0000_0000_0000);
            asm.emit_u32(0xCA00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f64_x0();
            asm.vpush64(X0);
        }
        ir::F64_COPYSIGN => {
            asm.vpop64(X1); // b
            asm.vpop64(X0); // a
            asm.mov_imm64(X2, 0x7fff_ffff_ffff_ffff);
            asm.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.mov_imm64(X2, 0x8000_0000_0000_0000);
            asm.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X1 as u32) << 5) | (X1 as u32));
            asm.emit_u32(0xAA00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
            asm.canon_f64_x0();
            asm.vpush64(X0);
        }
        ir::F32_ADD | ir::F32_SUB | ir::F32_MUL | ir::F32_DIV => {
            let fop = match op {
                ir::F32_MUL => 0x1E20_0800,
                ir::F32_DIV => 0x1E20_1800,
                ir::F32_ADD => 0x1E20_2800,
                ir::F32_SUB => 0x1E20_3800,
                _ => unreachable!(),
            };
            asm.vpop32_zext(X1); // b
            asm.vpop32_zext(X0); // a
            asm.emit_u32(0x1E27_0000 | ((X0 as u32) << 5) | 0); // fmov s0, w0
            asm.emit_u32(0x1E27_0000 | ((X1 as u32) << 5) | 1); // fmov s1, w1
            asm.emit_u32(fop | (1 << 16) | (0 << 5) | 0); // fop s0, s0, s1
            asm.emit_u32(0x1E26_0000 | (0 << 5) | (X0 as u32)); // fmov w0, s0
            asm.canon_f32_x0();
            asm.vpush64(X0);
        }
        ir::F32_SQRT => {
            asm.vpop32_zext(X0);
            asm.emit_u32(0x1E27_0000 | ((X0 as u32) << 5) | 0); // fmov s0, w0
            asm.emit_u32(0x1E21_C000 | (0 << 5) | 0); // fsqrt s0, s0
            asm.emit_u32(0x1E26_0000 | (0 << 5) | (X0 as u32)); // fmov w0, s0
            asm.canon_f32_x0();
            asm.vpush64(X0);
        }
        ir::F64_ADD | ir::F64_SUB | ir::F64_MUL | ir::F64_DIV => {
            let fop = match op {
                ir::F64_MUL => 0x1E60_0800,
                ir::F64_DIV => 0x1E60_1800,
                ir::F64_ADD => 0x1E60_2800,
                ir::F64_SUB => 0x1E60_3800,
                _ => unreachable!(),
            };
            asm.vpop64(X1); // b
            asm.vpop64(X0); // a
            asm.emit_u32(0x9E67_0000 | ((X0 as u32) << 5) | 0); // fmov d0, x0
            asm.emit_u32(0x9E67_0000 | ((X1 as u32) << 5) | 1); // fmov d1, x1
            asm.emit_u32(fop | (1 << 16) | (0 << 5) | 0); // fop d0, d0, d1
            asm.emit_u32(0x9E66_0000 | (0 << 5) | (X0 as u32)); // fmov x0, d0
            asm.canon_f64_x0();
            asm.vpush64(X0);
        }
        ir::F64_SQRT => {
            asm.vpop64(X0);
            asm.emit_u32(0x9E67_0000 | ((X0 as u32) << 5) | 0); // fmov d0, x0
            asm.emit_u32(0x1E61_C000 | (0 << 5) | 0); // fsqrt d0, d0
            asm.emit_u32(0x9E66_0000 | (0 << 5) | (X0 as u32)); // fmov x0, d0
            asm.canon_f64_x0();
            asm.vpush64(X0);
        }
        ir::F32_EQ | ir::F32_NE | ir::F32_LT | ir::F32_GT | ir::F32_LE | ir::F32_GE => {
            let cond = match op {
                ir::F32_EQ => COND_EQ,
                ir::F32_NE => COND_NE,
                ir::F32_LT => COND_MI,
                ir::F32_GT => COND_GT,
                ir::F32_LE => COND_LS,
                ir::F32_GE => COND_GE,
                _ => unreachable!(),
            };
            asm.vpop32_zext(X1);
            asm.vpop32_zext(X0);
            asm.emit_u32(0x1E27_0000 | ((X0 as u32) << 5) | 0); // fmov s0, w0
            asm.emit_u32(0x1E27_0000 | ((X1 as u32) << 5) | 1); // fmov s1, w1
            asm.emit_u32(0x1E20_2000 | (1 << 16) | (0 << 5)); // fcmp s0, s1
            asm.cset(X0, cond);
            asm.vpush64(X0);
        }
        ir::F64_EQ | ir::F64_NE | ir::F64_LT | ir::F64_GT | ir::F64_LE | ir::F64_GE => {
            let cond = match op {
                ir::F64_EQ => COND_EQ,
                ir::F64_NE => COND_NE,
                ir::F64_LT => COND_MI,
                ir::F64_GT => COND_GT,
                ir::F64_LE => COND_LS,
                ir::F64_GE => COND_GE,
                _ => unreachable!(),
            };
            asm.vpop64(X1);
            asm.vpop64(X0);
            asm.emit_u32(0x9E67_0000 | ((X0 as u32) << 5) | 0); // fmov d0, x0
            asm.emit_u32(0x9E67_0000 | ((X1 as u32) << 5) | 1); // fmov d1, x1
            asm.emit_u32(0x1E60_2000 | (1 << 16) | (0 << 5)); // fcmp d0, d1
            asm.cset(X0, cond);
            asm.vpush64(X0);
        }

        // Exact `app-fp` v1.1 rounding, min/max, conversions & truncations
        ir::F32_CEIL
        | ir::F32_FLOOR
        | ir::F32_TRUNC
        | ir::F32_NEAREST
        | ir::F64_CEIL
        | ir::F64_FLOOR
        | ir::F64_TRUNC
        | ir::F64_NEAREST
        | ir::F32_CONVERT_I32_S
        | ir::F32_CONVERT_I32_U
        | ir::F32_CONVERT_I64_S
        | ir::F32_CONVERT_I64_U
        | ir::F32_DEMOTE_F64
        | ir::F64_CONVERT_I32_S
        | ir::F64_CONVERT_I32_U
        | ir::F64_CONVERT_I64_S
        | ir::F64_CONVERT_I64_U
        | ir::F64_PROMOTE_F32
        | ir::I32_TRUNC_SAT_F32_S
        | ir::I32_TRUNC_SAT_F32_U
        | ir::I32_TRUNC_SAT_F64_S
        | ir::I32_TRUNC_SAT_F64_U
        | ir::I64_TRUNC_SAT_F32_S
        | ir::I64_TRUNC_SAT_F32_U
        | ir::I64_TRUNC_SAT_F64_S
        | ir::I64_TRUNC_SAT_F64_U => {
            asm.vpop64(X1); // a
            asm.mov_imm64(X0, op as u64);
            asm.ldr_ctx64(X9, CTX_FN_FP_UNARY);
            asm.blr(X9);
            asm.vpush64(X0);
        }
        ir::F32_MIN | ir::F32_MAX | ir::F64_MIN | ir::F64_MAX => {
            asm.vpop64(X2); // b
            asm.vpop64(X1); // a
            asm.mov_imm64(X0, op as u64);
            asm.ldr_ctx64(X9, CTX_FN_FP_BINARY);
            asm.blr(X9);
            asm.vpush64(X0);
        }
        ir::I32_TRUNC_F32_S
        | ir::I32_TRUNC_F32_U
        | ir::I32_TRUNC_F64_S
        | ir::I32_TRUNC_F64_U
        | ir::I64_TRUNC_F32_S
        | ir::I64_TRUNC_F32_U
        | ir::I64_TRUNC_F64_S
        | ir::I64_TRUNC_F64_U => {
            asm.vpop64(X2); // a
            asm.mov_r64(X0, X19);
            asm.mov_imm64(X1, op as u64);
            asm.ldr_ctx64(X9, CTX_FN_FP_CONVERT);
            asm.blr(X9);
            asm.ldr_ctx64(X9, CTX_TRAP_CODE);
            asm.cbz64_skip1(X9);
            asm.b_trap(TrapStub::TrapExit, trap_patches);
            asm.vpush64(X0);
        }
        _ => return Err(AotError::InvalidMetadata("unsupported FastOp in aarch64 AOT")),
    }
    Ok(())
}

// =========================================================================
// Low-Level `aarch64` 32-Bit Word Emitter (`100%` `#![forbid(unsafe_code)]`)
// =========================================================================

struct Arm64Emitter {
    code: Vec<u8>,
}

impl Arm64Emitter {
    fn pos(&self) -> usize {
        self.code.len()
    }

    fn emit_u32(&mut self, inst: u32) {
        self.code.extend_from_slice(&inst.to_le_bytes());
    }

    fn stp_push(&mut self, r1: u8, r2: u8) {
        self.emit_u32(0xA9BF_03E0 | ((r2 as u32) << 10) | (r1 as u32));
    }

    fn ldp_pop(&mut self, r1: u8, r2: u8) {
        self.emit_u32(0xA8C1_03E0 | ((r2 as u32) << 10) | (r1 as u32));
    }

    fn ret(&mut self) {
        self.emit_u32(0xD65F_03C0);
    }

    fn br(&mut self, rn: u8) {
        self.emit_u32(0xD61F_0000 | ((rn as u32) << 5));
    }

    fn blr(&mut self, rn: u8) {
        self.emit_u32(0xD63F_0000 | ((rn as u32) << 5));
    }

    fn adr(&mut self, rd: u8, byte_off: i32) {
        let immlo = ((byte_off as u32) & 3) << 29;
        let immhi = (((byte_off >> 2) as u32) & 0x7ffff) << 5;
        self.emit_u32(0x1000_0000 | immlo | immhi | (rd as u32));
    }

    fn mov_r64(&mut self, rd: u8, rm: u8) {
        self.emit_u32(0xAA00_03E0 | ((rm as u32) << 16) | (rd as u32));
    }

    fn mov_imm64(&mut self, rd: u8, val: u64) {
        let h0 = (val & 0xffff) as u32;
        let h1 = ((val >> 16) & 0xffff) as u32;
        let h2 = ((val >> 32) & 0xffff) as u32;
        let h3 = ((val >> 48) & 0xffff) as u32;
        self.emit_u32(0xD280_0000 | (h0 << 5) | (rd as u32)); // movz x_rd, #h0
        if h1 != 0 {
            self.emit_u32(0xF2A0_0000 | (h1 << 5) | (rd as u32));
        }
        if h2 != 0 {
            self.emit_u32(0xF2C0_0000 | (h2 << 5) | (rd as u32));
        }
        if h3 != 0 {
            self.emit_u32(0xF2E0_0000 | (h3 << 5) | (rd as u32));
        }
    }

    fn add_imm12_64(&mut self, rd: u8, rn: u8, imm12: u32) {
        self.emit_u32(0x9100_0000 | ((imm12 & 0xfff) << 10) | ((rn as u32) << 5) | (rd as u32));
    }

    fn sub_imm12_64(&mut self, rd: u8, rn: u8, imm12: u32) {
        self.emit_u32(0xD100_0000 | ((imm12 & 0xfff) << 10) | ((rn as u32) << 5) | (rd as u32));
    }

    fn add_off64(&mut self, rd: u8, rn: u8, off: u64) {
        if off < 4096 {
            self.add_imm12_64(rd, rn, off as u32);
        } else {
            self.mov_imm64(X11, off);
            self.add_r64(rd, rn, X11);
        }
    }

    fn sub_off64(&mut self, rd: u8, rn: u8, off: u64) {
        if off < 4096 {
            self.sub_imm12_64(rd, rn, off as u32);
        } else {
            self.mov_imm64(X11, off);
            self.sub_r64(rd, rn, X11);
        }
    }

    fn add_r64(&mut self, rd: u8, rn: u8, rm: u8) {
        self.emit_u32(0x8B00_0000 | ((rm as u32) << 16) | ((rn as u32) << 5) | (rd as u32));
    }

    fn add_lsl64(&mut self, rd: u8, rn: u8, rm: u8, shift: u8) {
        self.emit_u32(
            0x8B00_0000
                | ((rm as u32) << 16)
                | ((shift as u32) << 10)
                | ((rn as u32) << 5)
                | (rd as u32),
        );
    }

    fn sub_r64(&mut self, rd: u8, rn: u8, rm: u8) {
        self.emit_u32(0xCB00_0000 | ((rm as u32) << 16) | ((rn as u32) << 5) | (rd as u32));
    }

    fn add_r32(&mut self, rd: u8, rn: u8, rm: u8) {
        self.emit_u32(0x0B00_0000 | ((rm as u32) << 16) | ((rn as u32) << 5) | (rd as u32));
    }

    fn sub_r32(&mut self, rd: u8, rn: u8, rm: u8) {
        self.emit_u32(0x4B00_0000 | ((rm as u32) << 16) | ((rn as u32) << 5) | (rd as u32));
    }

    fn cmp_r64(&mut self, rn: u8, rm: u8) {
        self.emit_u32(0xEB00_001F | ((rm as u32) << 16) | ((rn as u32) << 5));
    }

    fn cmp_r32(&mut self, rn: u8, rm: u8) {
        self.emit_u32(0x6B00_001F | ((rm as u32) << 16) | ((rn as u32) << 5));
    }

    fn cmp_imm12_64(&mut self, rn: u8, imm12: u32) {
        self.emit_u32(0xF100_001F | ((imm12 & 0xfff) << 10) | ((rn as u32) << 5));
    }

    fn cmp_imm12_32(&mut self, rn: u8, imm12: u32) {
        self.emit_u32(0x7100_001F | ((imm12 & 0xfff) << 10) | ((rn as u32) << 5));
    }

    fn csel64(&mut self, rd: u8, rn: u8, rm: u8, cond: u8) {
        self.emit_u32(
            0x9A80_0000
                | ((rm as u32) << 16)
                | ((cond as u32) << 12)
                | ((rn as u32) << 5)
                | (rd as u32),
        );
    }

    fn csel32(&mut self, rd: u8, rn: u8, rm: u8, cond: u8) {
        self.emit_u32(
            0x1A80_0000
                | ((rm as u32) << 16)
                | ((cond as u32) << 12)
                | ((rn as u32) << 5)
                | (rd as u32),
        );
    }

    fn cset(&mut self, rd: u8, cond: u8) {
        self.emit_u32(0x1A9F_07E0 | (((cond ^ 1) as u32) << 12) | (rd as u32));
    }

    fn ldr_ctx64(&mut self, rt: u8, ctx_off: i32) {
        let idx = (ctx_off as u32) / 8;
        self.emit_u32(0xF940_0000 | (idx << 10) | ((X19 as u32) << 5) | (rt as u32));
    }

    fn str_ctx64(&mut self, rt: u8, ctx_off: i32) {
        let idx = (ctx_off as u32) / 8;
        self.emit_u32(0xF900_0000 | (idx << 10) | ((X19 as u32) << 5) | (rt as u32));
    }

    fn ldr_slot64(&mut self, rt: u8, base: u8, slot_idx: usize) {
        if slot_idx < 4096 {
            self.emit_u32(
                0xF940_0000 | ((slot_idx as u32) << 10) | ((base as u32) << 5) | (rt as u32),
            );
        } else {
            self.mov_imm64(X11, (slot_idx as u64) * 8);
            self.add_r64(X11, base, X11);
            self.emit_u32(0xF940_0000 | ((X11 as u32) << 5) | (rt as u32));
        }
    }

    fn str_slot64(&mut self, rt: u8, base: u8, slot_idx: usize) {
        if slot_idx < 4096 {
            self.emit_u32(
                0xF900_0000 | ((slot_idx as u32) << 10) | ((base as u32) << 5) | (rt as u32),
            );
        } else {
            self.mov_imm64(X11, (slot_idx as u64) * 8);
            self.add_r64(X11, base, X11);
            self.emit_u32(0xF900_0000 | ((X11 as u32) << 5) | (rt as u32));
        }
    }

    fn ldrsw_uoff0(&mut self, rt: u8, rn: u8) {
        self.emit_u32(0xB980_0000 | ((rn as u32) << 5) | (rt as u32));
    }

    fn vpush64(&mut self, rt: u8) {
        self.emit_u32(0xF800_8400 | ((X20 as u32) << 5) | (rt as u32)); // str xt, [x20], #8
    }

    fn vpop64(&mut self, rt: u8) {
        self.emit_u32(0xF85F_8C00 | ((X20 as u32) << 5) | (rt as u32)); // ldr xt, [x20, #-8]!
    }

    fn vpop32_zext(&mut self, rt: u8) {
        self.vpop64(rt);
        self.emit_u32(0x2A00_03E0 | ((rt as u32) << 16) | (rt as u32)); // mov wt, wt (zero-extends 32->64)
    }

    fn check_vstack_push(&mut self, trap_patches: &mut Vec<TrapPatch>) {
        self.ldr_ctx64(X9, CTX_VAL_STACK_LIMIT);
        self.cmp_r64(X20, X9);
        self.b_cond_trap(COND_HS, TrapStub::StackOverflow, trap_patches);
    }

    /// Pops `base: u32` into `x0`, checks `base + offset + width <= mem_len`, and computes `x9 = mem_ptr + base + offset`.
    fn emit_mem_addr_check(
        &mut self,
        offset: u32,
        width: u32,
        trap_patches: &mut Vec<TrapPatch>,
    ) {
        self.vpop32_zext(X0);
        if offset != 0 {
            self.mov_imm64(X9, offset as u64);
            self.add_r64(X0, X0, X9);
        }
        self.add_imm12_64(X9, X0, width);
        self.ldr_ctx64(X10, CTX_MEM_LEN);
        self.cmp_r64(X9, X10);
        self.b_cond_trap(COND_HI, TrapStub::MemOob, trap_patches);
        self.ldr_ctx64(X9, CTX_MEM_PTR);
        self.add_r64(X9, X9, X0);
    }

    fn canon_f32_x0(&mut self) {
        self.mov_imm64(X1, 0x7fff_ffff);
        self.emit_u32(0x0A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X1 as u32)); // and w1, w0, w1
        self.mov_imm64(X2, 0x7f80_0000);
        self.cmp_r32(X1, X2);
        self.mov_imm64(X2, CANON_F32_NAN as u64);
        self.csel32(X0, X2, X0, COND_HI);
    }

    fn canon_f64_x0(&mut self) {
        self.mov_imm64(X1, 0x7fff_ffff_ffff_ffff);
        self.emit_u32(0x8A00_0000 | ((X1 as u32) << 16) | ((X0 as u32) << 5) | (X1 as u32)); // and x1, x0, x1
        self.mov_imm64(X2, 0x7ff0_0000_0000_0000);
        self.cmp_r64(X1, X2);
        self.mov_imm64(X2, CANON_F64_NAN);
        self.csel64(X0, X2, X0, COND_HI);
    }

    /// Pure GPR 64-bit SWAR popcnt on `x0` (requires zero SIMD/NEON registers).
    fn emit_swar_popcnt64(&mut self) {
        self.emit_lsr64(X1, X0, 1);
        self.mov_imm64(X2, 0x5555_5555_5555_5555);
        self.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X1 as u32) << 5) | (X1 as u32));
        self.sub_r64(X0, X0, X1);

        self.mov_imm64(X2, 0x3333_3333_3333_3333);
        self.emit_lsr64(X1, X0, 2);
        self.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
        self.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X1 as u32) << 5) | (X1 as u32));
        self.add_r64(X0, X0, X1);

        self.emit_lsr64(X1, X0, 4);
        self.add_r64(X0, X0, X1);
        self.mov_imm64(X2, 0x0f0f_0f0f_0f0f_0f0f);
        self.emit_u32(0x8A00_0000 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));

        self.mov_imm64(X2, 0x0101_0101_0101_0101);
        self.emit_u32(0x9B00_7C00 | ((X2 as u32) << 16) | ((X0 as u32) << 5) | (X0 as u32));
        self.emit_lsr64(X0, X0, 56);
    }

    fn emit_lsr64(&mut self, rd: u8, rn: u8, shift: u8) {
        self.emit_u32(0xD340_FC00 | ((shift as u32) << 16) | ((rn as u32) << 5) | (rd as u32));
    }

    fn cbz64_skip1(&mut self, rt: u8) {
        self.emit_u32(0xB400_0000 | (2 << 5) | (rt as u32));
    }

    fn cbnz64_skip1(&mut self, rt: u8) {
        self.emit_u32(0xB500_0000 | (2 << 5) | (rt as u32));
    }

    fn cbnz32_skip1(&mut self, rt: u8) {
        self.emit_u32(0x3500_0000 | (2 << 5) | (rt as u32));
    }

    fn emit_cbnz64(&mut self, rt: u8, word_off: i32) {
        self.emit_u32(0xB500_0000 | (((word_off as u32) & 0x7ffff) << 5) | (rt as u32));
    }

    fn cbz32_placeholder(&mut self, rt: u8) -> usize {
        let p = self.pos();
        self.emit_u32(0x3400_0000 | (rt as u32));
        p
    }

    /// Emits `B.!cond +8; B <placeholder_imm26>` giving full `+/- 128 MiB` range on conditional branches.
    #[allow(non_snake_case)]
    fn b_Placeholder_far_if(&mut self, cond: u8) -> usize {
        let inv = cond ^ 1;
        self.emit_u32(0x5400_0000 | (2 << 5) | (inv as u32));
        self.b26_placeholder()
    }

    fn b26_placeholder(&mut self) -> usize {
        let p = self.pos();
        self.emit_u32(0x1400_0000);
        p
    }

    fn b_pc(&mut self, target_pc: usize, patches: &mut Vec<PcPatch>) {
        let inst_pos = self.b26_placeholder();
        patches.push(PcPatch {
            inst_pos,
            target_pc,
        });
    }

    fn b_trap(&mut self, stub: TrapStub, patches: &mut Vec<TrapPatch>) {
        let inst_pos = self.b26_placeholder();
        patches.push(TrapPatch { inst_pos, stub });
    }

    fn b_cond_trap(&mut self, cond: u8, stub: TrapStub, patches: &mut Vec<TrapPatch>) {
        let inv = cond ^ 1;
        self.emit_u32(0x5400_0000 | (2 << 5) | (inv as u32));
        self.b_trap(stub, patches);
    }

    fn bl_callee(&mut self, callee_def_idx: usize, patches: &mut Vec<CallPatch>) {
        let inst_pos = self.pos();
        self.emit_u32(0x9400_0000);
        patches.push(CallPatch {
            inst_pos,
            callee_def_idx,
        });
    }

    fn patch_cond_here(&mut self, inst_pos: usize) -> Result<(), AotError> {
        let target = self.pos();
        let diff_words = ((target as isize) - (inst_pos as isize)) / 4;
        if !(-(1 << 18)..(1 << 18)).contains(&diff_words) {
            return Err(AotError::CodegenLimit("aarch64 imm19 branch overflow"));
        }
        let orig = u32::from_le_bytes(self.code[inst_pos..inst_pos + 4].try_into().unwrap());
        let patched = (orig & 0xFF00_001F) | (((diff_words as u32) & 0x7ffff) << 5);
        self.code[inst_pos..inst_pos + 4].copy_from_slice(&patched.to_le_bytes());
        Ok(())
    }

    fn patch_b26_here(&mut self, inst_pos: usize) -> Result<(), AotError> {
        let target = self.pos();
        self.patch_b26(inst_pos, target)
    }

    fn patch_b26(&mut self, inst_pos: usize, target: usize) -> Result<(), AotError> {
        let diff_words = ((target as isize) - (inst_pos as isize)) / 4;
        if !(-(1 << 25)..(1 << 25)).contains(&diff_words) {
            return Err(AotError::CodegenLimit("aarch64 imm26 branch overflow"));
        }
        let patched = 0x1400_0000 | ((diff_words as u32) & 0x03ff_ffff);
        self.code[inst_pos..inst_pos + 4].copy_from_slice(&patched.to_le_bytes());
        Ok(())
    }

    fn patch_bl26(&mut self, inst_pos: usize, target: usize) -> Result<(), AotError> {
        let diff_words = ((target as isize) - (inst_pos as isize)) / 4;
        if !(-(1 << 25)..(1 << 25)).contains(&diff_words) {
            return Err(AotError::CodegenLimit("aarch64 imm26 call overflow"));
        }
        let patched = 0x9400_0000 | ((diff_words as u32) & 0x03ff_ffff);
        self.code[inst_pos..inst_pos + 4].copy_from_slice(&patched.to_le_bytes());
        Ok(())
    }
}
