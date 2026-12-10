// The AMD FCH's record of why the machine last reset or powered off (FCH::PM::S5_RESET_STATUS, 213-KRN-0329): its
// bits as Linux's print_s5_reset_status_mmio names them, which of them end a run by a fault or a watchdog, and the read
// that clears it. Shared by the kernel (kernel/src/arch/x86_64/fch.rs) and tests/fch_watchdog_host.rs.

/// The register's offset in the FCH's PM block: 32 bits, each bit written 1 cleared.
pub const OFFSET: u32 = 0xC0;

/// Each bit the FCH names, and what it records.
pub const NAMES: [(u32, &str); 20] = [
    (0, "THE THERMAL PIN BP_THERMTRIP_L TRIPPED"),
    (1, "THE POWER BUTTON HELD FOR 4 S"),
    (2, "THE SHUTDOWN PIN TRIPPED"),
    (4, "A REMOTE ASF POWER-OFF COMMAND"),
    (9, "THE CPU'S THERMAL LIMIT TRIPPED"),
    (16, "THE RESET PIN BP_SYS_RST_L"),
    (17, "A PCI RESET BY SOFTWARE"),
    (18, "SOFTWARE WROTE 0X4 TO 0XCF9"),
    (19, "SOFTWARE WROTE 0X6 TO 0XCF9"),
    (20, "SOFTWARE WROTE 0XE TO 0XCF9"),
    (21, "AN ACPI POWER STATE TRANSITION"),
    (22, "THE KEYBOARD RESET PIN KB_RST_L"),
    (23, "A CPU SHUTDOWN EVENT (A TRIPLE FAULT)"),
    (24, "THE FAILED-BOOT TIMER EXPIRED"),
    (25, "THE HARDWARE WATCHDOG EXPIRED"),
    (26, "A REMOTE ASF RESET COMMAND"),
    (27, "AN UNCORRECTED ERROR'S SYNC FLOOD"),
    (29, "THE FCH AND MP1 FAILED THE WARM RESET HANDSHAKE"),
    (30, "A PARITY ERROR"),
    (31, "A SOFTWARE SYNC FLOOD"),
];

/// The bits that say a run ended by a fault or a watchdog, not as asked: the thermal trips, a CPU shutdown, the failed-boot
/// timer and the watchdog, sync floods, the failed handshake and a parity error.
pub const FAULTS: u32 = 1 << 0 | 1 << 9 | 1 << 23 | 1 << 24 | 1 << 25 | 1 << 27 | 1 << 29 | 1 << 30 | 1 << 31;

/// The record as read: None when it does not answer (all ones, as Linux ignores it); else the value, cleared by writing it
/// back once when a bit is set, so the next boot sees only the next end.
pub fn take(value: u32, clear: impl FnOnce(u32)) -> Option<u32> {
    if value == u32::MAX { return None; }
    if value != 0 { clear(value); }
    Some(value)
}

/// The boot line's end: the name of each bit set, `; ` between, an unnamed one as `BIT n`; `NONE RECORDED` for none.
pub fn say(value: u32, out: &mut impl core::fmt::Write) -> core::fmt::Result {
    if value == 0 { return out.write_str("NONE RECORDED"); }
    let mut first = true;
    for bit in (0..32).filter(|b| value & 1 << b != 0) {
        if !first { out.write_str("; ")?; }
        first = false;
        match NAMES.iter().find(|(b, _)| *b == bit) { Some((_, name)) => out.write_str(name)?, None => write!(out, "BIT {}", bit)? }
    }
    Ok(())
}
