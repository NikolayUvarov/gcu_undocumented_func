//! gfx9_compute (178-DRV-0128, DRV's): compute on the Ryzen's integrated GPU (Cezanne, `1002:1638`, GC 9.3.0, gfx90c),
//! as data and checks that touch no hardware: where its registers are and the windows KRN is asked for (`regs`), the
//! PM4 packets (`pm4`), one MEC queue's MQD and the writes that load it (`queue`), the GC hub's page tables (`vm`),
//! the code objects LLVM's AMDGPU target writes (`code_object`, `msgpack`), one kernel's dispatch (`dispatch`), and
//! the microcode's headers with the PSP's commands that load it (`firmware`). Phase 2 adds the service that drives
//! them on the board; tests/gfx9_compute_host.rs and tests/gfx9_kernels_host.rs check them against models.
#![no_std]
extern crate alloc;

pub mod code_object;
pub mod dispatch;
pub mod firmware;
pub mod msgpack;
pub mod pm4;
pub mod queue;
pub mod regs;
pub mod vm;
