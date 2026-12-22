// The virt RAM trial asks the running kernel for the size of its frame pool and the number of online CPUs.
#![no_std]
#![no_main]
#[path = "../../common/abi.rs"] mod abi;
use abi::{SyscallMailbox, StatHeader, StatCpu, StatMemory};
use core::{arch::asm, mem::size_of};

unsafe fn call(m: *mut SyscallMailbox, number: usize, a: usize, b: usize, len: usize) {
    m.write_volatile(SyscallMailbox { syscall_num: number, arg1: a, arg2: b, result: 0, msg: [len, 0, 0, 0] });
    asm!("svc #0", options(nostack));
}

fn log(m: *mut SyscallMailbox, message: &[u8]) {
    unsafe { call(m, abi::SYSCALL_LOG, message.as_ptr() as usize, message.len(), 0); }
}

#[repr(C)]
struct Table<T, const N: usize>(StatHeader, [T; N]);

fn stat<T: Default + Copy, const N: usize>(m: *mut SyscallMailbox, class: usize) -> Table<T, N> {
    let mut table = Table(StatHeader::default(), [T::default(); N]);
    unsafe { call(m, abi::SYSCALL_STAT, class, core::ptr::addr_of_mut!(table) as usize, size_of::<Table<T, N>>()); }
    table
}

#[no_mangle]
#[link_section = ".text._start"]
pub extern "C" fn _start(_: &abi::BootInfo, m: *mut SyscallMailbox) -> ! {
    unsafe { call(m, abi::SYSCALL_PLATFORM_CAP, abi::PLATFORM_PRIVILEGE, abi::CAP_KIND_OBSERVE, 0); }
    let mem = stat::<StatMemory, 1>(m, abi::STAT_MEMORY);
    let cpus = stat::<StatCpu, 4>(m, abi::STAT_CPUS);
    if mem.0.count == 1 && mem.1[0].frames == 16 << 20 && mem.1[0].arena == 16 << 20 {
        log(m, b"RAM INIT: FRAME POOL 16 MIB, HEAP 16 MIB\n");
    }
    if cpus.0.count == cpus.0.total && cpus.1.iter().filter(|c| c.online != 0).count() == cpus.0.total as usize {
        match cpus.0.total {
            1 => log(m, b"RAM INIT: ONE CPU ONLINE\n"),
            4 => log(m, b"RAM INIT: FOUR CPUS ONLINE\n"),
            _ => (),
        }
    }
    loop { core::hint::spin_loop() }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop { core::hint::spin_loop() } }
