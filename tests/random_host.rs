//! Host tests of the random seed and the kernel's generator (100000-KRN-0279): ChaCha20 against RFC 8439's vector, the
//! generator's key erasure, and the loader's seed file renewed before it is used.
#![allow(dead_code)]
#[path = "../common/chacha20.rs"]
mod chacha20;
#[path = "../common/seed.rs"]
mod seed;

use std::cell::RefCell;

// A stand-in hash for the policy's tests (the loader's is SHA-256): FNV-1a over the parts, spread to 32 bytes.
fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (lane, chunk) in out.chunks_exact_mut(8).enumerate() {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ lane as u64;
        for part in parts { for &b in part.iter() { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); } h = (h ^ 0xff).wrapping_mul(0x100_0000_01b3); }
        chunk.copy_from_slice(&h.to_le_bytes());
    }
    out
}

#[test]
fn chacha20_block_is_rfc_8439s() {
    // RFC 8439, 2.3.2: key 00..1f, counter 1, nonce 00:00:00:09 00:00:00:4a 00:00:00:00.
    let key: [u8; 32] = core::array::from_fn(|i| i as u8);
    let out = chacha20::block(&chacha20::key_words(&key), 1, &[0x0900_0000, 0x4a00_0000, 0]);
    assert_eq!(out, [0xe4e7f110, 0x15593bd1, 0x1fdd0f50, 0xc47120a3, 0xc7f4d1c7, 0x0368c033, 0x9aaa2204, 0x4e6cd4c3,
                     0x466482d2, 0x09aa9f07, 0x05d7c214, 0xa2028bd9, 0xd19c12b5, 0xb94e16de, 0xe883d0cb, 0x4e3c50a2]);
}

#[test]
fn the_generator_rekeys_after_every_call() {
    let seed = [7u8; 32];
    let (mut a, mut b) = (chacha20::Generator::new(&seed), chacha20::Generator::new(&seed));
    let first = a.next(0);
    assert_eq!(first, b.next(0), "one seed, one stream");
    let second = a.next(0);
    assert_ne!(first, second);
    // After a call the key is no longer the seed: a generator made again from it does not give the second output.
    let mut again = chacha20::Generator::new(&seed);
    assert_ne!(again.next(1), second);
    // A second source folded in changes the stream.
    let mut mixed = chacha20::Generator::new(&seed);
    mixed.mix(&[1u8; 32]);
    assert_ne!(mixed.next(0), chacha20::Generator::new(&seed).next(0));
    assert_eq!(a.calls(), 2);
}

#[test]
fn the_seed_file_is_renewed_before_it_is_used() {
    let old = [3u8; 32];
    let written = RefCell::new(None);
    let (part, outcome) = seed::from_file(&hash, Some(&old), b"fresh", &mut |next| { *written.borrow_mut() = Some(*next); Ok(()) }, &mut || *written.borrow());
    assert_eq!(outcome, seed::File::Renewed);
    let next = written.borrow().unwrap();
    let (this, expected_next) = seed::split(&hash, &old, b"fresh");
    assert_eq!((part, next), (Some(this), expected_next));
    assert_ne!(this, next, "this boot's part is never the next file");
    assert_ne!(next, old);
}

#[test]
fn a_file_not_renewed_is_not_used() {
    let old = [3u8; 32];
    let (part, outcome) = seed::from_file(&hash, Some(&old), b"", &mut |_| Err("write error"), &mut || None);
    assert_eq!((part, outcome), (None, seed::File::NotRenewed("write error")));
    // Written, but read back otherwise: not used either.
    let (part, outcome) = seed::from_file(&hash, Some(&old), b"", &mut |_| Ok(()), &mut || Some(old));
    assert_eq!((part, outcome), (None, seed::File::NotRenewed("read back otherwise")));
    // No file, or one of another size: nothing written, nothing used.
    let mut wrote = false;
    assert_eq!(seed::from_file(&hash, None, b"", &mut |_| { wrote = true; Ok(()) }, &mut || None), (None, seed::File::Absent));
    assert_eq!(seed::from_file(&hash, Some(&[0u8; 16]), b"", &mut |_| { wrote = true; Ok(()) }, &mut || None), (None, seed::File::Malformed));
    assert!(!wrote);
}

#[test]
fn the_seed_names_its_sources_and_none_is_no_seed() {
    assert_eq!(seed::combine(&hash, None, None, None, 5), None);
    let (a, source) = seed::combine(&hash, Some(b"rng"), None, Some(&[1u8; 32]), 5).unwrap();
    assert_eq!(source, seed::FROM_EFI_RNG | seed::FROM_FILE);
    assert_eq!(seed::names(source).collect::<Vec<_>>(), ["EFI_RNG_PROTOCOL", "THE SEED FILE"]);
    let mut line = String::new();
    seed::describe(source, &mut line).unwrap();
    assert_eq!(line, "MIND CORE KERNEL: RANDOM: SEEDED FROM EFI_RNG_PROTOCOL, THE SEED FILE\n");
    line.clear();
    seed::describe(0, &mut line).unwrap();
    assert_eq!(line, "MIND CORE KERNEL: RANDOM: NO SEED FROM THE LOADER: SYSCALL_RANDOM REFUSES\n");
    // Every part counts: another counter, another tree seed, another file each give another seed.
    assert_ne!(a, seed::combine(&hash, Some(b"rng"), None, Some(&[1u8; 32]), 6).unwrap().0);
    assert_ne!(a, seed::combine(&hash, Some(b"rng"), Some(b"t"), Some(&[1u8; 32]), 5).unwrap().0);
    assert_ne!(a, seed::combine(&hash, Some(b"rng"), None, Some(&[2u8; 32]), 5).unwrap().0);
}
