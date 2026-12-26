//! Host tests of `mind::deflate` (259-APP-0290): what it writes is read back by `mind::inflate` and `mind::zip`, whatever
//! the input and however it came in pieces, and is no longer than it should be.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/zip.rs"]
mod zip;

use deflate::{Archive, Deflate};
use std::fmt::Write;

fn packed(data: &[u8], piece: usize) -> Vec<u8> {
    let (mut packing, mut out) = (Deflate::new(), Vec::new());
    for piece in data.chunks(piece.max(1)) { packing.write(piece, &mut out); }
    packing.finish(&mut out);
    out
}
fn unpacked(data: &[u8]) -> Vec<u8> { let mut out = Vec::new(); inflate::inflate(data, &mut |piece| { out.extend_from_slice(piece); true }).unwrap(); out }
fn dice(state: &mut u64) -> u64 { *state ^= *state << 13; *state ^= *state >> 7; *state ^= *state << 17; *state }

/// Inputs of many kinds: the first bytes are the same for any length asked.
fn inputs() -> Vec<(&'static str, Vec<u8>)> {
    let mut state = 7;
    let mut text = String::new();
    for row in 0..12_000u32 { write!(text, "<table:table-cell office:value-type=\"float\" office:value=\"{}\"><text:p>{}</text:p></table:table-cell>", row * 7 % 1000, row).unwrap(); }
    // Fibonacci's numbers of each byte: the longest codes there can be, more than 15 bits without the bound.
    let mut steep = Vec::new();
    let (mut a, mut b) = (1usize, 1usize);
    for byte in 0..23u8 { steep.extend(std::iter::repeat_n(byte, a)); (a, b) = (b, a + b); }
    for at in (1..steep.len()).rev() { let other = dice(&mut state) as usize % (at + 1); steep.swap(at, other); }
    vec![
        ("nothing", vec![]),
        ("a byte", vec![9]),
        ("the same byte", vec![0; 300_000]),
        ("chance", (0..200_000).map(|_| dice(&mut state) as u8).collect()),
        ("few letters", (0..200_000).map(|_| b"abcdnew"[dice(&mut state) as usize % 7]).collect()),
        ("a table", text.into_bytes()),
        ("steep", steep),
        // The same text again from just inside the window and from just outside it.
        ("far away", { let block: Vec<u8> = (0..32_768).map(|_| dice(&mut state) as u8).collect(); [&block[..], &block[..], &[1], &block[..], &block[1..], &block[..]].concat() }),
    ]
}

#[test]
fn what_is_written_is_read_back() {
    for (name, data) in inputs() {
        let whole = packed(&data, usize::MAX);
        assert!(unpacked(&whole) == data, "{name}");
        assert!(whole.len() <= data.len() + 5 * (data.len() / 65_535 + 1) + 1, "{name}: never much longer than it was: {}", whole.len());
        for piece in [1, 1000, 65_535, 65_536, 100_001] { assert!(packed(&data, piece) == whole, "{name} in pieces of {piece}"); }
    }
    // Every length up to a few hundred, and around a block's.
    let table = inputs().remove(5).1;
    for length in (0..400).chain(65_530..65_545).chain([131_069, 131_070, 131_071]) { assert!(unpacked(&packed(&table[..length], 777)) == table[..length], "{length}"); }
}

/// Short inputs, for which the code that both sides know is shorter than one of their own (259-APP-0327): of any bytes, and
/// as zlib writes them when it is told to use that code.
#[test]
fn short_inputs_of_any_bytes() {
    let mut state = 5;
    for round in 0..20_000 {
        let kinds = 1 + dice(&mut state) % [2, 5, 30, 256][round % 4];
        let data: Vec<u8> = (0..dice(&mut state) % 300).map(|_| (dice(&mut state) % kinds * 97) as u8).collect();
        assert!(unpacked(&packed(&data, 64)) == data, "{data:?}");
    }
    let hex = |bytes: Vec<u8>| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    assert_eq!(hex(packed("Маяк — 1".as_bytes(), 9)), "bb30e7c2868bfd1776293c6a98a2600800");
    assert_eq!(hex(packed(&(120..=255).step_by(8).collect::<Vec<u8>>(), 9)), "ab68e8983063c18a0d3b0e9cb870e3c18b0f3f00");
    // A table that ends soon after a block does, with letters other than ASCII's in the rest.
    let mut table = String::new();
    for row in 0..900 { write!(table, "<table:table-row><table:table-cell office:value-type=\"string\"><text:p>{}{}</text:p></table:table-cell></table:table-row>", ["Маяк", "Туман", "Лестница", "Шторм"][dice(&mut state) as usize % 4], row).unwrap(); }
    for length in 65_535..table.len().min(66_800) { assert!(unpacked(&packed(&table.as_bytes()[..length], usize::MAX)) == table.as_bytes()[..length], "{length}"); }
}

#[test]
fn it_is_small() {
    let sizes: Vec<(&str, usize, usize)> = inputs().iter().map(|(name, data)| (*name, data.len(), packed(data, 4096).len())).collect();
    let of = |name: &str| sizes.iter().find(|size| size.0 == name).unwrap().2;
    // zlib 1.2.11 at its level 6 makes 307, 80 628, 64 993 and 29 384 bytes of these four.
    assert!(of("the same byte") < 400 && of("few letters") < 83_000 && of("a table") < 67_000 && of("steep") < 31_000, "{sizes:?}");
}

#[test]
fn random_repeats() {
    let mut state = 99;
    for _ in 0..150 {
        let mut data: Vec<u8> = Vec::new();
        while data.len() < 150_000 {
            if data.is_empty() || dice(&mut state) % 3 == 0 { for _ in 0..dice(&mut state) % 40 { data.push(dice(&mut state) as u8 & 0x3F); } continue; }
            let from = data.len() - 1 - dice(&mut state) as usize % data.len().min(40_000);
            for at in from..from + dice(&mut state) as usize % 600 { data.push(data[at]); }
        }
        let piece = 1 + dice(&mut state) as usize % 90_000;
        assert!(unpacked(&packed(&data, piece)) == data);
    }
}

#[test]
fn an_archive() {
    let mut archive = Archive::new(Some(((2026, 12, 24), 13 * 3600 + 5 * 60 + 8)));
    archive.file("mimetype", false);
    archive.write(b"application/vnd.oasis.opendocument.spreadsheet");
    archive.file("content.xml", true);
    for row in 0..5000 { write!(archive, "<row n=\"{row}\"/>").unwrap(); }
    archive.file("Картинки/пусто", true);
    archive.file("last", false);
    let bytes = archive.finish();
    // The first file's name and text stand where a reader of ODF's type looks for them (ODF 1.3 part 2, 3.3).
    assert_eq!(&bytes[30..38 + 46], b"mimetypeapplication/vnd.oasis.opendocument.spreadsheet");
    assert_eq!(bytes[10..14], [0xA4, 0x68, 0x98, 0x5D], "13:05:08, 24 December 2026");
    let read = zip::Archive::open(&bytes, zip::Limits::default()).unwrap();
    let names: Vec<String> = read.entries().map(|entry| entry.name.to_string()).collect();
    assert_eq!(names, ["mimetype", "content.xml", "Картинки/пусто", "last"]);
    let of = |name: &str| { let mut out = Vec::new(); read.read(&read.find(name).unwrap(), &mut |piece| { out.extend_from_slice(piece); true }).unwrap(); out };
    assert_eq!(of("content.xml"), (0..5000).map(|row| format!("<row n=\"{row}\"/>")).collect::<String>().into_bytes());
    assert!(of("Картинки/пусто").is_empty() && of("last").is_empty());
    // An archive of nothing is one too.
    assert!(zip::Archive::open(&Archive::new(None).finish(), zip::Limits::default()).unwrap().is_empty());
}
