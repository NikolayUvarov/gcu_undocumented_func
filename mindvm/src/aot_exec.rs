//! Minimal audited `W^X` (`RW -> RX`) native AOT executor for MIND Core (`mindvm.elf`, `MC-3.3`, `MC-11.1`).
//! Confines all `unsafe` code outside `#![forbid(unsafe_code)]` `mindvm_core`:
//! 1. Allocates private 4 KiB pages (`PROT_READ | PROT_WRITE`, non-executable) via `mind::mem::Pages::new_small`;
//! 2. Copies SHA-256 verified `.maot` machine-code bytes into the writable mapping;
//! 3. Transitions `[address, address + aligned_len)` strictly `RW -> RX` (`PROT_READ | PROT_EXEC`) via
//!    `SYSCALL_MEM_PROTECT` (`264-KRN-0357`), never requesting `PROT_WRITE | PROT_EXEC` at any instant;
//! 4. Executes the position-independent entry trampoline and unmaps pages in `Drop` (`SYSCALL_FREE`).

use alloc::format;
use alloc::vec;

use mind::abi::{PROT_EXEC, PROT_READ, PROT_WRITE};
use mind::mem::{self, Pages};

use mindvm::aot::{
    aot_fp_binary_eval, aot_fp_convert_eval, aot_fp_unary_eval, trap_from_code, AotArch,
    AotCodeExecutor, AotError, AotExecContext, AotImage, AotLaunchError, AotRuntimeBridge,
    IndirectDispatch, TRAP_HOST_CAPTURED, TRAP_INVALID_CONV, TRAP_NONE, TRAP_STACK_OVERFLOW,
};
use mindvm::cap::VmTrap;
use mindvm::vm::LaunchError;

const PAGE_SIZE: usize = 4096;

#[cfg(target_arch = "x86_64")]
type AotEntryFn = extern "sysv64" fn(*mut AotExecContext, u64, *mut u64, *mut u64) -> u64;
#[cfg(target_arch = "aarch64")]
type AotEntryFn = extern "C" fn(*mut AotExecContext, u64, *mut u64, *mut u64) -> u64;

#[cfg(target_arch = "x86_64")]
macro_rules! aot_cb {
    (fn $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty $body:block) => {
        extern "sysv64" fn $name ( $($arg : $ty),* ) -> $ret $body
    };
}

#[cfg(target_arch = "aarch64")]
macro_rules! aot_cb {
    (fn $name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty $body:block) => {
        extern "C" fn $name ( $($arg : $ty),* ) -> $ret $body
    };
}

struct HostCallState<'a> {
    bridge: &'a mut dyn AotRuntimeBridge,
    val_stack: &'a mut [u64],
    locals_stack: &'a mut [u64],
}

#[inline]
fn record_trap(ctx: &mut AotExecContext, bridge: &mut dyn AotRuntimeBridge, trap: VmTrap) {
    bridge.capture_trap(trap);
    ctx.trap_code = TRAP_HOST_CAPTURED;
}

aot_cb!(fn raw_host_call(ctx_ptr: *mut AotExecContext, import_idx: u64, args_ptr: u64) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let st = unsafe { &mut *(ctx.host_opaque_ptr as *mut HostCallState<'_>) };
    let base = st.val_stack.as_ptr() as u64;
    let idx = ((args_ptr.saturating_sub(base)) / 8) as usize;
    let avail = st.val_stack.len().saturating_sub(idx).min(8);
    let mut call_args = [0u64; 8];
    call_args[..avail].copy_from_slice(&st.val_stack[idx..idx + avail]);
    match st.bridge.host_call(import_idx as usize, &call_args[..avail], &mut ctx.fuel_left) {
        Ok(Some(rv)) => {
            ctx.ret_val = rv;
            0
        }
        Ok(None) => {
            ctx.ret_val = 0;
            0
        }
        Err(trap) => {
            record_trap(ctx, st.bridge, trap);
            1
        }
    }
});

aot_cb!(fn raw_call_indirect(ctx_ptr: *mut AotExecContext, expected_type_idx: u64, elem_idx: u64) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let st = unsafe { &mut *(ctx.host_opaque_ptr as *mut HostCallState<'_>) };
    let vsp_base = st.val_stack.as_ptr() as u64;
    let mut vsp_idx = ((ctx.vsp_sync.saturating_sub(vsp_base)) / 8) as usize;
    match st.bridge.call_indirect_prepare(
        expected_type_idx as u32,
        elem_idx as u32,
        st.val_stack,
        &mut vsp_idx,
        &mut ctx.fuel_left,
    ) {
        Err(trap) => {
            record_trap(ctx, st.bridge, trap);
            0
        }
        Ok(IndirectDispatch::HostHandled) => {
            ctx.vsp_sync = vsp_base + (vsp_idx as u64) * 8;
            1
        }
        Ok(IndirectDispatch::NativeDefFunc {
            code_offset,
            num_params,
            num_locals,
            ..
        }) => {
            if ctx.call_depth + 1 >= ctx.max_call_depth {
                ctx.trap_code = TRAP_STACK_OVERFLOW;
                return 0;
            }
            let lp_base = st.locals_stack.as_ptr() as u64;
            let next_lp_idx = ((ctx.next_lp.saturating_sub(lp_base)) / 8) as usize;
            if next_lp_idx.saturating_add(num_locals) > st.locals_stack.len() || vsp_idx < num_params {
                ctx.trap_code = TRAP_STACK_OVERFLOW;
                return 0;
            }
            let arg_start = vsp_idx - num_params;
            for k in 0..num_params {
                st.locals_stack[next_lp_idx + k] = st.val_stack[arg_start + k];
            }
            st.locals_stack[next_lp_idx + num_params..next_lp_idx + num_locals].fill(0);
            ctx.vsp_sync = vsp_base + (arg_start as u64) * 8;
            ctx.call_depth += 1;
            ctx.code_base_ptr + (code_offset as u64)
        }
    }
});

aot_cb!(fn raw_memory_grow(ctx_ptr: *mut AotExecContext, delta: u64) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let st = unsafe { &mut *(ctx.host_opaque_ptr as *mut HostCallState<'_>) };
    match st.bridge.memory_grow(delta as u32, &mut ctx.fuel_left) {
        Ok(old_pages) => {
            let mem_slice = st.bridge.memory_slice_mut();
            ctx.mem_ptr = mem_slice.as_mut_ptr() as u64;
            ctx.mem_len = mem_slice.len() as u64;
            ctx.mem_pages = st.bridge.memory_pages() as u64;
            old_pages as u64
        }
        Err(trap) => {
            record_trap(ctx, st.bridge, trap);
            u64::MAX
        }
    }
});

aot_cb!(fn raw_memory_copy(ctx_ptr: *mut AotExecContext, dst: u64, src: u64, n: u64) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let st = unsafe { &mut *(ctx.host_opaque_ptr as *mut HostCallState<'_>) };
    match st.bridge.memory_copy(dst as u32, src as u32, n as u32, &mut ctx.fuel_left) {
        Ok(()) => 0,
        Err(trap) => {
            record_trap(ctx, st.bridge, trap);
            1
        }
    }
});

aot_cb!(fn raw_memory_fill(ctx_ptr: *mut AotExecContext, dst: u64, val: u64, n: u64) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let st = unsafe { &mut *(ctx.host_opaque_ptr as *mut HostCallState<'_>) };
    match st.bridge.memory_fill(dst as u32, (val & 0xff) as u8, n as u32, &mut ctx.fuel_left) {
        Ok(()) => 0,
        Err(trap) => {
            record_trap(ctx, st.bridge, trap);
            1
        }
    }
});

aot_cb!(fn raw_fp_unary(op: u64, a: u64) -> u64 {
    aot_fp_unary_eval(op as u8, a)
});

aot_cb!(fn raw_fp_binary(op: u64, a: u64, b: u64) -> u64 {
    aot_fp_binary_eval(op as u8, a, b)
});

aot_cb!(fn raw_fp_convert(ctx_ptr: *mut AotExecContext, op: u64, a: u64) -> u64 {
    match aot_fp_convert_eval(op as u8, a) {
        Ok(v) => v,
        Err(_) => {
            let ctx = unsafe { &mut *ctx_ptr };
            ctx.trap_code = TRAP_INVALID_CONV;
            0
        }
    }
});

pub struct MindOsWxExecutor;

/// Verifies on live MIND Core kernel (`SYSCALL_MEM_PROTECT`, `264-KRN-0357`) that `PROT_WRITE | PROT_EXEC`
/// and `PROT_READ | PROT_WRITE | PROT_EXEC` are deterministically refused with `Error::Rights` (`MC-3.3`).
pub fn verify_mind_os_wx_enforcement() -> Result<(), AotError> {
    let pages = Pages::new_small(PAGE_SIZE)
        .ok_or_else(|| AotError::WxProtectionFailed("Pages::new_small failed".into()))?;
    let addr = pages.address();
    if mem::protect(addr, PAGE_SIZE, PROT_WRITE | PROT_EXEC) != Err(mind::Error::Rights) {
        return Err(AotError::WxProtectionFailed(
            "kernel did not refuse PROT_WRITE | PROT_EXEC".into(),
        ));
    }
    if mem::protect(addr, PAGE_SIZE, PROT_READ | PROT_WRITE | PROT_EXEC) != Err(mind::Error::Rights)
    {
        return Err(AotError::WxProtectionFailed(
            "kernel did not refuse PROT_READ | PROT_WRITE | PROT_EXEC".into(),
        ));
    }
    mem::protect(addr, PAGE_SIZE, PROT_READ | PROT_EXEC)
        .map_err(|e| AotError::WxProtectionFailed(format!("RW -> RX failed: {:?}", e)))?;
    Ok(())
}

impl AotCodeExecutor for MindOsWxExecutor {
    fn execute_image(
        &mut self,
        image: &AotImage,
        def_idx: usize,
        entry_args: &[u64],
        fuel_budget: u64,
        bridge: &mut dyn AotRuntimeBridge,
    ) -> Result<(Option<u64>, u64, u64), AotLaunchError> {
        let native = AotArch::native().ok_or(AotError::UnsupportedHostArch)?;
        if image.arch != native {
            return Err(AotError::ArchMismatch {
                expected: native,
                found: image.arch,
            }
            .into());
        }
        let fn_meta = *image
            .funcs
            .get(def_idx)
            .ok_or(AotError::InvalidMetadata("entry def_idx out of bounds"))?;

        let code_len = image.code_bytes.len();
        let aligned_len = code_len.next_multiple_of(PAGE_SIZE).max(PAGE_SIZE);
        let mut pages = Pages::new_small(aligned_len).ok_or_else(|| {
            AotError::WxProtectionFailed("Pages::new_small allocation failed".into())
        })?;
        // 1. Copy verified code bytes while strictly RW (not executable).
        pages.as_mut_slice()[..code_len].copy_from_slice(&image.code_bytes);
        let code_base = pages.address();
        // 2. Transition strictly RW -> RX (`PROT_READ | PROT_EXEC`); write permission is removed before execution (`MC-3.3`).
        mem::protect(code_base, aligned_len, PROT_READ | PROT_EXEC).map_err(|e| {
            AotError::WxProtectionFailed(format!("SYSCALL_MEM_PROTECT RW -> RX failed: {:?}", e))
        })?;

        let max_stack = bridge.max_operand_stack();
        let max_depth = bridge.max_call_depth() as usize;
        let max_locals = bridge.max_locals_per_func();
        let locals_cap = (max_depth.saturating_add(2))
            .saturating_mul(max_locals.max(16))
            .max(fn_meta.num_locals as usize + 16);

        let mut val_stack = vec![0u64; max_stack + 1024];
        let mut locals_stack = vec![0u64; locals_cap];
        locals_stack[..entry_args.len()].copy_from_slice(entry_args);

        let init_vsp = val_stack.as_mut_ptr();
        let val_stack_limit = (init_vsp as u64) + (max_stack as u64) * 8;
        let init_lp = locals_stack.as_mut_ptr();
        let locals_limit = (init_lp as u64) + (locals_stack.len() as u64) * 8;

        let (mem_ptr, mem_len) = {
            let m = bridge.memory_slice_mut();
            (m.as_mut_ptr() as u64, m.len() as u64)
        };
        let mem_pages = bridge.memory_pages() as u64;
        let globals_ptr = bridge.globals_slice_mut().as_mut_ptr() as u64;

        let mut state = HostCallState {
            bridge,
            val_stack: &mut val_stack,
            locals_stack: &mut locals_stack,
        };

        let mut ctx = AotExecContext {
            mem_ptr,
            mem_len,
            mem_pages,
            globals_ptr,
            code_base_ptr: code_base as u64,
            val_stack_limit,
            locals_limit,
            call_depth: 0,
            max_call_depth: max_depth as u64,
            fuel_left: fuel_budget,
            steps: 0,
            vsp_sync: init_vsp as u64,
            next_lp: init_lp as u64,
            trap_code: TRAP_NONE,
            ret_val: 0,
            fn_host_call: raw_host_call as *const () as usize as u64,
            fn_call_indirect: raw_call_indirect as *const () as usize as u64,
            fn_memory_grow: raw_memory_grow as *const () as usize as u64,
            fn_memory_copy: raw_memory_copy as *const () as usize as u64,
            fn_memory_fill: raw_memory_fill as *const () as usize as u64,
            fn_fp_unary: raw_fp_unary as *const () as usize as u64,
            fn_fp_binary: raw_fp_binary as *const () as usize as u64,
            fn_fp_convert: raw_fp_convert as *const () as usize as u64,
            host_opaque_ptr: (&mut state as *mut HostCallState<'_>) as u64,
        };

        let entry_tramp_addr = code_base + (image.entry_trampoline_offset as usize);
        let target_fn_addr = (code_base + (fn_meta.code_offset as usize)) as u64;
        let entry_fn: AotEntryFn = unsafe { core::mem::transmute(entry_tramp_addr) };
        let status = entry_fn(&mut ctx as *mut AotExecContext, target_fn_addr, init_vsp, init_lp);

        // `pages` drops immediately here (`SYSCALL_FREE`), unmapping the RX buffer cleanly.
        drop(pages);

        if status != 0 || ctx.trap_code != TRAP_NONE {
            let trap = if ctx.trap_code == TRAP_HOST_CAPTURED {
                state
                    .bridge
                    .take_captured_trap()
                    .unwrap_or(VmTrap::Unreachable)
            } else {
                trap_from_code(ctx.trap_code)
            };
            return Err(LaunchError::Trap(trap).into());
        }

        let ret_val = if fn_meta.has_result {
            Some(state.val_stack[0])
        } else {
            None
        };
        let fuel_used = fuel_budget.saturating_sub(ctx.fuel_left);
        Ok((ret_val, fuel_used, ctx.steps))
    }
}
