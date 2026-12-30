//! Host tests of usb_host/src/words.rs (205-DRV-0167): the bytes of a DMA buffer come out whole at every alignment.
#[path = "../usb_host/src/words.rs"]
mod words;

#[test]
fn a_copy_is_whole_at_every_alignment_and_length() {
    let from: Vec<u8> = (0..4096u32).map(|i| (i * 7 + (i >> 8)) as u8).collect();
    for length in [0, 1, 7, 8, 12, 192, 1023, 1024, 1025, 2400, 3072, 4096] {
        for shift in 0..16 {
            let mut out = vec![0xEEu8; 4096 + 32];
            words::copy(&mut out[shift..shift + length], &from[..length]);
            assert_eq!(out[shift..shift + length], from[..length], "{length} bytes at {shift}");
            assert!(out[..shift].iter().chain(&out[shift + length..]).all(|&b| b == 0xEE), "{length} bytes at {shift}: outside");
        }
    }
}

#[test]
fn the_pieces_are_aligned_and_in_order() {
    let from: Vec<u8> = (0..3000u32).map(|i| (i % 251) as u8).collect();
    let mut seen = Vec::new();
    words::pieces(&from, |piece| { assert_eq!(piece.as_ptr() as usize % 16, 0); seen.extend_from_slice(piece); });
    assert_eq!(seen, from);
}
