#![no_std]
#![no_main]
use core::fmt::Write;
#[cfg(feature = "usb-installer")]
mod portable;
use core::panic::PanicInfo;
use uefi::prelude::*;
use uefi::proto::console::gop::{GraphicsOutput, ModeInfo, PixelFormat};
use uefi::proto::console::text::{Key, ScanCode};
use uefi::proto::media::file::{File, FileAttribute, FileMode, FileType};
#[cfg(target_arch = "x86_64")]
use uefi::proto::pi::mp::MpServices;
use uefi::table::boot::{AllocateType, BootServices, MemoryType, OpenProtocolAttributes, OpenProtocolParams, SearchType};
use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering::Relaxed};
#[path = "../../common/abi.rs"] mod abi;
use abi::{BootInfo, BootSlot, BootVolume, LaunchRecord, ProgramImage, StatPhys, PHOTO_PAUSE_MAX_S, BOOT_SLOT_A, BOOT_SLOT_B, BOOT_SLOT_ROOT, PIXEL_BGR, PIXEL_BITMASK, PIXEL_RGB, TRIAL_DEADLINE_S, BOOT_SAFE, VOLUME_ELTORITO, VOLUME_GPT, VOLUME_MBR, VOLUME_UNKNOWN}; mod edid; mod elf_reloc; #[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))] mod fetch; mod handoff; mod keychain; mod mark; mod slots; mod verify;
// The key file's format, the updater's and the parser's own (351-UPD-0029).
#[path = "../../libmind/src/release.rs"]
#[allow(dead_code)]
mod release;

const MEMORY_MAP_PAGES: usize = 16; // firmware memory map copied for the kernel (STAT PHYSMAP)

const FILE_BUFFER_PAGES: usize = 1024; // 4 MiB: the largest boot image
const MANIFEST_PAGES: usize = 16; // 64 KiB: the largest boot manifest (350-UPD-0003)
const WATCHDOG_S: usize = 300 + 2 * PHOTO_PAUSE_MAX_S as usize; // the firmware's five minutes, and the two pauses
const WATCHDOG_CODE: u64 = 0x4D49_4E44; // "MIND"; the firmware keeps the codes up to 0xFFFF

// aarch64's line (100000-PRT-0009): a UART the firmware names, the SPCR's PL011 or SBSA UART under ACPI, else the
// console a device tree's `stdout-path` names, a PL011 or a 16550 in memory. None otherwise: no address is written that
// may be RAM or nothing on another board (QEMU `virt`'s PL011 at 0x0900_0000 was written on every board before).
#[cfg(target_arch = "aarch64")]
#[path = "../../common/fdt.rs"] mod fdt;
#[cfg(target_arch = "aarch64")] mod nvme_stop;

// The head of EFI_PCI_IO_PROTOCOL, as far as stopping an NVMe controller uses it (UEFI 2.10, 14.4).
#[cfg(target_arch = "aarch64")]
mod pci_io {
    use core::ffi::c_void;
    use uefi::{proto::unsafe_protocol, Status};
    type Access = unsafe extern "efiapi" fn(*mut PciIo, u32, u8, u64, usize, *mut c_void) -> Status;
    type Config = unsafe extern "efiapi" fn(*mut PciIo, u32, u32, usize, *mut c_void) -> Status;
    type Location = unsafe extern "efiapi" fn(*mut PciIo, *mut usize, *mut usize, *mut usize, *mut usize) -> Status;
    pub const WIDTH_32: u32 = 2;
    #[repr(C)]
    #[unsafe_protocol("4cf5b200-68b8-4ca5-9eec-b23e3f50029a")]
    pub struct PciIo {
        poll_mem: usize, poll_io: usize,
        pub mem_read: Access, pub mem_write: Access,
        io_read: usize, io_write: usize,
        pub pci_read: Config, pci_write: usize,
        copy_mem: usize, map: usize, unmap: usize, allocate_buffer: usize, free_buffer: usize, flush: usize,
        pub location: Location,
    }
}
#[path = "../../common/seed.rs"] #[allow(dead_code)] mod seed;
#[cfg(target_arch = "aarch64")]
mod line {
    use core::ptr::{read_volatile, write_volatile};
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static BASE: AtomicUsize = AtomicUsize::new(0); // 0: no line of the loader's own
    static NS16550: AtomicUsize = AtomicUsize::new(0); // 0: a PL011; else 1 + the shift, the width in bits 8 and up
    pub fn kind() -> &'static str { if BASE.load(Relaxed) == 0 { "NONE" } else if NS16550.load(Relaxed) == 0 { "PL011" } else { "16550" } }
    pub fn base() -> usize { BASE.load(Relaxed) }
    fn set(base: u64, ns16550: Option<(u8, u8)>) {
        if base == 0 || base >= 1 << 40 { return; }
        NS16550.store(ns16550.map_or(0, |(shift, width)| 1 + shift as usize | (width as usize) << 8), Relaxed);
        BASE.store(base as usize, Relaxed);
    }
    // The SPCR's UART (interface type at 36: 3 a PL011, 0x0E the SBSA generic UART; its address in memory space at 40).
    unsafe fn spcr(rsdp: u64) -> Option<u64> {
        if rsdp == 0 || rsdp >= 1 << 40 { return None; }
        let root = core::slice::from_raw_parts(rsdp as *const u8, 36);
        if &root[..8] != b"RSD PTR " || root[15] < 2 { return None; }
        let xsdt = u64::from_le_bytes(root[24..32].try_into().ok()?);
        if xsdt == 0 || xsdt >= 1 << 40 { return None; }
        let len = (u32::from_le_bytes(core::slice::from_raw_parts((xsdt + 4) as *const u8, 4).try_into().ok()?) as usize).min(64 * 1024);
        let list = core::slice::from_raw_parts(xsdt as *const u8, len);
        for at in (36..len.saturating_sub(7)).step_by(8) {
            let table = u64::from_le_bytes(list[at..at + 8].try_into().ok()?);
            if table == 0 || table >= 1 << 40 { continue; }
            let t = core::slice::from_raw_parts(table as *const u8, 52);
            if &t[..4] == b"SPCR" && u32::from_le_bytes(t[4..8].try_into().ok()?) >= 52 && matches!(t[36], 0x03 | 0x0E) && t[40] == 0 {
                return Some(u64::from_le_bytes(t[44..52].try_into().ok()?));
            }
        }
        None
    }
    /// The line from the firmware's tables: ACPI's SPCR first, else the device tree's console.
    pub unsafe fn choose(rsdp: u64, device_tree: u64) {
        if rsdp != 0 { if let Some(base) = spcr(rsdp) { set(base, None); } return; }
        if device_tree == 0 || device_tree >= 1 << 40 { return; }
        let Some(size) = super::fdt::total_size(core::slice::from_raw_parts(device_tree as *const u8, 40)) else { return };
        if size > 1 << 24 { return; }
        let Some(tree) = super::fdt::Tree::open(core::slice::from_raw_parts(device_tree as *const u8, size)) else { return };
        match super::fdt::console(&tree) {
            Some(super::fdt::Uart { base, kind: super::fdt::UartKind::Pl011, .. }) => set(base, None),
            Some(super::fdt::Uart { base, kind: super::fdt::UartKind::Ns16550 { shift, width, .. }, .. }) => set(base, Some((shift, width))),
            None => {}
        }
    }
    pub unsafe fn byte(b: u8) {
        let base = BASE.load(Relaxed);
        if base == 0 { return; }
        match NS16550.load(Relaxed) {
            0 => {
                for _ in 0..100_000 { if read_volatile((base + 0x18) as *const u32) & 0x20 == 0 { break; } }
                write_volatile(base as *mut u32, b as u32);
            }
            n => {
                let (shift, width) = ((n & 0xFF) - 1, n >> 8);
                let lsr = base + (5 << shift);
                let empty = || match width { 4 => read_volatile(lsr as *const u32) as u8, 2 => read_volatile(lsr as *const u16) as u8, _ => read_volatile(lsr as *const u8) } & 0x20 != 0;
                for _ in 0..100_000 { if empty() { break; } }
                match width { 4 => write_volatile(base as *mut u32, b as u32), 2 => write_volatile(base as *mut u16, b as u16), _ => write_volatile(base as *mut u8, b) }
            }
        }
    }
}

// Boot errors go to the serial line (COM1, or on aarch64 the UART the firmware names) and the UEFI console, then the
// machine stops: never a silent hang.
struct Serial;
impl Write for Serial {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for byte in text.bytes() {
            unsafe {
                #[cfg(target_arch = "x86_64")] {
                    for _ in 0..100_000 { let status: u8; core::arch::asm!("in al, dx", out("al") status, in("dx") 0x3FDu16); if status & 0x20 != 0 { break; } }
                    core::arch::asm!("out dx, al", in("al") byte, in("dx") 0x3F8u16);
                }
                #[cfg(target_arch = "aarch64")] line::byte(byte);
            }
        }
        Ok(())
    }
}
// A mode the compositor can draw into: a linear framebuffer with 32-bit pixels.
fn drawable(info: &ModeInfo) -> bool {
    match (info.pixel_format(), info.pixel_bitmask()) {
        (PixelFormat::Rgb | PixelFormat::Bgr, _) => true,
        (PixelFormat::Bitmask, Some(m)) => 32 - (m.red | m.green | m.blue | m.reserved).leading_zeros() > 24,
        _ => false,
    }
}

// The mark EDK2 and Apple's firmware put on the handle of each active console output (gEfiConsoleOutDeviceGuid).
#[repr(C)]
#[uefi::proto::unsafe_protocol("d3b36f2c-d551-11d4-9a46-0090273fc14d")]
struct ConsoleOutDevice { _opaque: u8 }

// A line of the loader's progress on the text console (211-KRN-0016): without COM1 it shows where a boot stops.
// The pause for a photo of the screen (211-PRT-0004), in seconds: the first number in data/pause.txt on the loader's
// own volume, at most PHOTO_PAUSE_MAX_S. No file, or 0, no pause: it slowed every boot once no photo was needed (the
// maintainer, 2026-10-12, 211-KRN-0089).
fn photo_pause_s(services: &BootServices, image: Handle) -> u32 {
    let Some(mut sfs) = own_file_system(services, image) else { return 0 };
    let Ok(mut root) = sfs.open_volume() else { return 0 };
    let mut buffer = [0u8; 64];
    let Ok(text) = read_file(&mut root, "DATA\\", "PAUSE.TXT", &mut buffer) else { return 0 };
    let digits = text.iter().skip_while(|b| b.is_ascii_whitespace()).take_while(|b| b.is_ascii_digit());
    digits.fold(0u32, |n, &d| n.saturating_mul(10).saturating_add((d - b'0') as u32)).min(PHOTO_PAUSE_MAX_S)
}

// link.conf at the loader's own volume's root (800-KRN-0128): whether it is there, and its words joined by one space
// (at most LINK_WORDS_MAX bytes, whole words), for init to start the link to another machine.
fn link_conf(services: &BootServices, image: Handle) -> (u32, [u8; abi::LINK_WORDS_MAX]) {
    let mut words = [0u8; abi::LINK_WORDS_MAX];
    let Some(mut sfs) = own_file_system(services, image) else { return (0, words) };
    let Ok(mut root) = sfs.open_volume() else { return (0, words) };
    let mut buffer = [0u8; 512];
    let Ok(text) = read_file(&mut root, "", "LINK.CONF", &mut buffer) else { return (0, words) };
    let mut used = 0;
    for word in text.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()) {
        let need = word.len() + (used != 0) as usize;
        if used + need > words.len() { break; }
        if used != 0 { words[used] = b' '; used += 1; }
        words[used..used + word.len()].copy_from_slice(word); used += word.len();
    }
    (1, words)
}

// The first screen's mode data/displays.txt asks for on the loader's own volume (100004-KRN-0324): `mode first WxH`.
fn displays_asked(services: &BootServices, image: Handle) -> Option<(usize, usize)> {
    let mut sfs = own_file_system(services, image)?;
    let mut root = sfs.open_volume().ok()?;
    let mut buffer = [0u8; 2048];
    edid::asked(read_file(&mut root, "DATA\\", "DISPLAYS.TXT", &mut buffer).ok()?)
}

// The first screen's modes for the system (100004-KRN-0324): the drawable ones, the one asked for and what was done.
struct Screens { modes: [u32; abi::SCREEN_MODES_MAX], count: u32, asked: u32, choice: u32 }

// How long the loader looks for the safe start's key (173-KRN-0036), after keys already pressed since the firmware
// started; it adds this much to every boot.
const SAFE_KEY_MS: usize = 1000;

// Whether a safe start is asked (173-KRN-0036): Esc or S on the firmware's text input, pressed before or within
// SAFE_KEY_MS. A key held repeats: the keys after it are read and dropped, so that no driver of the system gets them.
fn safe_start(system_table: &mut SystemTable<Boot>) -> bool {
    say(system_table, format_args!("ESC OR S WITHIN {} S: A SAFE START, data/services.txt IGNORED", SAFE_KEY_MS / 1000));
    let safe_key = |key: Key| match key { Key::Special(code) => code == ScanCode::ESCAPE, Key::Printable(c) => matches!(char::from(c), 's' | 'S') };
    let mut asked = false;
    for _ in 0..SAFE_KEY_MS / 50 {
        while let Ok(Some(key)) = system_table.stdin().read_key() { asked |= safe_key(key); }
        if asked { break; }
        system_table.boot_services().stall(50_000);
    }
    if !asked { return false; }
    for _ in 0..4 {
        while let Ok(Some(_)) = system_table.stdin().read_key() {}
        system_table.boot_services().stall(50_000);
    }
    say(system_table, format_args!("SAFE START ASKED: init WILL IGNORE data/services.txt"));
    true
}

fn say(system_table: &SystemTable<Boot>, args: core::fmt::Arguments) {
    let mut console = unsafe { system_table.unsafe_clone() };
    let _ = writeln!(console.stdout(), "MIND CORE BOOT: {}", args);
    // Kept whole for the kernel's log, while it fits (213-KRN-0262).
    let mut line = Said([0; 256], 0);
    let _ = writeln!(line, "MIND CORE BOOT: {}", args);
    let (said, at) = unsafe { (&mut *core::ptr::addr_of_mut!(SAID), SAID_LEN.load(Relaxed)) };
    if at + line.1 <= said.len() { said[at..at + line.1].copy_from_slice(&line.0[..line.1]); SAID_LEN.store(at + line.1, Relaxed); }
}

// What say() showed, for the kernel's log (213-KRN-0262): only the screen had it.
static mut SAID: [u8; abi::LOADER_LINES_MAX] = [0; abi::LOADER_LINES_MAX];
static SAID_LEN: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
struct Said([u8; 256], usize);
impl core::fmt::Write for Said {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let n = text.len().min(self.0.len() - self.1);
        self.0[self.1..self.1 + n].copy_from_slice(&text.as_bytes()[..n]);
        self.1 += n;
        Ok(())
    }
}

// The kept lines in a volatile variable the kernel reads, as boot services end: gone at the next reset.
fn keep_said(system_table: &SystemTable<Boot>) {
    let said: &[u8; abi::LOADER_LINES_MAX] = unsafe { &*core::ptr::addr_of!(SAID) };
    let said = &said[..SAID_LEN.load(Relaxed)];
    let mut name = [0u16; 32];
    let Ok(name) = uefi::CStr16::from_str_with_buf(abi::LOADER_LINES_NAME, &mut name) else { return };
    let vendor = uefi::table::runtime::VariableVendor(uefi::Guid::from_bytes(abi::RUN_MARK_GUID));
    let attributes = uefi::table::runtime::VariableAttributes::BOOTSERVICE_ACCESS | uefi::table::runtime::VariableAttributes::RUNTIME_ACCESS;
    if system_table.runtime_services().set_variable(name, &vendor, attributes, said).is_err() { let _ = writeln!(Serial, "BOOT: THE LOADER'S LINES NOT KEPT FOR THE KERNEL'S LOG\r"); }
}

// A graphics mode and its framebuffer as the progress lines show them.
struct Shown(ModeInfo, u64);
impl core::fmt::Display for Shown {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        let format = match self.0.pixel_format() { PixelFormat::Rgb => "RGB", PixelFormat::Bgr => "BGR", PixelFormat::Bitmask => "BITMASK", PixelFormat::BltOnly => "BLT ONLY" };
        write!(f, "{}x{} STRIDE {} {} FB {:#018X}", self.0.resolution().0, self.0.resolution().1, self.0.stride(), format, self.1)
    }
}

// The screen's GOP, as Linux's EFI stub picks it (find_gop): the first of an active console output with a linear
// framebuffer, else the first with one, else the first. With two GPUs (a MacBook Pro's) or the console splitter's own
// GOP the first one listed may not be the screen's. Opened without taking it from the console: progress keeps showing.
// Sets the monitor's preferred mode from the output's EDID when it is listed with a linear framebuffer (211-PRT-0011);
// else keeps the firmware's mode if it has one, else switches to the largest such mode up to 1920x1200. A mode
// data/displays.txt asks for wins where it is listed drawable (100004-KRN-0324); `screens` says what was listed and done.
fn select_display(system_table: &SystemTable<Boot>, asked: Option<(usize, usize)>, screens: &mut Screens) -> Result<(*mut u32, ModeInfo), &'static str> {
    let services = system_table.boot_services();
    let handles = services.locate_handle_buffer(SearchType::from_proto::<GraphicsOutput>()).map_err(|_| "no graphics output")?;
    let params = |handle| OpenProtocolParams { handle, agent: services.image_handle(), controller: None };
    let open = |handle| unsafe { services.open_protocol::<GraphicsOutput>(params(handle), OpenProtocolAttributes::GetProtocol) };
    say(system_table, format_args!("{} GRAPHICS OUTPUTS", handles.len()));
    let (mut console, mut linear) = (None, None);
    for (index, &handle) in handles.iter().enumerate() {
        let Ok(mut gop) = open(handle) else { say(system_table, format_args!("GOP {}: CANNOT OPEN", index)); continue };
        // A BltOnly mode has no framebuffer; uefi panics on reading it (the console splitter's GOP with two GPUs).
        let info = gop.current_mode_info();
        let fb = if info.pixel_format() == PixelFormat::BltOnly { 0 } else { gop.frame_buffer().as_mut_ptr() as u64 };
        let is_console = services.test_protocol::<ConsoleOutDevice>(params(handle)).is_ok();
        say(system_table, format_args!("GOP {}: {}{}", index, Shown(info, fb), if is_console { " CONSOLE" } else { "" }));
        let usable = info.pixel_format() != PixelFormat::BltOnly && fb != 0;
        if usable && is_console && console.is_none() { console = Some(index); }
        if usable && linear.is_none() { linear = Some(index); }
    }
    let chosen = console.or(linear).unwrap_or(0);
    let handle = *handles.get(chosen).ok_or("no graphics output")?;
    let mut gop = open(handle).map_err(|_| "cannot open graphics output")?;
    let preferred = preferred_mode(system_table, handle, chosen);
    let mut modes = [(0usize, 0usize, false); MODES_MAX];
    let mut count = 0;
    for mode in gop.modes(services).take(MODES_MAX) { let (w, h) = mode.info().resolution(); modes[count] = (w, h, drawable(mode.info())); count += 1; }
    let current = gop.current_mode_info();
    screens.count = edid::listed(&modes[..count], &mut screens.modes) as u32;
    screens.asked = asked.map_or(0, |(w, h)| (w as u32) << 16 | h as u32);
    let choice = edid::choose(&modes[..count], drawable(&current), preferred, asked);
    screens.choice = match (asked, choice) { (None, _) => abi::SCREEN_AUTO, (Some(_), edid::Choice::Asked(_)) => abi::SCREEN_SET, _ => abi::SCREEN_NOT_LISTED };
    if let (Some((w, h)), false) = (asked, matches!(choice, edid::Choice::Asked(_))) {
        say(system_table, format_args!("data/displays.txt ASKS FOR {}x{}: NOT LISTED WITH A LINEAR FRAMEBUFFER, OR LARGER THAN 2880x1800", w, h));
    }
    let (n, why) = match choice {
        edid::Choice::Asked(n) => (n, "THE ONE data/displays.txt ASKS FOR"),
        edid::Choice::Preferred(n) => (n, "THE MONITOR'S PREFERRED"),
        edid::Choice::Largest(n) => (n, "THE FIRMWARE'S HAS NO LINEAR FRAMEBUFFER: THE LARGEST UP TO 1920x1200"),
        edid::Choice::Keep => (usize::MAX, if preferred.is_some() { "THE PREFERRED NOT LISTED WITH A LINEAR FRAMEBUFFER, OR LARGER THAN 2880x1800" } else { "NO PREFERRED MODE" }),
        edid::Choice::Nothing => return Err("no mode with a linear framebuffer (BltOnly)"),
    };
    let (w, h, _) = if n == usize::MAX { (current.resolution().0, current.resolution().1, true) } else { modes[n] };
    if n != usize::MAX && (w, h) != current.resolution() {
        let mode = gop.modes(services).nth(n).ok_or("the chosen mode is gone")?;
        gop.set_mode(&mode).map_err(|_| "cannot set a mode with a linear framebuffer")?;
        say(system_table, format_args!("{} MODES; SET {}x{}: {}", count, w, h, why));
    } else {
        say(system_table, format_args!("{} MODES; KEPT THE FIRMWARE'S {}x{}: {}", count, w, h, why));
    }
    let (fb_ptr, info) = (gop.frame_buffer().as_mut_ptr().cast::<u32>(), gop.current_mode_info());
    say(system_table, format_args!("USING GOP {}: {}", chosen, Shown(info, fb_ptr as u64)));
    Ok((fb_ptr, info))
}

// The modes of one output the loader looks at; a GOP lists a few dozen.
const MODES_MAX: usize = 128;

// The monitor's EDID as the firmware passes it on an output's handle: the active one (what the output uses, possibly
// overridden) or the discovered one (read from the monitor), UEFI 2.x section 12.9.
#[repr(C)]
#[uefi::proto::unsafe_protocol("bd8c1056-9f36-44ec-92a8-a6337f817986")]
struct EdidActive { size: u32, edid: *const u8 }
#[repr(C)]
#[uefi::proto::unsafe_protocol("1c0c34f6-d380-41fa-a049-8ad06c1a66aa")]
struct EdidDiscovered { size: u32, edid: *const u8 }

// The preferred width and height from the output's EDID, with a line that says where it came from or why there is none.
fn preferred_mode(system_table: &SystemTable<Boot>, handle: Handle, index: usize) -> Option<(usize, usize)> {
    let services = system_table.boot_services();
    let params = OpenProtocolParams { handle, agent: services.image_handle(), controller: None };
    let bytes = |size: u32, edid: *const u8| (size >= 128 && !edid.is_null()).then(|| unsafe { core::slice::from_raw_parts(edid, size as usize) });
    let (source, edid) = if let Some(e) = unsafe { services.open_protocol::<EdidActive>(params, OpenProtocolAttributes::GetProtocol) }.ok().and_then(|e| bytes(e.size, e.edid)) {
        ("ACTIVE", e)
    } else if let Some(e) = unsafe { services.open_protocol::<EdidDiscovered>(OpenProtocolParams { handle, agent: services.image_handle(), controller: None }, OpenProtocolAttributes::GetProtocol) }.ok().and_then(|e| bytes(e.size, e.edid)) {
        ("DISCOVERED", e)
    } else {
        say(system_table, format_args!("GOP {}: NO EDID", index));
        return None;
    };
    match edid::preferred(edid) {
        Ok((w, h)) => { say(system_table, format_args!("GOP {}: EDID ({}, {} BYTES): THE MONITOR PREFERS {}x{}", index, source, edid.len(), w, h)); Some((w, h)) }
        Err(why) => { say(system_table, format_args!("GOP {}: EDID ({}, {} BYTES) WITHOUT A PREFERRED MODE: {:?}", index, source, edid.len(), why)); None }
    }
}

fn halt() -> ! {
    #[cfg(target_arch = "x86_64")] loop { unsafe { core::arch::asm!("cli; hlt"); } }
    #[cfg(target_arch = "aarch64")] loop { unsafe { core::arch::asm!("msr daifset, #0xf", "wfi"); } }
}
#[cfg(target_arch = "x86_64")] const MACHINE: u16 = 0x3E;
#[cfg(target_arch = "aarch64")] const MACHINE: u16 = 0xB7;
fn fail(system_table: &mut SystemTable<Boot>, file: &str, reason: &str) -> ! {
    let _ = writeln!(Serial, "\r\nBOOT ERROR: {}: {}\r", file, reason);
    show_text(system_table);
    let _ = writeln!(system_table.stdout(), "BOOT ERROR: {}: {}", file, reason);
    halt()
}

// The file system of this loader's own volume, opened without taking it: the loader that started this one holds it too
// (351-UPD-0010).
fn own_file_system(services: &BootServices, image: Handle) -> Option<uefi::table::boot::ScopedProtocol<'_, uefi::proto::media::fs::SimpleFileSystem>> {
    let device = loaded_image(services, image)?.device()?;
    let params = OpenProtocolParams { handle: device, agent: image, controller: None };
    unsafe { services.open_protocol(params, OpenProtocolAttributes::GetProtocol) }.ok()
}

// A slot's own loader that cannot boot its slot says why and returns to the loader that started it (351-UPD-0010).
fn back(system_table: &SystemTable<Boot>, chained: Chained, file: &str, reason: &str) -> Status {
    let _ = writeln!(Serial, "\r\nBOOT: SLOT {}: {}: {}; BACK TO THE LOADER AT EFI/BOOT/\r", chained.slot as char, file, reason);
    say(system_table, format_args!("SLOT {}: {}: {}; BACK TO THE LOADER AT EFI/BOOT/", chained.slot as char, file, reason));
    Status::LOAD_ERROR
}

// Apple's console control (211-KRN-0015): a Mac's firmware keeps its console in graphics mode, where text never shows.
#[repr(C)]
#[uefi::proto::unsafe_protocol("f42f7782-012e-4c12-9956-49f94304f721")]
struct ConsoleControl {
    get_mode: usize,
    set_mode: unsafe extern "efiapi" fn(this: *mut ConsoleControl, mode: u32) -> Status,
    lock_std_in: usize,
}

// Puts the console in text mode where the firmware has Apple's console control; elsewhere it is already.
fn show_text(system_table: &SystemTable<Boot>) {
    let services = system_table.boot_services();
    let Ok(handle) = services.get_handle_for_protocol::<ConsoleControl>() else { return };
    let params = OpenProtocolParams { handle, agent: services.image_handle(), controller: None };
    if let Ok(mut control) = unsafe { services.open_protocol::<ConsoleControl>(params, OpenProtocolAttributes::GetProtocol) } {
        let set_mode = control.set_mode;
        let _ = unsafe { set_mode(&mut *control, 0) }; // EfiConsoleControlScreenText
    }
}

// The firmware's system table while boot services run: a panic is reported on the screen too.
static BOOT_TABLE: AtomicPtr<c_void> = AtomicPtr::new(core::ptr::null_mut());

fn keep_program(services: &BootServices, data: &[u8]) -> ProgramImage { let address = services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, data.len().div_ceil(4096)).unwrap(); unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), address as *mut u8, data.len()); } ProgramImage { data: address as *const u8, len: data.len() } }
#[repr(C)] struct Elf64_Ehdr { e_ident: [u8; 16], e_type: u16, e_machine: u16, e_version: u32, e_entry: u64, e_phoff: u64, e_shoff: u64, e_flags: u32, e_ehsize: u16, e_phentsize: u16, e_phnum: u16, e_shentsize: u16, e_shnum: u16, e_shstrndx: u16 }
#[repr(C)] struct Elf64_Phdr { p_type: u32, p_flags: u32, p_offset: u64, p_vaddr: u64, p_paddr: u64, p_filesz: u64, p_memsz: u64, p_align: u64 }

// Header and segment bounds are checked before anything is read through them.
fn check_elf(data: &[u8]) -> Result<(&Elf64_Ehdr, &[Elf64_Phdr], u64, u64), &'static str> {
    if data.len() < core::mem::size_of::<Elf64_Ehdr>() { return Err("file too short for an ELF header"); }
    let ehdr = unsafe { &*(data.as_ptr() as *const Elf64_Ehdr) };
    if ehdr.e_ident[0..4] != [0x7f, b'E', b'L', b'F'] { return Err("bad ELF magic"); }
    if ehdr.e_ident[4] != 2 || ehdr.e_ident[5] != 1 || ehdr.e_machine != MACHINE || !matches!(ehdr.e_type, 2 | 3) { return Err("not a little-endian executable for this processor"); }
    if ehdr.e_phentsize as usize != core::mem::size_of::<Elf64_Phdr>() || ehdr.e_phoff % 8 != 0 { return Err("bad program header table"); }
    let table_end = (ehdr.e_phnum as u64).checked_mul(ehdr.e_phentsize as u64).and_then(|size| size.checked_add(ehdr.e_phoff));
    if table_end.is_none_or(|end| end > data.len() as u64) { return Err("program headers outside the file"); }
    let phdrs = unsafe { core::slice::from_raw_parts(data.as_ptr().add(ehdr.e_phoff as usize) as *const Elf64_Phdr, ehdr.e_phnum as usize) };
    let (mut min_vaddr, mut max_vaddr) = (u64::MAX, 0);
    for phdr in phdrs.iter().filter(|p| p.p_type == 1) {
        let file_end = phdr.p_offset.checked_add(phdr.p_filesz);
        let memory_end = phdr.p_vaddr.checked_add(phdr.p_memsz);
        if file_end.is_none_or(|end| end > data.len() as u64) || phdr.p_filesz > phdr.p_memsz || memory_end.is_none() { return Err("segment outside the file"); }
        min_vaddr = min_vaddr.min(phdr.p_vaddr); max_vaddr = max_vaddr.max(memory_end.unwrap());
    }
    if min_vaddr >= max_vaddr || max_vaddr - min_vaddr > 256 * 1024 * 1024 { return Err("no loadable segment or image too large"); }
    if !(min_vaddr..max_vaddr).contains(&ehdr.e_entry) { return Err("entry point outside the image"); }
    Ok((ehdr, phdrs, min_vaddr, max_vaddr))
}

fn load_elf(boot_services: &BootServices, file_data: &[u8]) -> Result<u64, &'static str> {
    let (ehdr, phdrs, min_vaddr, max_vaddr) = check_elf(file_data)?;
    let total_size = max_vaddr - min_vaddr;
    let pages = total_size as usize / 4096 + 1;
    let base_addr = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_CODE, pages).map_err(|_| "out of memory")?;
    for phdr in phdrs.iter().filter(|p| p.p_type == 1) {
        let dest = (base_addr + phdr.p_vaddr - min_vaddr) as *mut u8;
        unsafe {
            core::ptr::copy_nonoverlapping(file_data.as_ptr().add(phdr.p_offset as usize), dest, phdr.p_filesz as usize);
            core::ptr::write_bytes(dest.add(phdr.p_filesz as usize), 0, (phdr.p_memsz - phdr.p_filesz) as usize); // .bss
        }
    }
    let image = unsafe { core::slice::from_raw_parts_mut(base_addr as *mut u8, total_size as usize) };
    for phdr in phdrs.iter().filter(|p| p.p_type == 2) { elf_reloc::apply(image, min_vaddr, base_addr, phdr.p_vaddr, phdr.p_filesz as usize).map_err(|_| "invalid ELF relocations")?; }
    unsafe { fetch::visible(base_addr as usize, total_size as usize); }
    let runs = kernel_runs(boot_services, base_addr..base_addr + pages as u64 * 4096)?;
    let _ = writeln!(Serial, "BOOT: KERNEL AT {:#x}, {} PAGES: {}\r", base_addr, pages, runs);
    Ok(base_addr + ehdr.e_entry - min_vaddr)
}

// The kernel's pages run and are written until it has tables of its own: a firmware that keeps attributes (UEFI 2.10,
// EFI_MEMORY_ATTRIBUTE_PROTOCOL) is asked, as LOADER_CODE alone does not promise it (205-PRT-0022).
fn kernel_runs(services: &BootServices, pages: core::ops::Range<u64>) -> Result<&'static str, &'static str> {
    use uefi::{proto::security::MemoryProtection, table::boot::MemoryAttribute};
    let kept = MemoryAttribute::EXECUTE_PROTECT | MemoryAttribute::READ_ONLY | MemoryAttribute::READ_PROTECT;
    let firmware = services.get_handle_for_protocol::<MemoryProtection>().ok().and_then(|handle| {
        let params = OpenProtocolParams { handle, agent: services.image_handle(), controller: None };
        unsafe { services.open_protocol::<MemoryProtection>(params, OpenProtocolAttributes::GetProtocol) }.ok()
    });
    let blocked = || firmware.as_ref().and_then(|f| f.get_memory_attributes(pages.clone()).ok()).map(|a| a.intersects(kept));
    fetch::runs(blocked, || firmware.as_ref().is_some_and(|f| f.clear_memory_attributes(pages.clone(), kept).is_ok()))
}

// The x86 AP start page below 1 MiB and the APIC IDs of the enabled CPUs (BSP first, from MP services).
#[cfg(target_arch = "x86_64")]
fn processors(boot_services: &BootServices) -> (usize, [u32; 8], usize) {
    let ap_trampoline = boot_services.allocate_pages(AllocateType::MaxAddress(0xFFFFF), MemoryType::LOADER_DATA, 1).expect("AP bootstrap") as usize;
    let mut apic_ids = [0u32; 8]; let mut cpu_count = 1; apic_ids[0] = core::arch::x86_64::__cpuid(1).ebx >> 24;
    if let Ok(handle) = boot_services.get_handle_for_protocol::<MpServices>() {
        let mp = boot_services.open_protocol_exclusive::<MpServices>(handle).unwrap(); let bsp = mp.who_am_i().unwrap(); let count = mp.get_number_of_processors().unwrap();
        for i in 0..count.total { let processor = mp.get_processor_info(i).unwrap(); if i != bsp && processor.is_enabled() && cpu_count < apic_ids.len() { apic_ids[cpu_count] = processor.processor_id as u32; cpu_count += 1; } }
    }
    (ap_trampoline, apic_ids, cpu_count)
}
// aarch64: one CPU so far (the others start through PSCI, issue 203); its MPIDR affinity as the ID.
#[cfg(target_arch = "aarch64")]
fn processors(_boot_services: &BootServices) -> (usize, [u32; 8], usize) {
    let mpidr: u64; unsafe { core::arch::asm!("mrs {}, mpidr_el1", out(reg) mpidr); }
    let mut ids = [0u32; 8]; ids[0] = (mpidr & 0xFF_FFFF) as u32;
    (0, ids, 1)
}

// The partition the firmware loaded this program from: the hard drive node of its device's path (211-KRN-0012).
// Its data: number u32, start u64, size u64, signature [16], partition format u8 (1 MBR, 2 GPT), signature type u8.
fn boot_volume(services: &BootServices, image: Handle) -> BootVolume {
    use uefi::proto::device_path::{DevicePath, DeviceSubType, DeviceType};
    use uefi::proto::loaded_image::LoadedImage;
    let params = |handle| OpenProtocolParams { handle, agent: image, controller: None };
    let device = unsafe { services.open_protocol::<LoadedImage>(params(image), OpenProtocolAttributes::GetProtocol) }.ok().and_then(|loaded| loaded.device());
    let Some(device) = device else { return BootVolume::default() };
    let Ok(path) = (unsafe { services.open_protocol::<DevicePath>(params(device), OpenProtocolAttributes::GetProtocol) }) else { return BootVolume::default() };
    // An El Torito entry (352-KRN-0268): its number, its start and its size in the medium's blocks.
    if let Some(node) = path.node_iter().find(|n| n.full_type() == (DeviceType::MEDIA, DeviceSubType::MEDIA_CD_ROM)) {
        let d = node.data();
        if d.len() < 20 { return BootVolume::default(); }
        let word = |at: usize| u64::from_le_bytes(d[at..at + 8].try_into().unwrap());
        return BootVolume { kind: VOLUME_ELTORITO, partition: u32::from_le_bytes(d[0..4].try_into().unwrap()), start: word(4), sectors: word(12), signature: [0; 16] };
    }
    let Some(node) = path.node_iter().find(|n| n.full_type() == (DeviceType::MEDIA, DeviceSubType::MEDIA_HARD_DRIVE)) else { return BootVolume::default() };
    let d = node.data();
    if d.len() < 38 { return BootVolume::default(); }
    let word = |at: usize| u64::from_le_bytes(d[at..at + 8].try_into().unwrap());
    let mut signature = [0u8; 16];
    signature.copy_from_slice(&d[20..36]);
    let kind = match (d[36], d[37]) { (1, 1) => VOLUME_MBR, (2, 2) => VOLUME_GPT, _ => VOLUME_UNKNOWN };
    BootVolume { kind, partition: u32::from_le_bytes(d[0..4].try_into().unwrap()), start: word(4), sectors: word(12), signature }
}

// The largest boot volume read into memory (352-KRN-0268).
const LIVE_MAX: u64 = 512 << 20;

// The volume the firmware started this program from, read whole into memory (352-KRN-0268): a live system's boot volume,
// which no driver of the running system reads from a disc. As many bytes as its FAT boot sector says it has; its files
// were checked against the manifest as they were read, and vfs_server checks the manifest on this copy again.
fn live_volume(services: &BootServices, image: Handle) -> Result<(u64, u64), &'static str> {
    use uefi::proto::loaded_image::LoadedImage;
    use uefi::proto::media::block::BlockIO;
    let params = |handle| OpenProtocolParams { handle, agent: image, controller: None };
    let device = unsafe { services.open_protocol::<LoadedImage>(params(image), OpenProtocolAttributes::GetProtocol) }.ok().and_then(|loaded| loaded.device()).ok_or("NO DEVICE")?;
    let block = unsafe { services.open_protocol::<BlockIO>(params(device), OpenProtocolAttributes::GetProtocol) }.map_err(|_| "NO BLOCK I/O")?;
    let media = block.media();
    let (size, id) = (media.block_size() as u64, media.media_id());
    if size == 0 || size % 512 != 0 || size > 4096 { return Err("A BLOCK SIZE OTHER THAN 512 TO 4096"); }
    let first = services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, 1).map_err(|_| "OUT OF MEMORY")?;
    let boot = unsafe { core::slice::from_raw_parts_mut(first as *mut u8, size as usize) };
    let read = block.read_blocks(id, 0, boot).map_err(|_| "ITS FIRST BLOCK UNREAD");
    let bpb = read.map(|_| (u16::from_le_bytes([boot[11], boot[12]]), u16::from_le_bytes([boot[19], boot[20]]), u32::from_le_bytes(boot[32..36].try_into().unwrap()), boot[510] == 0x55 && boot[511] == 0xAA));
    let _ = unsafe { services.free_pages(first, 1) };
    let (per, small, large, signed) = bpb?;
    let total = if small != 0 { small as u64 } else { large as u64 };
    if !signed || per != 512 || total == 0 { return Err("NO FAT BOOT SECTOR"); }
    let bytes = (total * 512).next_multiple_of(size);
    if bytes > (media.last_block() + 1) * size { return Err("LARGER THAN ITS MEDIUM"); }
    if bytes > LIVE_MAX { return Err("LARGER THAN 512 MIB"); }
    let pages = (bytes as usize).div_ceil(4096);
    let address = services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, pages).map_err(|_| "OUT OF MEMORY")?;
    let chunk = (4 << 20) / size * size;
    let mut at = 0;
    while at < bytes {
        let n = chunk.min(bytes - at);
        let into = unsafe { core::slice::from_raw_parts_mut((address + at) as *mut u8, n as usize) };
        if block.read_blocks(id, at / size, into).is_err() { let _ = unsafe { services.free_pages(address, pages) }; return Err("A READ FAILED"); }
        at += n;
    }
    Ok((address, bytes))
}

// `dir` and `name` as one UEFI path: "" for the volume's root, or a directory ending in a backslash.
fn path16<'b>(dir: &str, name: &str, buf: &'b mut [u16; 64]) -> Result<&'b uefi::CStr16, &'static str> {
    let mut n = 0;
    for c in dir.chars().chain(name.chars()) {
        if n + 1 >= buf.len() || !c.is_ascii() { return Err("bad file name"); }
        buf[n] = c as u16;
        n += 1;
    }
    buf[n] = 0;
    uefi::CStr16::from_u16_with_nul(&buf[..=n]).map_err(|_| "bad file name")
}

// Reads a whole file of the boot volume into `buffer`.
fn read_file<'a>(root: &mut uefi::proto::media::file::Directory, dir: &str, name: &str, buffer: &'a mut [u8]) -> Result<&'a [u8], &'static str> {
    let mut name_buf = [0u16; 64];
    let path = path16(dir, name, &mut name_buf)?;
    let handle = root.open(path, FileMode::Read, FileAttribute::empty()).map_err(|_| "file not found")?;
    let FileType::Regular(mut file) = handle.into_type().map_err(|_| "unreadable")? else { return Err("not a regular file") };
    let size = file.read(buffer).map_err(|_| "read error")?;
    if size == buffer.len() { return Err("file larger than its buffer"); }
    Ok(&buffer[..size])
}

// Overwrites a boot record in place and flushes it to the disk (351-UPD-0006).
fn write_record(root: &mut uefi::proto::media::file::Directory, name: &str, data: &[u8]) -> Result<(), &'static str> {
    let mut name_buf = [0u16; 64];
    let path = path16("", name, &mut name_buf)?;
    let handle = root.open(path, FileMode::CreateReadWrite, FileAttribute::empty()).map_err(|_| "cannot open")?;
    let mut file = handle.into_regular_file().ok_or("not a regular file")?;
    file.set_position(0).map_err(|_| "cannot seek")?;
    file.write(data).map_err(|_| "write error")?;
    file.flush().map_err(|_| "flush error")
}

const RECORD_FILES: [&str; 2] = ["MIND\\BOOT0", "MIND\\BOOT1"];

// A trial needs the exact next sector back after the firmware closes the flushed file.
fn count_try(root: &mut uefi::proto::media::file::Directory, name: &str, record: &slots::Record) -> Result<(), &'static str> {
    let expected = record.encode();
    write_record(root, name, &expected)?;
    let mut check = [0u8; slots::RECORD + 1];
    if read_file(root, "", name, &mut check)? != expected { return Err("trial readback differs"); }
    Ok(())
}

// The counter, which differs from boot to boot: one more input to the seed, never the only one.
fn counter() -> u64 {
    #[cfg(target_arch = "x86_64")] { unsafe { core::arch::x86_64::_rdtsc() } }
    #[cfg(target_arch = "aarch64")] { let v: u64; unsafe { core::arch::asm!("mrs {}, cntvct_el0", out(reg) v); } v }
}

// The seed for the kernel's generator (100000-KRN-0279): the firmware's random protocol, the device tree's rng-seed
// (wiped in place once read) and the seed file, renewed before its part is used. Every source found goes into it.
#[cfg_attr(not(target_arch = "aarch64"), allow(unused_variables))]
fn random_seed(services: &BootServices, image: Handle, device_tree: u64, use_file: bool) -> (u32, [u8; 32]) {
    use sha2::{Digest, Sha256};
    let hash = |parts: &[&[u8]]| -> [u8; 32] {
        let mut h = Sha256::new();
        for part in parts { h.update((part.len() as u64).to_le_bytes()); h.update(part); }
        h.finalize().into()
    };
    let mut rng = [0u8; 32];
    let efi = services.get_handle_for_protocol::<uefi::proto::rng::Rng>().ok()
        .and_then(|h| services.open_protocol_exclusive::<uefi::proto::rng::Rng>(h).ok())
        .is_some_and(|mut p| p.get_rng(None, &mut rng).is_ok());
    #[allow(unused_mut)] let (mut tree, mut tree_len) = ([0u8; 64], 0);
    #[cfg(target_arch = "aarch64")] if device_tree != 0 {
        let size = unsafe { u32::from_be(core::ptr::read_unaligned((device_tree + 4) as *const u32)) } as usize;
        let blob = unsafe { core::slice::from_raw_parts(device_tree as *const u8, size) };
        if let Some(value) = fdt::Tree::open(blob).and_then(|t| t.at_path(b"/chosen")).and_then(|n| n.prop("rng-seed")) {
            tree_len = value.len().min(tree.len());
            tree[..tree_len].copy_from_slice(&value[..tree_len]);
            unsafe { core::ptr::write_bytes(value.as_ptr() as *mut u8, 0, value.len()); }
        }
    }
    let at = counter();
    let mut fresh = [0u8; 32 + 64 + 8];
    fresh[..32].copy_from_slice(&rng); fresh[32..32 + tree_len].copy_from_slice(&tree[..tree_len]); fresh[96..].copy_from_slice(&at.to_le_bytes());
    let mut root = if use_file { own_file_system(services, image).and_then(|mut sfs| sfs.open_volume().ok()) } else { None };
    let mut old = [0u8; seed::LEN + 1];
    let held = root.as_mut().and_then(|r| read_file(r, "", seed::FILE, &mut old).ok()).map(|b| b.len());
    let (file_part, outcome) = match root.as_mut() {
        Some(r) => {
            let (old_bytes, root) = (held.map(|n| &old[..n]), core::cell::RefCell::new(r));
            let mut back = [0u8; seed::LEN + 1];
            seed::from_file(&hash, old_bytes, &fresh, &mut |next| write_record(&mut root.borrow_mut(), seed::FILE, next),
                &mut || read_file(&mut root.borrow_mut(), "", seed::FILE, &mut back).ok().and_then(|b| <[u8; seed::LEN]>::try_from(b).ok()))
        }
        None => (None, seed::File::Absent),
    };
    let combined = seed::combine(&hash, efi.then_some(&rng[..]), (tree_len > 0).then_some(&tree[..tree_len]), file_part.as_ref(), at);
    if let seed::File::NotRenewed(why) = outcome { let _ = writeln!(Serial, "BOOT: {} ({})\r", outcome.name(), why); }
    match combined {
        Some((bytes, source)) => {
            let _ = write!(Serial, "BOOT: RANDOM SEED FROM");
            for (i, name) in seed::names(source).enumerate() { let _ = write!(Serial, "{}{}", if i == 0 { " " } else { ", " }, name); }
            let _ = writeln!(Serial, "{}\r", if outcome == seed::File::Renewed { " (RENEWED)" } else { "" });
            (source, bytes)
        }
        None => { let _ = writeln!(Serial, "BOOT: NO RANDOM SEED: NO EFI_RNG_PROTOCOL, NO rng-seed IN THE TREE, {}\r", outcome.name()); (0, [0; 32]) }
    }
}

// The mark of how far this boot got (000-KRN-0211), on a volume with slots only. A write that fails is said on the
// serial line and never stops the boot.
fn mark(services: &BootServices, image: Handle, stage: mark::Stage) {
    let written = (|| {
        let mut sfs = own_file_system(services, image).ok_or("no file system")?;
        let mut root = sfs.open_volume().map_err(|_| "cannot open the volume")?;
        let mut name = [0u16; 64];
        if root.open(path16("", mark::DIR, &mut name)?, FileMode::Read, FileAttribute::empty()).is_err() { return Ok(None); }
        let mut old = [0u8; mark::LEN + 1];
        let last = read_file(&mut root, "", mark::FILE, &mut old).ok().and_then(mark::count);
        let count = if stage == mark::Stage::Started { mark::next(last) } else { last.unwrap_or(0) };
        write_record(&mut root, mark::FILE, &mark::encode(count, stage)).map(|()| Some(count))
    })();
    match written {
        Ok(Some(count)) => { let _ = writeln!(Serial, "BOOT: MARK {} {}\r", count, stage.name()); }
        Ok(None) => {}
        Err(e) => { let _ = writeln!(Serial, "BOOT: NO MARK {} ({})\r", stage.name(), e); }
    }
}

// The key file of `dir` ("" or a slot's directory) checked under the root keys built in, its version not below `held`,
// the one the boot records name (351-UPD-0029): its boot role, which signs the manifest there.
fn volume_keys(root: &mut uefi::proto::media::file::Directory, dir: &str, held: u64) -> Result<release::Role, (&'static str, &'static str)> {
    checked_keys(dir, held, |name, buffer| read_file(root, dir, name, buffer).map(|data| data.len()))
}

fn checked_keys(dir: &str, held: u64, read: impl FnMut(&str, &mut [u8]) -> Result<usize, &'static str>) -> Result<release::Role, (&'static str, &'static str)> {
    let built_in = keychain::built_in(&verify::ROOT_KEYS, verify::ROOT_THRESHOLD);
    match keychain::check(built_in, held, read, |file| release::parse_keys(file).ok(), verify::ed25519) {
        Ok(checked) => {
            let _ = writeln!(Serial, "\r\nBOOT: {}KEYS: VERSION {}, CHECKED UNDER THE ROOT KEYS BUILT IN{}{}\r", dir,
                             checked.keys.version, if verify::ROOT_TEST_KEYS { " (THE TEST ROOT KEYS)" } else { "" },
                             match checked.rotations { 0 => "", 1 => ", THROUGH 1 ROOT CHANGE", _ => ", THROUGH ITS ROOT CHANGES" });
            Ok(checked.keys.roles[0])
        }
        Err(refusal) => {
            let _ = writeln!(Serial, "\r\nBOOT: {}{}\r", dir, refusal);
            Err(("KEYS", refusal.reason()))
        }
    }
}

// A slot whose signed manifest names a version below the floor is not booted (351-UPD-0024).
fn at_or_above(root: &mut uefi::proto::media::file::Directory, dir: &str, floor: u64, boot: &release::Role, manifest_buf: &mut [u8]) -> Result<(), (&'static str, &'static str)> {
    if floor == 0 { return Ok(()); }
    let mut signature = [0u8; 128];
    let signature = read_file(root, dir, "MANIFEST.SIG", &mut signature).map_err(|e| ("MANIFEST.SIG", e))?;
    let text = read_file(root, dir, "MANIFEST", manifest_buf).map_err(|e| ("MANIFEST", e))?;
    let version = verify::Manifest::verified(text, signature, boot).map_err(|e| ("MANIFEST", e))?.version();
    if version < floor {
        let _ = writeln!(Serial, "\r\nBOOT: {}: VERSION {} BELOW THE FLOOR {}\r", dir, version, floor);
        return Err(("MANIFEST", "below the version floor (MC-9.4)"));
    }
    Ok(())
}
fn slot_dir(slot: u8) -> &'static str { if slot == b'A' { "MIND\\A\\" } else { "MIND\\B\\" } }

// The loader on this processor: as a manifest lists it (the one at EFI/BOOT/), and its name in a slot (351-UPD-0010).
#[cfg(target_arch = "x86_64")] const LOADER: (&str, &str) = ("EFI/BOOT/BOOTX64.EFI", "BOOTX64.EFI");
#[cfg(target_arch = "aarch64")] const LOADER: (&str, &str) = ("EFI/BOOT/BOOTAA64.EFI", "BOOTAA64.EFI");
// What a loader tells the slot's loader it starts, as its UCS-2 load options: "MIND-CHAIN 1 <slot> <trial> <safe>".
const CHAIN: &str = "MIND-CHAIN 1";

// A slot's loader started by the loader at EFI/BOOT/ (351-UPD-0010): the slot, whether on trial, whether a safe start.
#[derive(Clone, Copy)]
struct Chained { slot: u8, trial: bool, safe: bool }

fn loaded_image(services: &BootServices, image: Handle) -> Option<uefi::table::boot::ScopedProtocol<'_, uefi::proto::loaded_image::LoadedImage>> {
    let params = OpenProtocolParams { handle: image, agent: services.image_handle(), controller: None };
    unsafe { services.open_protocol(params, OpenProtocolAttributes::GetProtocol) }.ok()
}

// The chain this loader was started with, from its load options; None for any other options, or none.
fn chained(services: &BootServices, image: Handle) -> Option<Chained> {
    let loaded = loaded_image(services, image)?;
    let bytes = loaded.load_options_as_bytes()?;
    let mut text = [0u8; 32];
    let mut len = 0;
    for pair in bytes.chunks_exact(2) {
        let c = u16::from_le_bytes([pair[0], pair[1]]);
        if c == 0 { break; }
        if c > 0x7f || len == text.len() { return None; }
        text[len] = c as u8; len += 1;
    }
    let mut words = core::str::from_utf8(&text[..len]).ok()?.strip_prefix(CHAIN)?.split(' ');
    let flag = |word: Option<&str>| match word { Some("0") => Some(false), Some("1") => Some(true), _ => None };
    let (empty, slot, trial, safe) = (words.next(), words.next(), flag(words.next())?, flag(words.next())?);
    let slot = match (empty, slot, words.next()) { (Some(""), Some("A"), None) => b'A', (Some(""), Some("B"), None) => b'B', _ => return None };
    Some(Chained { slot, trial, safe })
}

// The SHA-256 of the file this loader was started from: by the path the firmware names, else EFI/BOOT/'s.
fn own_digest(services: &BootServices, image: Handle, root: &mut uefi::proto::media::file::Directory, buffer: &mut [u8]) -> Option<[u8; 32]> {
    use uefi::proto::device_path::DevicePathNodeEnum;
    let (mut path, mut len, mut readable) = ([0u8; 63], 0, true);
    if let Some(file) = loaded_image(services, image).as_ref().and_then(|loaded| loaded.file_path()) {
        // A path in several nodes is joined by backslashes; the root's own is left out.
        for node in file.node_iter() {
            let Ok(DevicePathNodeEnum::MediaFilePath(name)) = node.as_enum() else { continue };
            for c in core::iter::once(b'\\' as u16).chain(name.path_name().iter()).take_while(|&c| c != 0) {
                if c == b'\\' as u16 && (len == 0 || path[len - 1] == b'\\') { continue; }
                readable &= c <= 0x7f && len < path.len();
                if readable { path[len] = c as u8; len += 1; }
            }
        }
    }
    let named = core::str::from_utf8(&path[..len]).ok().filter(|p| readable && !p.is_empty());
    let data = named.and_then(|p| read_file(root, "", p, buffer).ok().map(|d| d.len()))
        .or_else(|| read_file(root, "EFI\\BOOT\\", LOADER.1, buffer).ok().map(|d| d.len()))?;
    use sha2::{Digest, Sha256};
    Some(Sha256::digest(&buffer[..data]).into())
}

// The slot's own loader (351-UPD-0010). None in the slot (one staged before), or the same file as this one: Ok, this
// loader loads the slot. Another: checked against the slot's signed manifest and started from the bytes checked, told
// the slot, the trial and the safe start; it returns only when it could not load its slot, and that is the error.
fn chain(services: &BootServices, image: Handle, root: &mut uefi::proto::media::file::Directory, to: Chained, own: Option<[u8; 32]>, boot: &release::Role,
         file_buf: &mut [u8], manifest_buf: &mut [u8]) -> Result<(), (&'static str, &'static str)> {
    use uefi::proto::device_path::{build, DevicePath};
    use uefi::table::boot::LoadImageSource;
    let dir = slot_dir(to.slot);
    let data = match read_file(root, dir, LOADER.1, file_buf) { Err("file not found") => return Ok(()), other => other.map_err(|e| (LOADER.0, e))? };
    use sha2::{Digest, Sha256};
    let digest: [u8; 32] = Sha256::digest(data).into();
    if own == Some(digest) { return Ok(()); }
    let mut signature = [0u8; 128];
    let signature = read_file(root, dir, "MANIFEST.SIG", &mut signature).map_err(|e| ("MANIFEST.SIG", e))?;
    let text = read_file(root, dir, "MANIFEST", manifest_buf).map_err(|e| ("MANIFEST", e))?;
    verify::Manifest::verified(text, signature, boot).map_err(|e| ("MANIFEST", e))?.check(LOADER.0, data).map_err(|e| (LOADER.0, e))?;
    // The full path of the file: this loader's device, then the file, so that the slot's loader reads its own volume.
    let mut name = [0u16; 64];
    let mut full = [core::mem::MaybeUninit::<u8>::uninit(); 512];
    let device = loaded_image(services, image).and_then(|loaded| loaded.device()).ok_or((LOADER.0, "this loader's device is not known"))?;
    let params = OpenProtocolParams { handle: device, agent: image, controller: None };
    let device_path = unsafe { services.open_protocol::<DevicePath>(params, OpenProtocolAttributes::GetProtocol) }.map_err(|_| (LOADER.0, "this loader's device has no path"))?;
    let mut builder = build::DevicePathBuilder::with_buf(&mut full);
    for node in device_path.node_iter() { builder = builder.push(&node).map_err(|_| (LOADER.0, "a device path too long"))?; }
    let file_name = path16(if to.slot == b'A' { "\\MIND\\A\\" } else { "\\MIND\\B\\" }, LOADER.1, &mut name).map_err(|e| (LOADER.0, e))?;
    let path = builder.push(&build::media::FilePath { path_name: file_name }).and_then(|b| b.finalize()).map_err(|_| (LOADER.0, "a device path too long"))?;
    let _ = writeln!(Serial, "\r\nBOOT: SLOT {}: STARTING ITS OWN LOADER, SHA-256 {:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}\r", to.slot as char,
                     digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7]);
    let handle = services.load_image(image, LoadImageSource::FromBuffer { buffer: data, file_path: Some(path) })
        .map_err(|e| (LOADER.0, if e.status() == Status::SECURITY_VIOLATION { "Secure Boot refuses it" } else { "the firmware does not load it" }))?;
    let mut options = [0u16; 24];
    for (unit, byte) in options.iter_mut().zip(CHAIN.bytes().chain([b' ', to.slot, b' ', b'0' + to.trial as u8, b' ', b'0' + to.safe as u8])) { *unit = byte as u16; }
    let started = match loaded_image(services, handle) {
        Some(mut loaded) => { unsafe { loaded.set_load_options(options.as_ptr().cast(), core::mem::size_of_val(&options) as u32) }; drop(loaded); services.start_image(handle) }
        None => Err(Status::LOAD_ERROR.into()),
    };
    let _ = services.unload_image(handle);
    let _ = writeln!(Serial, "\r\nBOOT: SLOT {}: ITS LOADER RETURNED ({:?})\r", to.slot as char, started.err().map(|e| e.status()));
    Err((LOADER.0, "it returned: it could not load its slot"))
}

// Reads the kernel and the boot services from `dir` ("" or a slot's directory), checks each against the manifest there,
// signed by a key of `boot`, and loads them; on an error nothing stays allocated but a kernel that failed to relocate.
fn load_set(services: &BootServices, root: &mut uefi::proto::media::file::Directory, dir: &str, boot: &release::Role, file_buf: &mut [u8], manifest_buf: &mut [u8])
    -> Result<(u64, [ProgramImage; abi::BOOT_IMAGES], [u8; 32], LaunchRecord), (&'static str, &'static str)> {
    checked_set(services, |name, buf| read_file(root, dir, name, buf), boot, file_buf, manifest_buf)
}

fn checked_set(services: &BootServices, mut read: impl for<'b> FnMut(&str, &'b mut [u8]) -> Result<&'b [u8], &'static str>,
               boot: &release::Role, file_buf: &mut [u8], manifest_buf: &mut [u8])
    -> Result<(u64, [ProgramImage; abi::BOOT_IMAGES], [u8; 32], LaunchRecord), (&'static str, &'static str)> {
    // Nothing is loaded before the manifest's signature checks; each image is checked against it (350-UPD-0003).
    let mut signature = [0u8; 128];
    let signature = read("MANIFEST.SIG", &mut signature).map_err(|e| ("MANIFEST.SIG", e))?;
    let text = read("MANIFEST", manifest_buf).map_err(|e| ("MANIFEST", e))?;
    let manifest = verify::Manifest::verified(text, signature, boot).map_err(|e| ("MANIFEST", e))?;
    // Only system services are loaded into memory; loader reads applications from disk later.
    let mut programs = [ProgramImage { data: core::ptr::null(), len: 0 }; abi::BOOT_IMAGES];
    let mut checked = 0;
    let loaded = (|| {
        for (image, name) in programs.iter_mut().zip(abi::BOOT_FILES) {
            match read(name, file_buf) {
                Ok(data) => {
                    manifest.check(name, data).map_err(|e| (name, e))?;
                    *image = keep_program(services, data);
                    checked += 1;
                }
                // A service the signed manifest does not list may be absent (one of the other architecture, one not
                // built yet such as the updater, 351-KRN-0022); init leaves it out. One it lists must be there.
                Err("file not found") if name != "init.elf" && !manifest.names(name) => {}
                Err(e) => return Err((name, e)),
            }
        }
        // The kernel last: its pages are the only ones not given back on an error.
        let kernel = read("kernel.elf", file_buf).map_err(|e| ("kernel.elf", e))?;
        manifest.check("kernel.elf", kernel).map_err(|e| ("kernel.elf", e))?;
        checked += 1;
        load_elf(services, kernel).map_err(|e| ("kernel.elf", e))
    })();
    let kernel_entry = match loaded {
        Ok(entry) => entry,
        Err(e) => {
            for image in programs.iter().filter(|p| p.len > 0) { let _ = unsafe { services.free_pages(image.data as u64, image.len.div_ceil(4096)) }; }
            return Err(e);
        }
    };
    // The launch record: which manifest, signed by which key, covered what was loaded (MC-9.5).
    let digest = manifest.digest();
    let _ = write!(Serial, "\r\nBOOT: MANIFEST ");
    for b in &digest[..8] { let _ = write!(Serial, "{:02x}", b); }
    let _ = writeln!(Serial, " KEY {}{} VERIFIED, {} IMAGES CHECKED\r", manifest.key(), if manifest.test_key() { " (THE TEST KEY)" } else { "" }, checked);
    let mut launch = LaunchRecord { test_key: manifest.test_key() as u32, images: checked, ..Default::default() };
    for (to, from) in launch.key.iter_mut().zip(manifest.key().bytes()) { *to = from; }
    Ok((kernel_entry, programs, digest, launch))
}

// The slots (351-UPD-0006): follows the newer valid boot record, counts down a trial's tries on the disk before the
// slot runs, and falls back to the other slot when one is not confirmed in time or does not verify. Returns the slot
// loaded and whether it runs on trial; None for a volume without boot records, which boots from its root.
// A slot with a loader of its own other than this one is loaded by that loader (351-UPD-0010).
fn load_slots(services: &BootServices, image: Handle, safe: bool, root: &mut uefi::proto::media::file::Directory, file_buf: &mut [u8], manifest_buf: &mut [u8])
    -> Option<Result<(u64, [ProgramImage; abi::BOOT_IMAGES], u8, bool, [u8; 32], LaunchRecord), (&'static str, &'static str)>> {
    let mut present = [false; 2];
    let mut records = [None; 2];
    for (k, name) in RECORD_FILES.iter().enumerate() {
        let mut data = [0u8; slots::RECORD + 1];
        let damaged = match read_file(root, "", name, &mut data) {
            Err("file not found") => continue,
            Err(_) => true,
            // A record of another format is not read (351-UPD-0024): the disk is written again.
            Ok(data) if slots::Record::other_format(data).is_some() => {
                let format = slots::Record::other_format(data).unwrap_or(0);
                let _ = writeln!(Serial, "\r\nBOOT: RECORD {} OF FORMAT {}, NOT READ: WRITE THE DISK AGAIN\r", name, format);
                false
            }
            // A record never written is all zeros: empty, not damaged.
            Ok(data) => { records[k] = slots::Record::parse(data); records[k].is_none() && data.iter().any(|&b| b != 0) }
        };
        present[k] = true;
        if damaged { let _ = writeln!(Serial, "\r\nBOOT: RECORD {} DAMAGED, IGNORED\r", name); }
    }
    if present == [false; 2] { return None; }
    let plan = slots::plan(records);
    let mut order = plan.order;
    let mut written = None;
    match plan.chosen {
        None => { let _ = writeln!(Serial, "\r\nBOOT: NO VALID BOOT RECORD; TRYING SLOT A, THEN B\r"); }
        Some(k) => {
            let r = records[k].unwrap();
            let _ = writeln!(Serial, "\r\nBOOT: RECORD {} SEQUENCE {}: SLOT {}, {}, {} TRIES LEFT\r", RECORD_FILES[k], r.sequence, r.slot as char,
                             if r.confirmed { "CONFIRMED" } else { "NOT CONFIRMED" }, r.tries);
            if !r.confirmed && r.tries == 0 { let _ = writeln!(Serial, "BOOT: SLOT {} NOT CONFIRMED, NO TRIES LEFT\r", r.slot as char); }
        }
    }
    if let Some((file, record)) = plan.write {
        match count_try(root, RECORD_FILES[file], &record) {
            Ok(()) => written = Some((file, record)),
            // A try that cannot be counted could repeat for ever: the fallback boots, or with none the slot, not on trial.
            Err(e) => {
                let _ = writeln!(Serial, "BOOT: CANNOT RECORD THE TRY ({}); SLOT {} NOT ON TRIAL\r", e, order[0] as char);
                order = if order[1] != 0 { [order[1], 0] } else { [order[0], 0] };
            }
        }
    }
    let own = own_digest(services, image, root, file_buf);
    let floor = plan.floor;
    if floor > 0 { let _ = writeln!(Serial, "BOOT: VERSION FLOOR {}\r", floor); }
    if plan.keys > 0 { let _ = writeln!(Serial, "BOOT: KEY FILE VERSION {} OR ABOVE\r", plan.keys); }
    let mut last = ("boot volume", "no slot to boot");
    for (k, &slot) in order.iter().enumerate() {
        if slot == 0 { continue; }
        let trial = k == 0 && written.is_some();
        let set = volume_keys(root, slot_dir(slot), plan.keys).and_then(|boot| {
            at_or_above(root, slot_dir(slot), floor, &boot, manifest_buf)
                .and_then(|()| chain(services, image, root, Chained { slot, trial, safe }, own, &boot, file_buf, manifest_buf))
                .and_then(|()| load_set(services, root, slot_dir(slot), &boot, file_buf, manifest_buf))
        });
        match set {
            Ok((entry, programs, digest, launch)) => return Some(Ok((entry, programs, slot, trial, digest, launch))),
            Err((file, reason)) => {
                let _ = writeln!(Serial, "\r\nBOOT: SLOT {}: {}: {}\r", slot as char, file, reason);
                last = (file, reason);
                // A trial slot that does not verify has no tries left.
                if let (true, Some(w)) = (trial, written) {
                    let (file, record) = slots::spent(w);
                    let _ = write_record(root, RECORD_FILES[file], &record.encode());
                }
            }
        }
    }
    Some(Err(last))
}

#[entry]
fn main(image: Handle, mut system_table: SystemTable<Boot>) -> Status {
    BOOT_TABLE.store(system_table.as_ptr().cast_mut(), Relaxed);
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let table = |guid| system_table.config_table().iter().find(|e| e.guid == guid).map_or(0, |e| e.address as u64);
        let rsdp = match table(uefi::table::cfg::ACPI2_GUID) { 0 => table(uefi::table::cfg::ACPI_GUID), r => r };
        line::choose(rsdp, table(uefi::guid!("b1b621d5-f19c-41a5-830b-d9152c69aae0")));
        let _ = writeln!(Serial, "\r\nBOOT: THE LINE: {} AT {:#x}, FROM THE {}\r", line::kind(), line::base(), if rsdp != 0 { "SPCR" } else { "DEVICE TREE" });
    }
    show_text(&system_table);
    // The firmware's watchdog to the handover (801-KRN-0258), whether or not its boot manager set one: a loader that
    // stops is restarted, and on a trial the next start is the fallback's. ExitBootServices ends it; from there the
    // kernel arms the chipset's.
    let _ = system_table.boot_services().set_watchdog_timer(WATCHDOG_S, WATCHDOG_CODE, None);
    // Started by the loader at EFI/BOOT/ for its slot (351-UPD-0010): that one chose the slot and asked for the pause
    // and the safe start's key.
    let chained = chained(system_table.boot_services(), image);
    #[cfg(feature = "usb-installer")]
    let live = if chained.is_none() && portable::offered(system_table.boot_services(), image) { portable::start(&mut system_table, image) } else { None };
    #[cfg(feature = "usb-installer")]
    let installing = live.is_some();
    #[cfg(not(feature = "usb-installer"))]
    let installing = false;
    match chained {
        None if installing => {}
        None => {
            say(&system_table, format_args!("STARTED; READING THE KERNEL AND THE SERVICES FROM ITS OWN VOLUME"));
            mark(system_table.boot_services(), image, mark::Stage::Started);
        }
        Some(c) => {
            let _ = writeln!(Serial, "\r\nBOOT: SLOT {}'S OWN LOADER, STARTED BY THE LOADER AT EFI/BOOT/{}\r", c.slot as char, if c.trial { ", ON TRIAL" } else { "" });
            say(&system_table, format_args!("SLOT {}'S OWN LOADER STARTED; READING ITS KERNEL AND SERVICES", c.slot as char));
        }
    }
    // When asked, time to read what the firmware printed above this line before the loader's own lines push it out of
    // the small text console (the MacBook Pro, 2026-10-09).
    let pause_s = if installing { 0 } else { photo_pause_s(system_table.boot_services(), image) };
    let (link_present, link_words) = if installing { (0, [0; abi::LINK_WORDS_MAX]) } else { link_conf(system_table.boot_services(), image) };
    if pause_s > 0 && chained.is_none() {
        say(&system_table, format_args!("A PAUSE OF {} S: THE LINES ABOVE ARE THE FIRMWARE'S", pause_s));
        system_table.boot_services().stall(pause_s as usize * 1_000_000);
    }
    let safe = !installing && match chained { Some(c) => c.safe, None => safe_start(&mut system_table) };
    let loaded = {
        let boot_services = system_table.boot_services();
        (|| -> Result<_, (&'static str, &'static str)> {
            // The volume this loader was read from (211-KRN-0012), not the first one the firmware lists: that may be
            // another disk's EFI partition, such as a Mac's internal disk.
            let mut sfs = own_file_system(boot_services, image).ok_or(("boot volume", "no file system on the loader's device"))?;
            let mut root = sfs.open_volume().map_err(|_| ("boot volume", "cannot open"))?;
            let file_buf_addr = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, FILE_BUFFER_PAGES).map_err(|_| ("file buffer", "out of memory"))?;
            let file_buf = unsafe { core::slice::from_raw_parts_mut(file_buf_addr as *mut u8, FILE_BUFFER_PAGES * 4096) };
            let manifest_addr = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, MANIFEST_PAGES).map_err(|_| ("MANIFEST", "out of memory"))?;
            let manifest_buf = unsafe { core::slice::from_raw_parts_mut(manifest_addr as *mut u8, MANIFEST_PAGES * 4096) };
            #[cfg(feature = "usb-installer")]
            if let Some(ref live) = live {
                let boot = checked_keys("INSTALL", 0, |name, buf| live.read(name, buf).map(|b| b.len()))?;
                return checked_set(boot_services, |name, buf| live.read(name, buf), &boot, file_buf, manifest_buf)
                    .map(|(entry, programs, digest, launch)| (entry, programs, Some((b'A', false)), digest, launch));
            }
            // A volume with boot records boots a slot; one without, as before them, its root (351-UPD-0006). A slot's
            // own loader loads its slot, and gives its buffers back when it cannot: the loader that started it goes on.
            let set = match chained {
                Some(c) => volume_keys(&mut root, slot_dir(c.slot), 0).and_then(|boot| load_set(boot_services, &mut root, slot_dir(c.slot), &boot, file_buf, manifest_buf))
                    .map(|(entry, programs, digest, launch)| (entry, programs, Some((c.slot, c.trial)), digest, launch)),
                None => match load_slots(boot_services, image, safe, &mut root, file_buf, manifest_buf) {
                    Some(slot) => slot.map(|(entry, programs, slot, trial, digest, launch)| (entry, programs, Some((slot, trial)), digest, launch)),
                    None => volume_keys(&mut root, "", 0).and_then(|boot| load_set(boot_services, &mut root, "", &boot, file_buf, manifest_buf))
                        .map(|(entry, programs, digest, launch)| (entry, programs, None, digest, launch)),
                },
            };
            if set.is_err() && chained.is_some() {
                let _ = unsafe { boot_services.free_pages(file_buf_addr, FILE_BUFFER_PAGES) };
                let _ = unsafe { boot_services.free_pages(manifest_addr, MANIFEST_PAGES) };
            }
            set
        })()
    };
    let (kernel_entry, programs, slot, digest, launch) = match (loaded, chained) {
        (Ok(loaded), _) => loaded,
        (Err((file, reason)), Some(c)) => return back(&system_table, c, file, reason),
        (Err((file, reason)), None) => fail(&mut system_table, file, reason),
    };
    if !installing { mark(system_table.boot_services(), image, mark::Stage::Read); }
    // Where the system came from and which copy runs, for the kernel and vfs_server (211-KRN-0012, 351-KRN-0014).
    let boot_volume = boot_volume(system_table.boot_services(), image);
    #[cfg(feature = "usb-installer")]
    let boot_volume = live.as_ref().map_or(boot_volume, |l| l.volume);
    let boot_slot = BootSlot { slot: match slot { Some((b'A', _)) => BOOT_SLOT_A, Some(_) => BOOT_SLOT_B, None => BOOT_SLOT_ROOT },
                               trial: slot.is_some_and(|(_, trial)| trial) as u32, deadline_s: TRIAL_DEADLINE_S, manifest: digest };
    let _ = writeln!(Serial, "BOOT: VOLUME {} PARTITION {} AT LBA {}\r", match boot_volume.kind { VOLUME_MBR => "MBR", VOLUME_GPT => "GPT", VOLUME_ELTORITO => "EL TORITO", _ => "UNKNOWN" }, boot_volume.partition, boot_volume.start);
    // A live boot (352-KRN-0268): from an El Torito entry, the volume is read into memory for the running system.
    let (live_volume, live_volume_len) = if boot_volume.kind != VOLUME_ELTORITO { (0, 0) } else {
        #[cfg(feature = "usb-installer")]
        let loaded_volume = live.as_ref().map(|l| (l.address, l.bytes));
        #[cfg(not(feature = "usb-installer"))]
        let loaded_volume = None;
        match loaded_volume.map(Ok).unwrap_or_else(|| live_volume(system_table.boot_services(), image)) {
            Ok((address, bytes)) => { let _ = writeln!(Serial, "BOOT: THE VOLUME READ INTO MEMORY: {} KB\r", bytes / 1024); (address, bytes) }
            Err(why) => { let _ = writeln!(Serial, "BOOT: THE VOLUME NOT READ INTO MEMORY: {}\r", why); (0, 0) }
        }
    };
    if let Some((slot, trial)) = slot {
        let _ = writeln!(Serial, "BOOT: SLOT {} LOADED{}\r", slot as char, if trial { " ON TRIAL" } else { "" });
        say(&system_table, format_args!("SLOT {}{}", slot as char, if trial { ", ON TRIAL" } else { "" }));
    }
    say(&system_table, format_args!("KERNEL AND {} SERVICES READ", programs.iter().filter(|p| p.len > 0).count()));
    // No graphics output at all (U-Boot drives no display on a board whose panel it does not know): on aarch64 the
    // system starts without a screen, its console on the serial line (100000-PRT-0009); x86 stops as before.
    let asked = displays_asked(system_table.boot_services(), image);
    let mut screens = Screens { modes: [0; abi::SCREEN_MODES_MAX], count: 0, asked: 0, choice: abi::SCREEN_AUTO };
    let display = match (select_display(&system_table, asked, &mut screens), chained) {
        (Ok(display), _) => Some(display),
        #[cfg(target_arch = "aarch64")]
        (Err("no graphics output"), _) => {
            say(&system_table, format_args!("NO GRAPHICS OUTPUT: STARTING WITHOUT A SCREEN"));
            let _ = writeln!(Serial, "BOOT: NO GRAPHICS OUTPUT: STARTING WITHOUT A SCREEN\r");
            None
        }
        (Err(reason), Some(c)) => return back(&system_table, c, "display", reason),
        (Err(reason), None) => fail(&mut system_table, "display", reason),
    };
    let (fb_ptr, (width, height, stride), (pixel_format, pixel_masks)) = match display {
        Some((fb_ptr, mode)) => (fb_ptr, (mode.resolution().0, mode.resolution().1, mode.stride()), match (mode.pixel_format(), mode.pixel_bitmask()) {
            (PixelFormat::Rgb, _) => (PIXEL_RGB, [0; 3]),
            (PixelFormat::Bitmask, Some(m)) => (PIXEL_BITMASK, [m.red, m.green, m.blue]),
            _ => (PIXEL_BGR, [0; 3]),
        }),
        None => (core::ptr::null_mut(), (0, 0, 0), (PIXEL_BGR, [0; 3])),
    };
    // The ACPI 2.0 root pointer (or the 1.0 one), for the kernel's reset register.
    let acpi_rsdp = system_table.config_table().iter().find(|e| e.guid == uefi::table::cfg::ACPI2_GUID).or_else(|| system_table.config_table().iter().find(|e| e.guid == uefi::table::cfg::ACPI_GUID)).map_or(0, |e| e.address as u64);
    // The runtime services table: the kernel calls its variable services after boot services end (351-KRN-0027).
    let efi_runtime = system_table.runtime_services() as *const _ as u64;
    // The device tree a board without ACPI gives, read by the kernel's board code (210-KRN-0029, for 210-APL-0002).
    let device_tree = system_table.config_table().iter().find(|e| e.guid == uefi::guid!("b1b621d5-f19c-41a5-830b-d9152c69aae0")).map_or(0, |e| e.address as u64);
    if device_tree != 0 {
        let size = unsafe { u32::from_be(core::ptr::read_unaligned((device_tree + 4) as *const u32)) };
        let _ = writeln!(Serial, "BOOT: DEVICE TREE AT {:#x}, {} BYTES\r", device_tree, size);
    }
    let (random_source, random_seed) = random_seed(system_table.boot_services(), image, device_tree, !installing);
    let (boot_info, kernel_stack, cpu_count) = {
        let boot_services = system_table.boot_services();
        let heap_len = 64 * 1024 * 1024; let heap_ptr = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, heap_len / 4096).unwrap() as *mut u8; let (ap_trampoline, apic_ids, cpu_count) = processors(boot_services);
        let handoff = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, 65).unwrap() as usize; let memory_map = boot_services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, MEMORY_MAP_PAGES).unwrap() as *mut StatPhys;
        // On AArch64 the kernel discovers secondary CPUs from MADT or FDT after EFI has exited (100005-KRN-0420).
        let cpu_limit = if cfg!(target_arch = "aarch64") { 256 } else { cpu_count };
        let mut info = handoff::base(programs[0], heap_ptr, heap_len, memory_map, device_tree, cpu_limit, apic_ids);
        info.programs[1..].copy_from_slice(&programs[1..abi::BOOT_PREFIX_IMAGES]);
        info.extra_programs.copy_from_slice(&programs[abi::BOOT_PREFIX_IMAGES..abi::BOOT_IMAGES]);
        (info.fb_ptr, info.width, info.height, info.stride) = (fb_ptr, width, height, stride);
        (info.pixel_format, info.pixel_masks) = (pixel_format, pixel_masks);
        (info.screen_modes, info.screen_mode_count) = (screens.modes, screens.count);
        (info.screen_asked, info.screen_choice) = (screens.asked, screens.choice);
        (info.ap_trampoline, info.acpi_rsdp, info.efi_runtime) = (ap_trampoline, acpi_rsdp, efi_runtime);
        (info.boot_volume, info.boot_slot, info.launch) = (boot_volume, boot_slot, launch);
        (info.photo_pause_s, info.link_present, info.link_words) = (pause_s, link_present, link_words);
        info.boot_flags = if safe { BOOT_SAFE } else { 0 };
        (info.live_volume, info.live_volume_len) = (live_volume, live_volume_len);
        (info.random_source, info.random_seed) = (random_source, random_seed);
        unsafe { (handoff as *mut BootInfo).write(info); } (handoff, handoff + 65 * 4096, cpu_count)
    };
    // When asked, time for a photo of these lines before the screen changes (211-PRT-0004).
    if pause_s > 0 {
        say(&system_table, format_args!("{} CPUS; A PAUSE OF {} S FOR A PHOTO OF THESE LINES", cpu_count, pause_s));
        system_table.boot_services().stall(pause_s as usize * 1_000_000);
    }
    if !installing { mark(system_table.boot_services(), image, mark::Stage::Handover); }
    // After the last read of the disk: an NVMe controller the firmware left running is stopped (205-PRT-0023).
    #[cfg(target_arch = "aarch64")] stop_nvme(&system_table, image);
    say(&system_table, format_args!("{} CPUS; EXITING BOOT SERVICES", cpu_count));
    keep_said(&system_table);
    BOOT_TABLE.store(core::ptr::null_mut(), Relaxed);
    let (_system_table, memory_map) = system_table.exit_boot_services(MemoryType::LOADER_DATA);
    // The final memory map, after boot services are gone, as the kernel will see the machine.
    unsafe {
        let info = boot_info as *mut BootInfo; let capacity = MEMORY_MAP_PAGES * 4096 / core::mem::size_of::<StatPhys>();
        for (index, entry) in memory_map.entries().take(capacity).enumerate() {
            (*info).memory_map.cast_mut().add(index).write(StatPhys { kind: entry.ty.0, index: index as u32, start: entry.phys_start, pages: entry.page_count });
            (*info).memory_map_len = index + 1;
        }
    }
    #[cfg(target_arch = "x86_64")]
    unsafe { core::arch::asm!("cli", "mov rsp, rcx", "xor ebp, ebp", "call rax", in("rax") kernel_entry, in("rcx") kernel_stack, in("rdi") boot_info, options(noreturn)); }
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("msr daifset, #0xf", "mov sp, x1", "mov x29, xzr", "mov x30, xzr", "br x2", in("x0") boot_info, in("x1") kernel_stack, in("x2") kernel_entry, options(noreturn)); }
}
// Each NVMe function (class 01:08:02) the firmware left enabled: a normal shutdown, then disabled, so that no queue of
// the firmware's lives on in memory the kernel takes back (205-PRT-0023, KRN's answer of 2026-12-16). One line each.
#[cfg(target_arch = "aarch64")]
fn stop_nvme(system_table: &SystemTable<Boot>, image: Handle) {
    struct Bar<'a>(*mut pci_io::PciIo, &'a BootServices);
    impl nvme_stop::Regs for Bar<'_> {
        fn read(&mut self, offset: u32) -> Option<u32> {
            let mut value = 0u32;
            unsafe { ((*self.0).mem_read)(self.0, pci_io::WIDTH_32, 0, offset as u64, 1, &mut value as *mut u32 as *mut c_void) }.is_success().then_some(value)
        }
        fn write(&mut self, offset: u32, value: u32) -> Option<()> {
            let mut value = value;
            unsafe { ((*self.0).mem_write)(self.0, pci_io::WIDTH_32, 0, offset as u64, 1, &mut value as *mut u32 as *mut c_void) }.is_success().then_some(())
        }
        fn pause(&mut self, us: u32) { self.1.stall(us as usize); }
    }
    let services = system_table.boot_services();
    let Ok(handles) = services.locate_handle_buffer(SearchType::ByProtocol(&<pci_io::PciIo as uefi::Identify>::GUID)) else { return };
    for handle in handles.iter().copied() {
        let params = OpenProtocolParams { handle, agent: image, controller: None };
        let Ok(mut opened) = (unsafe { services.open_protocol::<pci_io::PciIo>(params, OpenProtocolAttributes::GetProtocol) }) else { continue };
        let pci: *mut pci_io::PciIo = &mut *opened;
        let mut class = 0u32;
        if unsafe { ((*pci).pci_read)(pci, pci_io::WIDTH_32, 8, 1, &mut class as *mut u32 as *mut c_void) }.is_error() || class >> 8 != 0x01_0802 { continue; }
        let (mut segment, mut bus, mut device, mut function) = (0usize, 0usize, 0usize, 0usize);
        let _ = unsafe { ((*pci).location)(pci, &mut segment, &mut bus, &mut device, &mut function) };
        let mut line = Said([0; 256], 0);
        let _ = match nvme_stop::stop(&mut Bar(pci, services)) {
            nvme_stop::Outcome::Idle { cc, csts } => write!(line, "LEFT DISABLED BY THE FIRMWARE (CC {:#X}, CSTS {:#X}): NOTHING WRITTEN", cc, csts),
            nvme_stop::Outcome::Refused { cc, csts } => write!(line, "UNREADABLE OR IN A FATAL STATE (CC {:#X}, CSTS {:#X}): NOT TOUCHED", cc, csts),
            nvme_stop::Outcome::Failed { at } => write!(line, "A REGISTER ACCESS AT +{:#X} FAILED DURING THE STOP", at),
            nvme_stop::Outcome::Stopped { shutdown_confirmed, shutdown_ms, disable_ms, cc, csts } => write!(line, "SHUT DOWN ({} IN {} MS) AND DISABLED IN {} MS BEFORE THE HANDOVER: CC {:#X}, CSTS {:#X}",
                if shutdown_confirmed { "COMPLETE" } else { "NOT CONFIRMED" }, shutdown_ms, disable_ms, cc, csts),
            nvme_stop::Outcome::StillReady { cc, csts } => write!(line, "STILL READY AT CAP.TO AFTER CC.EN WAS CLEARED (CC {:#X}, CSTS {:#X})", cc, csts),
        };
        let text = core::str::from_utf8(&line.0[..line.1]).unwrap_or("?");
        say(system_table, format_args!("NVME {:02X}:{:02X}.{:X}: {}", bus, device, function, text));
        let _ = writeln!(Serial, "BOOT: NVME {:02X}:{:02X}.{:X}: {}\r", bus, device, function, text);
    }
}

#[panic_handler] fn panic(info: &PanicInfo) -> ! {
    let _ = writeln!(Serial, "\r\nBOOT PANIC: {}\r", info);
    // Taken once: a panic inside the console's own write ends on the serial line.
    if let Some(mut system_table) = unsafe { SystemTable::<Boot>::from_ptr(BOOT_TABLE.swap(core::ptr::null_mut(), Relaxed)) } {
        show_text(&system_table);
        let _ = writeln!(system_table.stdout(), "BOOT PANIC: {}", info);
    }
    halt()
}
#[no_mangle] pub extern "C" fn wcslen(mut s: *const u16) -> usize { let mut len = 0; unsafe { while *s != 0 { len += 1; s = s.add(1); } } len }
