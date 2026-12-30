//! `MindVm` pre-decoded 64-bit fast bytecode interpreter, `mind:app@1.0` & `mind:host@1.0` host capability dispatch,
//! and default-deny `LaunchPlan` enforcement (`100%` `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::cap::{
    sanitize_rel_path, CapKind, HostCapTable, VmTrap, ERR_DENIED, ERR_FENCED, ERR_INVALID, ERR_IO,
    ERR_NOT_FOUND, ERR_READ_ONLY, ERR_STATE, ERR_TOO_LARGE,
};
use crate::checkpoint::{self, Mode as NeedMode};
use crate::float::*;
use crate::mapp::{MappError, MappPackage};
use crate::state::{CheckpointSession, StateError};
use crate::ui::{UiCanvas, UiEvent};
use crate::wasm_ir::{
    ir, ComponentProfile, HostImportOp, PredecodedModule, VmError, WASM_PAGE_BYTES,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VmLimits {
    pub fuel_limit: u64,
    pub max_memory_pages: u32,
    pub max_call_depth: u32,
    pub max_operand_stack: usize,
    pub max_handles: u32,
}

impl Default for VmLimits {
    fn default() -> Self {
        Self {
            fuel_limit: 5_000_000,
            max_memory_pages: 64, // 4 MiB default ceiling
            max_call_depth: 128,
            max_operand_stack: 16_384,
            max_handles: 64,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsMountMode {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsMountGrant {
    pub alias: String,
    pub mode: FsMountMode,
}

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub args: Vec<String>,
    pub mounts: Vec<FsMountGrant>,
    pub store_name: Option<String>,
    pub allow_console: bool,
    pub allow_ui: bool,
    pub allow_clock: bool,
    pub deterministic_clock_ns: Option<u64>,
    pub wall_clock_utc_s: u64,
    pub net_allowlist: Vec<(String, u16)>,
    pub initial_ui_events: Vec<UiEvent>,
    pub limits: VmLimits,
}

impl Default for LaunchPlan {
    fn default() -> Self {
        Self {
            args: Vec::new(),
            mounts: Vec::new(),
            store_name: None,
            allow_console: true,
            allow_ui: false,
            allow_clock: true,
            deterministic_clock_ns: Some(1_000_000_000),
            wall_clock_utc_s: 1_797_206_400,
            net_allowlist: Vec::new(),
            initial_ui_events: Vec::new(),
            limits: VmLimits::default(),
        }
    }
}

impl LaunchPlan {
    pub fn held_need_bindings(&self) -> Vec<&str> {
        let mut out = Vec::new();
        if self.allow_console {
            out.push("console");
        }
        if self.allow_ui {
            out.push("ui");
        }
        if self.allow_clock {
            out.push("clock");
        }
        if self.store_name.is_some() {
            out.push("store");
        }
        if !self.net_allowlist.is_empty() {
            out.push("net");
        }
        for m in &self.mounts {
            out.push(m.alias.as_str());
        }
        out
    }
}

pub trait HostFsBackend {
    fn read_file(&mut self, mount_idx: usize, rel_path: &str) -> Result<Vec<u8>, i32>;
    fn write_file(&mut self, mount_idx: usize, rel_path: &str, data: &[u8]) -> Result<(), i32>;
    fn list_dir(&mut self, mount_idx: usize, rel_path: &str) -> Result<String, i32>;
}

pub trait HostNetBackend {
    fn connect(&mut self, host: &str, port: u16) -> Result<u32, i32>;
    fn send(&mut self, conn_id: u32, data: &[u8]) -> Result<usize, i32>;
    fn recv(&mut self, conn_id: u32, out: &mut [u8]) -> Result<usize, i32>;
}

/// Default-deny network backend (zero sockets).
#[derive(Default)]
pub struct NullNetBackend;

impl HostNetBackend for NullNetBackend {
    fn connect(&mut self, _host: &str, _port: u16) -> Result<u32, i32> {
        Err(ERR_DENIED)
    }
    fn send(&mut self, _conn_id: u32, _data: &[u8]) -> Result<usize, i32> {
        Err(ERR_DENIED)
    }
    fn recv(&mut self, _conn_id: u32, _out: &mut [u8]) -> Result<usize, i32> {
        Err(ERR_DENIED)
    }
}

/// In-memory virtual filesystem mounts for deterministic self-tests and embedded checks.
#[derive(Clone, Debug, Default)]
pub struct MemFsBackend {
    pub dirs: Vec<Vec<(String, Vec<u8>)>>,
}

impl MemFsBackend {
    pub fn new(num_mounts: usize) -> Self {
        Self {
            dirs: vec![Vec::new(); num_mounts],
        }
    }

    pub fn insert_file(&mut self, mount_idx: usize, path: &str, data: Vec<u8>) {
        if let Some(files) = self.dirs.get_mut(mount_idx) {
            if let Some(existing) = files.iter_mut().find(|(p, _)| p == path) {
                existing.1 = data;
            } else {
                files.push((path.to_string(), data));
            }
        }
    }

    pub fn get_file(&self, mount_idx: usize, path: &str) -> Option<&[u8]> {
        self.dirs
            .get(mount_idx)?
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, d)| d.as_slice())
    }
}

impl HostFsBackend for MemFsBackend {
    fn read_file(&mut self, mount_idx: usize, rel_path: &str) -> Result<Vec<u8>, i32> {
        let files = self.dirs.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
        files
            .iter()
            .find(|(p, _)| p == rel_path)
            .map(|(_, d)| d.clone())
            .ok_or(ERR_NOT_FOUND)
    }

    fn write_file(&mut self, mount_idx: usize, rel_path: &str, data: &[u8]) -> Result<(), i32> {
        let files = self.dirs.get_mut(mount_idx).ok_or(ERR_NOT_FOUND)?;
        if let Some(existing) = files.iter_mut().find(|(p, _)| p == rel_path) {
            existing.1 = data.to_vec();
        } else {
            files.push((rel_path.to_string(), data.to_vec()));
        }
        Ok(())
    }

    fn list_dir(&mut self, mount_idx: usize, rel_path: &str) -> Result<String, i32> {
        let files = self.dirs.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
        let prefix = if rel_path.is_empty() {
            String::new()
        } else {
            format!("{}/", rel_path)
        };
        let mut names: Vec<String> = Vec::new();
        for (p, _) in files {
            if let Some(rest) = p.strip_prefix(&prefix) {
                let first = rest.split('/').next().unwrap_or("");
                if !first.is_empty() && !names.iter().any(|n| n == first) {
                    names.push(first.to_string());
                }
            }
        }
        names.sort();
        Ok(names.join("\n"))
    }
}

#[derive(Clone, Debug)]
pub enum LaunchError {
    Mapp(MappError),
    Wasm(VmError),
    State(StateError),
    UnmetRequiredNeed(String),
    Trap(VmTrap),
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::Mapp(e) => write!(f, "{}", e),
            LaunchError::Wasm(e) => write!(f, "{}", e),
            LaunchError::State(e) => write!(f, "{}", e),
            LaunchError::UnmetRequiredNeed(n) => write!(
                f,
                "launch refused: required Need `{}` (mode Refuse) not granted in LaunchPlan (MC-3.1)",
                n
            ),
            LaunchError::Trap(t) => write!(f, "{}", t),
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunOutcome {
    pub exit_code: i32,
    pub return_bits: Option<u64>,
    pub fuel_used: u64,
    pub steps_executed: u64,
    pub memory_pages: u32,
    pub console_output: Vec<u8>,
    pub windows: Vec<UiCanvas>,
    pub committed_epoch: Option<u64>,
    pub audit_refusals: u32,
}

#[derive(Clone, Copy)]
struct CallFrame {
    func_idx: usize, // index in `module.funcs` (0-based defined functions)
    pc: usize,
    local_base: usize,
    stack_base: usize,
}

/// Pre-instantiated VM instance supporting both full `.mapp` turns and warm microbenchmarks.
pub struct VmInstance {
    pub module: PredecodedModule,
    pub memory: Vec<u8>,
    pub memory_pages: u32,
    pub effective_max_pages: u32,
    pub globals: Vec<u64>,
    pub table: Vec<Option<u32>>,
    pub caps: HostCapTable,
    pub root_caps_handle: u64,
    pub windows: Vec<UiCanvas>,
    pub marain_isos: Vec<Option<Vec<u8>>>,
    pub console_output: Vec<u8>,
    pub audit_refusals: u32,
    pub max_call_depth: u32,
    pub max_operand_stack: usize,
}

impl VmInstance {
    pub fn new(module: PredecodedModule, limits: VmLimits) -> Result<Self, LaunchError> {
        let effective_max_pages = match module.memory.max_pages {
            Some(decl_max) => decl_max.min(limits.max_memory_pages),
            None => limits.max_memory_pages,
        };
        if module.memory.min_pages > effective_max_pages {
            return Err(LaunchError::Wasm(VmError::MemoryLimitExceedsCeiling {
                declared: module.memory.min_pages,
                ceiling: effective_max_pages,
            }));
        }
        let init_bytes = (module.memory.min_pages as usize)
            .checked_mul(WASM_PAGE_BYTES)
            .ok_or(LaunchError::Trap(VmTrap::OutOfMemory))?;
        let mut memory = vec![0u8; init_bytes];
        for seg in &module.data {
            let start = seg.offset as usize;
            let end = start + seg.bytes.len();
            if end > memory.len() {
                return Err(LaunchError::Wasm(VmError::DataSegmentOutOfBounds));
            }
            memory[start..end].copy_from_slice(&seg.bytes);
        }

        let mut globals = Vec::with_capacity(module.globals.len());
        for g in &module.globals {
            let v = match g.init_from_global {
                Some(idx) => *globals.get(idx as usize).unwrap_or(&g.init_bits),
                None => g.init_bits,
            };
            globals.push(v);
        }

        let tbl_len = module.table.map_or(0, |t| t.min_elems as usize);
        let mut table = vec![None; tbl_len];
        for el in &module.elems {
            let start = el.offset as usize;
            for (i, &fidx) in el.func_indices.iter().enumerate() {
                table[start + i] = Some(fidx);
            }
        }

        let mut caps = HostCapTable::new(limits.max_handles);
        let root_caps_handle = caps
            .mint(1, CapKind::AppCaps, 0, u64::MAX)
            .map_err(LaunchError::Trap)?;

        Ok(Self {
            module,
            memory,
            memory_pages: 0, // updated right below
            effective_max_pages,
            globals,
            table,
            caps,
            root_caps_handle,
            windows: Vec::new(),
            marain_isos: Vec::new(),
            console_output: Vec::new(),
            audit_refusals: 0,
            max_call_depth: limits.max_call_depth.max(4),
            max_operand_stack: limits.max_operand_stack.max(256),
        })
        .map(|mut inst| {
            inst.memory_pages = inst.module.memory.min_pages;
            inst
        })
    }

    /// Executes an exported function in the fast pre-decoded 64-bit `FastOp` dispatch loop.
    pub fn call_export<FS: HostFsBackend, NET: HostNetBackend, ST: checkpoint::Store>(
        &mut self,
        export_name: &str,
        args: &[u64],
        fuel_budget: u64,
        pkg: Option<&MappPackage>,
        plan: &LaunchPlan,
        fs_backend: &mut FS,
        net_backend: &mut NET,
        mut ckp_ctx: Option<(&mut ST, &mut CheckpointSession)>,
    ) -> Result<(Option<u64>, u64, u64), LaunchError> {
        let wasm_fidx = self
            .module
            .find_export_func(export_name)
            .ok_or_else(|| LaunchError::Wasm(VmError::MissingExport(export_name.to_string())))?
            as usize;
        let num_imports = self.module.imports.len();
        if wasm_fidx < num_imports {
            return Err(LaunchError::Wasm(VmError::InvalidFuncIndex(wasm_fidx as u32)));
        }
        let def_idx = wasm_fidx - num_imports;
        let entry_fn = &self.module.funcs[def_idx];
        if args.len() != entry_fn.num_params as usize {
            return Err(LaunchError::Wasm(VmError::TypeMismatch(
                "entry export parameter arity mismatch",
            )));
        }

        let mut fuel_left = fuel_budget;
        let mut steps = 0u64;
        let mut op_stack: Vec<u64> = Vec::with_capacity(256);
        let mut locals_stack: Vec<u64> = Vec::with_capacity(256);
        let mut frames: Vec<CallFrame> = Vec::with_capacity(32);

        locals_stack.extend_from_slice(args);
        locals_stack.resize(entry_fn.num_locals as usize, 0);

        let mut cur_func = def_idx;
        let mut cur_pc = 0usize;
        let mut cur_local_base = 0usize;
        let mut cur_stack_base = 0usize;

        loop {
            if fuel_left == 0 {
                return Err(LaunchError::Trap(VmTrap::OutOfFuel));
            }
            fuel_left -= 1;
            steps += 1;

            let instr = self.module.funcs[cur_func].ops[cur_pc];
            cur_pc += 1;

            match instr.op {
                ir::UNREACHABLE => return Err(LaunchError::Trap(VmTrap::Unreachable)),
                ir::JUMP_IF_ZERO => {
                    let cond = op_stack.pop().unwrap() as u32;
                    if cond == 0 {
                        cur_pc = instr.imm as usize;
                    }
                }
                ir::BR => {
                    let arity = (instr.aux >> 15) as usize;
                    let target_len = cur_stack_base + ((instr.aux & 0x7fff) as usize);
                    if arity == 1 {
                        let kept = op_stack.pop().unwrap();
                        op_stack.truncate(target_len);
                        op_stack.push(kept);
                    } else {
                        op_stack.truncate(target_len);
                    }
                    cur_pc = instr.imm as usize;
                }
                ir::BR_IF => {
                    let cond = op_stack.pop().unwrap() as u32;
                    if cond != 0 {
                        let arity = (instr.aux >> 15) as usize;
                        let target_len = cur_stack_base + ((instr.aux & 0x7fff) as usize);
                        if arity == 1 {
                            let kept = op_stack.pop().unwrap();
                            op_stack.truncate(target_len);
                            op_stack.push(kept);
                        } else {
                            op_stack.truncate(target_len);
                        }
                        cur_pc = instr.imm as usize;
                    }
                }
                ir::BR_TABLE => {
                    let idx = op_stack.pop().unwrap() as u32 as usize;
                    let bt = &self.module.br_tables[instr.imm as usize];
                    let tgt = bt.targets.get(idx).copied().unwrap_or(bt.default);
                    let target_len = cur_stack_base + (tgt.target_height as usize);
                    if tgt.arity == 1 {
                        let kept = op_stack.pop().unwrap();
                        op_stack.truncate(target_len);
                        op_stack.push(kept);
                    } else {
                        op_stack.truncate(target_len);
                    }
                    cur_pc = tgt.target_pc as usize;
                }
                ir::RETURN => {
                    let ret_val = if instr.flags != 0 {
                        Some(op_stack.pop().unwrap())
                    } else {
                        None
                    };
                    op_stack.truncate(cur_stack_base);
                    locals_stack.truncate(cur_local_base);
                    if let Some(caller) = frames.pop() {
                        if let Some(v) = ret_val {
                            op_stack.push(v);
                        }
                        cur_func = caller.func_idx;
                        cur_pc = caller.pc;
                        cur_local_base = caller.local_base;
                        cur_stack_base = caller.stack_base;
                    } else {
                        let fuel_used = fuel_budget - fuel_left;
                        return Ok((ret_val, fuel_used, steps));
                    }
                }
                ir::CALL => {
                    let fidx = instr.imm as usize;
                    if fidx < num_imports {
                        let host_op = self.module.imports[fidx].host_op;
                        let tidx = self.module.imports[fidx].type_idx as usize;
                        let param_count = self.module.types[tidx].params.len();
                        let arg_start = op_stack.len() - param_count;
                        let mut call_args = [0u64; 8];
                        for (k, &v) in op_stack[arg_start..].iter().enumerate() {
                            call_args[k] = v;
                        }
                        op_stack.truncate(arg_start);
                        let res = self
                            .invoke_host_import(
                                host_op,
                                &call_args[..param_count],
                                &mut fuel_left,
                                pkg,
                                plan,
                                fs_backend,
                                net_backend,
                                ckp_ctx.as_mut().map(|(s, c)| (&mut **s, &mut **c)),
                            )
                            .map_err(LaunchError::Trap)?;
                        if let Some(rv) = res {
                            op_stack.push(rv);
                        }
                    } else {
                        if (frames.len() + 1) as u32 >= self.max_call_depth {
                            return Err(LaunchError::Trap(VmTrap::StackOverflow));
                        }
                        let callee_def = fidx - num_imports;
                        let nparams = self.module.funcs[callee_def].num_params as usize;
                        let nlocals = self.module.funcs[callee_def].num_locals as usize;
                        frames.push(CallFrame {
                            func_idx: cur_func,
                            pc: cur_pc,
                            local_base: cur_local_base,
                            stack_base: cur_stack_base,
                        });
                        let arg_start = op_stack.len() - nparams;
                        let new_local_base = locals_stack.len();
                        locals_stack.extend_from_slice(&op_stack[arg_start..]);
                        op_stack.truncate(arg_start);
                        locals_stack.resize(new_local_base + nlocals, 0);
                        cur_func = callee_def;
                        cur_pc = 0;
                        cur_local_base = new_local_base;
                        cur_stack_base = op_stack.len();
                    }
                }
                ir::CALL_INDIRECT => {
                    let elem_idx = op_stack.pop().unwrap() as u32 as usize;
                    let Some(Some(fidx_u32)) = self.table.get(elem_idx).copied() else {
                        return Err(LaunchError::Trap(VmTrap::TableOutOfBounds));
                    };
                    let fidx = fidx_u32 as usize;
                    let expected_ft = &self.module.types[instr.imm as usize];
                    let actual_tidx = if fidx < num_imports {
                        self.module.imports[fidx].type_idx as usize
                    } else {
                        self.module.funcs[fidx - num_imports].type_idx as usize
                    };
                    if &self.module.types[actual_tidx] != expected_ft {
                        return Err(LaunchError::Trap(VmTrap::IndirectCallTypeMismatch));
                    }
                    if fidx < num_imports {
                        let host_op = self.module.imports[fidx].host_op;
                        let param_count = self.module.types[actual_tidx].params.len();
                        let arg_start = op_stack.len() - param_count;
                        let mut call_args = [0u64; 8];
                        for (k, &v) in op_stack[arg_start..].iter().enumerate() {
                            call_args[k] = v;
                        }
                        op_stack.truncate(arg_start);
                        let res = self
                            .invoke_host_import(
                                host_op,
                                &call_args[..param_count],
                                &mut fuel_left,
                                pkg,
                                plan,
                                fs_backend,
                                net_backend,
                                ckp_ctx.as_mut().map(|(s, c)| (&mut **s, &mut **c)),
                            )
                            .map_err(LaunchError::Trap)?;
                        if let Some(rv) = res {
                            op_stack.push(rv);
                        }
                    } else {
                        if (frames.len() + 1) as u32 >= self.max_call_depth {
                            return Err(LaunchError::Trap(VmTrap::StackOverflow));
                        }
                        let callee_def = fidx - num_imports;
                        let nparams = self.module.funcs[callee_def].num_params as usize;
                        let nlocals = self.module.funcs[callee_def].num_locals as usize;
                        frames.push(CallFrame {
                            func_idx: cur_func,
                            pc: cur_pc,
                            local_base: cur_local_base,
                            stack_base: cur_stack_base,
                        });
                        let arg_start = op_stack.len() - nparams;
                        let new_local_base = locals_stack.len();
                        locals_stack.extend_from_slice(&op_stack[arg_start..]);
                        op_stack.truncate(arg_start);
                        locals_stack.resize(new_local_base + nlocals, 0);
                        cur_func = callee_def;
                        cur_pc = 0;
                        cur_local_base = new_local_base;
                        cur_stack_base = op_stack.len();
                    }
                }
                ir::DROP => {
                    op_stack.pop();
                }
                ir::SELECT => {
                    let c = op_stack.pop().unwrap() as u32;
                    let v2 = op_stack.pop().unwrap();
                    let v1 = op_stack.pop().unwrap();
                    op_stack.push(if c != 0 { v1 } else { v2 });
                }
                ir::LOCAL_GET => {
                    if op_stack.len() >= self.max_operand_stack {
                        return Err(LaunchError::Trap(VmTrap::StackOverflow));
                    }
                    op_stack.push(locals_stack[cur_local_base + (instr.imm as usize)]);
                }
                ir::LOCAL_SET => {
                    let v = op_stack.pop().unwrap();
                    locals_stack[cur_local_base + (instr.imm as usize)] = v;
                }
                ir::LOCAL_TEE => {
                    let v = *op_stack.last().unwrap();
                    locals_stack[cur_local_base + (instr.imm as usize)] = v;
                }
                ir::GLOBAL_GET => {
                    if op_stack.len() >= self.max_operand_stack {
                        return Err(LaunchError::Trap(VmTrap::StackOverflow));
                    }
                    op_stack.push(self.globals[instr.imm as usize]);
                }
                ir::GLOBAL_SET => {
                    self.globals[instr.imm as usize] = op_stack.pop().unwrap();
                }
                ir::I32_LOAD => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<4>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u32::from_le_bytes(b) as u64);
                }
                ir::I64_LOAD => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<8>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u64::from_le_bytes(b));
                }
                ir::F32_LOAD => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<4>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u32::from_le_bytes(b) as u64);
                }
                ir::F64_LOAD => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<8>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u64::from_le_bytes(b));
                }
                ir::I32_LOAD8_S => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<1>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push((b[0] as i8 as i32 as u32) as u64);
                }
                ir::I32_LOAD8_U => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<1>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(b[0] as u64);
                }
                ir::I32_LOAD16_S => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<2>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push((i16::from_le_bytes(b) as i32 as u32) as u64);
                }
                ir::I32_LOAD16_U => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<2>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u16::from_le_bytes(b) as u64);
                }
                ir::I64_LOAD8_S => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<1>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push((b[0] as i8 as i64) as u64);
                }
                ir::I64_LOAD8_U => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<1>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(b[0] as u64);
                }
                ir::I64_LOAD16_S => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<2>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push((i16::from_le_bytes(b) as i64) as u64);
                }
                ir::I64_LOAD16_U => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<2>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u16::from_le_bytes(b) as u64);
                }
                ir::I64_LOAD32_S => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<4>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push((i32::from_le_bytes(b) as i64) as u64);
                }
                ir::I64_LOAD32_U => {
                    let base = op_stack.pop().unwrap() as u32;
                    let b = self.mem_read::<4>(base, instr.imm).map_err(LaunchError::Trap)?;
                    op_stack.push(u32::from_le_bytes(b) as u64);
                }
                ir::I32_STORE | ir::F32_STORE => {
                    let v = op_stack.pop().unwrap() as u32;
                    let base = op_stack.pop().unwrap() as u32;
                    self.mem_write(base, instr.imm, &v.to_le_bytes())
                        .map_err(LaunchError::Trap)?;
                }
                ir::I64_STORE | ir::F64_STORE => {
                    let v = op_stack.pop().unwrap();
                    let base = op_stack.pop().unwrap() as u32;
                    self.mem_write(base, instr.imm, &v.to_le_bytes())
                        .map_err(LaunchError::Trap)?;
                }
                ir::I32_STORE8 | ir::I64_STORE8 => {
                    let v = op_stack.pop().unwrap() as u8;
                    let base = op_stack.pop().unwrap() as u32;
                    self.mem_write(base, instr.imm, &[v])
                        .map_err(LaunchError::Trap)?;
                }
                ir::I32_STORE16 | ir::I64_STORE16 => {
                    let v = op_stack.pop().unwrap() as u16;
                    let base = op_stack.pop().unwrap() as u32;
                    self.mem_write(base, instr.imm, &v.to_le_bytes())
                        .map_err(LaunchError::Trap)?;
                }
                ir::I64_STORE32 => {
                    let v = op_stack.pop().unwrap() as u32;
                    let base = op_stack.pop().unwrap() as u32;
                    self.mem_write(base, instr.imm, &v.to_le_bytes())
                        .map_err(LaunchError::Trap)?;
                }
                ir::MEMORY_SIZE => {
                    op_stack.push(self.memory_pages as u64);
                }
                ir::MEMORY_GROW => {
                    let delta = op_stack.pop().unwrap() as u32;
                    let new_pages = self
                        .memory_pages
                        .checked_add(delta)
                        .ok_or(LaunchError::Trap(VmTrap::OutOfMemory))?;
                    if new_pages > self.effective_max_pages {
                        return Err(LaunchError::Trap(VmTrap::OutOfMemory));
                    }
                    let old_pages = self.memory_pages;
                    if delta > 0 {
                        let growth_fuel = (delta as u64) * 64;
                        if fuel_left < growth_fuel {
                            return Err(LaunchError::Trap(VmTrap::OutOfFuel));
                        }
                        fuel_left -= growth_fuel;
                        self.memory
                            .resize((new_pages as usize) * WASM_PAGE_BYTES, 0);
                        self.memory_pages = new_pages;
                    }
                    op_stack.push(old_pages as u64);
                }
                ir::I32_CONST | ir::F32_CONST => {
                    if op_stack.len() >= self.max_operand_stack {
                        return Err(LaunchError::Trap(VmTrap::StackOverflow));
                    }
                    op_stack.push(instr.imm as u64);
                }
                ir::I64_CONST | ir::F64_CONST => {
                    if op_stack.len() >= self.max_operand_stack {
                        return Err(LaunchError::Trap(VmTrap::StackOverflow));
                    }
                    op_stack.push(self.module.const64_pool[instr.imm as usize]);
                }
                ir::MEMORY_COPY => {
                    let n = op_stack.pop().unwrap() as u32 as usize;
                    let src = op_stack.pop().unwrap() as u32 as usize;
                    let dst = op_stack.pop().unwrap() as u32 as usize;
                    let src_end = src.checked_add(n).ok_or(LaunchError::Trap(VmTrap::MemoryOutOfBounds))?;
                    let dst_end = dst.checked_add(n).ok_or(LaunchError::Trap(VmTrap::MemoryOutOfBounds))?;
                    if src_end > self.memory.len() || dst_end > self.memory.len() {
                        return Err(LaunchError::Trap(VmTrap::MemoryOutOfBounds));
                    }
                    let copy_fuel = (n as u64) / 64;
                    if fuel_left < copy_fuel {
                        return Err(LaunchError::Trap(VmTrap::OutOfFuel));
                    }
                    fuel_left -= copy_fuel;
                    self.memory.copy_within(src..src_end, dst);
                }
                ir::MEMORY_FILL => {
                    let n = op_stack.pop().unwrap() as u32 as usize;
                    let val = op_stack.pop().unwrap() as u8;
                    let dst = op_stack.pop().unwrap() as u32 as usize;
                    let dst_end = dst.checked_add(n).ok_or(LaunchError::Trap(VmTrap::MemoryOutOfBounds))?;
                    if dst_end > self.memory.len() {
                        return Err(LaunchError::Trap(VmTrap::MemoryOutOfBounds));
                    }
                    let fill_fuel = (n as u64) / 64;
                    if fuel_left < fill_fuel {
                        return Err(LaunchError::Trap(VmTrap::OutOfFuel));
                    }
                    fuel_left -= fill_fuel;
                    self.memory[dst..dst_end].fill(val);
                }
                other => {
                    exec_alu_op(other, &mut op_stack).map_err(LaunchError::Trap)?;
                }
            }
        }
    }

    fn mem_read<const N: usize>(&self, base: u32, offset: u32) -> Result<[u8; N], VmTrap> {
        let addr = (base as usize)
            .checked_add(offset as usize)
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        let end = addr.checked_add(N).ok_or(VmTrap::MemoryOutOfBounds)?;
        let slice = self.memory.get(addr..end).ok_or(VmTrap::MemoryOutOfBounds)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn mem_write(&mut self, base: u32, offset: u32, bytes: &[u8]) -> Result<(), VmTrap> {
        let addr = (base as usize)
            .checked_add(offset as usize)
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        let end = addr
            .checked_add(bytes.len())
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        let dst = self
            .memory
            .get_mut(addr..end)
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        dst.copy_from_slice(bytes);
        Ok(())
    }

    fn mem_slice(&self, ptr: i32, len: i32) -> Result<&[u8], VmTrap> {
        if ptr < 0 || len < 0 {
            return Err(VmTrap::MemoryOutOfBounds);
        }
        let start = ptr as usize;
        let end = start
            .checked_add(len as usize)
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        self.memory.get(start..end).ok_or(VmTrap::MemoryOutOfBounds)
    }

    fn mem_slice_mut(&mut self, ptr: i32, len: i32) -> Result<&mut [u8], VmTrap> {
        if ptr < 0 || len < 0 {
            return Err(VmTrap::MemoryOutOfBounds);
        }
        let start = ptr as usize;
        let end = start
            .checked_add(len as usize)
            .ok_or(VmTrap::MemoryOutOfBounds)?;
        self.memory
            .get_mut(start..end)
            .ok_or(VmTrap::MemoryOutOfBounds)
    }

    fn mem_str(&self, ptr: i32, len: i32) -> Result<Result<String, i32>, VmTrap> {
        let bytes = self.mem_slice(ptr, len)?;
        Ok(core::str::from_utf8(bytes)
            .map(String::from)
            .map_err(|_| ERR_INVALID))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn invoke_host_import<FS: HostFsBackend, NET: HostNetBackend, ST: checkpoint::Store>(
        &mut self,
        op: HostImportOp,
        args: &[u64],
        fuel_left: &mut u64,
        pkg: Option<&MappPackage>,
        plan: &LaunchPlan,
        fs_backend: &mut FS,
        net_backend: &mut NET,
        ckp_ctx: Option<(&mut ST, &mut CheckpointSession)>,
    ) -> Result<Option<u64>, VmTrap> {
        const HOST_FUEL_COST: u64 = 10;
        if *fuel_left < HOST_FUEL_COST {
            return Err(VmTrap::OutOfFuel);
        }
        *fuel_left -= HOST_FUEL_COST;

        let i32_res = |code: i32| -> Option<u64> { Some((code as u32) as u64) };
        let i64_res = |val: i64| -> Option<u64> { Some(val as u64) };

        match op {
            HostImportOp::CapClose => {
                self.caps.close(args[0], 1)?;
                Ok(i32_res(0))
            }
            HostImportOp::ConsoleLog => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                if !plan.allow_console {
                    self.audit_refusals += 1;
                    return Ok(i32_res(ERR_DENIED));
                }
                let ptr = args[1] as i32;
                let len = args[2] as i32;
                if len > 65_536 {
                    return Ok(i32_res(ERR_TOO_LARGE));
                }
                let data = self.mem_slice(ptr, len)?.to_vec();
                if self.console_output.len() + data.len() > 262_144 {
                    return Ok(i32_res(ERR_TOO_LARGE));
                }
                self.console_output.extend_from_slice(&data);
                Ok(i32_res(data.len() as i32))
            }
            HostImportOp::ConsoleArgCount => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                Ok(i32_res(plan.args.len() as i32))
            }
            HostImportOp::ConsoleArgRead => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                let idx = args[1] as i32;
                let dst_ptr = args[2] as i32;
                let dst_cap = args[3] as i32;
                let Some(arg) = (idx >= 0).then(|| plan.args.get(idx as usize)).flatten() else {
                    return Ok(i32_res(ERR_NOT_FOUND));
                };
                let ab = arg.as_bytes();
                if (ab.len() as i32) > dst_cap {
                    return Ok(i32_res(ERR_TOO_LARGE));
                }
                let dst = self.mem_slice_mut(dst_ptr, ab.len() as i32)?;
                dst.copy_from_slice(ab);
                Ok(i32_res(ab.len() as i32))
            }
            HostImportOp::FsScopeOpen => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                let alias = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i64_res(code as i64)),
                };
                let want_write = (args[3] as i32) != 0;
                let Some((mount_idx, grant)) = plan
                    .mounts
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.alias == alias)
                else {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                };
                if want_write && grant.mode == FsMountMode::ReadOnly {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_READ_ONLY as i64));
                }
                let kind = if want_write {
                    CapKind::FsWriteScope
                } else {
                    CapKind::FsReadScope
                };
                let h = self.caps.mint(1, kind, mount_idx as u32, 10_000)?;
                Ok(Some(h))
            }
            HostImportOp::FsAssetRead => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                let path = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i32_res(code)),
                };
                let dst_ptr = args[3] as i32;
                let dst_cap = args[4] as i32;
                let _ = self.mem_slice(dst_ptr, dst_cap)?;
                let Some(package) = pkg else {
                    return Ok(i32_res(ERR_NOT_FOUND));
                };
                match package.get_asset(&path) {
                    Err(code) => {
                        self.audit_refusals += 1;
                        Ok(i32_res(code))
                    }
                    Ok(None) => Ok(i32_res(ERR_NOT_FOUND)),
                    Ok(Some(data)) => {
                        if (data.len() as i32) > dst_cap {
                            return Ok(i32_res(ERR_TOO_LARGE));
                        }
                        let dst = self.mem_slice_mut(dst_ptr, data.len() as i32)?;
                        dst.copy_from_slice(data);
                        Ok(i32_res(data.len() as i32))
                    }
                }
            }
            HostImportOp::FsReadFile => {
                let (mount_idx, _writable) = self.caps.validate_fs(args[0], 1, 1)?;
                let path = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i32_res(code)),
                };
                let dst_ptr = args[3] as i32;
                let dst_cap = args[4] as i32;
                let _ = self.mem_slice(dst_ptr, dst_cap)?;
                let clean = match sanitize_rel_path(&path, false) {
                    Ok(c) => c,
                    Err(code) => {
                        self.audit_refusals += 1;
                        return Ok(i32_res(code));
                    }
                };
                match fs_backend.read_file(mount_idx as usize, clean) {
                    Err(code) => {
                        if code == ERR_DENIED || code == crate::cap::ERR_PATH_TRAVERSAL {
                            self.audit_refusals += 1;
                        }
                        Ok(i32_res(code))
                    }
                    Ok(data) => {
                        if (data.len() as i32) > dst_cap {
                            return Ok(i32_res(ERR_TOO_LARGE));
                        }
                        let dst = self.mem_slice_mut(dst_ptr, data.len() as i32)?;
                        dst.copy_from_slice(&data);
                        Ok(i32_res(data.len() as i32))
                    }
                }
            }
            HostImportOp::FsWriteFile => {
                let (mount_idx, writable) = self.caps.validate_fs(args[0], 1, 1)?;
                let path = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i32_res(code)),
                };
                let data = self.mem_slice(args[3] as i32, args[4] as i32)?.to_vec();
                if !writable {
                    self.audit_refusals += 1;
                    return Ok(i32_res(ERR_READ_ONLY));
                }
                let clean = match sanitize_rel_path(&path, false) {
                    Ok(c) => c,
                    Err(code) => {
                        self.audit_refusals += 1;
                        return Ok(i32_res(code));
                    }
                };
                match fs_backend.write_file(mount_idx as usize, clean, &data) {
                    Err(code) => {
                        if code == ERR_READ_ONLY
                            || code == ERR_DENIED
                            || code == crate::cap::ERR_PATH_TRAVERSAL
                        {
                            self.audit_refusals += 1;
                        }
                        Ok(i32_res(code))
                    }
                    Ok(()) => Ok(i32_res(data.len() as i32)),
                }
            }
            HostImportOp::FsListDir => {
                let (mount_idx, _writable) = self.caps.validate_fs(args[0], 1, 1)?;
                let path = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i32_res(code)),
                };
                let dst_ptr = args[3] as i32;
                let dst_cap = args[4] as i32;
                let _ = self.mem_slice(dst_ptr, dst_cap)?;
                let clean = match sanitize_rel_path(&path, true) {
                    Ok(c) => c,
                    Err(code) => {
                        self.audit_refusals += 1;
                        return Ok(i32_res(code));
                    }
                };
                match fs_backend.list_dir(mount_idx as usize, clean) {
                    Err(code) => Ok(i32_res(code)),
                    Ok(listing) => {
                        let lb = listing.as_bytes();
                        if (lb.len() as i32) > dst_cap {
                            return Ok(i32_res(ERR_TOO_LARGE));
                        }
                        let dst = self.mem_slice_mut(dst_ptr, lb.len() as i32)?;
                        dst.copy_from_slice(lb);
                        Ok(i32_res(lb.len() as i32))
                    }
                }
            }
            HostImportOp::StoreOpen => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                if plan.store_name.is_none() || ckp_ctx.is_none() {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                }
                let h = self.caps.mint(1, CapKind::StoreCap, 0, 10_000)?;
                Ok(Some(h))
            }
            HostImportOp::StoreLoadState => {
                self.caps.validate(args[0], 1, CapKind::StoreCap, 1)?;
                let dst_ptr = args[1] as i32;
                let dst_cap = args[2] as i32;
                let _ = self.mem_slice(dst_ptr, dst_cap)?;
                let Some((_store, session)) = ckp_ctx else {
                    return Ok(i32_res(ERR_STATE));
                };
                match &session.restored_payload {
                    None => Ok(i32_res(0)),
                    Some(bytes) => {
                        if (bytes.len() as i32) > dst_cap {
                            return Ok(i32_res(ERR_TOO_LARGE));
                        }
                        let dst = self.mem_slice_mut(dst_ptr, bytes.len() as i32)?;
                        dst.copy_from_slice(bytes);
                        Ok(i32_res(bytes.len() as i32))
                    }
                }
            }
            HostImportOp::StoreSaveState => {
                self.caps.validate(args[0], 1, CapKind::StoreCap, 1)?;
                let payload = self.mem_slice(args[1] as i32, args[2] as i32)?.to_vec();
                let (Some(package), Some((store, session))) = (pkg, ckp_ctx) else {
                    return Ok(i32_res(ERR_STATE));
                };
                match session.commit(store, &package.manifest, &payload) {
                    Ok(new_epoch) => Ok(i32_res(new_epoch as i32)),
                    Err(StateError::Fenced) => {
                        self.audit_refusals += 1;
                        Ok(i32_res(ERR_FENCED))
                    }
                    Err(StateError::RawMemoryDumpProhibited) => {
                        self.audit_refusals += 1;
                        Ok(i32_res(ERR_INVALID))
                    }
                    Err(_) => Ok(i32_res(ERR_STATE)),
                }
            }
            HostImportOp::StoreEpoch => {
                self.caps.validate(args[0], 1, CapKind::StoreCap, 0)?;
                let epoch = ckp_ctx.map_or(0, |(_, s)| s.epoch);
                Ok(i64_res(epoch as i64))
            }
            HostImportOp::UiOpenWindow => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                if !plan.allow_ui {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                }
                let title = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i64_res(code as i64)),
                };
                let w = args[3] as i32;
                let h = args[4] as i32;
                if w <= 0 || h <= 0 || self.windows.len() >= 4 {
                    return Ok(i64_res(ERR_INVALID as i64));
                }
                let Some(mut canvas) = UiCanvas::new(title, w as u32, h as u32) else {
                    return Ok(i64_res(ERR_TOO_LARGE as i64));
                };
                for ev in &plan.initial_ui_events {
                    let _ = canvas.push_event(*ev);
                }
                let win_idx = self.windows.len() as u32;
                self.windows.push(canvas);
                let handle = self.caps.mint(1, CapKind::UiWindow, win_idx, 100_000)?;
                Ok(Some(handle))
            }
            HostImportOp::UiClear => {
                let win_idx = self.caps.validate(args[0], 1, CapKind::UiWindow, 1)? as usize;
                self.windows[win_idx].clear(args[1] as u32);
                Ok(i32_res(0))
            }
            HostImportOp::UiFillRect => {
                let win_idx = self.caps.validate(args[0], 1, CapKind::UiWindow, 1)? as usize;
                self.windows[win_idx].fill_rect(
                    args[1] as i32,
                    args[2] as i32,
                    args[3] as i32,
                    args[4] as i32,
                    args[5] as u32,
                );
                Ok(i32_res(0))
            }
            HostImportOp::UiDrawText => {
                let win_idx = self.caps.validate(args[0], 1, CapKind::UiWindow, 1)? as usize;
                let text = match self.mem_str(args[3] as i32, args[4] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i32_res(code)),
                };
                self.windows[win_idx].draw_text(
                    args[1] as i32,
                    args[2] as i32,
                    &text,
                    args[5] as u32,
                );
                Ok(i32_res(0))
            }
            HostImportOp::UiPresent => {
                let win_idx = self.caps.validate(args[0], 1, CapKind::UiWindow, 1)? as usize;
                self.windows[win_idx].present();
                Ok(i32_res(self.windows[win_idx].presents as i32))
            }
            HostImportOp::UiPollEvent => {
                let win_idx = self.caps.validate(args[0], 1, CapKind::UiWindow, 1)? as usize;
                Ok(Some(self.windows[win_idx].poll_event()))
            }
            HostImportOp::NetConnect => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                let host = match self.mem_str(args[1] as i32, args[2] as i32)? {
                    Ok(s) => s,
                    Err(code) => return Ok(i64_res(code as i64)),
                };
                let port = args[3] as i32;
                if !(1..=65535).contains(&port) {
                    return Ok(i64_res(ERR_INVALID as i64));
                }
                let port_u16 = port as u16;
                if !plan
                    .net_allowlist
                    .iter()
                    .any(|(h, p)| h.eq_ignore_ascii_case(&host) && *p == port_u16)
                {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                }
                match net_backend.connect(&host, port_u16) {
                    Err(code) => Ok(i64_res(code as i64)),
                    Ok(conn_id) => {
                        let h = self.caps.mint(1, CapKind::NetFlow, conn_id, 10_000)?;
                        Ok(Some(h))
                    }
                }
            }
            HostImportOp::NetSend => {
                let conn_id = self.caps.validate(args[0], 1, CapKind::NetFlow, 1)?;
                let data = self.mem_slice(args[1] as i32, args[2] as i32)?.to_vec();
                match net_backend.send(conn_id, &data) {
                    Ok(n) => Ok(i32_res(n as i32)),
                    Err(code) => Ok(i32_res(code)),
                }
            }
            HostImportOp::NetRecv => {
                let conn_id = self.caps.validate(args[0], 1, CapKind::NetFlow, 1)?;
                let dst_ptr = args[1] as i32;
                let dst_cap = args[2] as i32;
                if dst_cap < 0 || dst_cap > 65_536 {
                    return Ok(i32_res(ERR_INVALID));
                }
                let mut tmp = vec![0u8; dst_cap as usize];
                match net_backend.recv(conn_id, &mut tmp) {
                    Err(code) => Ok(i32_res(code)),
                    Ok(n) => {
                        let n = n.min(tmp.len());
                        let dst = self.mem_slice_mut(dst_ptr, n as i32)?;
                        dst.copy_from_slice(&tmp[..n]);
                        Ok(i32_res(n as i32))
                    }
                }
            }
            HostImportOp::ClockMonotonicNs => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                if !plan.allow_clock {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                }
                let ns = plan.deterministic_clock_ns.unwrap_or(1_000_000_000);
                Ok(i64_res(ns as i64))
            }
            HostImportOp::ClockWallUtcS => {
                self.caps.validate(args[0], 1, CapKind::AppCaps, 0)?;
                if !plan.allow_clock {
                    self.audit_refusals += 1;
                    return Ok(i64_res(ERR_DENIED as i64));
                }
                Ok(i64_res(plan.wall_clock_utc_s as i64))
            }
            // `mind:host@1.0` (`core-det` 1.0 Marain M3 compatibility)
            HostImportOp::MarainChargeFuel => {
                let cost = args[0];
                if *fuel_left < cost {
                    return Err(VmTrap::OutOfFuel);
                }
                *fuel_left -= cost;
                Ok(None)
            }
            HostImportOp::MarainTrapCode => {
                let _code = args[0] as u32;
                let msg = self
                    .mem_str(args[1] as i32, args[2] as i32)?
                    .unwrap_or_else(|_| "MarainTrap".to_string());
                Err(VmTrap::GuestTrap(msg))
            }
            HostImportOp::MarainIsoNew => {
                // Capture canonical ABI bytes or raw guest word inside affine host Iso slot.
                let val_word = args[0];
                let slot_idx = self.marain_isos.len() as u32;
                self.marain_isos
                    .push(Some(val_word.to_le_bytes().to_vec()));
                let h = self.caps.mint(1, CapKind::MarainIso, slot_idx, 1)?;
                Ok(Some(h))
            }
            HostImportOp::MarainIsoRead => {
                let idx = self.caps.validate(args[0], 1, CapKind::MarainIso, 0)? as usize;
                let bytes = self
                    .marain_isos
                    .get(idx)
                    .and_then(|o| o.as_ref())
                    .ok_or(VmTrap::StaleGeneration)?;
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&bytes[..8]);
                Ok(Some(u64::from_le_bytes(arr)))
            }
            HostImportOp::MarainIsoInto => {
                let idx = self.caps.validate(args[0], 1, CapKind::MarainIso, 0)? as usize;
                self.caps.close(args[0], 1)?;
                let bytes = self
                    .marain_isos
                    .get_mut(idx)
                    .and_then(|o| o.take())
                    .ok_or(VmTrap::StaleGeneration)?;
                let mut arr = [0u8; 8];
                arr.copy_from_slice(&bytes[..8]);
                Ok(Some(u64::from_le_bytes(arr)))
            }
            HostImportOp::MarainIsoDrop => {
                let idx = self.caps.validate(args[0], 1, CapKind::MarainIso, 0)? as usize;
                self.caps.close(args[0], 1)?;
                if let Some(slot) = self.marain_isos.get_mut(idx) {
                    *slot = None;
                }
                Ok(None)
            }
            HostImportOp::MarainCapInvoke => {
                self.audit_refusals += 1;
                Ok(i64_res(ERR_IO as i64))
            }
            HostImportOp::MarainPerformEffect => Err(VmTrap::GuestTrap(
                "unhandled Marain effect".to_string(),
            )),
            HostImportOp::MarainPushHandler | HostImportOp::MarainPopHandler => Ok(None),
        }
    }
}

/// Validates, pre-decodes, checks `LaunchPlan` needs, restores any `MIND-CKP` v4 checkpoint,
/// and executes a `.mapp` v1 package end-to-end.
pub fn execute_mapp_package<FS: HostFsBackend, NET: HostNetBackend, ST: checkpoint::Store>(
    mapp_bytes: &[u8],
    expected_pubkey: Option<&[u8; 32]>,
    plan: &LaunchPlan,
    fs_backend: &mut FS,
    net_backend: &mut NET,
    mut store: Option<&mut ST>,
) -> Result<RunOutcome, LaunchError> {
    let pkg = MappPackage::parse_and_verify(mapp_bytes, expected_pubkey).map_err(LaunchError::Mapp)?;

    // Check required Needs (`Mode::Refuse` fails closed if ungranted; `Mode::Degrade` continues with runtime refusal).
    let held = plan.held_need_bindings();
    for need in &pkg.manifest.required_needs {
        if need.mode == NeedMode::Refuse && !held.iter().any(|h| *h == need.binding.as_str()) {
            return Err(LaunchError::UnmetRequiredNeed(need.binding.clone()));
        }
    }

    let effective_pages = pkg.manifest.max_memory_pages.min(plan.limits.max_memory_pages);
    let effective_fuel = pkg.manifest.fuel_limit.min(plan.limits.fuel_limit);
    let mut effective_limits = plan.limits;
    effective_limits.max_memory_pages = effective_pages;
    effective_limits.fuel_limit = effective_fuel;

    // Validate EVERY component in Section 0x02 before executing anything (`RFC 002 §3.3`).
    let mut entry_module: Option<PredecodedModule> = None;
    for comp in &pkg.components {
        let m = PredecodedModule::validate_and_lower(&comp.wasm_bytes, effective_pages)
            .map_err(LaunchError::Wasm)?;
        if comp.name == pkg.manifest.entry_component {
            entry_module = Some(m);
        }
    }
    let module = entry_module.ok_or_else(|| {
        LaunchError::Mapp(MappError::MissingEntryComponent(
            pkg.manifest.entry_component.clone(),
        ))
    })?;

    // Open `MIND-CKP` v4 checkpoint session if `--store` and `state_schema` are configured.
    let mut session_opt: Option<CheckpointSession> = None;
    if let (Some(store_name), Some(_schema)) = (&plan.store_name, &pkg.manifest.state_schema) {
        if let Some(st) = store.as_deref_mut() {
            let sess = CheckpointSession::open(st, store_name, &pkg.manifest, &held)
                .map_err(LaunchError::State)?;
            session_opt = Some(sess);
        }
    }

    let profile = module.meta.profile;
    let export_name = pkg.manifest.entry_export.clone();
    let wasm_fidx = module
        .find_export_func(&export_name)
        .ok_or_else(|| LaunchError::Wasm(VmError::MissingExport(export_name.clone())))?
        as usize;
    let num_imports = module.imports.len();
    if wasm_fidx < num_imports {
        return Err(LaunchError::Wasm(VmError::InvalidFuncIndex(wasm_fidx as u32)));
    }
    let param_count = module.funcs[wasm_fidx - num_imports].num_params as usize;

    let mut inst = VmInstance::new(module, effective_limits)?;
    let call_args: Vec<u64> = match (profile, param_count) {
        (_, 0) => Vec::new(),
        (ComponentProfile::CoreDetV1_0, 1) => vec![0u64], // Unit / 0-arg Marain export
        (_, 1) => vec![inst.root_caps_handle],
        _ => {
            return Err(LaunchError::Wasm(VmError::TypeMismatch(
                "entry export must take 0 or 1 parameter (`caps: i64`)",
            )))
        }
    };

    let ckp_pair = match (store, session_opt.as_mut()) {
        (Some(st), Some(sess)) => Some((st, sess)),
        _ => None,
    };

    let (ret_bits, fuel_used, steps_executed) = inst.call_export(
        &export_name,
        &call_args,
        effective_fuel,
        Some(&pkg),
        plan,
        fs_backend,
        net_backend,
        ckp_pair,
    )?;

    let exit_code = ret_bits.map_or(0, |v| v as i32);
    let committed_epoch = session_opt.and_then(|s| (s.sequence > 0).then_some(s.epoch));

    Ok(RunOutcome {
        exit_code,
        return_bits: ret_bits,
        fuel_used,
        steps_executed,
        memory_pages: inst.memory_pages,
        console_output: inst.console_output,
        windows: inst.windows,
        committed_epoch,
        audit_refusals: inst.audit_refusals,
    })
}

// =========================================================================
// Fast ALU / Float / Conversion Dispatch
// =========================================================================

fn exec_alu_op(op: u8, stack: &mut Vec<u64>) -> Result<(), VmTrap> {
    match op {
        ir::I32_EQZ => {
            let a = stack.pop().unwrap() as u32;
            stack.push((a == 0) as u64);
        }
        ir::I32_EQ => bin_i32_cmp(stack, |a, b| a == b),
        ir::I32_NE => bin_i32_cmp(stack, |a, b| a != b),
        ir::I32_LT_S => bin_i32_cmp(stack, |a, b| (a as i32) < (b as i32)),
        ir::I32_LT_U => bin_i32_cmp(stack, |a, b| a < b),
        ir::I32_GT_S => bin_i32_cmp(stack, |a, b| (a as i32) > (b as i32)),
        ir::I32_GT_U => bin_i32_cmp(stack, |a, b| a > b),
        ir::I32_LE_S => bin_i32_cmp(stack, |a, b| (a as i32) <= (b as i32)),
        ir::I32_LE_U => bin_i32_cmp(stack, |a, b| a <= b),
        ir::I32_GE_S => bin_i32_cmp(stack, |a, b| (a as i32) >= (b as i32)),
        ir::I32_GE_U => bin_i32_cmp(stack, |a, b| a >= b),

        ir::I64_EQZ => {
            let a = stack.pop().unwrap();
            stack.push((a == 0) as u64);
        }
        ir::I64_EQ => bin_i64_cmp(stack, |a, b| a == b),
        ir::I64_NE => bin_i64_cmp(stack, |a, b| a != b),
        ir::I64_LT_S => bin_i64_cmp(stack, |a, b| (a as i64) < (b as i64)),
        ir::I64_LT_U => bin_i64_cmp(stack, |a, b| a < b),
        ir::I64_GT_S => bin_i64_cmp(stack, |a, b| (a as i64) > (b as i64)),
        ir::I64_GT_U => bin_i64_cmp(stack, |a, b| a > b),
        ir::I64_LE_S => bin_i64_cmp(stack, |a, b| (a as i64) <= (b as i64)),
        ir::I64_LE_U => bin_i64_cmp(stack, |a, b| a <= b),
        ir::I64_GE_S => bin_i64_cmp(stack, |a, b| (a as i64) >= (b as i64)),
        ir::I64_GE_U => bin_i64_cmp(stack, |a, b| a >= b),

        ir::F32_EQ => bin_f32_cmp(stack, |a, b| a == b),
        ir::F32_NE => bin_f32_cmp(stack, |a, b| a != b),
        ir::F32_LT => bin_f32_cmp(stack, |a, b| a < b),
        ir::F32_GT => bin_f32_cmp(stack, |a, b| a > b),
        ir::F32_LE => bin_f32_cmp(stack, |a, b| a <= b),
        ir::F32_GE => bin_f32_cmp(stack, |a, b| a >= b),

        ir::F64_EQ => bin_f64_cmp(stack, |a, b| a == b),
        ir::F64_NE => bin_f64_cmp(stack, |a, b| a != b),
        ir::F64_LT => bin_f64_cmp(stack, |a, b| a < b),
        ir::F64_GT => bin_f64_cmp(stack, |a, b| a > b),
        ir::F64_LE => bin_f64_cmp(stack, |a, b| a <= b),
        ir::F64_GE => bin_f64_cmp(stack, |a, b| a >= b),

        ir::I32_CLZ => unary_i32(stack, |a| a.leading_zeros()),
        ir::I32_CTZ => unary_i32(stack, |a| a.trailing_zeros()),
        ir::I32_POPCNT => unary_i32(stack, |a| a.count_ones()),
        ir::I32_ADD => bin_i32(stack, |a, b| a.wrapping_add(b)),
        ir::I32_SUB => bin_i32(stack, |a, b| a.wrapping_sub(b)),
        ir::I32_MUL => bin_i32(stack, |a, b| a.wrapping_mul(b)),
        ir::I32_DIV_S => {
            let b = stack.pop().unwrap() as i32;
            let a = stack.pop().unwrap() as i32;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            if a == i32::MIN && b == -1 {
                return Err(VmTrap::IntegerOverflow);
            }
            stack.push((a.wrapping_div(b) as u32) as u64);
        }
        ir::I32_DIV_U => {
            let b = stack.pop().unwrap() as u32;
            let a = stack.pop().unwrap() as u32;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            stack.push((a / b) as u64);
        }
        ir::I32_REM_S => {
            let b = stack.pop().unwrap() as i32;
            let a = stack.pop().unwrap() as i32;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            let r = if a == i32::MIN && b == -1 { 0 } else { a % b };
            stack.push((r as u32) as u64);
        }
        ir::I32_REM_U => {
            let b = stack.pop().unwrap() as u32;
            let a = stack.pop().unwrap() as u32;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            stack.push((a % b) as u64);
        }
        ir::I32_AND => bin_i32(stack, |a, b| a & b),
        ir::I32_OR => bin_i32(stack, |a, b| a | b),
        ir::I32_XOR => bin_i32(stack, |a, b| a ^ b),
        ir::I32_SHL => bin_i32(stack, |a, b| a.wrapping_shl(b)),
        ir::I32_SHR_S => bin_i32(stack, |a, b| ((a as i32).wrapping_shr(b)) as u32),
        ir::I32_SHR_U => bin_i32(stack, |a, b| a.wrapping_shr(b)),
        ir::I32_ROTL => bin_i32(stack, |a, b| a.rotate_left(b)),
        ir::I32_ROTR => bin_i32(stack, |a, b| a.rotate_right(b)),

        ir::I64_CLZ => unary_i64(stack, |a| a.leading_zeros() as u64),
        ir::I64_CTZ => unary_i64(stack, |a| a.trailing_zeros() as u64),
        ir::I64_POPCNT => unary_i64(stack, |a| a.count_ones() as u64),
        ir::I64_ADD => bin_i64(stack, |a, b| a.wrapping_add(b)),
        ir::I64_SUB => bin_i64(stack, |a, b| a.wrapping_sub(b)),
        ir::I64_MUL => bin_i64(stack, |a, b| a.wrapping_mul(b)),
        ir::I64_DIV_S => {
            let b = stack.pop().unwrap() as i64;
            let a = stack.pop().unwrap() as i64;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            if a == i64::MIN && b == -1 {
                return Err(VmTrap::IntegerOverflow);
            }
            stack.push(a.wrapping_div(b) as u64);
        }
        ir::I64_DIV_U => {
            let b = stack.pop().unwrap();
            let a = stack.pop().unwrap();
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            stack.push(a / b);
        }
        ir::I64_REM_S => {
            let b = stack.pop().unwrap() as i64;
            let a = stack.pop().unwrap() as i64;
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            let r = if a == i64::MIN && b == -1 { 0 } else { a % b };
            stack.push(r as u64);
        }
        ir::I64_REM_U => {
            let b = stack.pop().unwrap();
            let a = stack.pop().unwrap();
            if b == 0 {
                return Err(VmTrap::DivisionByZero);
            }
            stack.push(a % b);
        }
        ir::I64_AND => bin_i64(stack, |a, b| a & b),
        ir::I64_OR => bin_i64(stack, |a, b| a | b),
        ir::I64_XOR => bin_i64(stack, |a, b| a ^ b),
        ir::I64_SHL => bin_i64(stack, |a, b| a.wrapping_shl(b as u32)),
        ir::I64_SHR_S => bin_i64(stack, |a, b| ((a as i64).wrapping_shr(b as u32)) as u64),
        ir::I64_SHR_U => bin_i64(stack, |a, b| a.wrapping_shr(b as u32)),
        ir::I64_ROTL => bin_i64(stack, |a, b| a.rotate_left(b as u32)),
        ir::I64_ROTR => bin_i64(stack, |a, b| a.rotate_right(b as u32)),

        ir::F32_ABS => unary_i32(stack, f32_abs),
        ir::F32_NEG => unary_i32(stack, f32_neg),
        ir::F32_CEIL => unary_i32(stack, f32_ceil),
        ir::F32_FLOOR => unary_i32(stack, f32_floor),
        ir::F32_TRUNC => unary_i32(stack, f32_trunc),
        ir::F32_NEAREST => unary_i32(stack, f32_nearest),
        ir::F32_SQRT => unary_i32(stack, f32_sqrt),
        ir::F32_ADD => bin_i32(stack, f32_add),
        ir::F32_SUB => bin_i32(stack, f32_sub),
        ir::F32_MUL => bin_i32(stack, f32_mul),
        ir::F32_DIV => bin_i32(stack, f32_div),
        ir::F32_MIN => bin_i32(stack, f32_min),
        ir::F32_MAX => bin_i32(stack, f32_max),
        ir::F32_COPYSIGN => bin_i32(stack, f32_copysign),

        ir::F64_ABS => unary_i64(stack, f64_abs),
        ir::F64_NEG => unary_i64(stack, f64_neg),
        ir::F64_CEIL => unary_i64(stack, f64_ceil),
        ir::F64_FLOOR => unary_i64(stack, f64_floor),
        ir::F64_TRUNC => unary_i64(stack, f64_trunc),
        ir::F64_NEAREST => unary_i64(stack, f64_nearest),
        ir::F64_SQRT => unary_i64(stack, f64_sqrt),
        ir::F64_ADD => bin_i64(stack, f64_add),
        ir::F64_SUB => bin_i64(stack, f64_sub),
        ir::F64_MUL => bin_i64(stack, f64_mul),
        ir::F64_DIV => bin_i64(stack, f64_div),
        ir::F64_MIN => bin_i64(stack, f64_min),
        ir::F64_MAX => bin_i64(stack, f64_max),
        ir::F64_COPYSIGN => bin_i64(stack, f64_copysign),

        ir::I32_WRAP_I64 => {
            let a = stack.pop().unwrap() as u32;
            stack.push(a as u64);
        }
        ir::I32_TRUNC_F32_S => {
            let a = stack.pop().unwrap() as u32;
            let r = i32_trunc_f32_s(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push((r as u32) as u64);
        }
        ir::I32_TRUNC_F32_U => {
            let a = stack.pop().unwrap() as u32;
            let r = i32_trunc_f32_u(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r as u64);
        }
        ir::I32_TRUNC_F64_S => {
            let a = stack.pop().unwrap();
            let r = i32_trunc_f64_s(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push((r as u32) as u64);
        }
        ir::I32_TRUNC_F64_U => {
            let a = stack.pop().unwrap();
            let r = i32_trunc_f64_u(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r as u64);
        }
        ir::I64_EXTEND_I32_S => {
            let a = stack.pop().unwrap() as u32 as i32 as i64;
            stack.push(a as u64);
        }
        ir::I64_EXTEND_I32_U => {
            let a = stack.pop().unwrap() as u32;
            stack.push(a as u64);
        }
        ir::I64_TRUNC_F32_S => {
            let a = stack.pop().unwrap() as u32;
            let r = i64_trunc_f32_s(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r as u64);
        }
        ir::I64_TRUNC_F32_U => {
            let a = stack.pop().unwrap() as u32;
            let r = i64_trunc_f32_u(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r);
        }
        ir::I64_TRUNC_F64_S => {
            let a = stack.pop().unwrap();
            let r = i64_trunc_f64_s(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r as u64);
        }
        ir::I64_TRUNC_F64_U => {
            let a = stack.pop().unwrap();
            let r = i64_trunc_f64_u(a).ok_or(VmTrap::InvalidConversionToInt)?;
            stack.push(r);
        }
        ir::F32_CONVERT_I32_S => {
            let a = stack.pop().unwrap() as u32 as i32;
            stack.push(canon_f32(a as f32) as u64);
        }
        ir::F32_CONVERT_I32_U => {
            let a = stack.pop().unwrap() as u32;
            stack.push(canon_f32(a as f32) as u64);
        }
        ir::F32_CONVERT_I64_S => {
            let a = stack.pop().unwrap() as i64;
            stack.push(canon_f32(a as f32) as u64);
        }
        ir::F32_CONVERT_I64_U => {
            let a = stack.pop().unwrap();
            stack.push(canon_f32(a as f32) as u64);
        }
        ir::F32_DEMOTE_F64 => {
            let a = stack.pop().unwrap();
            stack.push(canon_f32(f64::from_bits(a) as f32) as u64);
        }
        ir::F64_CONVERT_I32_S => {
            let a = stack.pop().unwrap() as u32 as i32;
            stack.push(canon_f64(a as f64));
        }
        ir::F64_CONVERT_I32_U => {
            let a = stack.pop().unwrap() as u32;
            stack.push(canon_f64(a as f64));
        }
        ir::F64_CONVERT_I64_S => {
            let a = stack.pop().unwrap() as i64;
            stack.push(canon_f64(a as f64));
        }
        ir::F64_CONVERT_I64_U => {
            let a = stack.pop().unwrap();
            stack.push(canon_f64(a as f64));
        }
        ir::F64_PROMOTE_F32 => {
            let a = stack.pop().unwrap() as u32;
            stack.push(canon_f64(f32::from_bits(a) as f64));
        }
        ir::I32_REINTERPRET_F32 => {
            let a = stack.pop().unwrap() as u32;
            stack.push(a as u64);
        }
        ir::I64_REINTERPRET_F64 => {}
        ir::F32_REINTERPRET_I32 => {
            let a = stack.pop().unwrap() as u32;
            stack.push(a as u64);
        }
        ir::F64_REINTERPRET_I64 => {}

        ir::I32_EXTEND8_S => unary_i32(stack, |a| (a as u8 as i8 as i32) as u32),
        ir::I32_EXTEND16_S => unary_i32(stack, |a| (a as u16 as i16 as i32) as u32),
        ir::I64_EXTEND8_S => unary_i64(stack, |a| (a as u8 as i8 as i64) as u64),
        ir::I64_EXTEND16_S => unary_i64(stack, |a| (a as u16 as i16 as i64) as u64),
        ir::I64_EXTEND32_S => unary_i64(stack, |a| (a as u32 as i32 as i64) as u64),

        ir::I32_TRUNC_SAT_F32_S => unary_i32(stack, |a| i32_trunc_sat_f32_s(a) as u32),
        ir::I32_TRUNC_SAT_F32_U => unary_i32(stack, i32_trunc_sat_f32_u),
        ir::I32_TRUNC_SAT_F64_S => {
            let a = stack.pop().unwrap();
            stack.push((i32_trunc_sat_f64_s(a) as u32) as u64);
        }
        ir::I32_TRUNC_SAT_F64_U => {
            let a = stack.pop().unwrap();
            stack.push(i32_trunc_sat_f64_u(a) as u64);
        }
        ir::I64_TRUNC_SAT_F32_S => {
            let a = stack.pop().unwrap() as u32;
            stack.push(i64_trunc_sat_f32_s(a) as u64);
        }
        ir::I64_TRUNC_SAT_F32_U => {
            let a = stack.pop().unwrap() as u32;
            stack.push(i64_trunc_sat_f32_u(a));
        }
        ir::I64_TRUNC_SAT_F64_S => unary_i64(stack, |a| i64_trunc_sat_f64_s(a) as u64),
        ir::I64_TRUNC_SAT_F64_U => unary_i64(stack, i64_trunc_sat_f64_u),
        _ => return Err(VmTrap::Unreachable),
    }
    Ok(())
}

#[inline]
fn unary_i32(stack: &mut Vec<u64>, f: impl FnOnce(u32) -> u32) {
    let a = stack.pop().unwrap() as u32;
    stack.push(f(a) as u64);
}

#[inline]
fn bin_i32(stack: &mut Vec<u64>, f: impl FnOnce(u32, u32) -> u32) {
    let b = stack.pop().unwrap() as u32;
    let a = stack.pop().unwrap() as u32;
    stack.push(f(a, b) as u64);
}

#[inline]
fn bin_i32_cmp(stack: &mut Vec<u64>, f: impl FnOnce(u32, u32) -> bool) {
    let b = stack.pop().unwrap() as u32;
    let a = stack.pop().unwrap() as u32;
    stack.push(f(a, b) as u64);
}

#[inline]
fn unary_i64(stack: &mut Vec<u64>, f: impl FnOnce(u64) -> u64) {
    let a = stack.pop().unwrap();
    stack.push(f(a));
}

#[inline]
fn bin_i64(stack: &mut Vec<u64>, f: impl FnOnce(u64, u64) -> u64) {
    let b = stack.pop().unwrap();
    let a = stack.pop().unwrap();
    stack.push(f(a, b));
}

#[inline]
fn bin_i64_cmp(stack: &mut Vec<u64>, f: impl FnOnce(u64, u64) -> bool) {
    let b = stack.pop().unwrap();
    let a = stack.pop().unwrap();
    stack.push(f(a, b) as u64);
}

#[inline]
fn bin_f32_cmp(stack: &mut Vec<u64>, f: impl FnOnce(f32, f32) -> bool) {
    let b = f32::from_bits(stack.pop().unwrap() as u32);
    let a = f32::from_bits(stack.pop().unwrap() as u32);
    stack.push(f(a, b) as u64);
}

#[inline]
fn bin_f64_cmp(stack: &mut Vec<u64>, f: impl FnOnce(f64, f64) -> bool) {
    let b = f64::from_bits(stack.pop().unwrap());
    let a = f64::from_bits(stack.pop().unwrap());
    stack.push(f(a, b) as u64);
}
