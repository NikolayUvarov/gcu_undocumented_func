//! usb_host's revival of a polled endpoint that failed (usb_host/src/revive.rs, 213-DRV-0131): what each completion
//! code needs, and the Reset Endpoint command's control word, against the xHCI specification 1.2 (6.4.3.7, TRB type 14).
#[path = "../usb_host/src/revive.rs"]
#[allow(dead_code)] // `lost` is the usbpolls suite's
mod revive;
use revive::{reset_endpoint, revival, Revival, STALL, TRANSACTION_ERROR};

#[test]
fn a_transaction_error_keeps_the_toggle_and_leaves_the_device_alone() {
    // The Ryzen's CH340 (2026-12-02): COMPLETION 4 when a neighbour was plugged into the hub; the device still answered.
    assert_eq!(revival(TRANSACTION_ERROR), Revival { keep_toggle: true, clear_halt: false });
}

#[test]
fn a_stall_resets_the_toggle_and_clears_the_devices_halt() {
    assert_eq!(revival(STALL), Revival { keep_toggle: false, clear_halt: true });
}

#[test]
fn any_other_failure_resets_the_hosts_side_alone() {
    for code in [0, 2, 3, 5, 21, 26, 255] { assert_eq!(revival(code), Revival { keep_toggle: false, clear_halt: false }, "code {code}"); }
}

#[test]
fn the_reset_endpoint_word_carries_type_14_tsp_the_endpoint_and_the_slot() {
    let word = reset_endpoint(5, 5, true);
    assert_eq!(word >> 10 & 0x3F, 14);
    assert_eq!(word >> 9 & 1, 1);
    assert_eq!(word >> 16 & 0x1F, 5);
    assert_eq!(word >> 24, 5);
    assert_eq!(word & 0x1FF, 0); // the cycle bit is the ring's to set, the rest reserved
    assert_eq!(reset_endpoint(16, 31, false), 14 << 10 | 31 << 16 | 16 << 24);
}

#[test]
fn an_endpoint_that_fails_each_time_it_is_revived_is_logged_ever_more_rarely() {
    let said: Vec<u32> = (0..70).filter(|&n| revive::said(n)).collect();
    assert_eq!(said, [0, 1, 2, 4, 8, 16, 32, 64]);
}
