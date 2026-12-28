//! Host tests of a program's request note (100005-KRN-0416): `MINDREQ2`'s layout, both words, and the notes refused.
#[path = "../libmind/src/request_note.rs"]
mod request_note;

use request_note::*;

#[test]
fn the_note_holds_both_words_and_the_memory() {
    let note = request_note(0x8000_0001, 160, more::BENCH);
    assert_eq!(note.len(), REQUEST_NOTE);
    assert_eq!(REQUEST_NOTE, 20);
    assert_eq!(&note[..8], b"MINDREQ2");
    assert_eq!(&note[8..12], &0x8000_0001u32.to_le_bytes());
    assert_eq!(&note[12..16], &160u32.to_le_bytes());
    assert_eq!(&note[16..20], &1u32.to_le_bytes());
    assert_eq!(read_request_note(&note), Ok((0x8000_0001, 160, 1)));
}

#[test]
fn no_second_word_reads_as_zero() {
    assert_eq!(read_request_note(&request_note(9, 0, More::NONE)), Ok((9, 0, 0)));
}

#[test]
fn the_second_words_flags() {
    assert_eq!((more::BENCH, more::WORKER), (More(1), More(4)));
    assert!(more::WORKER.in_word(5) && !more::WORKER.in_word(3));
    assert!(more::BENCH.in_word(1) && more::BENCH.in_word(0xFFFF_FFFF));
    assert!(!more::BENCH.in_word(0) && !more::BENCH.in_word(2));
    assert!(!More::NONE.in_word(0xFFFF_FFFF));
    assert_eq!(More(2).and(more::BENCH), More(3));
}

#[test]
fn an_older_note_is_refused_by_name() {
    let mut old = [0u8; 16];
    old[..8].copy_from_slice(b"MINDREQ1");
    old[8] = 1;
    let why = read_request_note(&old).unwrap_err();
    assert!(why.contains("MINDREQ1"), "{why}");
    // Padded to the new size it is still the older note.
    let mut padded = [0u8; 20];
    padded[..16].copy_from_slice(&old);
    assert!(read_request_note(&padded).unwrap_err().contains("MINDREQ1"));
}

#[test]
fn a_short_or_other_note_is_refused() {
    let note = request_note(1, 2, more::BENCH);
    for cut in 0..REQUEST_NOTE {
        assert!(read_request_note(&note[..cut]).is_err(), "{cut} bytes");
    }
    let mut other = note;
    other[7] = b'3';
    assert!(read_request_note(&other).is_err());
    assert!(read_request_note(&[0u8; 20]).is_err());
}

#[test]
fn the_tools_and_tests_read_the_same_magic() {
    for (file, text) in [
        ("scripts/sign_manifest.py", include_str!("../scripts/sign_manifest.py")),
        ("tools/mbuildd/src/release_sign.rs", include_str!("../tools/mbuildd/src/release_sign.rs")),
        ("tests/isolation_app.rs", include_str!("isolation_app.rs")),
    ] {
        assert!(!text.contains("MINDREQ1"), "{file} still reads MINDREQ1");
    }
    assert!(include_str!("../scripts/sign_manifest.py").contains("REQUEST_MAGIC = b\"MINDREQ2\""));
    assert!(include_str!("../tools/mbuildd/src/release_sign.rs").contains("REQUEST_MAGIC: &[u8; 8] = b\"MINDREQ2\""));
}
