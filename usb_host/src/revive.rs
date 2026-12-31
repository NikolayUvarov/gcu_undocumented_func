// What a polled IN endpoint that failed needs before it is polled again for its next owner (213-DRV-0131), by the
// completion code it failed with (xHCI 1.2, 4.6.8 and 6.4.5). No kernel here: tests/usb_revive_host.rs.

/// The completion codes that decide it.
pub const TRANSACTION_ERROR: u32 = 4;
pub const STALL: u32 = 6;

/// The host's endpoint is reset with its transfer state kept (TSP) or not, and the device's halt cleared or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revival { pub keep_toggle: bool, pub clear_halt: bool }

/// A transaction error halts the host's side alone: its toggle is kept, as Linux's soft retry. A stall halts the
/// device's too: the toggle starts again on both sides (CLEAR_FEATURE ENDPOINT_HALT). Any other code: the host's alone.
pub const fn revival(code: u32) -> Revival {
    match code {
        TRANSACTION_ERROR => Revival { keep_toggle: true, clear_halt: false },
        STALL => Revival { keep_toggle: false, clear_halt: true },
        _ => Revival { keep_toggle: false, clear_halt: false },
    }
}

/// Whether the n-th failure of an endpoint polled again (0: before any revival) is logged: the first three, then at
/// 4, 8, 16 and on, so one that fails each time it is polled again does not fill the log.
pub const fn said(revivals: u32) -> bool { revivals < 3 || revivals.is_power_of_two() }

/// The Reset Endpoint command's control word (TRB type 14): TSP at bit 9, the endpoint (DCI) at 16, the slot at 24.
pub const fn reset_endpoint(slot: u8, dci: u8, keep_toggle: bool) -> u32 {
    14 << 10 | (keep_toggle as u32) << 9 | (dci as u32) << 16 | (slot as u32) << 24
}

static REPORTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// The test build `lose-a-poll` alone (the usbpolls suite, 000-DRV-0177): whether the report just kept is taken for a
/// failure the bus never had: the fourth of an endpoint never polled again, one such endpoint at a time.
pub fn lost(revivals: u32) -> bool {
    use core::sync::atomic::Ordering::Relaxed;
    cfg!(feature = "lose-a-poll") && revivals == 0 && REPORTS.fetch_add(1, Relaxed) == 3 && { REPORTS.store(0, Relaxed); true }
}
