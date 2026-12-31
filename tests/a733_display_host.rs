//! 205-DRV-0142: the A733's DE layer and blender put back on only over the boot screen MIND draws into.
#![allow(dead_code)]
#[path = "../common/a733_display.rs"]
mod display;
use display::{decide, Decision, State, BLD_CTL, VCH0_ATTR};

const FB: u64 = 0xFC00_0000;
// The firmware's own values (SunxiHdmiDxe, 1080p): layer 0xff008405, blender 0x101.
const ON: State = State { attr: 0xff00_8405, size: 0x0437_077f, pitch: 7680, addr: FB as u32, bld: 0x101, top: 0 };

#[test]
fn shown_screens_need_no_write_and_turned_off_ones_get_two_masked_writes() {
    assert_eq!(decide(ON, FB), Decision::Showing);
    let restore = Decision::Restore([(VCH0_ATTR, 1, 1), (BLD_CTL, 0x101, 0x101)]);
    // The upstream exit callback: layer bit 0 cleared and the blender zeroed.
    assert_eq!(decide(State { attr: 0xff00_8404, bld: 0, ..ON }, FB), restore);
    assert_eq!(decide(State { bld: 0, ..ON }, FB), restore);
    assert_eq!(decide(State { attr: 0xff00_8404, ..ON }, FB), restore);
}

#[test]
fn another_buffer_or_no_screen_is_never_written() {
    let off = State { attr: 0, bld: 0, ..ON };
    for (state, screen) in [(State { addr: 0xFE00_0000, ..off }, FB), (off, 0), (State { addr: 0, ..off }, FB), (off, 0x1_FC00_0000)] {
        assert_eq!(decide(state, screen), Decision::OtherBuffer);
    }
}
