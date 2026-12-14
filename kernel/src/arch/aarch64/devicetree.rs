// The board from the device tree (100000-PRT-0009), when the firmware gives no ACPI (U-Boot's UEFI; Tow-Boot on the
// PinePhone): the GIC, the virtual timer's interrupt, the CPUs PSCI starts and its conduit, the console `stdout-path`
// names, a PL031, a generic ECAM and the reserved ranges, read by common/fdt.rs into board.rs's one record, as acpi.rs
// fills it from the MADT, GTDT, FADT, SPCR and MCFG; and the device nodes init may lend (100000-KRN-0171). The tree is
// untrusted: what lies outside the identity map is not used, and a node is lent only by its own pages (scheduler.rs).
use super::{acpi, board, fdt};
use core::fmt::Write;
use core::sync::atomic::Ordering;

const WINDOW: u64 = crate::mmu::IDENTITY_END;
// A device address the kernel can reach (its identity map), else 0: not used.
fn mapped(address: u64) -> usize { if address != 0 && address < WINDOW { address as usize } else { 0 } }

// The blob at `address`, its size from its header: at most 16 MiB, within the identity map.
pub(super) unsafe fn blob(address: u64) -> Option<&'static [u8]> {
    if address == 0 || address.checked_add(40)? > WINDOW { return None; }
    let size = fdt::total_size(core::slice::from_raw_parts(address as *const u8, 40))?;
    if size < 40 || size > 1 << 24 || address.checked_add(size as u64)? > WINDOW { return None; }
    Some(core::slice::from_raw_parts(address as *const u8, size))
}

/// Open the warm-reset log only on a reserved device mapping, before a task can run.
pub unsafe fn start_log(info: &crate::BootInfo) {
    let Some(tree) = blob(info.device_tree).and_then(fdt::Tree::open) else { return };
    extern "C" { static __kernel_end: u8; }
    let image = (crate::_start as *const () as u64, core::ptr::addr_of!(__kernel_end) as u64);
    let map = core::slice::from_raw_parts(info.memory_map, info.memory_map_len);
    match fdt::log_range(&tree, WINDOW, image, |s, e| {
        if crate::platform::kernel_owns(s, e) { return Err("KERNEL REGISTERS"); }
        fdt::log_memory(s, e, map.iter().map(|r| (r.kind, r.start, r.pages)), crate::nodes::holds_ram)
    }) {
        Ok(Some((s, n))) => crate::klog::lasting::start(s as usize, n as usize),
        Ok(None) => (),
        Err(reason) => { let _ = writeln!(crate::PanicSerial, "MIND CORE KERNEL: LASTING LOG REFUSED: {}", reason); }
    }
}

/// Fills board.rs from the device tree at `address`; false when there is none the kernel can read.
pub unsafe fn init(address: u64) -> bool {
    let Some(tree) = blob(address).and_then(fdt::Tree::open) else { return false };
    let b = fdt::board(&tree);
    // The console first, so that the lines below reach it.
    if let Some(uart) = b.console {
        let (kind, shift, width) = match uart.kind {
            fdt::UartKind::Pl011 => (board::UART_PL011, 0, 4),
            fdt::UartKind::Ns16550 { shift, width, .. } => (board::UART_16550, shift as usize, width as usize),
        };
        board::set(&board::UART_KIND, kind);
        board::set(&board::UART_SHIFT, shift);
        board::set(&board::UART_WIDTH, width);
        board::set(&board::UART, mapped(uart.base));
        if let Some(spi) = uart.spi { board::set(&board::UART_LINE, spi as usize); }
    }
    if let Some(gic) = b.gic {
        board::set(&board::GIC_VERSION, gic.version as usize);
        board::set(&board::GICD, mapped(gic.distributor));
        if gic.version == 2 {
            board::set(&board::GICC, mapped(gic.cpu_interface));
            board::set(&board::V2M, mapped(gic.v2m));
            board::set(&board::GITS, 0);
            // No interface numbers in the tree: each CPU reads its own from the distributor (interrupts.rs).
            board::INTERFACE_FROM_GIC.store(true, Ordering::Relaxed);
        } else {
            board::set(&board::GICR, mapped(gic.redistributor));
            board::set(&board::GITS, mapped(gic.its));
        }
    }
    if let Some(intid) = b.timer { board::set(&board::TIMER_PPI, intid as usize); }
    if let Some(conduit) = b.psci { acpi::set_conduit(conduit == fdt::Conduit::Smc); }
    if let Some((base, spi)) = b.rtc { board::set(&board::RTC, mapped(base)); if let Some(spi) = spi { board::set(&board::RTC_LINE, spi as usize); } }
    if super::a733_pcie::board(&tree) { super::retained::select(); }
    else if let Some((base, first, last)) = b.ecam { crate::pcicfg::configure(base, first, last); }
    if let Some(w) = b.watchdog { board::set(&board::WATCHDOG, mapped(w.base)); board::set(&board::WATCHDOG_V103, usize::from(w.kind == fdt::WatchdogKind::V103)); }
    if !b.dma_coherent {
        board::DMA_COHERENT.store(false, Ordering::Relaxed);
        crate::serial_print("MIND CORE KERNEL: DMA: NOT COHERENT (NO dma-coherent IN THE TREE): DMA REGIONS MAPPED UNCACHED\n");
    }
    if let Some(led) = b.status_led { board::set(&board::STATUS_LED, mapped(led.port)); board::set(&board::STATUS_PIN, led.pin as usize); }
    if let Some(u) = b.second_uart.filter(|u| mapped(u.base) != 0 && mapped(u.ccu) != 0 && mapped(u.pio) != 0) {
        board::set(&board::SECOND_UART, u.base as usize); board::set(&board::SECOND_LINE, u.spi as usize);
        board::set(&board::SECOND_CCU, u.ccu as usize); board::set(&board::SECOND_PIO, u.pio as usize);
    }
    let mut count = 0;
    let (started, left) = fdt::cpus(&tree, |mpidr| {
        if count < acpi::CPUS.len() {
            acpi::CPUS[count].store(mpidr & 0xFF_00FF_FFFF, Ordering::Relaxed);
            acpi::INTERFACES[count].store(mpidr & 7, Ordering::Relaxed); // until the CPU reads its own
            count += 1;
        }
    });
    acpi::CPU_COUNT.store(count, Ordering::Release);
    let mut reserved = 0;
    fdt::reserved(&tree, |start, size| { if board::reserve(start, size) { reserved += 1; } });
    // The devices init may lend, the console flagged (100000-KRN-0171).
    // The H616's display blocks the Zero 3's tree leaves out, added after the tree's own (100004-KRN-0320).
    let mut display = 0;
    crate::platform_nodes::build(|table| {
        fdt::devices(&tree, |d| {
            let flags = if d.console { crate::abi::NODE_CONSOLE } else { 0 } | if d.more { crate::abi::NODE_MORE } else { 0 };
            table.add(d.compatible, flags, &d.regs[..d.reg_count], &d.lines[..d.line_count]);
        });
        display = table.add_h616_display();
    });
    let nodes = crate::platform_nodes::table();
    let shared = (0..nodes.count()).filter(|&i| (0..nodes.get(i).map_or(0, |n| n.reg_count as usize)).any(|r| nodes.sharer(i, r).is_some())).count();
    let mut out = crate::PanicSerial;
    let uart = match (board::get(&board::UART_KIND), board::get(&board::UART_SHIFT), board::get(&board::UART_WIDTH)) {
        (board::UART_16550, shift, width) => ("16550", shift, width), _ => ("PL011", 0, 4),
    };
    let _ = writeln!(out, "MIND CORE KERNEL: BOARD FROM THE DEVICE TREE: GICV{} GICD={:#x} GICC={:#x} GICR={:#x} ITS={:#x} V2M={:#x} UART={:#x} {} SHIFT {} WIDTH {} LINE {} TIMER PPI {} CPUS {} PSCI {} RTC={:#x} ECAM {} RESERVED {} ENTERED AT EL{}\r",
        board::get(&board::GIC_VERSION), board::get(&board::GICD), board::get(&board::GICC), board::get(&board::GICR), board::get(&board::GITS), board::get(&board::V2M),
        board::get(&board::UART), uart.0, uart.1, uart.2, board::get(&board::UART_LINE), board::get(&board::TIMER_PPI), started,
        match b.psci { Some(fdt::Conduit::Smc) => "SMC", Some(fdt::Conduit::Hvc) => "HVC", None => "NONE" }, board::get(&board::RTC),
        if crate::pcicfg::ecam().is_some() { "YES" } else { "NONE" }, reserved, board::get(&board::ENTRY_EL));
    if display > 0 { let _ = writeln!(out, "MIND CORE KERNEL: THE H616'S {} DISPLAY BLOCKS ADDED AS NODES: THE TREE NAMES NONE\r", display); }
    let _ = writeln!(out, "MIND CORE KERNEL: DEVICE TREE: {} DEVICE NODES TO LEND{}, {} OF THEM SHARING A PAGE WITH ANOTHER: THOSE PAGES ARE LENT TO NONE\r",
        nodes.count(), if nodes.left_out() > 0 { " (MORE LEFT OUT)" } else { "" }, shared);
    if b.console.is_some() && tree.stdout_uses_serial0() { crate::serial_print("MIND CORE KERNEL: DEVICE TREE: CONSOLE FROM serial0 (NO stdout-path)\n"); }
    if b.console.is_none() { crate::serial_print("MIND CORE KERNEL: DEVICE TREE: NO CONSOLE THIS KERNEL DRIVES\n"); }
    if b.gic.is_none() { crate::serial_print("MIND CORE KERNEL: DEVICE TREE: NO GIC OF A KNOWN KIND\n"); }
    if left > 0 { let _ = writeln!(out, "MIND CORE KERNEL: DEVICE TREE: {} CPUS LEFT OUT (NOT STARTED THROUGH PSCI)\r", left); }
    if b.psci.is_none() { crate::serial_print("MIND CORE KERNEL: DEVICE TREE: NO PSCI 0.2: ONE CPU, NO RESTART\n"); }
    // The A64's counter can jump (its erratum): every read of it is retried as Linux does (100000-PRT-0012). Freescale's
    // erratum, whose reads are retried until two agree, is named only.
    match b.timer_erratum {
        Some(fdt::Erratum::Sun50iA64) => {
            board::COUNTER_SUN50I.store(true, Ordering::Relaxed);
            crate::serial_print("MIND CORE KERNEL: DEVICE TREE: THE TIMER NAMES THE A64'S COUNTER ERRATUM: EACH READ RETRIED WHILE ITS LOW BITS ARE ALL ONES OR ZEROS\n");
        }
        Some(fdt::Erratum::FslA008585) => crate::serial_print("MIND CORE KERNEL: DEVICE TREE: THE TIMER NAMES FREESCALE'S COUNTER ERRATUM A-008585, NOT WORKED AROUND\n"),
        None => {}
    }
    if let Some(f) = b.framebuffer { let _ = writeln!(out, "MIND CORE KERNEL: DEVICE TREE: A SIMPLE FRAMEBUFFER {}x{} AT {:#x}, NOT USED\r", f.width, f.height, f.base); }
    true
}

/// The tree's USB controllers the firmware left running, stopped before its boot-services memory, which holds their
/// lists, joins the frame pool (100004-KRN-0307). A range over RAM (`ram`) or past the identity map is not touched.
pub unsafe fn stop_usb(address: u64, ram: impl Fn(u64) -> bool) {
    use super::usb_halt::{self as halt, Kind};
    let Some(tree) = blob(address).and_then(fdt::Tree::open) else { return };
    let mut out = crate::PanicSerial;
    halt::controllers(&tree, |kind, base, size| {
        let at = mapped(base);
        if at == 0 || size < 0x20 || base.saturating_add(size) > WINDOW || ram(base) { return; }
        let read = |offset: usize| core::ptr::read_volatile((at + offset) as *const u32);
        let write = |offset: usize, value: u32| core::ptr::write_volatile((at + offset) as *mut u32, value);
        match kind {
            Kind::Ehci => {
                let op = halt::ehci_operational(read(0));
                if op as u64 + 8 > size { return; }
                let Some(command) = halt::ehci_stop(read(op)) else { return };
                write(op, command);
                let halted = (0..20).any(|_| { super::clock::spin_us(100); read(op + halt::USBSTS) & halt::HALTED != 0 });
                let _ = writeln!(out, "MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE EHCI AT {:#x} RUNNING: {}\r", base, if halted { "HALTED" } else { "NOT HALTED IN 2 MS" });
            }
            Kind::Ohci => {
                let Some(control) = halt::ohci_stop(read(halt::HC_CONTROL)) else { return };
                write(halt::HC_INTERRUPT_DISABLE, 1 << 31);
                write(halt::HC_CONTROL, control);
                let _ = writeln!(out, "MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE OHCI AT {:#x} RUNNING (HCCA AT {:#x}): PUT IN USBRESET\r", base, read(halt::HC_HCCA));
            }
        }
    });
}
