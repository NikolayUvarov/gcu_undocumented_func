#![no_std]
#![no_main]
//! Test-only console program (QEMU `updater` suite, 100005-KRN-0459): writes and closes files one after another in the
//! directory of the file it is started with, until it is ended, so that a restart or a power-off finds it writing. File
//! number n goes to `<n % 16>.bin`: its number and its length as two u32, then (i * 31 + n) % 251 at offset i, from 1 to
//! 40 KiB. The suite reads them on the host. It writes nothing if `vfs_server` lets it close the volumes to changes
//! (`settle`), which is init's alone. Never packaged into the normal OS.
use core::fmt::Write;
use mind::abi::{BootInfo, SLOT_FILE};
use mind::fs::{self, Error, File, CHUNK};
use mind::idl::vfs;
use mind::ipc::Endpoint;

mind::request!(REQUEST_CONSOLE | REQUEST_FILE);

static mut BUFFER: [u8; CHUNK] = [0; CHUNK];

struct Path { bytes: [u8; 128], len: usize }
impl Write for Path {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.len + text.len();
        self.bytes.get_mut(self.len..end).ok_or(core::fmt::Error)?.copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

fn file(dir: &str, n: u32, buffer: &mut [u8; CHUNK]) -> Result<(), Error> {
    let mut path = Path { bytes: [0; 128], len: 0 };
    let _ = write!(path, "{}/{}.bin", dir, n % 16);
    let length = 1024 + (n as usize * 7919) % (39 << 10);
    let mut out = File::create(core::str::from_utf8(&path.bytes[..path.len]).unwrap_or(""))?;
    let mut at = 0;
    while at < length {
        let piece = (length - at).min(CHUNK);
        for (i, byte) in buffer[..piece].iter_mut().enumerate() { *byte = (((at + i) * 31 + n as usize) % 251) as u8; }
        if at == 0 { buffer[..4].copy_from_slice(&n.to_le_bytes()); buffer[4..8].copy_from_slice(&(length as u32).to_le_bytes()); }
        out.write(&buffer[..piece])?;
        at += piece;
    }
    Ok(())
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let Some((dir, _)) = mind::process::args_str().trim().rsplit_once('/') else { mind::println!("USAGE: WRITES <A FILE IN THE DIRECTORY TO WRITE IN>"); mind::process::exit_with(2) };
    fs::use_scope(Endpoint(SLOT_FILE), dir);
    if !matches!(vfs::settle(Endpoint(SLOT_FILE)), Ok(Err(vfs::Error::Denied))) { mind::println!("WRITES: SETTLE NOT REFUSED"); mind::process::exit_with(3) }
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(BUFFER) };
    mind::println!("WRITES: STARTED IN {}", dir);
    for n in 0u32.. {
        if let Err(error) = file(dir, n, buffer) { mind::println!("WRITES: FILE {}: {:?}", n, error); mind::process::exit_with(1) }
        if n == 31 { mind::println!("WRITES: 32 FILES CLOSED"); }
    }
}
