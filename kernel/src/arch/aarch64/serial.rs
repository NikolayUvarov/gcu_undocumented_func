// The boot and diagnostic serial line: the PL011 UART the SPCR names (QEMU `virt`'s by default), or the console a device
// tree's `stdout-path` names, a PL011 or a 16550 in memory (100000-PRT-0010: the A64's DesignWare UART). The firmware
// has set its speed and format up; the kernel only sends.
use super::board;
use core::ptr::{read_volatile, write_volatile};

pub unsafe fn init_serial() {}

// A 16550's register `n`, read or written `width` bytes wide at `n << shift`.
unsafe fn read_16550(base: usize, n: usize) -> u8 {
    let at = base + (n << board::get(&board::UART_SHIFT));
    match board::get(&board::UART_WIDTH) { 4 => read_volatile(at as *const u32) as u8, 2 => read_volatile(at as *const u16) as u8, _ => read_volatile(at as *const u8) }
}
unsafe fn write_16550(base: usize, n: usize, value: u8) {
    let at = base + (n << board::get(&board::UART_SHIFT));
    match board::get(&board::UART_WIDTH) { 4 => write_volatile(at as *mut u32, value as u32), 2 => write_volatile(at as *mut u16, value as u16), _ => write_volatile(at as *mut u8, value) }
}

pub unsafe fn serial_write_byte(b: u8) {
    let uart = board::get(&board::UART);
    if uart == 0 { return; }
    if board::get(&board::UART_KIND) == board::UART_16550 {
        // LSR (5) bit 5: the holding register is empty. Bounded, so a UART that never empties cannot hang the kernel.
        for _ in 0..1_000_000 { if read_16550(uart, 5) & 0x20 != 0 { break; } core::hint::spin_loop(); }
        write_16550(uart, 0, b);
        return;
    }
    while read_volatile((uart + 0x18) as *const u32) & 0x20 != 0 {} // TXFF
    write_volatile(uart as *mut u32, b as u32);
}

// The console as a byte channel (100000-KRN-0222): its received bytes, room to send one, and its interrupts.
pub unsafe fn console_take(out: &mut [u8]) -> usize {
    let (uart, is16550) = (board::get(&board::UART), board::get(&board::UART_KIND) == board::UART_16550);
    // A DesignWare UART's busy-detect interrupt (IIR 7: LCR written while it was busy, by the firmware, as the kernel
    // never writes it) holds the line until USR, register 31, is read. A plain 16550's IIR never reads 7.
    if uart != 0 && is16550 && read_16550(uart, 2) & 0x0F == 0x07 { read_16550(uart, 31); }
    let mut n = 0;
    // 16550: LSR bit 0, data ready; PL011: FR bit 4, the receiver is empty.
    while uart != 0 && n < out.len() && if is16550 { read_16550(uart, 5) & 1 != 0 } else { read_volatile((uart + 0x18) as *const u32) & 0x10 == 0 } {
        out[n] = if is16550 { read_16550(uart, 0) } else { read_volatile(uart as *const u32) as u8 }; n += 1;
    }
    n
}
// 16550: LSR bit 5, the holding register is empty; PL011: FR bit 5, the transmit FIFO is full.
pub unsafe fn console_room() -> bool {
    let uart = board::get(&board::UART);
    uart != 0 && if board::get(&board::UART_KIND) == board::UART_16550 { read_16550(uart, 5) & 0x20 != 0 } else { read_volatile((uart + 0x18) as *const u32) & 0x20 == 0 }
}
// Receive (and its timeout) and transmit interrupts on or off: 16550 IER bits 0 and 1, PL011 IMSC bits 4, 6 and 5. The
// PL011's transmit interrupt is cleared too, as QEMU's sends at once and keeps it up; a pending receive one never is: QEMU
// raises it again only when its FIFO goes from empty to one byte, and the bytes would stay there.
pub unsafe fn console_interrupts(rx: bool, tx: bool) {
    let uart = board::get(&board::UART);
    if uart == 0 { return; }
    if board::get(&board::UART_KIND) == board::UART_16550 { write_16550(uart, 1, rx as u8 | (tx as u8) << 1); return; }
    write_volatile((uart + 0x44) as *mut u32, if rx { 0x20 } else { 0x7FF });
    write_volatile((uart + 0x38) as *mut u32, if rx { 0x50 } else { 0 } | if tx { 0x20 } else { 0 });
}

// UART1 as a second console channel (the H5's, 100004-KRN-0378; the A733's, 205-KRN-0390): a DesignWare 16550 with 32-bit
// registers 4 bytes apart, which the kernel opens once and drives; no write to it is lent.
static SECOND_OPEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
fn second() -> usize { board::get(&board::SECOND_UART) }
fn second_registers() -> crate::nodes::SecondOpen { crate::nodes::second_open(board::get(&board::SECOND_CCU) as u64, board::get(&board::SECOND_PIO) as u64) }
unsafe fn second_get(n: usize) -> u8 { read_volatile((second() + n * 4) as *const u32) as u8 }
unsafe fn second_set(n: usize, value: u8) { write_volatile((second() + n * 4) as *mut u32, value as u32) }

/// Opens the second UART once: its clock the 24 MHz oscillator undivided, else refused; the bus gate, reset and pins each
/// read first, `said` as the firmware left it, and only their bits changed; FIFOs on (receive interrupt at half), RTS/CTS
/// on, 115 200 8N1.
pub unsafe fn second_open(said: &mut dyn FnMut(core::fmt::Arguments)) -> bool {
    if second() == 0 || SECOND_OPEN.load(core::sync::atomic::Ordering::Relaxed) { return second() != 0; }
    let open = second_registers();
    if !open.undivided(read_volatile(open.clock.0 as *const u32)) { return false; }
    for (at, mask, value) in open.writes {
        let old = read_volatile(at as *const u32); said(format_args!("MIND CORE KERNEL: SECOND UART: {:#X} READS {:#010X}, MASK {:#010X} TO {:#010X}\n", at, old, mask, value));
        write_volatile(at as *mut u32, old & !mask | value);
    }
    second_set(1, 0); // IER: no interrupts yet
    second_set(2, 0x87); // FCR: FIFOs on and emptied, the receive interrupt at half full
    second_set(4, 0x22); // MCR: RTS, and the line's own RTS/CTS (AFCE)
    if !second_rate(115_200) { return false; }
    SECOND_OPEN.store(true, core::sync::atomic::Ordering::Relaxed);
    true
}

/// The rate: the transmitter emptied first (LSR.TEMT) while the other end takes bytes (MSR.CTS), then the divisor under DLAB,
/// 8N1 after. False when no divisor is within 2 % or the UART stays busy: a DesignWare UART takes LCR only while idle, so
/// both FIFOs are emptied and it is asked again (bytes a sleeping controller never took would keep it busy for ever).
/// The wait: 25 ms, longer than 256 bytes take at 115 200 baud.
pub unsafe fn second_rate(rate: u32) -> bool {
    let Some(divisor) = crate::nodes::uart_divisor(24_000_000, rate) else { return false };
    if second() == 0 { return false; }
    let until = super::clock::now_ns() + 25_000_000; while second_get(5) & 0x40 == 0 && second_get(6) & 0x10 != 0 && super::clock::now_ns() < until { core::hint::spin_loop(); }
    for _ in 0..100 {
        second_set(3, 0x83);
        if second_get(3) == 0x83 {
            second_set(0, divisor as u8); second_set(1, (divisor >> 8) as u8); second_set(3, 0x03);
            if second_get(3) == 0x03 { return true; }
        }
        second_set(2, 0x87); // both FIFOs emptied and kept on
    }
    false
}

/// The second UART's received bytes, and the overruns its line had meanwhile (LSR bit 1).
pub unsafe fn second_take(out: &mut [u8]) -> (usize, u64) {
    if second() == 0 { return (0, 0); }
    if second_get(2) & 0x0F == 0x07 { second_get(31); } // a busy-detect interrupt ends when USR is read
    let (mut n, mut overruns) = (0, 0);
    while n < out.len() {
        let lsr = second_get(5);
        overruns += (lsr >> 1 & 1) as u64;
        if lsr & 1 == 0 { break; }
        out[n] = second_get(0); n += 1;
    }
    (n, overruns)
}
/// Room for one byte in the transmit FIFO (USR bit 1), so an interrupt refills it whole.
pub unsafe fn second_room() -> bool { second() != 0 && second_get(31) & 2 != 0 }
pub unsafe fn second_send(byte: u8) { if second() != 0 { second_set(0, byte); } }
/// Receive (and its timeout) and transmit interrupts on or off; both off leave the line's registers as they are.
pub unsafe fn second_interrupts(rx: bool, tx: bool) { if second() != 0 && SECOND_OPEN.load(core::sync::atomic::Ordering::Relaxed) { second_set(1, rx as u8 | (tx as u8) << 1); } }
/// The bits the kernel keeps at `at` once it opened the second UART.
pub fn second_bits(at: u64) -> u32 { if SECOND_OPEN.load(core::sync::atomic::Ordering::Relaxed) { second_registers().bits(at) } else { 0 } }
