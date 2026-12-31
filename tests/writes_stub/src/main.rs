#![no_std]
#![no_main]
//! Test-only console program (QEMU `updater` suite, 100005-KRN-0459): writes and closes files one after another in the
//! directory of the file it is started with, until it is ended, so that a restart or a power-off finds it writing. File
//! number n goes to `<n % 16>.bin`: its number and its length as two u32, then (i * 31 + n) % 251 at offset i, from 1 to
//! 40 KiB. The suite reads them on the host. It writes nothing if `vfs_server` lets it close the volumes to changes
//! (`settle`), which is init's alone. Started with a file named `check.bin` it also reads back the file it wrote eight files before,
//! after each, and writes one more file over in place (500-ASR-0004: the disk's driver is killed meanwhile); it ends at the
//! first byte that is not its own.
//! Never packaged into the normal OS.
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

/// File `n`, read back: the length and every byte as `file` wrote them. Err: the offset of the first that is not.
fn check(dir: &str, n: u32, buffer: &mut [u8; CHUNK]) -> Result<Result<(), usize>, Error> {
    let mut path = Path { bytes: [0; 128], len: 0 };
    let _ = write!(path, "{}/{}.bin", dir, n % 16);
    let length = 1024 + (n as usize * 7919) % (39 << 10);
    let mut input = File::open(core::str::from_utf8(&path.bytes[..path.len]).unwrap_or(""))?;
    let mut at = 0;
    loop {
        let got = input.read(buffer)?;
        if got == 0 { return Ok(if at == length { Ok(()) } else { Err(at) }); }
        for (i, &byte) in buffer[..got].iter().enumerate() {
            let own = match at + i { k @ 0..=3 => n.to_le_bytes()[k], k @ 4..=7 => (length as u32).to_le_bytes()[k - 4], k => ((k * 31 + n as usize) % 251) as u8 };
            if at + i >= length || byte != own { return Ok(Err(at + i)); }
        }
        at += got;
    }
}

const REGIONS: usize = 4;

fn in_place(n: u32, i: usize) -> u8 { ((i * 31 + n as usize * 7) % 251) as u8 }

/// `place.dat` in `dir`, four regions of CHUNK written over in turn: a few bytes of the region are read first, so that
/// vfs_server keeps copies of its sectors, then the whole region is written and read back. Ok(false): not what was written.
fn overwrite(place: &mut File, n: u32, buffer: &mut [u8; CHUNK]) -> Result<bool, Error> {
    let at = n as usize % REGIONS * CHUNK;
    let mut few = [0; 100];
    if n as usize >= REGIONS {
        place.read_at(at + 1, &mut few)?;
        if few.iter().enumerate().any(|(i, &byte)| byte != in_place(n - REGIONS as u32, i + 1)) { return Ok(false); }
    }
    for (i, byte) in buffer.iter_mut().enumerate() { *byte = in_place(n, i); }
    let mut done = 0;
    while done < CHUNK { done += place.write_at(at + done, &buffer[done..])?; }
    buffer.fill(0);
    let mut got = 0;
    while got < CHUNK { match place.read_at(at + got, &mut buffer[got..])? { 0 => return Ok(false), more => got += more } }
    Ok(buffer.iter().enumerate().all(|(i, &byte)| byte == in_place(n, i)))
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let Some((dir, rest)) = mind::process::args_str().trim().rsplit_once('/') else { mind::println!("USAGE: WRITES <A FILE IN THE DIRECTORY TO WRITE IN>"); mind::process::exit_with(2) };
    fs::use_scope(Endpoint(SLOT_FILE), dir);
    if !matches!(vfs::settle(Endpoint(SLOT_FILE)), Ok(Err(vfs::Error::Denied))) { mind::println!("WRITES: SETTLE NOT REFUSED"); mind::process::exit_with(3) }
    let buffer = unsafe { &mut *core::ptr::addr_of_mut!(BUFFER) };
    mind::println!("WRITES: STARTED IN {}", dir);
    let mut place = if rest == "check.bin" {
        let mut path = Path { bytes: [0; 128], len: 0 };
        let _ = write!(path, "{}/place.dat", dir);
        match File::create(core::str::from_utf8(&path.bytes[..path.len]).unwrap_or("")) { Ok(file) => Some(file), Err(error) => { mind::println!("WRITES: NO PLACE.DAT: {:?}", error); mind::process::exit_with(6) } }
    } else { None };
    let mut turn = 0;
    for n in 0u32.. {
        if let Some(place) = place.as_mut() {
            for _ in 0..8 {
                match overwrite(place, turn, buffer) {
                    Ok(true) => turn += 1,
                    Ok(false) => { mind::println!("WRITES: PLACE.DAT, TURN {}, IS NOT ITS OWN", turn); mind::process::exit_with(7) }
                    Err(error) => { mind::println!("WRITES: PLACE.DAT, TURN {}: {:?}", turn, error); mind::process::exit_with(8) }
                }
            }
        }
        if let Err(error) = file(dir, n, buffer) { mind::println!("WRITES: FILE {}: {:?}", n, error); mind::process::exit_with(1) }
        if n == 31 { mind::println!("WRITES: 32 FILES CLOSED"); }
        if rest == "check.bin" && n >= 8 {
            match check(dir, n - 8, buffer) {
                Ok(Ok(())) => {}
                Ok(Err(at)) => { mind::println!("WRITES: FILE {} IS NOT ITS OWN AT BYTE {}", n - 8, at); mind::process::exit_with(4) }
                Err(error) => { mind::println!("WRITES: FILE {} NOT READ BACK: {:?}", n - 8, error); mind::process::exit_with(5) }
            }
        }
    }
}
