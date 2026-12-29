//! Parallel contact reports for the H5 USB bridge (100004-DRV-0160).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../usb_hid/src/touch.rs"]
mod touch;
use abi::{pointer_absolute_fields, POINTER_LEFT, POINTER_SCALE};
use touch::Touch;

fn report(points: &[(usize, u8, u16, u16)]) -> [u8; 52] {
    let mut data = [0; 52];
    data[0] = 0x15;
    for &(slot, id, x, y) in points {
        let start = 1 + slot * 5;
        data[start] = id | 64;
        data[start + 1..start + 3].copy_from_slice(&x.to_le_bytes());
        data[start + 3..start + 5].copy_from_slice(&y.to_le_bytes());
    }
    data[51] = points.len() as u8;
    data
}

fn read(t: &mut Touch, bytes: &[u8]) -> Option<(u8, usize, usize, i32)> {
    t.event(bytes).and_then(pointer_absolute_fields)
}

#[test]
fn first_slot_press_motion_and_release_at_last_position() {
    let mut t = Touch::default();
    let first = report(&[(0, 0, 0, 69)]);
    assert_eq!(read(&mut t, &first), Some((POINTER_LEFT, 0, 69 * 4095 / 480, 0)));
    assert_eq!(read(&mut t, &first), None);
    assert_eq!(read(&mut t, &report(&[(0, 0, 400, 240)])), Some((1, 2047, 2047, 0)));
    assert_eq!(read(&mut t, &report(&[])), Some((0, 2047, 2047, 0)));
    assert_eq!(read(&mut t, &report(&[])), None);
}

#[test]
fn the_primary_contact_can_move_to_another_slot_without_handing_off() {
    let mut t = Touch::default();
    assert_eq!(read(&mut t, &report(&[(1, 63, 0, 0)])), Some((1, 0, 0, 0)));
    let two = report(&[(0, 1, 0, 0), (9, 63, 800, 480)]);
    assert_eq!(read(&mut t, &two), Some((1, POINTER_SCALE - 1, POINTER_SCALE - 1, 0)));
    let other = report(&[(0, 1, 0, 0)]);
    assert_eq!(read(&mut t, &other), Some((0, 4095, 4095, 0)));
    assert_eq!(read(&mut t, &other), None);
    assert_eq!(read(&mut t, &report(&[])), None);
    assert_eq!(read(&mut t, &other), Some((1, 0, 0, 0)));
}

#[test]
fn short_or_foreign_packets_do_not_release_a_held_finger_but_unplug_does() {
    let mut t = Touch::default();
    assert_eq!(read(&mut t, &report(&[(0, 9, 800, 0)])), Some((1, 4095, 0, 0)));
    for n in 0..52 { assert_eq!(read(&mut t, &report(&[])[..n]), None); }
    assert_eq!(read(&mut t, &[0; 52]), None);
    assert_eq!(read(&mut t, &[0x15; 53]), None);
    assert!(t.pressed());
    assert_eq!(t.release().and_then(pointer_absolute_fields), Some((0, 4095, 0, 0)));
    assert_eq!(t.release(), None);
}

#[test]
fn coordinate_bounds_and_tip_not_contact_id_control_press() {
    let mut t = Touch::default();
    assert_eq!(read(&mut t, &report(&[(0, 5, u16::MAX, 481)])), Some((1, 4095, 4095, 0)));
    let mut up = report(&[(0, 5, 0, 0)]);
    up[1] = 5;
    assert_eq!(read(&mut t, &up), Some((0, 4095, 4095, 0)));
}

#[test]
fn only_the_parallel_touch_interface_matches() {
    let mut d = vec![5, 13, 9, 4, 0xa1, 1, 0x85, 21];
    for slot in 0..10 {
        if slot > 0 { d.extend([5, 13]); }
        d.extend([9, 34, 161, 2, 5, 13, 9, 81, 117, 6, 149, 1, 21, 0, 37, 63, 129, 2,
                  9, 66, 37, 1, 117, 1, 149, 1, 129, 2, 117, 1, 149, 1, 129, 3,
                  5, 1, 22, 0, 0, 38, 32, 3, 117, 16, 85, 0, 101, 0, 9, 48, 54, 0, 0,
                  70, 32, 3, 129, 66, 38, 224, 1, 9, 49, 70, 224, 1, 129, 66, 192]);
    }
    d.resize(749, 0);
    assert!(Touch::matches(0x222a, 1, 0, &d));
    assert!(!Touch::matches(0x222a, 1, 1, &d));
    assert!(!Touch::matches(0x222a, 2, 0, &d));
    assert!(!Touch::matches(1, 1, 0, &d));
    for n in 0..d.len() { assert!(!Touch::matches(0x222a, 1, 0, &d[..n])); }
    d[8 + 71 * 9 + 19] = 0;
    assert!(!Touch::matches(0x222a, 1, 0, &d));
}
