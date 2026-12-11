#![no_std]
#![no_main]
use core::{fmt::Write, panic::PanicInfo};
use sha2::{Digest, Sha256};
use uefi::{prelude::*, CStr16, Identify};
use uefi::proto::{console::gop::GraphicsOutput, device_path::{build, DevicePath}, media::{file::{Directory, File, FileAttribute, FileMode, FileType, RegularFile}, fs::SimpleFileSystem}};
use uefi::table::{boot::{AllocateType, BootServices, LoadImageSource, MemoryType, OpenProtocolAttributes, OpenProtocolParams, SearchType}, runtime::ResetType};
#[path = "../../../../common/fdt.rs"] mod fdt;

const FDT_GUID: uefi::Guid = uefi::guid!("b1b621d5-f19c-41a5-830b-d9152c69aae0");
const LOG_BYTES: usize = 65536;
// AArch64 EDK2 requires reserved allocations to use its 64 KiB runtime granularity.
const RESERVE_GRANULE: u64 = 65536;

struct Log { file: RegularFile, used: usize }
impl Write for Log {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        if text.len() > LOG_BYTES - self.used { return Err(core::fmt::Error); }
        self.file.write(text.as_bytes()).map_err(|_| core::fmt::Error)?;
        self.used += text.len();
        Ok(())
    }
}
impl Log {
    fn sync(&mut self) -> Result<(), Status> { self.file.flush().map_err(|e| e.status()) }
}

fn regular(root: &mut Directory, name: &CStr16, mode: FileMode) -> Result<RegularFile, Status> {
    match root.open(name, mode, FileAttribute::empty()).and_then(|h| h.into_type()).map_err(|e| e.status())? {
        FileType::Regular(file) => Ok(file),
        _ => Err(Status::INVALID_PARAMETER),
    }
}

fn read(root: &mut Directory, name: &CStr16, out: &mut [u8]) -> Result<usize, Status> {
    let mut file = regular(root, name, FileMode::Read)?;
    let mut used = 0;
    while used < out.len() {
        let size = file.read(&mut out[used..]).map_err(|e| e.status())?;
        if size == 0 { return Ok(used); }
        used += size;
    }
    let mut extra = [0u8; 1];
    if file.read(&mut extra).map_err(|e| e.status())? != 0 { return Err(Status::BAD_BUFFER_SIZE); }
    Ok(used)
}

fn log_map(bs: &BootServices, log: &mut Log, buffer: &mut [u8]) -> Result<(), Status> {
    let map = bs.memory_map(buffer).map_err(|e| e.status())?;
    writeln!(log, "UEFI memory map before child loading (not the final ExitBootServices map):").map_err(|_| Status::DEVICE_ERROR)?;
    for m in map.entries() {
        writeln!(log, "{:?} {:#018x} pages={} attributes={:?}", m.ty, m.phys_start, m.page_count, m.att).map_err(|_| Status::DEVICE_ERROR)?;
    }
    Ok(())
}

fn log_registers(log: &mut Log, el: u64) -> Result<(), Status> {
    let (sctlr, tcr, ttbr0, mair, mmfr0): (u64, u64, u64, u64, u64);
    unsafe {
        match el {
            1 => core::arch::asm!("mrs {}, sctlr_el1", "mrs {}, tcr_el1", "mrs {}, ttbr0_el1", "mrs {}, mair_el1", "mrs {}, id_aa64mmfr0_el1",
                out(reg) sctlr, out(reg) tcr, out(reg) ttbr0, out(reg) mair, out(reg) mmfr0, options(nomem, nostack, preserves_flags)),
            2 => core::arch::asm!("mrs {}, sctlr_el2", "mrs {}, tcr_el2", "mrs {}, ttbr0_el2", "mrs {}, mair_el2", "mrs {}, id_aa64mmfr0_el1",
                out(reg) sctlr, out(reg) tcr, out(reg) ttbr0, out(reg) mair, out(reg) mmfr0, options(nomem, nostack, preserves_flags)),
            _ => return Err(Status::UNSUPPORTED),
        }
    }
    writeln!(log, "MMU: EL{} SCTLR={:#x} TCR={:#x} TTBR0={:#x} MAIR={:#x} MMFR0={:#x}", el, sctlr, tcr, ttbr0, mair, mmfr0).map_err(|_| Status::DEVICE_ERROR)?;
    log.sync()
}

fn target(bs: &BootServices, image: Handle) -> Result<Handle, Status> {
    let handles = bs.locate_handle_buffer(SearchType::ByProtocol(&SimpleFileSystem::GUID)).map_err(|e| e.status())?;
    let mut found = None;
    for handle in handles.iter().copied() {
        let params = OpenProtocolParams { handle, agent: image, controller: None };
        let Ok(mut fs) = (unsafe { bs.open_protocol::<SimpleFileSystem>(params, OpenProtocolAttributes::GetProtocol) }) else { continue };
        let Ok(mut root) = fs.open_volume() else { continue };
        let mut mark = [0u8; 64];
        if read(&mut root, cstr16!("MINDTARGET"), &mut mark).ok().is_some_and(|n| &mark[..n] == b"MIND-A733-VOLUME 1\n") {
            if found.is_some() { return Err(Status::INVALID_PARAMETER); }
            found = Some(handle);
        }
    }
    found.ok_or(Status::NOT_FOUND)
}

fn log_usb(tree: &fdt::Tree, log: &mut Log) -> Result<(), Status> {
    // Read only qualified A733 controller pages, before firmware drivers exit.
    for (name, base) in [("allwinner,sunxi-ehci0", 0x04101000usize), ("allwinner,sunxi-ehci1", 0x04200000)] {
        if tree.find(|n| n.compatible(&[name]) && n.enabled()
            && n.reg().is_some_and(|mut r| r.next() == Some((base as u64, 0xfff)))).is_none() { continue; }
        write!(log, "USB before EBS {:#x}:", base).map_err(|_| Status::DEVICE_ERROR)?;
        for offset in [0, 4, 8, 0x10, 0x14, 0x18, 0x50, 0x400, 0x404, 0x408] {
            let value = unsafe { core::ptr::read_volatile((base + offset) as *const u32) };
            write!(log, " +{:x}={:08x}", offset, value).map_err(|_| Status::DEVICE_ERROR)?;
        }
        writeln!(log).map_err(|_| Status::DEVICE_ERROR)?;
        log.sync()?;
    }
    Ok(())
}

fn log_mmc(tree: &fdt::Tree, log: &mut Log) -> Result<(), Status> {
    let qualified = |name, base, span| tree.find(|n| n.compatible(&[name]) && n.enabled()
        && n.reg().is_some_and(|mut r| r.next() == Some((base, span)) && r.next().is_none())).is_some();
    if !qualified("allwinner,sun60iw2-ccu", 0x02002000, 0x2000)
        || !qualified("allwinner,sun60iw2-pinctrl", 0x02000000, 0x600)
        || !qualified("allwinner,sunxi-mmc-v5p3x", 0x04020000, 0x1000) { return Ok(()); }
    let snapshot = |log: &mut Log, label: &str, base: usize, offsets: &[usize]| -> Result<(), Status> {
        write!(log, "{} before EBS {:#x}:", label, base).map_err(|_| Status::DEVICE_ERROR)?;
        for &offset in offsets {
            let value = unsafe { core::ptr::read_volatile((base + offset) as *const u32) };
            write!(log, " +{:x}={:08x}", offset, value).map_err(|_| Status::DEVICE_ERROR)?;
        }
        writeln!(log).map_err(|_| Status::DEVICE_ERROR)?;
        log.sync()
    };
    snapshot(log, "SD CCU", 0x02002000, &[0x59c, 0x5c0, 0x5e0, 0xd00, 0xd0c])?;
    snapshot(log, "SD pins", 0x02000000, &[0x40, 0x300, 0x310, 0x330])?;
    let module = unsafe { core::ptr::read_volatile(0x02002d00 as *const u32) };
    let bus = unsafe { core::ptr::read_volatile(0x02002d0c as *const u32) };
    if module & (1 << 31) == 0 || bus & 0x10001 != 0x10001 {
        writeln!(log, "SD controller not read: clock or reset not enabled").map_err(|_| Status::DEVICE_ERROR)?;
        return log.sync();
    }
    // Status only: no FIFO, response consumption, command or write to the controller or card.
    snapshot(log, "SD controller", 0x04020000, &[0, 4, 0xc, 0x30, 0x38, 0x3c, 0x5c, 0x80, 0x8c, 0x100, 0x140, 0x144, 0x300])
}

fn run(image: Handle, st: &SystemTable<Boot>) -> Result<(), Status> {
    let bs = st.boot_services();
    let mut fs = bs.get_image_file_system(image).map_err(|e| e.status())?;
    let mut root = fs.open_volume().map_err(|e| e.status())?;
    let mut file = regular(&mut root, cstr16!("TRIAL.LOG"), FileMode::ReadWrite)?;
    file.set_position(0).map_err(|e| e.status())?;
    let mut log = Log { file, used: 0 };
    writeln!(log, "MIND A733 PROBE 1\nFirmware: {:?} revision={}", st.firmware_vendor(), st.firmware_revision()).map_err(|_| Status::DEVICE_ERROR)?;
    log.sync()?;
    let result = (|| {
        let mut mode = [0u8; 16];
        let n = read(&mut root, cstr16!("TRIAL.MODE"), &mut mode)?;
        let chain = match &mode[..n] { b"probe\n" => false, b"mind\n" => true, _ => return Err(Status::INVALID_PARAMETER) };
        let current_el: u64;
        unsafe { core::arch::asm!("mrs {}, CurrentEL", out(reg) current_el, options(nomem, nostack)); }
        writeln!(log, "Entry EL{}; chain={}", current_el >> 2, chain).map_err(|_| Status::DEVICE_ERROR)?;
        log_registers(&mut log, current_el >> 2)?;
        let address = bs.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::ACPI_RECLAIM, 256).map_err(|e| e.status())?;
        let data = unsafe { core::slice::from_raw_parts_mut(address as *mut u8, 1024 * 1024) };
        let n = read(&mut root, cstr16!("BOARD.DTB"), data)?;
        let tree = fdt::Tree::open(&data[..n]).filter(|t| t.size == n && t.walk(|_| true)).ok_or(Status::COMPROMISED_DATA)?;
        if !tree.at_path(b"/").is_some_and(|r| r.compatible(&["xunlong,orangepi-4-pro"])) { return Err(Status::UNSUPPORTED); }
        let mut cpus = [0u64; 8];
        let mut seen = 0;
        let (online, skipped) = fdt::cpus(&tree, |id| { if seen < cpus.len() { cpus[seen] = id; } seen += 1; });
        if online != 8 || skipped != 0 || !cpus.iter().enumerate().all(|(i, id)| *id == (i as u64) << 8) { return Err(Status::UNSUPPORTED); }
        writeln!(log, "DT at {:#x}, {} bytes; SHA256={:x}; CPUs={:?}", address, n, Sha256::digest(&data[..n]), cpus).map_err(|_| Status::DEVICE_ERROR)?;
        log_usb(&tree, &mut log)?;
        log_mmc(&tree, &mut log)?;
        let map_address = bs.allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, 16).map_err(|e| e.status())?;
        let map_buffer = unsafe { core::slice::from_raw_parts_mut(map_address as *mut u8, 65536) };
        log_map(bs, &mut log, map_buffer)?;
        let mut valid = true;
        let mut bl31 = false;
        fdt::reserved(&tree, |base, size| {
            bl31 |= base == 0x48000000 && size == 0x1000000;
            let Some(end) = base.checked_add(size).and_then(|v| v.checked_add(RESERVE_GRANULE - 1)).map(|v| v & !(RESERVE_GRANULE - 1)) else { valid = false; return };
            let base = base & !(RESERVE_GRANULE - 1);
            if size == 0 { valid = false; return; }
            let Ok(map) = bs.memory_map(map_buffer) else { valid = false; return };
            let mut covered = 0;
            let mut protected = true;
            for m in map.entries() {
                let Some(top) = m.page_count.checked_mul(4096).and_then(|s| m.phys_start.checked_add(s)) else { valid = false; return };
                let length = top.min(end).saturating_sub(m.phys_start.max(base));
                if length > 0 {
                    covered += length;
                    if m.ty == MemoryType::CONVENTIONAL {
                        let start = m.phys_start.max(base);
                        if let Err(error) = bs.allocate_pages(AllocateType::Address(start), MemoryType::RESERVED, (length / 4096) as usize) {
                            protected = false;
                            let _ = writeln!(log, "Reserve {:#x}+{:#x} failed: {:?}", start, length, error.status());
                        }
                    } else {
                        if !matches!(m.ty, MemoryType::RESERVED | MemoryType::UNUSABLE) {
                            protected = false;
                            let _ = writeln!(log, "Reservation overlaps {:?} at {:#x}", m.ty, m.phys_start);
                        }
                    }
                }
            }
            protected &= covered == end - base;
            valid &= protected;
            let _ = writeln!(log, "DT reserved {:#x}..{:#x}; covered={:#x}; protected before MIND={}", base, end, covered, protected);
        });
        if !valid || !bl31 { return Err(Status::COMPROMISED_DATA); }
        unsafe { bs.install_configuration_table(&FDT_GUID, address as *const core::ffi::c_void) }.map_err(|e| e.status())?;
        if let Ok(handles) = bs.locate_handle_buffer(SearchType::ByProtocol(&GraphicsOutput::GUID)) {
            for handle in handles.iter().copied() {
                let params = OpenProtocolParams { handle, agent: image, controller: None };
                if let Ok(mut gop) = unsafe { bs.open_protocol::<GraphicsOutput>(params, OpenProtocolAttributes::GetProtocol) } {
                    let info = gop.current_mode_info();
                    writeln!(log, "GOP {:?}, stride={}, format={:?}", info.resolution(), info.stride(), info.pixel_format()).map_err(|_| Status::DEVICE_ERROR)?;
                    if info.pixel_format() != uefi::proto::console::gop::PixelFormat::BltOnly {
                        let mut fb = gop.frame_buffer();
                        writeln!(log, "Framebuffer {:#x}, {} bytes", fb.as_mut_ptr() as usize, fb.size()).map_err(|_| Status::DEVICE_ERROR)?;
                    }
                }
            }
        }
        log_map(bs, &mut log, map_buffer)?;
        writeln!(log, "FDT INSTALLED; PROBE COMPLETE").map_err(|_| Status::DEVICE_ERROR)?;
        log.sync()?;
        if !chain { return Ok(()); }
        let handle = target(bs, image)?;
        let params = OpenProtocolParams { handle, agent: image, controller: None };
        let device_path = unsafe { bs.open_protocol::<DevicePath>(params, OpenProtocolAttributes::GetProtocol) }.map_err(|e| e.status())?;
        let mut full = [core::mem::MaybeUninit::<u8>::uninit(); 1024];
        let mut builder = build::DevicePathBuilder::with_buf(&mut full);
        for node in device_path.node_iter() { builder = builder.push(&node).map_err(|_| Status::BAD_BUFFER_SIZE)?; }
        let path = builder.push(&build::media::FilePath { path_name: cstr16!("\\EFI\\BOOT\\BOOTAA64.EFI") }).and_then(|b| b.finalize()).map_err(|_| Status::BAD_BUFFER_SIZE)?;
        let child = bs.load_image(image, LoadImageSource::FromDevicePath { device_path: path, from_boot_manager: false }).map_err(|e| e.status())?;
        writeln!(log, "MIND LOADED; STARTING (kernel entry not yet observed)").map_err(|_| Status::DEVICE_ERROR)?;
        log.sync()?;
        bs.start_image(child).map_err(|e| e.status())?;
        Err(Status::ABORTED)
    })();
    if let Err(status) = result { let _ = writeln!(log, "REFUSED: {:?}", status); let _ = log.sync(); }
    result
}

#[entry]
fn main(image: Handle, mut st: SystemTable<Boot>) -> Status {
    let _ = st.stdout().reset(false);
    let _ = writeln!(st.stdout(), "MIND A733: recording firmware handoff to TRIAL.LOG");
    let result = run(image, &st);
    let _ = writeln!(st.stdout(), "MIND A733 probe: {:?}; returning to Ubuntu in 3 seconds", result);
    st.boot_services().stall(3_000_000);
    st.runtime_services().reset(ResetType::COLD, Status::SUCCESS, None)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! { loop { core::hint::spin_loop(); } }
