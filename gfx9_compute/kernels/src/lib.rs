//! The first kernels of the Ryzen's GPU (178-DRV-0128, phase 1): a vector sum and an f32 matrix product, each element
//! in the CPU's order of operations (a multiply, then an add; no fused multiply-add), so that phase 2 compares the
//! GPU's results with the CPU's bit for bit. Raw pointers only: no slice, no bounds check, no panic path on the GPU.
//! The workgroup shapes are fixed here and in gfx9_compute's host cases (VADD_GROUP, MATMUL_GROUP).
#![no_std]
#![feature(abi_gpu_kernel, stdarch_amdgpu)]

use core::arch::amdgpu::{workgroup_id_x, workgroup_id_y, workitem_id_x, workitem_id_y};

/// Threads in a workgroup: 64 for `vadd` (one wave), 8 x 8 for `matmul`.
pub const VADD_GROUP: u32 = 64;
pub const MATMUL_GROUP: u32 = 8;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }

/// c[i] = a[i] + b[i] for i < n.
#[unsafe(no_mangle)]
pub unsafe extern "gpu-kernel" fn vadd(a: *const f32, b: *const f32, c: *mut f32, n: u32) {
    let i = workgroup_id_x() * VADD_GROUP + workitem_id_x();
    if i < n {
        let i = i as usize;
        unsafe { *c.add(i) = *a.add(i) + *b.add(i) };
    }
}

/// c (m x n) = a (m x k) times b (k x n), row-major, each sum from j = 0 up.
#[unsafe(no_mangle)]
pub unsafe extern "gpu-kernel" fn matmul(a: *const f32, b: *const f32, c: *mut f32, m: u32, n: u32, k: u32) {
    let row = workgroup_id_y() * MATMUL_GROUP + workitem_id_y();
    let col = workgroup_id_x() * MATMUL_GROUP + workitem_id_x();
    if row >= m || col >= n { return; }
    let mut sum = 0.0f32;
    let mut j = 0;
    while j < k {
        let product = unsafe { *a.add((row * k + j) as usize) * *b.add((j * n + col) as usize) };
        sum += product;
        j += 1;
    }
    unsafe { *c.add((row * n + col) as usize) = sum };
}
