//! `std::process` (`exit`, `abort`, `id`, and honest `Unsupported` on `Command::spawn` until `KRN` lands
//! package-scoped helper spawning, MC-12.3; 650-DEV-0004).

use alloc::string::String;
use alloc::vec::Vec;
use crate::io::{self, Error};
use crate::pal;

pub fn exit(code: i32) -> ! {
    unsafe { pal::exit(code) }
}

pub fn abort() -> ! {
    unsafe { pal::abort() }
}

pub fn id() -> u32 {
    unsafe { pal::getpid() as u32 }
}

pub struct Child;

pub struct Command {
    program: String,
    args: Vec<String>,
}

impl Command {
    pub fn new(program: &str) -> Self {
        Self { program: String::from(program), args: Vec::new() }
    }

    pub fn arg(&mut self, arg: &str) -> &mut Self {
        self.args.push(String::from(arg));
        self
    }

    pub fn get_program(&self) -> &str {
        &self.program
    }

    pub fn get_args(&self) -> &[String] {
        &self.args
    }

    /// Fails explicitly with `ENOSYS` (`ErrorKind::Unsupported`) until `KRN` lands package-scoped helper spawning
    /// (MC-12.3).
    pub fn spawn(&mut self) -> io::Result<Child> {
        Err(Error::from_raw_os_error(pal::ENOSYS))
    }
}
