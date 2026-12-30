//! linuxrt (000-LNK-0064): a static-pie Linux x86_64 program (Rattle's) in its own MIND task. The kernel loads this
//! runtime beside the program (SPAWN_RUNTIME) and sends the program's `syscall`, an invalid opcode under MIND, here
//! (UD_ENTRY, 000-KRN-0430); each call is translated into native calls and the program resumed. The kernel knows no Linux.
#![no_std]
#![no_main]
mind::entry!(main);

#[cfg(not(target_arch = "x86_64"))]
fn main(_: &'static mind::abi::BootInfo) {
    about();
    mind::println!("LINUXRT: LINUX PROGRAMS RUN ON X86-64 ONLY");
    mind::process::exit_with(1)
}

#[cfg(target_arch = "x86_64")]
mod linux;
#[cfg(target_arch = "x86_64")]
use linux::main;

// What `linuxrt --help` says.
fn about() {
    mind::about!("linuxrt — the runtime that runs a static-pie Linux x86-64 program in its own task, its calls translated there.\nUsage: linux [--caps] <program> [arguments] (the shell's command; run alone it says so and ends)");
}
