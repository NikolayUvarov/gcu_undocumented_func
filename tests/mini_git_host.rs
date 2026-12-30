//! Host tests for `mgit` (650-DEV-0001): `pkt-line` bounds and sideband errors, RFC 3174 SHA-1 and Git object IDs,
//! Smart HTTP v1/v2 advertisement and `git-upload-pack` negotiation, Packfile v2 with `OFS_DELTA` and `REF_DELTA`
//! chains (deterministic vectors including 64 KiB `cp_size == 0` copy plus real `git pack-objects` / `git upload-pack`
//! streams), Adler-32 / SHA-1 trailer / delta bounds refusals, and directory-confined checkout verification with
//! symlink (`120000`), path-traversal (`..`, `/`, `:`) and `.git` tree injection refusals.
extern crate alloc;

#[path = "../libmind/src/inflate.rs"]
#[allow(dead_code)]
mod inflate;

#[path = "../mgit/src/sha1.rs"]
#[allow(dead_code)]
mod sha1;

#[path = "../mgit/src/pkt.rs"]
#[allow(dead_code)]
mod pkt;

#[path = "../mgit/src/object.rs"]
#[allow(dead_code)]
mod object;

#[path = "../mgit/src/pack.rs"]
#[allow(dead_code)]
mod pack;

#[path = "../mgit/src/protocol.rs"]
#[allow(dead_code)]
mod protocol;

#[path = "../mgit/src/checkout.rs"]
#[allow(dead_code)]
mod checkout;

#[path = "../mgit/src/args.rs"]
#[allow(dead_code)]
mod args;

use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, Stdio};
use checkout::CheckoutFs;
use object::{MODE_DIR, MODE_EXEC, MODE_FILE, MODE_GITLINK, MODE_SYMLINK};
use pack::Limits;
use pkt::{Pkt, Sideband};
use sha1::{git_hash, ObjectId, ObjectKind, Sha1};

/// Pure in-memory directory-confined filesystem for testing `checkout`.
#[derive(Default)]
struct MemFs {
    dirs: BTreeSet<String>,
    files: BTreeMap<String, Vec<u8>>,
    flushed: usize,
}

impl MemFs {
    fn user_files(&self) -> Vec<(&str, &[u8])> {
        self.files
            .iter()
            .filter(|(k, _)| !k.starts_with(".mgit/"))
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect()
    }
}

impl CheckoutFs for MemFs {
    type Error = &'static str;

    fn mkdir(&mut self, rel_path: &str) -> Result<(), Self::Error> {
        if rel_path.starts_with('/') || rel_path.split('/').any(|p| p == "..") {
            return Err("escaped scope");
        }
        self.dirs.insert(rel_path.to_string());
        Ok(())
    }

    fn write_file(&mut self, rel_path: &str, data: &[u8]) -> Result<(), Self::Error> {
        if rel_path.is_empty() || rel_path.starts_with('/') || rel_path.split('/').any(|p| p == "..") {
            return Err("escaped scope");
        }
        self.files.insert(rel_path.to_string(), data.to_vec());
        Ok(())
    }

    fn read_file(&mut self, rel_path: &str) -> Result<Vec<u8>, Self::Error> {
        self.files.get(rel_path).cloned().ok_or("not found")
    }

    fn remove_file(&mut self, rel_path: &str) -> Result<(), Self::Error> {
        self.files.remove(rel_path);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        self.flushed += 1;
        Ok(())
    }
}

/// Minimal pure-Rust stored-block zlib encoder (RFC 1950 + RFC 1951 type-0 blocks + Adler-32) so deterministic packfile
/// tests need zero external crates.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    // CMF = 0x78 (DEFLATE, 32K window), FLG = 0x01 (0x7801 % 31 == 0, no dict).
    out.extend_from_slice(&[0x78, 0x01]);
    if data.is_empty() {
        out.push(0x01); // BFINAL=1, BTYPE=00
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    } else {
        let chunks: Vec<&[u8]> = data.chunks(65_535).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let last = i + 1 == chunks.len();
            out.push(u8::from(last)); // BTYPE=00
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    let adler = (b << 16) | a;
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn encode_pack_entry_header(obj_type: u8, mut size: usize, out: &mut Vec<u8>) {
    let mut first = (obj_type << 4) | ((size & 0x0F) as u8);
    size >>= 4;
    if size > 0 {
        first |= 0x80;
    }
    out.push(first);
    while size > 0 {
        let mut b = (size & 0x7F) as u8;
        size >>= 7;
        if size > 0 {
            b |= 0x80;
        }
        out.push(b);
    }
}

fn encode_ofs_negative(mut neg: usize, out: &mut Vec<u8>) {
    let mut bytes = [0u8; 16];
    let mut at = 15;
    bytes[at] = (neg & 0x7F) as u8;
    neg >>= 7;
    while neg > 0 {
        neg -= 1;
        at -= 1;
        bytes[at] = 0x80 | ((neg & 0x7F) as u8);
        neg >>= 7;
    }
    out.extend_from_slice(&bytes[at..16]);
}

fn encode_le_varint(mut v: usize, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7F) as u8;
        v >>= 7;
        if v > 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

enum TestPackEntry {
    Base(u8, Vec<u8>),
    OfsDelta(usize, Vec<u8>), // base entry index
    RefDelta(ObjectId, Vec<u8>),
}

fn build_test_pack(entries: &[TestPackEntry]) -> Vec<u8> {
    let mut pack = Vec::new();
    pack.extend_from_slice(b"PACK");
    pack.extend_from_slice(&2u32.to_be_bytes());
    pack.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    let mut offsets = Vec::with_capacity(entries.len());
    for entry in entries {
        let here = pack.len();
        offsets.push(here);
        match entry {
            TestPackEntry::Base(t, raw) => {
                encode_pack_entry_header(*t, raw.len(), &mut pack);
                pack.extend_from_slice(&zlib_stored(raw));
            }
            TestPackEntry::OfsDelta(base_idx, delta) => {
                encode_pack_entry_header(6, delta.len(), &mut pack);
                encode_ofs_negative(here - offsets[*base_idx], &mut pack);
                pack.extend_from_slice(&zlib_stored(delta));
            }
            TestPackEntry::RefDelta(base_oid, delta) => {
                encode_pack_entry_header(7, delta.len(), &mut pack);
                pack.extend_from_slice(&base_oid.0);
                pack.extend_from_slice(&zlib_stored(delta));
            }
        }
    }
    let trailer = sha1::digest(&pack);
    pack.extend_from_slice(&trailer);
    pack
}

fn resign_pack(mut pack: Vec<u8>) -> Vec<u8> {
    let body_end = pack.len() - 20;
    let trailer = sha1::digest(&pack[..body_end]);
    pack[body_end..].copy_from_slice(&trailer);
    pack
}

fn build_raw_tree(entries: &[(&str, &str, ObjectId)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (mode_oct, name, oid) in entries {
        out.extend_from_slice(mode_oct.as_bytes());
        out.push(b' ');
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(&oid.0);
    }
    out
}

#[test]
fn pkt_line_framing_bounds_and_sideband() {
    assert_eq!(pkt::decode(b"0000rest").unwrap(), (Pkt::Flush, &b"rest"[..]));
    assert_eq!(pkt::decode(b"0001").unwrap(), (Pkt::Delim, &b""[..]));
    assert_eq!(pkt::decode(b"0002").unwrap(), (Pkt::ResponseEnd, &b""[..]));
    assert_eq!(pkt::decode(b"0004").unwrap(), (Pkt::Data(b""), &b""[..]));
    assert_eq!(pkt::decode(b"0009hello!").unwrap(), (Pkt::Data(b"hello"), &b"!"[..]));

    // Exact maximum packet: 65520 total (`fff0`), 65516 payload.
    let big = vec![b'x'; pkt::MAX_PAYLOAD];
    let mut encoded = Vec::new();
    pkt::encode_data(&big, &mut encoded).unwrap();
    assert_eq!(&encoded[..4], b"fff0");
    assert_eq!(encoded.len(), pkt::MAX_PKT_LEN);
    let (decoded, rem) = pkt::decode(&encoded).unwrap();
    assert_eq!(decoded, Pkt::Data(big.as_slice()));
    assert!(rem.is_empty());

    // Malformed / out-of-bounds lengths refused.
    assert_eq!(pkt::decode(b"000"), Err(pkt::Error::Truncated));
    assert_eq!(pkt::decode(b"000g"), Err(pkt::Error::BadHex));
    assert_eq!(pkt::decode(b"0003"), Err(pkt::Error::BadLength(3)));
    assert_eq!(pkt::decode(b"fff1"), Err(pkt::Error::BadLength(0xfff1)));
    assert_eq!(pkt::decode(b"ffff"), Err(pkt::Error::BadLength(0xffff)));
    assert_eq!(pkt::decode(b"000aabc"), Err(pkt::Error::Truncated));
    assert_eq!(
        pkt::encode_data(&vec![0u8; pkt::MAX_PAYLOAD + 1], &mut Vec::new()),
        Err(pkt::Error::PayloadTooLarge(pkt::MAX_PAYLOAD + 1))
    );

    // Sideband demultiplexing.
    assert_eq!(pkt::decode_sideband(b"\x01PACK"), Ok(Sideband::Pack(b"PACK")));
    assert_eq!(pkt::decode_sideband(b"\x02Counting objects"), Ok(Sideband::Progress(b"Counting objects")));
    assert_eq!(
        pkt::decode_sideband(b"\x03repository access denied\n"),
        Err(pkt::Error::Remote("repository access denied".into()))
    );
    assert_eq!(pkt::decode_sideband(b""), Err(pkt::Error::BadSideband(0)));
    assert_eq!(pkt::decode_sideband(b"\x04bad"), Err(pkt::Error::BadSideband(4)));
}

#[test]
fn sha1_rfc3174_and_git_object_vectors() {
    assert_eq!(
        ObjectId(sha1::digest(b"")).to_string(),
        "da39a3ee5e6b4b0d3255bfef95601890afd80709"
    );
    assert_eq!(
        ObjectId(sha1::digest(b"abc")).to_string(),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    assert_eq!(
        ObjectId(sha1::digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")).to_string(),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );

    // 1 000 000 'a' bytes streamed across awkward block boundaries.
    for step in [1usize, 7, 63, 64, 65, 1023, 8192] {
        let mut h = Sha1::new();
        let chunk = vec![b'a'; step];
        let mut left = 1_000_000usize;
        while left > 0 {
            let n = left.min(step);
            h.update(&chunk[..n]);
            left -= n;
        }
        assert_eq!(
            ObjectId(h.finish()).to_string(),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f",
            "step {}",
            step
        );
    }

    // Standard Git object SHA-1 identifiers.
    assert_eq!(
        git_hash(ObjectKind::Blob, b"").to_string(),
        "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"
    );
    assert_eq!(
        git_hash(ObjectKind::Blob, b"hello\n").to_string(),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
    let tree_oid = git_hash(
        ObjectKind::Tree,
        &build_raw_tree(&[("100644", "hello.txt", ObjectId::from_hex("ce013625030ba8dba906f756967f9e9ca394464a").unwrap())]),
    );
    assert_eq!(tree_oid.to_string(), "aaa96ced2d9a1c8e72c56b253a0e2fe78393feb7");
}

#[test]
fn packfile_v2_ofs_and_ref_deltas_and_corrupt_refusals() {
    // Base blob > 64 KiB so we also exercise Git's `cp_size == 0` -> 65536 copy rule!
    let base_blob: Vec<u8> = (0..70_000usize).map(|i| ((i * 31 + 7) % 251) as u8).collect();
    let base_oid = git_hash(ObjectKind::Blob, &base_blob);

    // Delta 1 (OFS_DELTA on entry 0): copy 65536 bytes from offset 0 (`cp_size == 0` -> 0x10000!) + insert 6 bytes `"MIND!\n"`.
    let mut delta1 = Vec::new();
    encode_le_varint(base_blob.len(), &mut delta1);
    encode_le_varint(65_536 + 6, &mut delta1);
    delta1.push(0x80); // copy from offset 0, size 0 -> 0x10000 (65536)
    delta1.push(6); // insert 6 literal bytes
    delta1.extend_from_slice(b"MIND!\n");
    let mut expected1 = base_blob[..65_536].to_vec();
    expected1.extend_from_slice(b"MIND!\n");
    let expected1_oid = git_hash(ObjectKind::Blob, &expected1);

    // Delta 2 (REF_DELTA referencing Delta 1's OID!): copy 10 bytes at offset 65530 + insert `"CORE"`.
    let mut delta2 = Vec::new();
    encode_le_varint(expected1.len(), &mut delta2);
    encode_le_varint(16, &mut delta2);
    // offset = 65530 = 0x00FFFA -> bits 0x01 (0xFA) and 0x02 (0xFF); size = 12 -> bit 0x10 (12)
    delta2.extend_from_slice(&[0x80 | 0x01 | 0x02 | 0x10, 0xFA, 0xFF, 12]);
    delta2.push(4);
    delta2.extend_from_slice(b"CORE");
    let mut expected2 = expected1[65_530..65_542].to_vec();
    expected2.extend_from_slice(b"CORE");
    let expected2_oid = git_hash(ObjectKind::Blob, &expected2);

    // Put REF_DELTA *before* its OFS_DELTA base in the pack to verify order-independent Pass-2 resolution!
    let pack = build_test_pack(&[
        TestPackEntry::RefDelta(expected1_oid, delta2),
        TestPackEntry::Base(3, base_blob.clone()),
        TestPackEntry::OfsDelta(1, delta1),
    ]);

    let store = pack::unpack(&pack, &Limits::default(), &|_| None).unwrap();
    assert_eq!(store.len(), 3);
    assert_eq!(store.get(&base_oid).unwrap().data, base_blob);
    assert_eq!(store.get(&expected1_oid).unwrap().data, expected1);
    assert_eq!(store.get(&expected2_oid).unwrap().data, expected2);

    // 1. Corrupt SHA-1 trailer refused before trusting objects.
    let mut bad_trailer = pack.clone();
    let last = bad_trailer.len() - 1;
    bad_trailer[last] ^= 0x01;
    assert_eq!(pack::unpack(&bad_trailer, &Limits::default(), &|_| None).err(), Some(pack::Error::TrailerChecksum));

    // 2. Corrupt Adler-32 inside zlib stream (with valid outer pack SHA-1 trailer!) refused with ZlibChecksum.
    let single = build_test_pack(&[TestPackEntry::Base(3, b"check adler32".to_vec())]);
    let mut bad_adler = single.clone();
    let adler_byte = bad_adler.len() - 20 - 1;
    bad_adler[adler_byte] ^= 0x40;
    let bad_adler = resign_pack(bad_adler);
    assert_eq!(pack::unpack(&bad_adler, &Limits::default(), &|_| None).err(), Some(pack::Error::ZlibChecksum));

    // 3. Corrupt zlib header (with valid outer pack SHA-1 trailer!) refused with BadZlibHeader.
    let mut bad_zheader = single.clone();
    bad_zheader[13] = 0x00; // invalid CMF right after 1-byte pack entry header at index 12
    let bad_zheader = resign_pack(bad_zheader);
    assert_eq!(pack::unpack(&bad_zheader, &Limits::default(), &|_| None).err(), Some(pack::Error::BadZlibHeader));

    // 4. Out-of-bounds delta copy refused.
    let mut oob_delta = Vec::new();
    encode_le_varint(5, &mut oob_delta);
    encode_le_varint(10, &mut oob_delta);
    oob_delta.extend_from_slice(&[0x80 | 0x01 | 0x10, 2, 10]); // offset 2 + size 10 > base 5
    let oob_pack = build_test_pack(&[TestPackEntry::Base(3, b"12345".to_vec()), TestPackEntry::OfsDelta(0, oob_delta)]);
    assert_eq!(pack::unpack(&oob_pack, &Limits::default(), &|_| None).err(), Some(pack::Error::DeltaOutOfBounds));

    // 5. Reserved opcode 0x00 refused.
    let mut res_delta = Vec::new();
    encode_le_varint(5, &mut res_delta);
    encode_le_varint(1, &mut res_delta);
    res_delta.push(0x00);
    let res_pack = build_test_pack(&[TestPackEntry::Base(3, b"12345".to_vec()), TestPackEntry::OfsDelta(0, res_delta)]);
    assert_eq!(pack::unpack(&res_pack, &Limits::default(), &|_| None).err(), Some(pack::Error::DeltaReservedOpcode));

    // 6. Delta depth bound enforced.
    let tiny_limit = Limits { max_delta_depth: 1, ..Limits::default() };
    assert_eq!(pack::unpack(&pack, &tiny_limit, &|_| None).err(), Some(pack::Error::DeltaDepthExceeded(2)));
}

#[test]
fn checkout_verifies_blobs_and_refuses_symlinks_and_traversal() {
    let readme_bytes = b"# MIND Core\nOn-target git fetch.\n";
    let script_bytes = b"#!/bin/sh\necho ok\n";
    let main_rs_bytes = b"fn main() {}\n";

    let readme_oid = git_hash(ObjectKind::Blob, readme_bytes);
    let script_oid = git_hash(ObjectKind::Blob, script_bytes);
    let main_rs_oid = git_hash(ObjectKind::Blob, main_rs_bytes);

    let src_tree = build_raw_tree(&[("100644", "main.rs", main_rs_oid)]);
    let src_tree_oid = git_hash(ObjectKind::Tree, &src_tree);

    let root_tree = build_raw_tree(&[
        ("100644", "README.md", readme_oid),
        ("100755", "build.sh", script_oid),
        ("40000", "src", src_tree_oid),
    ]);
    let root_tree_oid = git_hash(ObjectKind::Tree, &root_tree);

    let commit_bytes = format!(
        "tree {}\nauthor Dev <dev@mind> 1700000000 +0000\ncommitter Dev <dev@mind> 1700000000 +0000\n\ninitial\n",
        root_tree_oid
    )
    .into_bytes();
    let commit_oid = git_hash(ObjectKind::Commit, &commit_bytes);

    let pack = build_test_pack(&[
        TestPackEntry::Base(3, readme_bytes.to_vec()),
        TestPackEntry::Base(3, script_bytes.to_vec()),
        TestPackEntry::Base(3, main_rs_bytes.to_vec()),
        TestPackEntry::Base(2, src_tree),
        TestPackEntry::Base(2, root_tree),
        TestPackEntry::Base(1, commit_bytes),
    ]);
    let store = pack::unpack(&pack, &Limits::default(), &|_| None).unwrap();

    let mut fs = MemFs::default();
    let report = checkout::checkout_commit(
        &mut fs,
        &store,
        commit_oid,
        "https://example.test/mind.git",
        "refs/heads/main",
        None,
        &[commit_oid],
        &[],
        false,
    )
    .unwrap();
    assert_eq!(report.commit, commit_oid);
    assert_eq!(report.files_written, 3);
    assert_eq!(report.files_verified, 3);
    assert_eq!(report.executables, vec!["build.sh".to_string()]);
    assert_eq!(fs.user_files().len(), 3);

    // Every checked-out file hashes back to its exact Git blob SHA-1.
    assert_eq!(git_hash(ObjectKind::Blob, &fs.read_file("README.md").unwrap()), readme_oid);
    assert_eq!(git_hash(ObjectKind::Blob, &fs.read_file("build.sh").unwrap()), script_oid);
    assert_eq!(git_hash(ObjectKind::Blob, &fs.read_file("src/main.rs").unwrap()), main_rs_oid);
    assert_eq!(checkout::verify_worktree(&mut fs).unwrap(), (commit_oid, 3));

    // Tampering with one byte of a checked-out file is caught by verify_worktree.
    fs.files.get_mut("src/main.rs").unwrap()[0] ^= 0xFF;
    assert!(matches!(checkout::verify_worktree(&mut fs), Err(checkout::Error::ReadBackMismatch { .. })));

    // Malicious tree entry names (`..`, `.`, `a/b`, `a\b`, `ram:x`, `.git`, `.GIT`, `GIT~1`, `.mgit`) are all refused!
    for bad_name in ["..", ".", "sub/escape", "sub\\escape", "ram:escape", ".git", ".GIT", "git~1", ".mgit", "bad*name"] {
        let bad_tree = build_raw_tree(&[("100644", bad_name, readme_oid)]);
        assert!(object::parse_tree(&bad_tree).is_err(), "failed to refuse {}", bad_name);
    }

    // Case-colliding sibling names on FAT are refused.
    let dup_tree = build_raw_tree(&[("100644", "Readme.md", readme_oid), ("100644", "README.MD", script_oid)]);
    assert!(matches!(object::parse_tree(&dup_tree), Err(object::Error::DuplicateEntry(_))));

    // Symlinks (`120000`) and submodules (`160000`) are refused by default with zero working-tree files written!
    for (oct, num, kind) in [("120000", MODE_SYMLINK, "symbolic link"), ("160000", MODE_GITLINK, "submodule gitlink")] {
        let link_tree = build_raw_tree(&[("100644", "ok.txt", readme_oid), (oct, "bad_entry", script_oid)]);
        let link_tree_oid = git_hash(ObjectKind::Tree, &link_tree);
        let link_commit = format!("tree {}\n\ntest\n", link_tree_oid).into_bytes();
        let link_commit_oid = git_hash(ObjectKind::Commit, &link_commit);
        let link_pack = build_test_pack(&[
            TestPackEntry::Base(3, readme_bytes.to_vec()),
            TestPackEntry::Base(3, b"../outside".to_vec()),
            TestPackEntry::Base(2, link_tree),
            TestPackEntry::Base(1, link_commit),
        ]);
        let link_store = pack::unpack(&link_pack, &Limits::default(), &|_| None).unwrap();
        let mut clean_fs = MemFs::default();
        let err = checkout::checkout_commit(
            &mut clean_fs,
            &link_store,
            link_commit_oid,
            "https://example.test/mind.git",
            "HEAD",
            None,
            &[],
            &[],
            false,
        )
        .unwrap_err();
        assert_eq!(
            err,
            checkout::Error::UnsupportedMode { path: "bad_entry".into(), mode: num, kind }
        );
        // Pre-validation stopped before any file (`ok.txt` or `bad_entry`) was written!
        assert!(clean_fs.files.is_empty());

        // With `skip_unsupported = true`, `ok.txt` is written & verified while `bad_entry` is never materialized and is reported.
        let rep = checkout::checkout_commit(
            &mut clean_fs,
            &link_store,
            link_commit_oid,
            "https://example.test/mind.git",
            "HEAD",
            None,
            &[],
            &[],
            true,
        )
        .unwrap();
        assert_eq!(rep.files_verified, 1);
        assert_eq!(rep.skipped.len(), 1);
        assert_eq!(rep.skipped[0].mode, num);
        assert!(clean_fs.read_file("bad_entry").is_err());
    }

    // Deeply nested trees past MAX_TREE_DEPTH (32) are refused without stack overflow.
    let mut deep_entries = vec![
        TestPackEntry::Base(3, readme_bytes.to_vec()),
    ];
    let cur_tree = build_raw_tree(&[("100644", "leaf.txt", readme_oid)]);
    let mut cur_oid = git_hash(ObjectKind::Tree, &cur_tree);
    deep_entries.push(TestPackEntry::Base(2, cur_tree));
    for level in 0..34 {
        let next_tree = build_raw_tree(&[("40000", &format!("d{}", level), cur_oid)]);
        cur_oid = git_hash(ObjectKind::Tree, &next_tree);
        deep_entries.push(TestPackEntry::Base(2, next_tree));
    }
    let deep_commit = format!("tree {}\n\ndeep\n", cur_oid).into_bytes();
    let deep_commit_oid = git_hash(ObjectKind::Commit, &deep_commit);
    deep_entries.push(TestPackEntry::Base(1, deep_commit));
    let deep_store = pack::unpack(&build_test_pack(&deep_entries), &Limits::default(), &|_| None).unwrap();
    assert!(matches!(
        checkout::checkout_commit(&mut MemFs::default(), &deep_store, deep_commit_oid, "https://e/r", "HEAD", None, &[], &[], false),
        Err(checkout::Error::TreeDepthExceeded(_))
    ));
    let _ = (MODE_DIR, MODE_FILE, MODE_EXEC);
}

#[test]
fn cli_argument_parsing_and_refusals() {
    let words = args::split("clone --depth 1 -b main --v2 https://github.com/org/repo.git/ ram:repo").unwrap();
    let parsed = args::parse(&words).unwrap();
    assert!(parsed.protocol_v2);
    assert_eq!(
        parsed.command,
        args::Command::Clone {
            url: "https://github.com/org/repo.git".into(),
            dir: "ram:repo".into(),
            branch: Some("main".into()),
            depth: Some(1),
        }
    );
    assert!(args::split("clone 'unclosed").is_err());
    assert!(args::parse(&args::split("clone --depth 0 https://a/b ram:x").unwrap()).is_err());
    assert!(args::parse(&args::split("push https://a/b").unwrap()).is_err());
}

#[test]
fn smart_http_v1_and_v2_against_host_git_upload_pack() {
    // Verify interoperability against real host `git` (`upload-pack --stateless-rpc` and `pack-objects`), both v1 and v2,
    // including shallow depth-1 clone and incremental fetch with added, modified, unchanged and deleted files!
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }

    let tmp = std::env::temp_dir().join(format!("mgit-host-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let run_git = |args: &[&str]| {
        let out = Command::new("git").args(args).current_dir(&tmp).output().unwrap();
        assert!(out.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&out.stderr));
        out.stdout
    };

    run_git(&["init", "-q", "-b", "main"]);
    run_git(&["config", "user.email", "test@mind.core"]);
    run_git(&["config", "user.name", "MIND Test"]);

    // Commit 1: unchanged.txt, mod.txt, to_remove.txt, nested/lib.rs.
    std::fs::create_dir_all(tmp.join("nested")).unwrap();
    std::fs::write(tmp.join("unchanged.txt"), b"stays untouched across fetch\n").unwrap();
    std::fs::write(tmp.join("mod.txt"), b"version one of file with delta\n".repeat(40)).unwrap();
    std::fs::write(tmp.join("to_remove.txt"), b"gone in commit two\n").unwrap();
    std::fs::write(tmp.join("nested/lib.rs"), b"pub fn answer() -> u32 { 41 }\n").unwrap();
    run_git(&["add", "."]);
    run_git(&["commit", "-q", "-m", "commit 1"]);
    let c1_hex = String::from_utf8(run_git(&["rev-parse", "HEAD"])).unwrap().trim().to_string();
    let c1_oid = ObjectId::from_hex(&c1_hex).unwrap();

    // Commit 2: modify mod.txt & nested/lib.rs, remove to_remove.txt, add run.sh (executable 100755).
    std::fs::write(
        tmp.join("mod.txt"),
        [b"version one of file with delta\n".repeat(39).as_slice(), b"version TWO tail!\n"].concat(),
    )
    .unwrap();
    std::fs::write(tmp.join("nested/lib.rs"), b"pub fn answer() -> u32 { 42 }\n").unwrap();
    std::fs::remove_file(tmp.join("to_remove.txt")).unwrap();
    std::fs::write(tmp.join("run.sh"), b"#!/bin/sh\necho 42\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    run_git(&["add", "-A"]);
    run_git(&["commit", "-q", "-m", "commit 2"]);
    let c2_hex = String::from_utf8(run_git(&["rev-parse", "HEAD"])).unwrap().trim().to_string();
    let c2_oid = ObjectId::from_hex(&c2_hex).unwrap();

    // Exercise real `git pack-objects` with REF_DELTA (no `--delta-base-offset`) and with OFS_DELTA (`--delta-base-offset`).
    let rev_objects = run_git(&["rev-list", "--objects", "--all"]);
    let obj_lines: Vec<u8> = rev_objects
        .split(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .flat_map(|l| [l.split(|&b| b == b' ').next().unwrap(), b"\n"].concat())
        .collect();
    for extra_flag in [&[][..], &["--delta-base-offset"][..]] {
        let mut cmd = Command::new("git");
        cmd.arg("pack-objects").arg("--stdout").arg("-q").args(extra_flag).current_dir(&tmp);
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(&obj_lines).unwrap();
        let pack_out = child.wait_with_output().unwrap();
        assert!(pack_out.status.success());
        let parsed = pack::unpack(&pack_out.stdout, &Limits::default(), &|_| None).unwrap();
        assert!(parsed.get(&c1_oid).is_some());
        assert!(parsed.get(&c2_oid).is_some());
    }

    // Exercise full Smart HTTP v1 clone at c1 (`--depth 1`) followed by incremental fetch to c2 (`HEAD`)!
    let adv_v1_raw = run_git(&["upload-pack", "--stateless-rpc", "--advertise-refs", "."]);
    let mut http_adv_v1 = Vec::new();
    pkt::encode_line("# service=git-upload-pack", &mut http_adv_v1).unwrap();
    pkt::encode_flush(&mut http_adv_v1);
    http_adv_v1.extend_from_slice(&adv_v1_raw);

    let protocol::Advertisement::V1 { refs, capabilities } = protocol::parse_advertisement(&http_adv_v1).unwrap() else {
        panic!("expected v1");
    };
    let (head_oid, head_ref) = protocol::select_ref(&refs, capabilities.symref_head.as_deref(), None).unwrap();
    assert_eq!(head_oid, c2_oid);
    assert_eq!(head_ref, "refs/heads/main");

    let stateless_post = |v2: bool, input: &[u8]| -> Vec<u8> {
        let mut cmd = Command::new("git");
        cmd.args(["upload-pack", "--stateless-rpc", "."]).current_dir(&tmp);
        if v2 {
            cmd.env("GIT_PROTOCOL", "version=2");
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(input).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        out.stdout
    };

    // Clone commit 1 at depth 1 (v1).
    let req_c1 = protocol::build_v1_upload_request(
        &capabilities,
        &protocol::FetchRequest { want: c1_oid, depth: Some(1), existing_shallows: &[], haves: &[], quiet: true },
    )
    .unwrap();
    let res_c1 = protocol::parse_v1_upload_response(&stateless_post(false, &req_c1), capabilities.sideband).unwrap();
    let store_c1 = pack::unpack(&res_c1.packfile, &Limits::default(), &|_| None).unwrap();
    let mut v1_fs = MemFs::default();
    let rep1 = checkout::checkout_commit(
        &mut v1_fs,
        &store_c1,
        c1_oid,
        "https://10.0.2.2/repo.git",
        "refs/heads/main",
        None,
        &res_c1.shallows,
        &res_c1.unshallows,
        false,
    )
    .unwrap();
    assert_eq!(rep1.files_verified, 4);
    assert!(v1_fs.read_file("to_remove.txt").is_ok());

    // Incremental fetch from c1 to c2 (`have c1`, `shallow c1`, `deepen 1`)!
    let prev_state = checkout::read_repo_state(&mut v1_fs).unwrap();
    let req_c2 = protocol::build_v1_upload_request(
        &capabilities,
        &protocol::FetchRequest {
            want: c2_oid,
            depth: Some(1),
            existing_shallows: &prev_state.shallows,
            haves: &[c1_oid],
            quiet: true,
        },
    )
    .unwrap();
    let res_c2 = protocol::parse_v1_upload_response(&stateless_post(false, &req_c2), capabilities.sideband).unwrap();
    let store_c2 = {
        let cell = core::cell::RefCell::new(&mut v1_fs);
        pack::unpack(&res_c2.packfile, &Limits::default(), &|oid| {
            let mut g = cell.borrow_mut();
            checkout::load_local_object(*g, &prev_state.index, oid)
        })
        .unwrap()
    };
    let rep2 = checkout::checkout_commit(
        &mut v1_fs,
        &store_c2,
        c2_oid,
        "https://10.0.2.2/repo.git",
        "refs/heads/main",
        Some(&prev_state),
        &res_c2.shallows,
        &res_c2.unshallows,
        false,
    )
    .unwrap();
    assert_eq!(rep2.commit, c2_oid);
    assert_eq!(rep2.files_verified, 4);
    assert_eq!(rep2.files_removed, 1);
    assert!(v1_fs.read_file("to_remove.txt").is_err());
    assert_eq!(v1_fs.read_file("unchanged.txt").unwrap(), b"stays untouched across fetch\n");
    assert_eq!(v1_fs.read_file("nested/lib.rs").unwrap(), b"pub fn answer() -> u32 { 42 }\n");
    assert_eq!(checkout::verify_worktree(&mut v1_fs).unwrap(), (c2_oid, 4));

    // Also verify Smart HTTP protocol v2 (`version 2` -> `ls-refs` -> `fetch --depth 1`)!
    let mut cmd_adv2 = Command::new("git");
    cmd_adv2
        .args(["upload-pack", "--stateless-rpc", "--advertise-refs", "."])
        .env("GIT_PROTOCOL", "version=2")
        .current_dir(&tmp);
    let adv_v2_raw = cmd_adv2.output().unwrap().stdout;
    let protocol::Advertisement::V2 { capabilities: caps2, has_ls_refs, has_fetch } =
        protocol::parse_advertisement(&adv_v2_raw).unwrap()
    else {
        panic!("expected v2");
    };
    assert!(has_ls_refs && has_fetch);
    let ls_resp = stateless_post(true, &protocol::build_v2_ls_refs().unwrap());
    let (refs2, symref2) = protocol::parse_v2_ls_refs(&ls_resp).unwrap();
    let (want2, _) = protocol::select_ref(&refs2, symref2.as_deref(), None).unwrap();
    assert_eq!(want2, c2_oid);

    let fetch2_req = protocol::build_v2_fetch_request(
        &caps2,
        &protocol::FetchRequest { want: want2, depth: Some(1), existing_shallows: &[], haves: &[], quiet: true },
    )
    .unwrap();
    let fetch2_res = protocol::parse_v2_fetch_response(&stateless_post(true, &fetch2_req)).unwrap();
    let store_v2 = pack::unpack(&fetch2_res.packfile, &Limits::default(), &|_| None).unwrap();
    let mut v2_fs = MemFs::default();
    let rep_v2 = checkout::checkout_commit(
        &mut v2_fs,
        &store_v2,
        want2,
        "https://10.0.2.2/repo.git",
        "refs/heads/main",
        None,
        &fetch2_res.shallows,
        &fetch2_res.unshallows,
        false,
    )
    .unwrap();
    assert_eq!(rep_v2.files_verified, 4);
    assert_eq!(checkout::verify_worktree(&mut v2_fs).unwrap(), (c2_oid, 4));

    let _ = std::fs::remove_dir_all(&tmp);
}

fn decode_hex_vec(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in 0..(hex.len() / 2) {
        let hi = sha1::hex_nibble(bytes[i * 2]).unwrap();
        let lo = sha1::hex_nibble(bytes[i * 2 + 1]).unwrap();
        out.push((hi << 4) | lo);
    }
    out
}

#[test]
fn sha1dc_detects_shattered_collision_pair_and_preserves_normal_digests() {
    // Published 320-byte colliding prefixes of `shattered-1.pdf` and `shattered-2.pdf`
    // (Stevens et al., CRYPTO 2017; both have standard SHA-1 `f92d74e3874587aaf443d1db961d4e26dde13e9c`).
    let shattered_1 = decode_hex_vec(concat!(
        "255044462d312e330a25e2e3cfd30a0a0a312030206f626a0a3c3c2f576964746820",
        "32203020522f4865696768742033203020522f547970652034203020522f53756274",
        "7970652035203020522f46696c7465722036203020522f436f6c6f72537061636520",
        "37203020522f4c656e6774682038203020522f42697473506572436f6d706f6e656e",
        "7420383e3e0a73747265616d0affd8fffe00245348412d3120697320646561642121",
        "212121852fec092339759c39b1a1c63c4c97e1fffe017346dc9166b67e118f029ab6",
        "21b2560ff9ca67cca8c7f85ba84c79030c2b3de218f86db3a90901d5df45c14f26fedf",
        "b3dc38e96ac22fe7bd728f0e45bce046d23c570feb141398bb552ef5a0a82be331fea4",
        "8037b8b5d71f0e332edf93ac3500eb4ddc0decc1a864790c782c76215660dd309791",
        "d06bd0af3f98cda4bc4629b1"
    ));
    let shattered_2 = decode_hex_vec(concat!(
        "255044462d312e330a25e2e3cfd30a0a0a312030206f626a0a3c3c2f57696474",
        "682032203020522f4865696768742033203020522f54797065203420302052",
        "2f537562747970652035203020522f46696c7465722036203020522f436f6c6f",
        "7253706163652037203020522f4c656e6774682038203020522f426974735065",
        "72436f6d706f6e656e7420383e3e0a73747265616d0affd8fffe00245348412d",
        "3120697320646561642121212121852fec092339759c39b1a1c63c4c97e1fffe",
        "017f46dc93a6b67e013b029aaa1db2560b45ca67d688c7f84b8c4c791fe02b3d",
        "f614f86db1690901c56b45c1530afedfb76038e972722fe7ad728f0e4904e046",
        "c230570fe9d41398abe12ef5bc942be33542a4802d98b5d70f2a332ec37fac35",
        "14e74ddc0f2cc1a874cd0c78305a21566461309789606bd0bf3f98cda8044629a1"
    ));
    assert_eq!(shattered_1.len(), 320);
    assert_eq!(shattered_2.len(), 320);
    assert_ne!(shattered_1, shattered_2);

    // The shared 192-byte non-colliding PDF setup prefix passes cleanly.
    assert!(sha1::digest_checked(&shattered_1[..192]).is_ok());

    // Even feeding ONLY the first 256 bytes (up through the first near-collision block) detects II(52, 0)!
    let hit1_256 = sha1::digest_checked(&shattered_1[..256]).unwrap_err();
    assert_eq!((hit1_256.block_index, hit1_256.dv_type, hit1_256.dv_k, hit1_256.dv_b), (3, 2, 52, 0));

    // Full 320-byte colliding prefixes are detected and refused on BOTH halves, even when streamed 7 bytes at a time!
    let mut stream1 = Sha1::new();
    for chunk in shattered_1.chunks(7) {
        stream1.update(chunk);
    }
    let hit1 = stream1.finish_checked().unwrap_err();
    assert_eq!((hit1.block_index, hit1.dv_type, hit1.dv_k, hit1.dv_b), (3, 2, 52, 0));

    let hit2 = sha1::digest_checked(&shattered_2).unwrap_err();
    assert_eq!((hit2.block_index, hit2.dv_type, hit2.dv_k, hit2.dv_b), (3, 2, 52, 0));

    // And safe-hash mode guarantees the two colliding messages produce distinct digests!
    assert_ne!(sha1::digest(&shattered_1), sha1::digest(&shattered_2));
}

#[test]
fn ssh_url_parsing_quoting_pin_enforcement_and_stateful_pkt_framing() {
    // 1. `ssh://` URL forms.
    let args::RemoteSpec::Ssh(r1) = args::parse_remote("ssh://git@10.0.2.2:2222/mind/core.git/").unwrap() else {
        panic!("expected ssh");
    };
    assert_eq!((r1.user.as_str(), r1.host.as_str(), r1.port, r1.path.as_str()), ("git", "10.0.2.2", 2222, "/mind/core.git"));
    assert_eq!(r1.upload_pack_command().unwrap(), "git-upload-pack '/mind/core.git'");

    let args::RemoteSpec::Ssh(r2) = args::parse_remote("ssh://git.example.org/repo.git").unwrap() else {
        panic!("expected ssh");
    };
    assert_eq!((r2.user.as_str(), r2.host.as_str(), r2.port, r2.path.as_str()), ("git", "git.example.org", 22, "/repo.git"));

    let args::RemoteSpec::Ssh(r_tilde) = args::parse_remote("ssh://alice@host:2200/~alice/work's.git").unwrap() else {
        panic!("expected ssh");
    };
    assert_eq!(r_tilde.path, "~alice/work's.git");
    assert_eq!(r_tilde.upload_pack_command().unwrap(), "git-upload-pack '~alice/work'\\''s.git'");

    // 2. SCP-style `[user@]host:path` forms.
    let args::RemoteSpec::Ssh(r3) = args::parse_remote("git@github.com:NikolayUvarov/gcu_undocumented_func.git").unwrap() else {
        panic!("expected scp ssh");
    };
    assert_eq!(
        (r3.user.as_str(), r3.host.as_str(), r3.port, r3.path.as_str()),
        ("git", "github.com", 22, "NikolayUvarov/gcu_undocumented_func.git")
    );
    assert_eq!(r3.upload_pack_command().unwrap(), "git-upload-pack 'NikolayUvarov/gcu_undocumented_func.git'");

    let args::RemoteSpec::Ssh(r4) = args::parse_remote("10.0.2.2:repo.git").unwrap() else {
        panic!("expected default-user scp ssh");
    };
    assert_eq!((r4.user.as_str(), r4.host.as_str(), r4.port, r4.path.as_str()), ("git", "10.0.2.2", 22, "repo.git"));

    // 3. Option-injection and malformed SSH URLs are refused.
    assert!(args::parse_remote("ssh://git@10.0.2.2/--upload-pack=evil").is_err());
    assert!(args::parse_remote("git@10.0.2.2:-oProxyCommand=evil").is_err());
    assert!(args::parse_remote("ssh://git@10.0.2.2/").is_err());
    assert!(args::parse_remote("ftp://10.0.2.2/repo.git").is_err());

    // 4. Explicit `--ssh-pin` requirement cites MC-11.6.
    let err_msg = args::require_ssh_pin(&r1, None).unwrap_err();
    assert!(err_msg.contains("MC-11.6") && err_msg.contains("--ssh-pin"), "got: {err_msg}");
    let pin_hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let words = args::split(&format!("clone --depth 1 --ssh-pin {pin_hex} git@10.0.2.2:repo.git ram:dst")).unwrap();
    let opts = args::parse(&words).unwrap();
    assert!(opts.ssh_pin.is_some());
    assert!(args::require_ssh_pin(&r1, opts.ssh_pin).is_ok());

    let sk_words = args::split("ssh-key git@10.0.2.2:2222").unwrap();
    let sk_opts = args::parse(&sk_words).unwrap();
    assert_eq!(sk_opts.command, args::Command::SshKey { host: "10.0.2.2".into(), port: 2222 });

    // 5. `.mgit/config` persists `ssh-pin` across `clone` -> `fetch`.
    let mut fs = MemFs::default();
    fs.mkdir(".mgit").unwrap();
    fs.write_file(".mgit/HEAD", b"0123456789abcdef0123456789abcdef01234567\n").unwrap();
    checkout::save_ssh_pin(&mut fs, "ssh://git@10.0.2.2:2222/repo.git", "refs/heads/main", opts.ssh_pin.unwrap()).unwrap();
    let loaded = checkout::read_repo_state(&mut fs).unwrap();
    assert_eq!(loaded.ssh_pin, opts.ssh_pin);

    // 6. Stateful `pkt_section_end` frames advertisement without consuming trailing stream bytes.
    let mut stream = Vec::new();
    pkt::encode_line("# service=git-upload-pack", &mut stream).unwrap();
    pkt::encode_flush(&mut stream);
    pkt::encode_line("0123456789abcdef0123456789abcdef01234567 refs/heads/main", &mut stream).unwrap();
    pkt::encode_flush(&mut stream);
    let expected_end = stream.len();
    stream.extend_from_slice(b"trailing_bytes_for_next_phase");
    for cut in 0..expected_end {
        assert_eq!(protocol::pkt_section_end(&stream[..cut]).unwrap(), None);
    }
    assert_eq!(protocol::pkt_section_end(&stream).unwrap(), Some(expected_end));
}
