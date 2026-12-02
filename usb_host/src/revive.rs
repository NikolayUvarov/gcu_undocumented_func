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
