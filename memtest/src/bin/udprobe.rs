#![no_std]
#![no_main]
// udprobe: test program of the task's own #UD (000-KRN-0430). UD_ENTRY is refused to a task without a runtime, and on
// aarch64 to every task; then the program's own invalid opcode ends it as a fault, as ever.
use mind::abi::{BootInfo, ERR_INVALID, SYSCALL_UD_ENTRY};
use mind::process::{spawn_with_runtime, Image, Quota};
use mind::sys::{call, Error};

mind::request!(REQUEST_CONSOLE);

fn main(_: &'static BootInfo) {
    mind::about!("udprobe — test program of UD_ENTRY's refusal and of an invalid opcode's fault.\nUsage: udprobe");
    let refused = call(SYSCALL_UD_ENTRY, main as *const () as usize, 0) == ERR_INVALID && call(SYSCALL_UD_ENTRY, 0, 0) == ERR_INVALID;
    mind::println!("[UDPROBE] UD_ENTRY REFUSED={}", refused);
    // SPAWN_RUNTIME: refused as invalid on aarch64 before any right is looked at; elsewhere this task's own rights refuse it.
    let spawned = spawn_with_runtime(b"udprobe", Image::Memory { cap: 0, len: 4096, number: 0 }, &[], 0, Quota::default(), 0, 4096);
    mind::println!("[UDPROBE] SPAWN_RUNTIME {}", match spawned { Err(Error::Invalid) => "INVALID", Err(_) => "REFUSED", Ok(_) => "SPAWNED" });
    mind::time::sleep(200);
    #[cfg(target_arch = "x86_64")]
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}

mind::entry!(main);
