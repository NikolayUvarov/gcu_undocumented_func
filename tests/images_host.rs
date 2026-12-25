//! Host tests of the loader's image numbers (common/images.rs, 000-KRN-0434): one number for one content, never two
//! contents under one.
#[path = "../common/images.rs"]
mod images;
use images::*;
use std::collections::HashMap;

fn digest(n: u32) -> [u8; DIGEST] { let mut d = [0u8; DIGEST]; d[28..].copy_from_slice(&n.to_be_bytes()); d }

#[test]
fn the_same_content_keeps_its_number() {
    let mut images = Images::<4>::new();
    let (a, b) = (images.number(&digest(1)), images.number(&digest(2)));
    assert_eq!((a, b), (1, 2));
    for _ in 0..10 { assert_eq!((images.number(&digest(1)), images.number(&digest(2))), (a, b)); }
}

#[test]
fn digests_that_differ_in_one_bit_are_two_images() {
    let mut images = Images::<300>::new();
    let base = [0x5A; DIGEST];
    let first = images.number(&base);
    for bit in 0..DIGEST * 8 {
        let mut other = base;
        other[bit / 8] ^= 1 << (bit % 8);
        assert_ne!(images.number(&other), first, "bit {bit}");
    }
    assert_eq!(images.number(&base), first);
}

#[test]
fn the_content_not_started_for_longest_falls_out_and_gets_a_new_number() {
    let mut images = Images::<3>::new();
    for n in 1..=3 { images.number(&digest(n)); }
    assert_eq!(images.number(&digest(1)), 1); // 2 is the oldest now
    assert_eq!(images.number(&digest(4)), 4);
    assert_eq!([1, 3, 4].map(|n| images.number(&digest(n))), [1, 3, 4]);
    assert_eq!(images.number(&digest(2)), 5);
}

#[test]
fn no_number_ever_stands_for_two_contents() {
    let mut images = Images::<8>::new();
    let mut given: HashMap<u32, u32> = HashMap::new();
    let mut x = 1u32;
    for _ in 0..20_000 {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let content = x >> 16 & 31;
        let number = images.number(&digest(content));
        assert_ne!(number, 0);
        assert_eq!(*given.entry(number).or_insert(content), content);
    }
}
