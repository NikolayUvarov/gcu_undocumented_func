//! Host tests of what the loader does with the kernel it copied before it jumps there (bootloader/src/fetch.rs,
//! 205-PRT-0022): the cache lines cleaned, and what is asked of a firmware that keeps memory from running.
#[path = "../bootloader/src/fetch.rs"]
#[allow(dead_code)]
mod fetch;
use fetch::*;
use std::cell::Cell;

#[test]
fn the_line_comes_from_ctr_el0() {
    // Cortex-A53's and Cortex-A76's CTR_EL0 have DminLine 4: 16 words, 64 bytes.
    assert_eq!(data_line(0x8444_8004), Some(64));
    assert_eq!(data_line(3 << 16), Some(32));
    assert_eq!(data_line(5 << 16), Some(128));
    assert_eq!(data_line(0x8444_8004 | 1 << 28), None, "IDC: no clean needed");
    assert_eq!(data_line(0x8444_8004 | 1 << 29), Some(64), "DIC is the instruction cache's");
}

#[test]
fn every_byte_of_the_image_is_in_a_cleaned_line() {
    for line in [16usize, 32, 64, 128, 2048] {
        for start in [0x4000_0000usize, 0x4000_0001, 0x4000_003F, 0x4000_0040, 0x4000_07FF] {
            for len in [1usize, 15, 16, 63, 64, 65, 4095, 4096, 5000] {
                let cleaned: Vec<usize> = lines(start, len, line).collect();
                assert!(cleaned.iter().all(|at| at % line == 0));
                assert!((start..start + len).all(|b| cleaned.contains(&(b & !(line - 1)))), "{start:#x} {len} {line}");
                // No line outside the image, and none twice.
                assert_eq!(cleaned.len(), (start + len - 1) / line - start / line + 1, "{start:#x} {len} {line}");
            }
        }
    }
    assert_eq!(lines(0x1000, 0, 64).count(), 0);
}

// A firmware's answers in order, and whether it was asked to lift the protection.
fn firmware(answers: &[Option<bool>], lifts: bool) -> (Result<&'static str, &'static str>, bool) {
    let (at, asked) = (Cell::new(0), Cell::new(false));
    let result = runs(|| { let a = answers[at.get()]; at.set(at.get() + 1); a }, || { asked.set(true); lifts });
    (result, asked.get())
}

#[test]
fn a_firmware_that_lets_it_run_is_asked_nothing() {
    assert_eq!(firmware(&[Some(false)], false), (Ok("EXECUTABLE"), false));
}

#[test]
fn a_protected_kernel_is_made_to_run_or_refused() {
    assert_eq!(firmware(&[Some(true), Some(false)], true), (Ok("MADE EXECUTABLE"), true));
    // It says yes and the pages stay protected, or it says no: a jump there would end in a fault without a line.
    assert_eq!(firmware(&[Some(true), Some(true)], true).0, Err("the firmware keeps its memory from running"));
    assert_eq!(firmware(&[Some(true)], false).0, Err("the firmware keeps its memory from running"));
}

#[test]
fn a_firmware_that_does_not_tell_boots_as_before() {
    assert_eq!(firmware(&[None], false), (Ok("THE FIRMWARE DOES NOT TELL ITS ATTRIBUTES"), true));
    // Mixed attributes cannot be read at once (NO_MAPPING), and can be lifted.
    assert_eq!(firmware(&[None, Some(false)], true).0, Ok("MADE EXECUTABLE"));
}
