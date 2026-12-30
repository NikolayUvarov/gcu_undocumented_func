//! Single-pass deterministic `x86_64` baseline machine-code emitter (`100%` `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).
//! Targets baseline `x86-64-v1` (GPR + SSE2, compatible with QEMU `-cpu qemu64` and all x86-64 processors)
//! using `extern "sysv64"` calling convention across all host and MIND Core platforms.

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

// Register numbers (`0..=15`)
const RAX: u8 = 0;
const RCX: u8 = 1;
const RDX: u8 = 2;
const RBX: u8 = 3; // pinned: `ctx: *mut AotExecContext`
const RSP: u8 = 4;
const RBP: u8 = 5;
const RSI: u8 = 6;
const RDI: u8 = 7;
const R12: u8 = 12; // pinned: `vsp: *mut u64`
const R13: u8 = 13; // pinned: `lp: *mut u64`
const R14: u8 = 14; // pinned: `vsp_base: *mut u64`
const R15: u8 = 15; // pinned: `fuel_left: u64`

// x86 condition codes
const CC_B: u8 = 0x2; // < unsigned
const CC_AE: u8 = 0x3; // >= unsigned
const CC_E: u8 = 0x4; // ==
const CC_NE: u8 = 0x5; // !=
const CC_BE: u8 = 0x6; // <= unsigned
const CC_A: u8 = 0x7; // > unsigned
const CC_P: u8 = 0xA; // parity / NaN unordered
const CC_NP: u8 = 0xB; // not parity
const CC_L: u8 = 0xC; // < signed
const CC_GE: u8 = 0xD; // >= signed
const CC_LE: u8 = 0xE; // <= signed
const CC_G: u8 = 0xF; // > signed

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
    disp_pos: usize,
    next_ip: usize,
    target_pc: usize,
}

struct TrapPatch {
    disp_pos: usize,
    next_ip: usize,
    stub: TrapStub,
}

struct CallPatch {
    disp_pos: usize,
    next_ip: usize,
    callee_def_idx: usize,
}

/// Emits position-independent `x86_64` code for all defined functions in `module`.
/// Returns `(entry_trampoline_offset, func_metadata, code_bytes)`.
pub fn emit_x86_64_module(
    module: &PredecodedModule,
) -> Result<(u32, Vec<AotFuncMeta>, Vec<u8>), AotError> {
    let mut asm = X64Emitter {
        code: Vec::with_capacity(module.funcs.len() * 256 + 128),
    };

    let entry_trampoline_offset = asm.pos() as u32;
    emit_entry_trampoline(&mut asm);

    let mut funcs_meta = Vec::with_capacity(module.funcs.len());
    let mut call_patches: Vec<CallPatch> = Vec::new();

    for func in &module.funcs {
        asm.align16();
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
        asm.patch_rel32(cp.disp_pos, cp.next_ip, target)?;
    }

    Ok((entry_trampoline_offset, funcs_meta, asm.code))
}

/// `extern "sysv64" fn(ctx: *mut AotExecContext, target_fn: u64, init_vsp: *mut u64, init_lp: *mut u64) -> u64`
fn emit_entry_trampoline(asm: &mut X64Emitter) {
    // 6 callee-saved pushes + 1 alignment push + 8B retaddr = 64B (16B aligned).
    asm.push_r64(RBX);
    asm.push_r64(RBP);
    asm.push_r64(R12);
    asm.push_r64(R13);
    asm.push_r64(R14);
    asm.push_r64(R15);
    asm.push_r64(RDX);

    asm.mov_r64(RBX, RDI); // ctx
    asm.mov_r64(R12, RDX); // vsp
    asm.mov_r64(R13, RCX); // lp
    asm.mov_r64(R14, RDX); // vsp_base
    asm.load_m64(R15, RBX, CTX_FUEL_LEFT);

    asm.call_r64(RSI);

    asm.store_m64(RBX, CTX_FUEL_LEFT, R15);
    asm.store_m64(RBX, CTX_VSP_SYNC, R12);

    asm.pop_r64(RDX);
    asm.pop_r64(R15);
    asm.pop_r64(R14);
    asm.pop_r64(R13);
    asm.pop_r64(R12);
    asm.pop_r64(RBP);
    asm.pop_r64(RBX);
    asm.ret();
}

fn emit_defined_func(
    asm: &mut X64Emitter,
    module: &PredecodedModule,
    func: &CompiledFunc,
    call_patches: &mut Vec<CallPatch>,
) -> Result<(), AotError> {
    // Prologue: 8B retaddr + `sub rsp, 8` => 16B stack alignment inside body.
    asm.sub_imm32_64(RSP, 8);

    let mut pc_offsets = vec![0usize; func.ops.len() + 1];
    let mut pc_patches: Vec<PcPatch> = Vec::new();
    let mut trap_patches: Vec<TrapPatch> = Vec::new();
    let num_imports = module.imports.len();

    for (pc, instr) in func.ops.iter().enumerate() {
        pc_offsets[pc] = asm.pos();

        // Deterministic per-instruction fuel & step accounting (`MC-5.1`).
        asm.test_r64(R15, R15);
        asm.jcc_trap(CC_E, TrapStub::OutOfFuel, &mut trap_patches);
        asm.sub_imm32_64(R15, 1);
        asm.add_mem64_imm8(RBX, CTX_STEPS, 1);

        match instr.op {
            ir::UNREACHABLE => {
                asm.jmp_trap(TrapStub::Unreachable, &mut trap_patches);
            }
            ir::JUMP_IF_ZERO => {
                asm.vpop_r64(RAX);
                asm.test_r32(RAX, RAX);
                asm.jcc_pc(CC_E, instr.imm as usize, &mut pc_patches);
            }
            ir::BR => {
                let arity = (instr.aux >> 15) as usize;
                let target_h = (instr.aux & 0x7fff) as i32;
                if arity == 1 {
                    asm.vpop_r64(RAX);
                    asm.lea_m64(R12, R14, target_h * 8);
                    asm.vpush_r64(RAX);
                } else {
                    asm.lea_m64(R12, R14, target_h * 8);
                }
                asm.jmp_pc(instr.imm as usize, &mut pc_patches);
            }
            ir::BR_IF => {
                let arity = (instr.aux >> 15) as usize;
                let target_h = (instr.aux & 0x7fff) as i32;
                asm.vpop_r64(RCX);
                asm.test_r32(RCX, RCX);
                let skip = asm.jcc_placeholder(CC_E);
                if arity == 1 {
                    asm.vpop_r64(RAX);
                    asm.lea_m64(R12, R14, target_h * 8);
                    asm.vpush_r64(RAX);
                } else {
                    asm.lea_m64(R12, R14, target_h * 8);
                }
                asm.jmp_pc(instr.imm as usize, &mut pc_patches);
                asm.patch_here(skip)?;
            }
            ir::BR_TABLE => {
                let bt = module
                    .br_tables
                    .get(instr.imm as usize)
                    .ok_or(AotError::InvalidMetadata("br_table index out of bounds"))?;
                let arity = bt.default.arity as usize;
                asm.vpop_r32_zext(RCX); // idx (u32 -> u64)
                if arity == 1 {
                    asm.vpop_r64(RDX); // kept value
                }
                if bt.targets.is_empty() {
                    asm.lea_m64(R12, R14, (bt.default.target_height as i32) * 8);
                    if arity == 1 {
                        asm.vpush_r64(RDX);
                    }
                    asm.jmp_pc(bt.default.target_pc as usize, &mut pc_patches);
                } else {
                    asm.cmp_r32_imm32(RCX, bt.targets.len() as i32);
                    let to_default = asm.jcc_placeholder(CC_AE);

                    // `lea rax, [rip + table]`; `movsxd r8, [rax + rcx*4]`; `add rax, r8`; `jmp rax`
                    let lea_patch = asm.lea_rip_placeholder(RAX);
                    asm.emit(&[0x4C, 0x63, 0x04, 0x88]); // movsxd r8, dword ptr [rax + rcx*4]
                    asm.emit(&[0x49, 0x03, 0xC0]); // add rax, r8
                    asm.emit(&[0xFF, 0xE0]); // jmp rax

                    let table_pos = asm.pos();
                    asm.patch_rel32(lea_patch.0, lea_patch.1, table_pos)?;
                    let table_slots_pos = asm.pos();
                    for _ in 0..bt.targets.len() {
                        asm.emit(&0i32.to_le_bytes());
                    }

                    for (k, tgt) in bt.targets.iter().enumerate() {
                        let stub_pos = asm.pos();
                        let rel = (stub_pos as isize) - (table_pos as isize);
                        let rel32 = i32::try_from(rel)
                            .map_err(|_| AotError::CodegenLimit("br_table offset overflow"))?;
                        let slot = table_slots_pos + k * 4;
                        asm.code[slot..slot + 4].copy_from_slice(&rel32.to_le_bytes());

                        asm.lea_m64(R12, R14, (tgt.target_height as i32) * 8);
                        if arity == 1 {
                            asm.vpush_r64(RDX);
                        }
                        asm.jmp_pc(tgt.target_pc as usize, &mut pc_patches);
                    }

                    asm.patch_here(to_default)?;
                    asm.lea_m64(R12, R14, (bt.default.target_height as i32) * 8);
                    if arity == 1 {
                        asm.vpush_r64(RDX);
                    }
                    asm.jmp_pc(bt.default.target_pc as usize, &mut pc_patches);
                }
            }
            ir::RETURN => {
                if instr.flags != 0 {
                    asm.vpop_r64(RAX);
                    asm.mov_r64(R12, R14);
                    asm.vpush_r64(RAX);
                } else {
                    asm.mov_r64(R12, R14);
                }
                asm.xor_r32(RAX, RAX);
                asm.add_imm32_64(RSP, 8);
                asm.ret();
            }
            ir::CALL => {
                let fidx = instr.imm as usize;
                if fidx < num_imports {
                    let tidx = module.imports[fidx].type_idx as usize;
                    let nparams = module.types[tidx].params.len() as i32;
                    let has_res = !module.types[tidx].results.is_empty();
                    if nparams > 0 {
                        asm.sub_imm32_64(R12, nparams * 8);
                    }
                    asm.store_m64(RBX, CTX_FUEL_LEFT, R15);
                    asm.mov_r64(RDI, RBX);
                    asm.mov_imm64(RSI, fidx as u64);
                    asm.mov_r64(RDX, R12);
                    asm.load_m64(RAX, RBX, CTX_FN_HOST_CALL);
                    asm.call_r64(RAX);
                    asm.load_m64(R15, RBX, CTX_FUEL_LEFT);
                    asm.test_r64(RAX, RAX);
                    asm.jcc_trap(CC_NE, TrapStub::TrapExit, &mut trap_patches);
                    if has_res {
                        asm.load_m64(RAX, RBX, CTX_RET_VAL);
                        asm.vpush_r64(RAX);
                    }
                } else {
                    let callee_def = fidx - num_imports;
                    let callee = &module.funcs[callee_def];
                    let nparams = callee.num_params as usize;
                    let nlocals = callee.num_locals as usize;

                    // Check `call_depth + 1 < max_call_depth`
                    asm.load_m64(RAX, RBX, CTX_CALL_DEPTH);
                    asm.add_imm32_64(RAX, 1);
                    asm.cmp_r64_m64(RAX, RBX, CTX_MAX_CALL_DEPTH);
                    asm.jcc_trap(CC_AE, TrapStub::StackOverflow, &mut trap_patches);

                    // `rdx = new_lp = r13 + cur_func.num_locals * 8`; check `new_lp + nlocals*8 <= locals_limit`
                    asm.lea_m64(RDX, R13, (func.num_locals as i32) * 8);
                    asm.lea_m64(RCX, RDX, (nlocals as i32) * 8);
                    asm.cmp_r64_m64(RCX, RBX, CTX_LOCALS_LIMIT);
                    asm.jcc_trap(CC_A, TrapStub::StackOverflow, &mut trap_patches);

                    // Copy `nparams` args from `[r12 - nparams*8 .. r12)` to `[rdx .. rdx + nparams*8)`
                    if nparams > 0 {
                        asm.sub_imm32_64(R12, (nparams as i32) * 8);
                        for k in 0..nparams {
                            let off = (k as i32) * 8;
                            asm.load_m64(RCX, R12, off);
                            asm.store_m64(RDX, off, RCX);
                        }
                    }
                    // Zero declared non-param locals `nparams..nlocals`
                    let extra = nlocals - nparams;
                    if extra > 0 {
                        asm.xor_r32(RCX, RCX);
                        if extra <= 16 {
                            for k in nparams..nlocals {
                                asm.store_m64(RDX, (k as i32) * 8, RCX);
                            }
                        } else {
                            asm.lea_m64(RDI, RDX, (nparams as i32) * 8);
                            asm.mov_imm64(RSI, extra as u64);
                            let loop_top = asm.pos();
                            asm.store_m64(RDI, 0, RCX);
                            asm.add_imm32_64(RDI, 8);
                            asm.sub_imm32_64(RSI, 1);
                            let j = asm.jcc_placeholder(CC_NE);
                            asm.patch_rel32(j.0, j.1, loop_top)?;
                        }
                    }

                    // Increment `call_depth`, save `(r13, r14)` (16B -> keeps 16B stack alignment!), call callee
                    asm.store_m64(RBX, CTX_CALL_DEPTH, RAX);
                    asm.push_r64(R13);
                    asm.push_r64(R14);
                    asm.mov_r64(R13, RDX);
                    asm.mov_r64(R14, R12);
                    asm.call_callee(callee_def, call_patches);
                    asm.pop_r64(R14);
                    asm.pop_r64(R13);
                    asm.test_r64(RAX, RAX);
                    asm.jcc_trap(CC_NE, TrapStub::TrapExit, &mut trap_patches);
                    asm.sub_mem64_imm8(RBX, CTX_CALL_DEPTH, 1);
                }
            }
            ir::CALL_INDIRECT => {
                asm.vpop_r32_zext(RDX); // elem_idx
                asm.store_m64(RBX, CTX_VSP_SYNC, R12);
                asm.lea_m64(RAX, R13, (func.num_locals as i32) * 8);
                asm.store_m64(RBX, CTX_NEXT_LP, RAX);
                asm.store_m64(RBX, CTX_FUEL_LEFT, R15);

                asm.mov_r64(RDI, RBX);
                asm.mov_imm64(RSI, instr.imm as u64);
                // RDX already holds `elem_idx`
                asm.load_m64(RAX, RBX, CTX_FN_CALL_INDIRECT);
                asm.call_r64(RAX);

                asm.load_m64(R12, RBX, CTX_VSP_SYNC);
                asm.load_m64(R15, RBX, CTX_FUEL_LEFT);
                asm.test_r64(RAX, RAX);
                asm.jcc_trap(CC_E, TrapStub::TrapExit, &mut trap_patches);
                asm.cmp_r64_imm8(RAX, 1);
                let done_host = asm.jcc_placeholder(CC_E);

                asm.push_r64(R13);
                asm.push_r64(R14);
                asm.load_m64(R13, RBX, CTX_NEXT_LP);
                asm.mov_r64(R14, R12);
                asm.call_r64(RAX);
                asm.pop_r64(R14);
                asm.pop_r64(R13);
                asm.test_r64(RAX, RAX);
                asm.jcc_trap(CC_NE, TrapStub::TrapExit, &mut trap_patches);
                asm.sub_mem64_imm8(RBX, CTX_CALL_DEPTH, 1);
                asm.patch_here(done_host)?;
            }
            ir::DROP => {
                asm.sub_imm32_64(R12, 8);
            }
            ir::SELECT => {
                asm.vpop_r64(RCX); // cond
                asm.vpop_r64(RDX); // v2
                asm.vpop_r64(RAX); // v1
                asm.test_r32(RCX, RCX);
                asm.cmov_r64(CC_E, RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::LOCAL_GET => {
                asm.check_vstack_push(&mut trap_patches);
                asm.load_m64(RAX, R13, (instr.imm as i32) * 8);
                asm.vpush_r64(RAX);
            }
            ir::LOCAL_SET => {
                asm.vpop_r64(RAX);
                asm.store_m64(R13, (instr.imm as i32) * 8, RAX);
            }
            ir::LOCAL_TEE => {
                asm.load_m64(RAX, R12, -8);
                asm.store_m64(R13, (instr.imm as i32) * 8, RAX);
            }
            ir::GLOBAL_GET => {
                asm.check_vstack_push(&mut trap_patches);
                asm.load_m64(RDX, RBX, CTX_GLOBALS_PTR);
                asm.load_m64(RAX, RDX, (instr.imm as i32) * 8);
                asm.vpush_r64(RAX);
            }
            ir::GLOBAL_SET => {
                asm.vpop_r64(RAX);
                asm.load_m64(RDX, RBX, CTX_GLOBALS_PTR);
                asm.store_m64(RDX, (instr.imm as i32) * 8, RAX);
            }
            ir::I32_LOAD | ir::F32_LOAD | ir::I64_LOAD32_U => {
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.load_m32_zext(RAX, RDX, 0);
                asm.vpush_r64(RAX);
            }
            ir::I64_LOAD | ir::F64_LOAD => {
                asm.emit_mem_addr_check(instr.imm, 8, &mut trap_patches);
                asm.load_m64(RAX, RDX, 0);
                asm.vpush_r64(RAX);
            }
            ir::I32_LOAD8_S => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.load_m8_sext32(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I32_LOAD8_U | ir::I64_LOAD8_U => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.load_m8_zext(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I32_LOAD16_S => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.load_m16_sext32(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I32_LOAD16_U | ir::I64_LOAD16_U => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.load_m16_zext(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I64_LOAD8_S => {
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.load_m8_sext64(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I64_LOAD16_S => {
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.load_m16_sext64(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I64_LOAD32_S => {
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.load_m32_sext64(RAX, RDX);
                asm.vpush_r64(RAX);
            }
            ir::I32_STORE | ir::F32_STORE | ir::I64_STORE32 => {
                asm.vpop_r64(RCX);
                asm.emit_mem_addr_check(instr.imm, 4, &mut trap_patches);
                asm.store_m32(RDX, RCX);
            }
            ir::I64_STORE | ir::F64_STORE => {
                asm.vpop_r64(RCX);
                asm.emit_mem_addr_check(instr.imm, 8, &mut trap_patches);
                asm.store_m64(RDX, 0, RCX);
            }
            ir::I32_STORE8 | ir::I64_STORE8 => {
                asm.vpop_r64(RCX);
                asm.emit_mem_addr_check(instr.imm, 1, &mut trap_patches);
                asm.store_m8(RDX, RCX);
            }
            ir::I32_STORE16 | ir::I64_STORE16 => {
                asm.vpop_r64(RCX);
                asm.emit_mem_addr_check(instr.imm, 2, &mut trap_patches);
                asm.store_m16(RDX, RCX);
            }
            ir::MEMORY_SIZE => {
                asm.load_m64(RAX, RBX, CTX_MEM_PAGES);
                asm.vpush_r64(RAX);
            }
            ir::MEMORY_GROW => {
                asm.vpop_r32_zext(RSI);
                asm.store_m64(RBX, CTX_FUEL_LEFT, R15);
                asm.mov_r64(RDI, RBX);
                asm.load_m64(RAX, RBX, CTX_FN_MEMORY_GROW);
                asm.call_r64(RAX);
                asm.load_m64(R15, RBX, CTX_FUEL_LEFT);
                asm.cmp_r64_imm8(RAX, -1);
                asm.jcc_trap(CC_E, TrapStub::TrapExit, &mut trap_patches);
                asm.vpush_r64(RAX);
            }
            ir::MEMORY_COPY => {
                asm.vpop_r32_zext(RCX); // n
                asm.vpop_r32_zext(RDX); // src
                asm.vpop_r32_zext(RSI); // dst
                asm.store_m64(RBX, CTX_FUEL_LEFT, R15);
                asm.mov_r64(RDI, RBX);
                asm.load_m64(RAX, RBX, CTX_FN_MEMORY_COPY);
                asm.call_r64(RAX);
                asm.load_m64(R15, RBX, CTX_FUEL_LEFT);
                asm.test_r64(RAX, RAX);
                asm.jcc_trap(CC_NE, TrapStub::TrapExit, &mut trap_patches);
            }
            ir::MEMORY_FILL => {
                asm.vpop_r32_zext(RCX); // n
                asm.vpop_r32_zext(RDX); // val
                asm.vpop_r32_zext(RSI); // dst
                asm.store_m64(RBX, CTX_FUEL_LEFT, R15);
                asm.mov_r64(RDI, RBX);
                asm.load_m64(RAX, RBX, CTX_FN_MEMORY_FILL);
                asm.call_r64(RAX);
                asm.load_m64(R15, RBX, CTX_FUEL_LEFT);
                asm.test_r64(RAX, RAX);
                asm.jcc_trap(CC_NE, TrapStub::TrapExit, &mut trap_patches);
            }
            ir::I32_CONST | ir::F32_CONST => {
                asm.check_vstack_push(&mut trap_patches);
                asm.mov_imm64(RAX, instr.imm as u64);
                asm.vpush_r64(RAX);
            }
            ir::I64_CONST | ir::F64_CONST => {
                let val = *module
                    .const64_pool
                    .get(instr.imm as usize)
                    .ok_or(AotError::InvalidMetadata("const64 index out of bounds"))?;
                asm.check_vstack_push(&mut trap_patches);
                asm.mov_imm64(RAX, val);
                asm.vpush_r64(RAX);
            }
            other => emit_alu_or_fp(asm, other, &mut trap_patches)?,
        }
    }
    pc_offsets[func.ops.len()] = asm.pos();

    // Patch intra-function PC branches
    for p in pc_patches {
        let target = *pc_offsets
            .get(p.target_pc)
            .ok_or(AotError::InvalidMetadata("branch PC out of bounds"))?;
        asm.patch_rel32(p.disp_pos, p.next_ip, target)?;
    }

    // Emit shared per-function trap stubs
    let pos_fuel = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_OUT_OF_FUEL as i32);
    let j_fuel = asm.jmp_placeholder();

    let pos_unreach = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_UNREACHABLE as i32);
    let j_unreach = asm.jmp_placeholder();

    let pos_div0 = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_DIV_BY_ZERO as i32);
    let j_div0 = asm.jmp_placeholder();

    let pos_ovf = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_INT_OVERFLOW as i32);
    let j_ovf = asm.jmp_placeholder();

    let pos_oob = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_MEM_OOB as i32);
    let j_oob = asm.jmp_placeholder();

    let pos_stk = asm.pos();
    asm.mov_mem64_imm32(RBX, CTX_TRAP_CODE, TRAP_STACK_OVERFLOW as i32);

    let pos_exit = asm.pos();
    asm.patch_rel32(j_fuel.0, j_fuel.1, pos_exit)?;
    asm.patch_rel32(j_unreach.0, j_unreach.1, pos_exit)?;
    asm.patch_rel32(j_div0.0, j_div0.1, pos_exit)?;
    asm.patch_rel32(j_ovf.0, j_ovf.1, pos_exit)?;
    asm.patch_rel32(j_oob.0, j_oob.1, pos_exit)?;

    asm.mov_imm64(RAX, 1);
    asm.add_imm32_64(RSP, 8);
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
        asm.patch_rel32(tp.disp_pos, tp.next_ip, target)?;
    }

    Ok(())
}

fn emit_alu_or_fp(
    asm: &mut X64Emitter,
    op: u8,
    trap_patches: &mut Vec<TrapPatch>,
) -> Result<(), AotError> {
    match op {
        ir::I32_EQZ => {
            asm.vpop_r64(RCX);
            asm.xor_r32(RAX, RAX);
            asm.test_r32(RCX, RCX);
            asm.setcc(CC_E, RAX);
            asm.vpush_r64(RAX);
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
            let cc = match op {
                ir::I32_EQ => CC_E,
                ir::I32_NE => CC_NE,
                ir::I32_LT_S => CC_L,
                ir::I32_LT_U => CC_B,
                ir::I32_GT_S => CC_G,
                ir::I32_GT_U => CC_A,
                ir::I32_LE_S => CC_LE,
                ir::I32_LE_U => CC_BE,
                ir::I32_GE_S => CC_GE,
                ir::I32_GE_U => CC_AE,
                _ => unreachable!(),
            };
            asm.vpop_r64(RCX); // b
            asm.vpop_r64(RDX); // a
            asm.xor_r32(RAX, RAX);
            asm.alu_rr32(0x3B, RDX, RCX); // cmp edx, ecx
            asm.setcc(cc, RAX);
            asm.vpush_r64(RAX);
        }
        ir::I64_EQZ => {
            asm.vpop_r64(RCX);
            asm.xor_r32(RAX, RAX);
            asm.test_r64(RCX, RCX);
            asm.setcc(CC_E, RAX);
            asm.vpush_r64(RAX);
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
            let cc = match op {
                ir::I64_EQ => CC_E,
                ir::I64_NE => CC_NE,
                ir::I64_LT_S => CC_L,
                ir::I64_LT_U => CC_B,
                ir::I64_GT_S => CC_G,
                ir::I64_GT_U => CC_A,
                ir::I64_LE_S => CC_LE,
                ir::I64_LE_U => CC_BE,
                ir::I64_GE_S => CC_GE,
                ir::I64_GE_U => CC_AE,
                _ => unreachable!(),
            };
            asm.vpop_r64(RCX); // b
            asm.vpop_r64(RDX); // a
            asm.xor_r32(RAX, RAX);
            asm.alu_rr64(0x3B, RDX, RCX); // cmp rdx, rcx
            asm.setcc(cc, RAX);
            asm.vpush_r64(RAX);
        }
        ir::I32_CLZ => {
            asm.vpop_r32_zext(RCX);
            asm.test_r32(RCX, RCX);
            let is_z = asm.jcc_placeholder(CC_E);
            asm.emit(&[0x0F, 0xBD, 0xC1]); // bsr eax, ecx
            asm.emit(&[0x83, 0xF0, 31]); // xor eax, 31
            let done = asm.jmp_placeholder();
            asm.patch_here(is_z)?;
            asm.mov_imm64(RAX, 32);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I32_CTZ => {
            asm.vpop_r32_zext(RCX);
            asm.test_r32(RCX, RCX);
            let is_z = asm.jcc_placeholder(CC_E);
            asm.emit(&[0x0F, 0xBC, 0xC1]); // bsf eax, ecx
            let done = asm.jmp_placeholder();
            asm.patch_here(is_z)?;
            asm.mov_imm64(RAX, 32);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I64_CLZ => {
            asm.vpop_r64(RCX);
            asm.test_r64(RCX, RCX);
            let is_z = asm.jcc_placeholder(CC_E);
            asm.emit(&[0x48, 0x0F, 0xBD, 0xC1]); // bsr rax, rcx
            asm.emit(&[0x48, 0x83, 0xF0, 63]); // xor rax, 63
            let done = asm.jmp_placeholder();
            asm.patch_here(is_z)?;
            asm.mov_imm64(RAX, 64);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I64_CTZ => {
            asm.vpop_r64(RCX);
            asm.test_r64(RCX, RCX);
            let is_z = asm.jcc_placeholder(CC_E);
            asm.emit(&[0x48, 0x0F, 0xBC, 0xC1]); // bsf rax, rcx
            let done = asm.jmp_placeholder();
            asm.patch_here(is_z)?;
            asm.mov_imm64(RAX, 64);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I32_POPCNT | ir::I64_POPCNT => {
            if op == ir::I32_POPCNT {
                asm.vpop_r32_zext(RAX);
            } else {
                asm.vpop_r64(RAX);
            }
            asm.emit_swar_popcnt64();
            asm.vpush_r64(RAX);
        }
        ir::I32_ADD => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr32(0x03, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I32_SUB => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr32(0x2B, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I32_MUL => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.emit(&[0x0F, 0xAF, 0xC1]); // imul eax, ecx
            asm.vpush_r64(RAX);
        }
        ir::I32_AND => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr32(0x23, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I32_OR => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr32(0x0B, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I32_XOR => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr32(0x33, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I32_SHL | ir::I32_SHR_S | ir::I32_SHR_U | ir::I32_ROTL | ir::I32_ROTR => {
            let subop = match op {
                ir::I32_ROTL => 0,
                ir::I32_ROTR => 1,
                ir::I32_SHL => 4,
                ir::I32_SHR_U => 5,
                ir::I32_SHR_S => 7,
                _ => unreachable!(),
            };
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.emit(&[0xD3, 0xC0 | (subop << 3) | RAX]);
            asm.vpush_r64(RAX);
        }
        ir::I32_DIV_S => {
            asm.vpop_r64(RCX); // b
            asm.vpop_r64(RAX); // a
            asm.test_r32(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.cmp_r32_imm32(RAX, i32::MIN);
            let ok = asm.jcc_placeholder(CC_NE);
            asm.cmp_r32_imm32(RCX, -1);
            asm.jcc_trap(CC_E, TrapStub::IntOverflow, trap_patches);
            asm.patch_here(ok)?;
            asm.emit(&[0x99]); // cdq
            asm.emit(&[0xF7, 0xF9]); // idiv ecx
            asm.mov_r32(RAX, RAX); // clear high 32 bits
            asm.vpush_r64(RAX);
        }
        ir::I32_REM_S => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.test_r32(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.cmp_r32_imm32(RAX, i32::MIN);
            let do_rem1 = asm.jcc_placeholder(CC_NE);
            asm.cmp_r32_imm32(RCX, -1);
            let do_rem2 = asm.jcc_placeholder(CC_NE);
            asm.xor_r32(RAX, RAX);
            let done = asm.jmp_placeholder();
            asm.patch_here(do_rem1)?;
            asm.patch_here(do_rem2)?;
            asm.emit(&[0x99]); // cdq
            asm.emit(&[0xF7, 0xF9]); // idiv ecx
            asm.mov_r32(RAX, RDX);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I32_DIV_U | ir::I32_REM_U => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.test_r32(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.xor_r32(RDX, RDX);
            asm.emit(&[0xF7, 0xF1]); // div ecx
            if op == ir::I32_REM_U {
                asm.mov_r32(RAX, RDX);
            } else {
                asm.mov_r32(RAX, RAX);
            }
            asm.vpush_r64(RAX);
        }
        ir::I64_ADD => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr64(0x03, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I64_SUB => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr64(0x2B, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I64_MUL => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.emit(&[0x48, 0x0F, 0xAF, 0xC1]); // imul rax, rcx
            asm.vpush_r64(RAX);
        }
        ir::I64_AND => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr64(0x23, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I64_OR => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr64(0x0B, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I64_XOR => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.alu_rr64(0x33, RAX, RCX);
            asm.vpush_r64(RAX);
        }
        ir::I64_SHL | ir::I64_SHR_S | ir::I64_SHR_U | ir::I64_ROTL | ir::I64_ROTR => {
            let subop = match op {
                ir::I64_ROTL => 0,
                ir::I64_ROTR => 1,
                ir::I64_SHL => 4,
                ir::I64_SHR_U => 5,
                ir::I64_SHR_S => 7,
                _ => unreachable!(),
            };
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.emit(&[0x48, 0xD3, 0xC0 | (subop << 3) | RAX]);
            asm.vpush_r64(RAX);
        }
        ir::I64_DIV_S => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.test_r64(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(RDX, i64::MIN as u64);
            asm.alu_rr64(0x3B, RAX, RDX);
            let ok = asm.jcc_placeholder(CC_NE);
            asm.cmp_r64_imm8(RCX, -1);
            asm.jcc_trap(CC_E, TrapStub::IntOverflow, trap_patches);
            asm.patch_here(ok)?;
            asm.emit(&[0x48, 0x99]); // cqo
            asm.emit(&[0x48, 0xF7, 0xF9]); // idiv rcx
            asm.vpush_r64(RAX);
        }
        ir::I64_REM_S => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.test_r64(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.mov_imm64(RDX, i64::MIN as u64);
            asm.alu_rr64(0x3B, RAX, RDX);
            let do_rem1 = asm.jcc_placeholder(CC_NE);
            asm.cmp_r64_imm8(RCX, -1);
            let do_rem2 = asm.jcc_placeholder(CC_NE);
            asm.xor_r32(RAX, RAX);
            let done = asm.jmp_placeholder();
            asm.patch_here(do_rem1)?;
            asm.patch_here(do_rem2)?;
            asm.emit(&[0x48, 0x99]); // cqo
            asm.emit(&[0x48, 0xF7, 0xF9]); // idiv rcx
            asm.mov_r64(RAX, RDX);
            asm.patch_here(done)?;
            asm.vpush_r64(RAX);
        }
        ir::I64_DIV_U | ir::I64_REM_U => {
            asm.vpop_r64(RCX);
            asm.vpop_r64(RAX);
            asm.test_r64(RCX, RCX);
            asm.jcc_trap(CC_E, TrapStub::DivByZero, trap_patches);
            asm.xor_r32(RDX, RDX);
            asm.emit(&[0x48, 0xF7, 0xF1]); // div rcx
            if op == ir::I64_REM_U {
                asm.mov_r64(RAX, RDX);
            }
            asm.vpush_r64(RAX);
        }
        ir::I32_WRAP_I64
        | ir::I64_EXTEND_I32_U
        | ir::I32_REINTERPRET_F32
        | ir::F32_REINTERPRET_I32 => {
            asm.vpop_r32_zext(RAX);
            asm.vpush_r64(RAX);
        }
        ir::I64_REINTERPRET_F64 | ir::F64_REINTERPRET_I64 => {}
        ir::I64_EXTEND_I32_S | ir::I64_EXTEND32_S => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x48, 0x63, 0xC0]); // movsxd rax, eax
            asm.vpush_r64(RAX);
        }
        ir::I32_EXTEND8_S => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x0F, 0xBE, 0xC0]); // movsx eax, al
            asm.vpush_r64(RAX);
        }
        ir::I32_EXTEND16_S => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x0F, 0xBF, 0xC0]); // movsx eax, ax
            asm.vpush_r64(RAX);
        }
        ir::I64_EXTEND8_S => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x48, 0x0F, 0xBE, 0xC0]); // movsx rax, al
            asm.vpush_r64(RAX);
        }
        ir::I64_EXTEND16_S => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x48, 0x0F, 0xBF, 0xC0]); // movsx rax, ax
            asm.vpush_r64(RAX);
        }

        // Inline SSE2 + branchless canonical quiet-NaN normalization (`0x7fc0_0000` / `0x7ff8_0000_0000_0000`)
        ir::F32_ABS => {
            asm.vpop_r32_zext(RAX);
            asm.emit(&[0x25, 0xFF, 0xFF, 0xFF, 0x7F]); // and eax, 0x7fffffff
            asm.canon_f32_rax();
            asm.vpush_r64(RAX);
        }
        ir::F32_NEG => {
            asm.vpop_r32_zext(RAX);
            asm.emit(&[0x35, 0x00, 0x00, 0x00, 0x80]); // xor eax, 0x80000000
            asm.canon_f32_rax();
            asm.vpush_r64(RAX);
        }
        ir::F32_COPYSIGN => {
            asm.vpop_r32_zext(RCX); // b
            asm.vpop_r32_zext(RAX); // a
            asm.emit(&[0x25, 0xFF, 0xFF, 0xFF, 0x7F]); // and eax, 0x7fffffff
            asm.emit(&[0x81, 0xE1, 0x00, 0x00, 0x00, 0x80]); // and ecx, 0x80000000
            asm.alu_rr32(0x0B, RAX, RCX);
            asm.canon_f32_rax();
            asm.vpush_r64(RAX);
        }
        ir::F64_ABS => {
            asm.vpop_r64(RAX);
            asm.mov_imm64(RCX, 0x7fff_ffff_ffff_ffff);
            asm.alu_rr64(0x23, RAX, RCX);
            asm.canon_f64_rax();
            asm.vpush_r64(RAX);
        }
        ir::F64_NEG => {
            asm.vpop_r64(RAX);
            asm.mov_imm64(RCX, 0x8000_0000_0000_0000);
            asm.alu_rr64(0x33, RAX, RCX);
            asm.canon_f64_rax();
            asm.vpush_r64(RAX);
        }
        ir::F64_COPYSIGN => {
            asm.vpop_r64(RDX); // b
            asm.vpop_r64(RAX); // a
            asm.mov_imm64(RCX, 0x7fff_ffff_ffff_ffff);
            asm.alu_rr64(0x23, RAX, RCX);
            asm.mov_imm64(RCX, 0x8000_0000_0000_0000);
            asm.alu_rr64(0x23, RDX, RCX);
            asm.alu_rr64(0x0B, RAX, RDX);
            asm.canon_f64_rax();
            asm.vpush_r64(RAX);
        }
        ir::F32_ADD | ir::F32_SUB | ir::F32_MUL | ir::F32_DIV => {
            let sse_op = match op {
                ir::F32_ADD => 0x58,
                ir::F32_MUL => 0x59,
                ir::F32_SUB => 0x5C,
                ir::F32_DIV => 0x5E,
                _ => unreachable!(),
            };
            asm.vpop_r32_zext(RCX); // b
            asm.vpop_r32_zext(RAX); // a
            asm.emit(&[0x66, 0x0F, 0x6E, 0xC0]); // movd xmm0, eax
            asm.emit(&[0x66, 0x0F, 0x6E, 0xC9]); // movd xmm1, ecx
            asm.emit(&[0xF3, 0x0F, sse_op, 0xC1]); // op xmm0, xmm1
            asm.emit(&[0x66, 0x0F, 0x7E, 0xC0]); // movd eax, xmm0
            asm.canon_f32_rax();
            asm.vpush_r64(RAX);
        }
        ir::F32_SQRT => {
            asm.vpop_r32_zext(RAX);
            asm.emit(&[0x66, 0x0F, 0x6E, 0xC0]); // movd xmm0, eax
            asm.emit(&[0xF3, 0x0F, 0x51, 0xC0]); // sqrtss xmm0, xmm0
            asm.emit(&[0x66, 0x0F, 0x7E, 0xC0]); // movd eax, xmm0
            asm.canon_f32_rax();
            asm.vpush_r64(RAX);
        }
        ir::F64_ADD | ir::F64_SUB | ir::F64_MUL | ir::F64_DIV => {
            let sse_op = match op {
                ir::F64_ADD => 0x58,
                ir::F64_MUL => 0x59,
                ir::F64_SUB => 0x5C,
                ir::F64_DIV => 0x5E,
                _ => unreachable!(),
            };
            asm.vpop_r64(RCX); // b
            asm.vpop_r64(RAX); // a
            asm.emit(&[0x66, 0x48, 0x0F, 0x6E, 0xC0]); // movq xmm0, rax
            asm.emit(&[0x66, 0x48, 0x0F, 0x6E, 0xC9]); // movq xmm1, rcx
            asm.emit(&[0xF2, 0x0F, sse_op, 0xC1]); // op xmm0, xmm1
            asm.emit(&[0x66, 0x48, 0x0F, 0x7E, 0xC0]); // movq rax, xmm0
            asm.canon_f64_rax();
            asm.vpush_r64(RAX);
        }
        ir::F64_SQRT => {
            asm.vpop_r64(RAX);
            asm.emit(&[0x66, 0x48, 0x0F, 0x6E, 0xC0]); // movq xmm0, rax
            asm.emit(&[0xF2, 0x0F, 0x51, 0xC0]); // sqrtsd xmm0, xmm0
            asm.emit(&[0x66, 0x48, 0x0F, 0x7E, 0xC0]); // movq rax, xmm0
            asm.canon_f64_rax();
            asm.vpush_r64(RAX);
        }
        ir::F32_EQ | ir::F32_NE | ir::F32_LT | ir::F32_GT | ir::F32_LE | ir::F32_GE => {
            asm.vpop_r32_zext(RCX); // b
            asm.vpop_r32_zext(RAX); // a
            asm.emit(&[0x66, 0x0F, 0x6E, 0xC0]); // movd xmm0, eax
            asm.emit(&[0x66, 0x0F, 0x6E, 0xC9]); // movd xmm1, ecx
            asm.emit_sse_fcmp(false, op);
            asm.vpush_r64(RAX);
        }
        ir::F64_EQ | ir::F64_NE | ir::F64_LT | ir::F64_GT | ir::F64_LE | ir::F64_GE => {
            asm.vpop_r64(RCX); // b
            asm.vpop_r64(RAX); // a
            asm.emit(&[0x66, 0x48, 0x0F, 0x6E, 0xC0]); // movq xmm0, rax
            asm.emit(&[0x66, 0x48, 0x0F, 0x6E, 0xC9]); // movq xmm1, rcx
            asm.emit_sse_fcmp(true, op);
            asm.vpush_r64(RAX);
        }

        // Exact `app-fp` v1.1 rounding, min/max, conversions & saturating/trapping truncations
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
            asm.vpop_r64(RSI); // a
            asm.mov_imm64(RDI, op as u64);
            asm.load_m64(RAX, RBX, CTX_FN_FP_UNARY);
            asm.call_r64(RAX);
            asm.vpush_r64(RAX);
        }
        ir::F32_MIN | ir::F32_MAX | ir::F64_MIN | ir::F64_MAX => {
            asm.vpop_r64(RDX); // b
            asm.vpop_r64(RSI); // a
            asm.mov_imm64(RDI, op as u64);
            asm.load_m64(RAX, RBX, CTX_FN_FP_BINARY);
            asm.call_r64(RAX);
            asm.vpush_r64(RAX);
        }
        ir::I32_TRUNC_F32_S
        | ir::I32_TRUNC_F32_U
        | ir::I32_TRUNC_F64_S
        | ir::I32_TRUNC_F64_U
        | ir::I64_TRUNC_F32_S
        | ir::I64_TRUNC_F32_U
        | ir::I64_TRUNC_F64_S
        | ir::I64_TRUNC_F64_U => {
            asm.vpop_r64(RDX); // a
            asm.mov_r64(RDI, RBX);
            asm.mov_imm64(RSI, op as u64);
            asm.load_m64(RAX, RBX, CTX_FN_FP_CONVERT);
            asm.call_r64(RAX);
            asm.load_m64(RCX, RBX, CTX_TRAP_CODE);
            asm.test_r64(RCX, RCX);
            asm.jcc_trap(CC_NE, TrapStub::TrapExit, trap_patches);
            asm.vpush_r64(RAX);
        }
        _ => return Err(AotError::InvalidMetadata("unsupported FastOp in x86_64 AOT")),
    }
    Ok(())
}

// =========================================================================
// Low-Level `x86_64` Byte Emitter (`100%` `#![forbid(unsafe_code)]`)
// =========================================================================

struct X64Emitter {
    code: Vec<u8>,
}

impl X64Emitter {
    fn pos(&self) -> usize {
        self.code.len()
    }

    fn emit(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    fn align16(&mut self) {
        while self.code.len() % 16 != 0 {
            self.code.push(0x90); // nop
        }
    }

    fn rex(&mut self, w: bool, reg: u8, rm: u8) {
        let b = 0x40
            | ((w as u8) << 3)
            | (((reg >> 3) & 1) << 2)
            | ((rm >> 3) & 1);
        if w || reg >= 8 || rm >= 8 {
            self.code.push(b);
        }
    }

    fn rex_force(&mut self, w: bool, reg: u8, rm: u8) {
        let b = 0x40
            | ((w as u8) << 3)
            | (((reg >> 3) & 1) << 2)
            | ((rm >> 3) & 1);
        self.code.push(b);
    }

    fn modrm_reg(&mut self, reg: u8, rm: u8) {
        self.code.push(0xC0 | ((reg & 7) << 3) | (rm & 7));
    }

    fn modrm_mem(&mut self, reg: u8, base: u8, disp: i32) {
        let rm = base & 7;
        let need_sib = rm == 4;
        if disp == 0 && rm != 5 {
            self.code.push(((reg & 7) << 3) | rm);
            if need_sib {
                self.code.push(0x24);
            }
        } else if (-128..=127).contains(&disp) {
            self.code.push(0x40 | ((reg & 7) << 3) | rm);
            if need_sib {
                self.code.push(0x24);
            }
            self.code.push(disp as i8 as u8);
        } else {
            self.code.push(0x80 | ((reg & 7) << 3) | rm);
            if need_sib {
                self.code.push(0x24);
            }
            self.code.extend_from_slice(&disp.to_le_bytes());
        }
    }

    fn push_r64(&mut self, r: u8) {
        if r >= 8 {
            self.code.push(0x41);
        }
        self.code.push(0x50 + (r & 7));
    }

    fn pop_r64(&mut self, r: u8) {
        if r >= 8 {
            self.code.push(0x41);
        }
        self.code.push(0x58 + (r & 7));
    }

    fn ret(&mut self) {
        self.code.push(0xC3);
    }

    fn call_r64(&mut self, r: u8) {
        if r >= 8 {
            self.code.push(0x41);
        }
        self.code.push(0xFF);
        self.modrm_reg(2, r);
    }

    fn mov_r64(&mut self, dst: u8, src: u8) {
        self.rex(true, dst, src);
        self.code.push(0x8B);
        self.modrm_reg(dst, src);
    }

    fn mov_r32(&mut self, dst: u8, src: u8) {
        self.rex(false, dst, src);
        self.code.push(0x8B);
        self.modrm_reg(dst, src);
    }

    fn xor_r32(&mut self, dst: u8, src: u8) {
        self.rex(false, dst, src);
        self.code.push(0x33);
        self.modrm_reg(dst, src);
    }

    fn mov_imm64(&mut self, dst: u8, val: u64) {
        if val == 0 {
            self.xor_r32(dst, dst);
        } else if val <= u32::MAX as u64 {
            if dst >= 8 {
                self.code.push(0x41);
            }
            self.code.push(0xB8 + (dst & 7));
            self.code.extend_from_slice(&(val as u32).to_le_bytes());
        } else {
            self.rex(true, 0, dst);
            self.code.push(0xB8 + (dst & 7));
            self.code.extend_from_slice(&val.to_le_bytes());
        }
    }

    fn load_m64(&mut self, dst: u8, base: u8, disp: i32) {
        self.rex(true, dst, base);
        self.code.push(0x8B);
        self.modrm_mem(dst, base, disp);
    }

    fn store_m64(&mut self, base: u8, disp: i32, src: u8) {
        self.rex(true, src, base);
        self.code.push(0x89);
        self.modrm_mem(src, base, disp);
    }

    fn load_m32_zext(&mut self, dst: u8, base: u8, disp: i32) {
        self.rex(false, dst, base);
        self.code.push(0x8B);
        self.modrm_mem(dst, base, disp);
    }

    fn load_m32_sext64(&mut self, dst: u8, base: u8) {
        self.rex(true, dst, base);
        self.code.push(0x63);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m8_zext(&mut self, dst: u8, base: u8) {
        self.rex(false, dst, base);
        self.emit(&[0x0F, 0xB6]);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m16_zext(&mut self, dst: u8, base: u8) {
        self.rex(false, dst, base);
        self.emit(&[0x0F, 0xB7]);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m8_sext32(&mut self, dst: u8, base: u8) {
        self.rex(false, dst, base);
        self.emit(&[0x0F, 0xBE]);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m16_sext32(&mut self, dst: u8, base: u8) {
        self.rex(false, dst, base);
        self.emit(&[0x0F, 0xBF]);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m8_sext64(&mut self, dst: u8, base: u8) {
        self.rex(true, dst, base);
        self.emit(&[0x0F, 0xBE]);
        self.modrm_mem(dst, base, 0);
    }

    fn load_m16_sext64(&mut self, dst: u8, base: u8) {
        self.rex(true, dst, base);
        self.emit(&[0x0F, 0xBF]);
        self.modrm_mem(dst, base, 0);
    }

    fn store_m32(&mut self, base: u8, src: u8) {
        self.rex(false, src, base);
        self.code.push(0x89);
        self.modrm_mem(src, base, 0);
    }

    fn store_m16(&mut self, base: u8, src: u8) {
        self.code.push(0x66);
        self.rex(false, src, base);
        self.code.push(0x89);
        self.modrm_mem(src, base, 0);
    }

    fn store_m8(&mut self, base: u8, src: u8) {
        self.rex_force(false, src, base);
        self.code.push(0x88);
        self.modrm_mem(src, base, 0);
    }

    fn lea_m64(&mut self, dst: u8, base: u8, disp: i32) {
        self.rex(true, dst, base);
        self.code.push(0x8D);
        self.modrm_mem(dst, base, disp);
    }

    fn lea_rip_placeholder(&mut self, dst: u8) -> (usize, usize) {
        self.rex(true, dst, 0);
        self.code.push(0x8D);
        self.code.push(0x05 | ((dst & 7) << 3));
        let disp_pos = self.pos();
        self.emit(&0i32.to_le_bytes());
        (disp_pos, self.pos())
    }

    fn alu_rr64(&mut self, opcode: u8, dst: u8, src: u8) {
        self.rex(true, dst, src);
        self.code.push(opcode);
        self.modrm_reg(dst, src);
    }

    fn alu_rr32(&mut self, opcode: u8, dst: u8, src: u8) {
        self.rex(false, dst, src);
        self.code.push(opcode);
        self.modrm_reg(dst, src);
    }

    fn test_r64(&mut self, a: u8, b: u8) {
        self.rex(true, a, b);
        self.code.push(0x85);
        self.modrm_reg(a, b);
    }

    fn test_r32(&mut self, a: u8, b: u8) {
        self.rex(false, a, b);
        self.code.push(0x85);
        self.modrm_reg(a, b);
    }

    fn add_imm32_64(&mut self, r: u8, imm: i32) {
        self.rex(true, 0, r);
        if (-128..=127).contains(&imm) {
            self.code.push(0x83);
            self.modrm_reg(0, r);
            self.code.push(imm as i8 as u8);
        } else {
            self.code.push(0x81);
            self.modrm_reg(0, r);
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    fn sub_imm32_64(&mut self, r: u8, imm: i32) {
        self.rex(true, 0, r);
        if (-128..=127).contains(&imm) {
            self.code.push(0x83);
            self.modrm_reg(5, r);
            self.code.push(imm as i8 as u8);
        } else {
            self.code.push(0x81);
            self.modrm_reg(5, r);
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    fn cmp_r32_imm32(&mut self, r: u8, imm: i32) {
        self.rex(false, 0, r);
        if (-128..=127).contains(&imm) {
            self.code.push(0x83);
            self.modrm_reg(7, r);
            self.code.push(imm as i8 as u8);
        } else {
            self.code.push(0x81);
            self.modrm_reg(7, r);
            self.code.extend_from_slice(&imm.to_le_bytes());
        }
    }

    fn cmp_r64_imm8(&mut self, r: u8, imm: i8) {
        self.rex(true, 0, r);
        self.code.push(0x83);
        self.modrm_reg(7, r);
        self.code.push(imm as u8);
    }

    fn cmp_r64_m64(&mut self, r: u8, base: u8, disp: i32) {
        self.rex(true, r, base);
        self.code.push(0x3B);
        self.modrm_mem(r, base, disp);
    }

    fn add_mem64_imm8(&mut self, base: u8, disp: i32, imm: i8) {
        self.rex(true, 0, base);
        self.code.push(0x83);
        self.modrm_mem(0, base, disp);
        self.code.push(imm as u8);
    }

    fn sub_mem64_imm8(&mut self, base: u8, disp: i32, imm: i8) {
        self.rex(true, 0, base);
        self.code.push(0x83);
        self.modrm_mem(5, base, disp);
        self.code.push(imm as u8);
    }

    fn mov_mem64_imm32(&mut self, base: u8, disp: i32, imm: i32) {
        self.rex(true, 0, base);
        self.code.push(0xC7);
        self.modrm_mem(0, base, disp);
        self.code.extend_from_slice(&imm.to_le_bytes());
    }

    fn setcc(&mut self, cc: u8, r: u8) {
        if r >= 4 {
            self.rex_force(false, 0, r);
        }
        self.emit(&[0x0F, 0x90 + cc]);
        self.modrm_reg(0, r);
    }

    fn cmov_r64(&mut self, cc: u8, dst: u8, src: u8) {
        self.rex(true, dst, src);
        self.emit(&[0x0F, 0x40 + cc]);
        self.modrm_reg(dst, src);
    }

    fn cmov_r32(&mut self, cc: u8, dst: u8, src: u8) {
        self.rex(false, dst, src);
        self.emit(&[0x0F, 0x40 + cc]);
        self.modrm_reg(dst, src);
    }

    fn vpush_r64(&mut self, r: u8) {
        self.store_m64(R12, 0, r);
        self.add_imm32_64(R12, 8);
    }

    fn vpop_r64(&mut self, r: u8) {
        self.sub_imm32_64(R12, 8);
        self.load_m64(r, R12, 0);
    }

    fn vpop_r32_zext(&mut self, r: u8) {
        self.sub_imm32_64(R12, 8);
        self.load_m32_zext(r, R12, 0);
    }

    fn check_vstack_push(&mut self, trap_patches: &mut Vec<TrapPatch>) {
        self.cmp_r64_m64(R12, RBX, CTX_VAL_STACK_LIMIT);
        self.jcc_trap(CC_AE, TrapStub::StackOverflow, trap_patches);
    }

    /// Pops `base: u32` into `rax`, checks `base + offset + width <= mem_len`, and computes `rdx = mem_ptr + base + offset`.
    fn emit_mem_addr_check(
        &mut self,
        offset: u32,
        width: u32,
        trap_patches: &mut Vec<TrapPatch>,
    ) {
        self.vpop_r32_zext(RAX);
        if offset != 0 {
            self.mov_imm64(RDX, offset as u64);
            self.alu_rr64(0x03, RAX, RDX); // rax = base_u64 + offset_u64 (no u64 overflow)
        }
        self.lea_m64(RDX, RAX, width as i32); // rdx = addr + width
        self.cmp_r64_m64(RDX, RBX, CTX_MEM_LEN);
        self.jcc_trap(CC_A, TrapStub::MemOob, trap_patches);
        self.load_m64(RDX, RBX, CTX_MEM_PTR);
        self.alu_rr64(0x03, RDX, RAX); // rdx = mem_ptr + addr
    }

    /// Branchless canonical quiet-NaN normalizer for `f32` in `eax`: `(eax & 0x7fffffff) > 0x7f800000 -> 0x7fc00000`.
    fn canon_f32_rax(&mut self) {
        self.mov_r32(RCX, RAX);
        self.emit(&[0x81, 0xE1, 0xFF, 0xFF, 0xFF, 0x7F]); // and ecx, 0x7fffffff
        self.cmp_r32_imm32(RCX, 0x7f80_0000);
        self.mov_imm64(RDX, CANON_F32_NAN as u64);
        self.cmov_r32(CC_A, RAX, RDX);
    }

    /// Branchless canonical quiet-NaN normalizer for `f64` in `rax`: `(rax & 0x7fff_ffff_ffff_ffff) > 0x7ff0_0000_0000_0000 -> CANON_F64_NAN`.
    fn canon_f64_rax(&mut self) {
        self.mov_r64(RCX, RAX);
        self.mov_imm64(RDX, 0x7fff_ffff_ffff_ffff);
        self.alu_rr64(0x23, RCX, RDX);
        self.mov_imm64(RDX, 0x7ff0_0000_0000_0000);
        self.alu_rr64(0x3B, RCX, RDX); // cmp rcx, rdx
        self.mov_imm64(RDX, CANON_F64_NAN);
        self.cmov_r64(CC_A, RAX, RDX);
    }

    /// Emits IEEE-754 `ucomiss`/`ucomisd` comparison (`xmm0` = a, `xmm1` = b) leaving `0` or `1` in `rax`.
    fn emit_sse_fcmp(&mut self, is_f64: bool, op: u8) {
        let swap = matches!(op, ir::F32_LT | ir::F32_LE | ir::F64_LT | ir::F64_LE);
        self.xor_r32(RAX, RAX);
        self.xor_r32(RCX, RCX);
        if is_f64 {
            self.code.push(0x66);
        }
        self.emit(&[0x0F, 0x2E, if swap { 0xC8 } else { 0xC1 }]); // ucomis* (xmm1,xmm0) or (xmm0,xmm1)
        match op {
            ir::F32_EQ | ir::F64_EQ => {
                self.setcc(CC_E, RAX);
                self.setcc(CC_NP, RCX);
                self.alu_rr32(0x23, RAX, RCX); // ZF=1 && PF=0
            }
            ir::F32_NE | ir::F64_NE => {
                self.setcc(CC_NE, RAX);
                self.setcc(CC_P, RCX);
                self.alu_rr32(0x0B, RAX, RCX); // ZF=0 || PF=1
            }
            ir::F32_GT | ir::F64_GT | ir::F32_LT | ir::F64_LT => {
                self.setcc(CC_A, RAX); // CF=0 && ZF=0 (false on unordered NaN!)
            }
            ir::F32_GE | ir::F64_GE | ir::F32_LE | ir::F64_LE => {
                self.setcc(CC_AE, RAX); // CF=0 (false on unordered NaN!)
            }
            _ => unreachable!(),
        }
    }

    /// Baseline x86-64-v1 64-bit SWAR popcnt on `rax` (requires no `CPUID.POPCNT`).
    fn emit_swar_popcnt64(&mut self) {
        // rcx = (rax >> 1) & 0x5555...; rax -= rcx
        self.mov_r64(RCX, RAX);
        self.emit(&[0x48, 0xC1, 0xE9, 1]); // shr rcx, 1
        self.mov_imm64(RDX, 0x5555_5555_5555_5555);
        self.alu_rr64(0x23, RCX, RDX);
        self.alu_rr64(0x2B, RAX, RCX);
        // rax = (rax & 0x3333...) + ((rax >> 2) & 0x3333...)
        self.mov_imm64(RDX, 0x3333_3333_3333_3333);
        self.mov_r64(RCX, RAX);
        self.emit(&[0x48, 0xC1, 0xE9, 2]); // shr rcx, 2
        self.alu_rr64(0x23, RAX, RDX);
        self.alu_rr64(0x23, RCX, RDX);
        self.alu_rr64(0x03, RAX, RCX);
        // rax = (rax + (rax >> 4)) & 0x0f0f...
        self.mov_r64(RCX, RAX);
        self.emit(&[0x48, 0xC1, 0xE9, 4]); // shr rcx, 4
        self.alu_rr64(0x03, RAX, RCX);
        self.mov_imm64(RDX, 0x0f0f_0f0f_0f0f_0f0f);
        self.alu_rr64(0x23, RAX, RDX);
        // rax = (rax * 0x0101...) >> 56
        self.mov_imm64(RDX, 0x0101_0101_0101_0101);
        self.emit(&[0x48, 0x0F, 0xAF, 0xC2]); // imul rax, rdx
        self.emit(&[0x48, 0xC1, 0xE8, 56]); // shr rax, 56
    }

    fn jmp_placeholder(&mut self) -> (usize, usize) {
        self.code.push(0xE9);
        let d = self.pos();
        self.emit(&0i32.to_le_bytes());
        (d, self.pos())
    }

    fn jcc_placeholder(&mut self, cc: u8) -> (usize, usize) {
        self.emit(&[0x0F, 0x80 + cc]);
        let d = self.pos();
        self.emit(&0i32.to_le_bytes());
        (d, self.pos())
    }

    fn jmp_pc(&mut self, target_pc: usize, patches: &mut Vec<PcPatch>) {
        let (disp_pos, next_ip) = self.jmp_placeholder();
        patches.push(PcPatch {
            disp_pos,
            next_ip,
            target_pc,
        });
    }

    fn jcc_pc(&mut self, cc: u8, target_pc: usize, patches: &mut Vec<PcPatch>) {
        let (disp_pos, next_ip) = self.jcc_placeholder(cc);
        patches.push(PcPatch {
            disp_pos,
            next_ip,
            target_pc,
        });
    }

    fn jmp_trap(&mut self, stub: TrapStub, patches: &mut Vec<TrapPatch>) {
        let (disp_pos, next_ip) = self.jmp_placeholder();
        patches.push(TrapPatch {
            disp_pos,
            next_ip,
            stub,
        });
    }

    fn jcc_trap(&mut self, cc: u8, stub: TrapStub, patches: &mut Vec<TrapPatch>) {
        let (disp_pos, next_ip) = self.jcc_placeholder(cc);
        patches.push(TrapPatch {
            disp_pos,
            next_ip,
            stub,
        });
    }

    fn call_callee(&mut self, callee_def_idx: usize, patches: &mut Vec<CallPatch>) {
        self.code.push(0xE8);
        let disp_pos = self.pos();
        self.emit(&0i32.to_le_bytes());
        let next_ip = self.pos();
        patches.push(CallPatch {
            disp_pos,
            next_ip,
            callee_def_idx,
        });
    }

    fn patch_here(&mut self, placeholder: (usize, usize)) -> Result<(), AotError> {
        let target = self.pos();
        self.patch_rel32(placeholder.0, placeholder.1, target)
    }

    fn patch_rel32(
        &mut self,
        disp_pos: usize,
        next_ip: usize,
        target: usize,
    ) -> Result<(), AotError> {
        let diff = (target as isize) - (next_ip as isize);
        let rel32 =
            i32::try_from(diff).map_err(|_| AotError::CodegenLimit("x86_64 rel32 jump overflow"))?;
        self.code[disp_pos..disp_pos + 4].copy_from_slice(&rel32.to_le_bytes());
        Ok(())
    }
}
