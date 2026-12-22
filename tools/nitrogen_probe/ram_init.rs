// The virt RAM trial asks the running kernel for the size of its frame pool and the number of online CPUs.
#![no_std]
#![no_main]
#[path = "../../common/abi.rs"] mod abi;
use abi::{SyscallMailbox, StatHeader, StatCpu, StatMemory};
use core::{arch::asm, mem::size_of};

fn log(m: &mut SyscallMailbox, message: &[u8]) {
    m.syscall_num = abi::SYSCALL_LOG;
    m.arg1 = message.as_ptr() as usize;
    m.arg2 = message.len();
    unsafe { asm!("svc #0"); }
}

#[repr(C)]
struct Table<T, const N: usize>(StatHeader, [T; N]);

fn stat<T: Default + Copy, const N: usize>(m: &mut SyscallMailbox, class: usize) -> Table<T, N> {
    let mut table = Table(StatHeader::default(), [T::default(); N]);
    m.syscall_num = abi::SYSCALL_STAT;
    m.arg1 = class;
    m.arg2 = core::ptr::addr_of_mut!(table) as usize;
    m.msg = [size_of::<Table<T, N>>(), 0, 0, 0];
    unsafe { asm!("svc #0"); }
    table
}

#[no_mangle]
#[link_section = ".text._start"]
pub extern "C" fn _start(_: &abi::BootInfo, m: &mut SyscallMailbox) -> ! {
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
