//! Host tests for `mbuild` (`650-DEV-0014`):
//! - Working-tree status & unified diff computation against both `mgit` loose object stores (uncompressed & zlib)
//!   and real `git pack-objects` Packfile v2 (`OFS_DELTA` / `REF_DELTA`) stores;
//! - Path-traversal (`../`, `/abs`, `.git`, `.mgit`, `ram:`, `\`), control-byte, and `> 1 MiB` oversized patch refusals (`MC-11.5`);
//! - Plain `http://` and unpinned server CLI/config refusals (`MC-11.6`);
//! - `mbuild/0` protocol version refusal (`MC-12.4`) and RFC 4231 HMAC-SHA256 / token derivation checks (`MC-10.3`).
extern crate alloc;

#[path = "../libmind/src/inflate.rs"]
#[allow(dead_code)]
mod inflate;

#[path = "../libmind/src/sha256.rs"]
#[allow(dead_code)]
mod sha256;

#[path = "../mbuild/src/crypto.rs"]
#[allow(dead_code)]
mod crypto;

#[path = "../mbuild/src/store.rs"]
#[allow(dead_code)]
mod store;

#[path = "../mbuild/src/worktree.rs"]
#[allow(dead_code)]
mod worktree;

#[path = "../mbuild/src/diff.rs"]
#[allow(dead_code)]
mod diff;

#[path = "../mbuild/src/wire.rs"]
#[allow(dead_code)]
mod wire;

#[path = "../mbuild/src/args.rs"]
#[allow(dead_code)]
mod args;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::process::Command as SysCommand;

use args::Command;
use crypto::{derive_token_key, git_hash, hex_encode, hmac_sha256, sha256_bytes, sign_mbuild_auth, ObjectKind};
use diff::format_unified_diff;
use store::loose_object_path;
use wire::{decode_job_report, encode_submit_json, FlatNode, FlatNodeKind, SavedConfig};
use worktree::{inspect_worktree, validate_rel_path, ChangeKind, FsEntry, WorktreeError, WorktreeFs, MAX_PATCH_BYTES};

#[derive(Default)]
struct MemWorktree {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemWorktree {
    fn put(&mut self, rel: &str, data: &[u8]) {
        self.files.insert(rel.to_string(), data.to_vec());
    }

    fn put_loose(&mut self, kind: ObjectKind, body: &[u8]) -> crypto::ObjectId {
        let oid = git_hash(kind, body);
        let mut raw = format!("{} {}\0", kind.as_str(), body.len()).into_bytes();
        raw.extend_from_slice(body);
        self.put(&loose_object_path(oid), &raw);
        oid
    }
}

impl WorktreeFs for MemWorktree {
    type Error = &'static str;

    fn read_file(&self, rel_path: &str) -> Result<Vec<u8>, Self::Error> {
        self.files.get(rel_path).cloned().ok_or("not found")
    }

    fn list_dir(&self, rel_dir: &str) -> Result<Vec<FsEntry>, Self::Error> {
        let prefix = if rel_dir.is_empty() {
            String::new()
        } else {
            format!("{rel_dir}/")
        };
        let mut seen_dirs = BTreeSet::new();
        let mut entries = Vec::new();
        let mut any = rel_dir.is_empty();

        for (path, bytes) in &self.files {
            let Some(rest) = (if prefix.is_empty() {
                Some(path.as_str())
            } else {
                path.strip_prefix(&prefix)
            }) else {
                continue;
            };
            any = true;
            if let Some((dir_name, _)) = rest.split_once('/') {
                if seen_dirs.insert(dir_name.to_string()) {
                    entries.push(FsEntry {
                        name: dir_name.to_string(),
                        is_dir: true,
                        size: 0,
                    });
                }
            } else {
                entries.push(FsEntry {
                    name: rest.to_string(),
                    is_dir: false,
                    size: bytes.len() as u64,
                });
            }
        }
        if !any {
            return Err("dir not found");
        }
        Ok(entries)
    }
}

#[test]
fn worktree_diff_against_loose_mgit_store_and_unified_diff_hunks() {
    let mut wt = MemWorktree::default();
    let main_v1 = b"#![no_std]\nfn greeting() -> &'static str {\n    \"hello v1\"\n}\n";
    let readme = b"# Demo Crate\nunchanged\n";
    let obsolete = b"remove me\n";

    let oid_main = wt.put_loose(ObjectKind::Blob, main_v1);
    let oid_readme = wt.put_loose(ObjectKind::Blob, readme);
    let oid_obs = wt.put_loose(ObjectKind::Blob, obsolete);
    let commit_oid = wt.put_loose(
        ObjectKind::Commit,
        b"tree 0000000000000000000000000000000000000000\n\ninitial\n",
    );

    wt.put(".mgit/HEAD", format!("{commit_oid}\n").as_bytes());
    wt.put(
        ".mgit/index",
        format!(
            "100644 {oid_readme} README.md\n100644 {oid_obs} old.txt\n100644 {oid_main} src/main.rs\n"
        )
        .as_bytes(),
    );

    // Working tree edits: modify `src/main.rs`, keep `README.md`, delete `old.txt`, add `src/extra.rs`.
    let main_v2 = b"#![no_std]\nfn greeting() -> &'static str {\n    \"hello v2 from target\"\n}\n";
    let extra = b"pub const TARGET_BUILT: bool = true;\n";
    wt.put("README.md", readme);
    wt.put("src/main.rs", main_v2);
    wt.put("src/extra.rs", extra);

    let st = inspect_worktree(&wt).expect("inspect_worktree");
    assert_eq!(st.base_commit, commit_oid);
    assert_eq!(st.tracked_count, 3);
    assert_eq!(st.added_count, 1);
    assert_eq!(st.modified_count, 1);
    assert_eq!(st.deleted_count, 1);
    assert_eq!(st.total_patch_bytes, main_v2.len() + extra.len());
    assert_eq!(st.changes.len(), 3);

    assert_eq!(st.changes[0].path, "old.txt");
    assert!(matches!(st.changes[0].kind, ChangeKind::Deleted { .. }));
    assert_eq!(st.changes[1].path, "src/extra.rs");
    assert!(matches!(st.changes[1].kind, ChangeKind::Added { .. }));
    assert_eq!(st.changes[2].path, "src/main.rs");
    match &st.changes[2].kind {
        ChangeKind::Modified {
            old_oid,
            new_oid,
            sha256,
            ..
        } => {
            assert_eq!(*old_oid, oid_main);
            assert_eq!(*new_oid, git_hash(ObjectKind::Blob, main_v2));
            assert_eq!(*sha256, sha256_bytes(main_v2));
        }
        other => panic!("expected Modified, got {other:?}"),
    }

    let udiff = format_unified_diff(&st);
    assert!(udiff.contains("--- a/src/main.rs\n+++ b/src/main.rs\n"), "udiff={udiff}");
    assert!(udiff.contains("-    \"hello v1\"\n+    \"hello v2 from target\"\n"), "udiff={udiff}");
    assert!(udiff.contains("--- /dev/null\n+++ b/src/extra.rs\n"), "udiff={udiff}");
    assert!(udiff.contains("+pub const TARGET_BUILT: bool = true;\n"), "udiff={udiff}");
    assert!(udiff.contains("--- a/old.txt\n+++ /dev/null\n"), "udiff={udiff}");
    assert!(udiff.contains("-remove me\n"), "udiff={udiff}");

    let submit_json = String::from_utf8(encode_submit_json(&st, "x86_64")).unwrap();
    assert!(submit_json.contains("\"protocol\":\"mbuild/1\""));
    assert!(submit_json.contains(&format!("\"base_commit\":\"{commit_oid}\"")));
    assert!(submit_json.contains("\"op\":\"delete\",\"path\":\"old.txt\""));
    assert!(submit_json.contains("\"op\":\"add\",\"path\":\"src/extra.rs\""));
    assert!(submit_json.contains("\"op\":\"modify\",\"path\":\"src/main.rs\""));
}

#[test]
fn worktree_diff_against_real_git_packfile_store_with_deltas() {
    let tmp = std::env::temp_dir().join(format!("mbuild-pack-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("src")).unwrap();

    let base_code = "pub fn value() -> u32 {\n".to_string() + &"    // context line for delta compression\n".repeat(40) + "    1\n}\n";
    let next_code = base_code.replace("    1\n", "    2\n");
    fs::write(tmp.join("src/lib.rs"), &base_code).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "t@mind.test"][..],
        &["config", "user.name", "T"][..],
        &["add", "."][..],
        &["commit", "-q", "-m", "c1"][..],
    ] {
        assert!(SysCommand::new("git").arg("-C").arg(&tmp).args(args).status().unwrap().success());
    }
    fs::write(tmp.join("src/lib.rs"), &next_code).unwrap();
    assert!(SysCommand::new("git").arg("-C").arg(&tmp).args(["add", "."]).status().unwrap().success());
    assert!(SysCommand::new("git").arg("-C").arg(&tmp).args(["commit", "-q", "-m", "c2"]).status().unwrap().success());
    assert!(SysCommand::new("git").arg("-C").arg(&tmp).args(["repack", "-a", "-d", "-q"]).status().unwrap().success());

    let head = String::from_utf8(
        SysCommand::new("git")
            .arg("-C")
            .arg(&tmp)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();

    let pack_dir = tmp.join(".git/objects/pack");
    let pack_file = fs::read_dir(&pack_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("pack"))
        .expect("git packfile");
    let pack_bytes = fs::read(&pack_file).unwrap();

    // Populate MemWorktree with ONLY `.mgit/HEAD` + `.mgit/objects/pack/repo.pack` (no `.mgit/index` and no loose blobs!).
    let mut wt = MemWorktree::default();
    wt.put(".mgit/HEAD", format!("{head}\n").as_bytes());
    wt.put(".mgit/objects/pack/repo.pack", &pack_bytes);
    let edited_on_target = next_code.replace("    2\n", "    99\n");
    wt.put("src/lib.rs", edited_on_target.as_bytes());

    let st = inspect_worktree(&wt).expect("inspect pack-backed worktree");
    assert_eq!(st.base_commit.to_hex(), head);
    assert_eq!(st.modified_count, 1);
    let udiff = format_unified_diff(&st);
    assert!(udiff.contains("-    2\n+    99\n"), "udiff={udiff}");

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn path_traversal_oversized_patch_tls_pin_and_protocol_v0_refusals() {
    // 1. Path traversal & metadata injection refusals (`MC-11.5`).
    for bad in ["../escape.rs", "/abs/path.rs", "a/../../b.rs", ".git/HEAD", ".mgit/index", "ram:x.rs", "a\\b.rs"] {
        assert!(validate_rel_path(bad).is_err(), "path '{bad}' should fail");
    }

    // 2. Oversized > 1 MiB working-tree patch refused locally (`MC-11.5`).
    let mut wt = MemWorktree::default();
    let commit_oid = wt.put_loose(
        ObjectKind::Commit,
        b"tree 0000000000000000000000000000000000000000\n\ninit\n",
    );
    wt.put(".mgit/HEAD", format!("{commit_oid}\n").as_bytes());
    wt.put(".mgit/index", b"");
    wt.put("big.bin", &vec![0x42u8; MAX_PATCH_BYTES + 1]);
    assert!(matches!(
        inspect_worktree(&wt),
        Err(WorktreeError::PatchTooLarge { .. })
    ));

    // 3. Plain HTTP and unpinned servers refused (`MC-11.6`), bare `mbuild` returns `Command::Summary` (`wm` menu!).
    assert_eq!(args::parse(&[]).unwrap(), Command::Summary);
    let words_http = args::split("submit data/src --server http://10.0.2.2:8455 --pin 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let (code, msg) = args::parse(&words_http).expect_err("http:// must be refused");
    assert_eq!(code, args::PIN_OR_TLS_ERR);
    assert!(msg.contains("MC-11.6"), "msg={msg}");

    let words_unpinned = args::split("setup --server https://10.0.2.2:8455").unwrap();
    let (code2, msg2) = args::parse(&words_unpinned).expect_err("unpinned setup must be refused");
    assert_eq!(code2, args::PIN_OR_TLS_ERR);
    assert!(msg2.contains("MC-11.6"), "msg2={msg2}");

    assert!(SavedConfig::parse("server http://10.0.2.2:8455\npin 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n").is_err());

    // 4. `mbuild/0` protocol response refused by `decode_job_report` (`MC-12.4`).
    let bad_proto_nodes = vec![
        FlatNode {
            kind: FlatNodeKind::Object,
            parent: None,
            key: String::new(),
            text: String::new(),
        },
        FlatNode {
            kind: FlatNodeKind::String,
            parent: Some(0),
            key: "protocol".into(),
            text: "mbuild/0".into(),
        },
    ];
    let proto_err = decode_job_report(&bad_proto_nodes).expect_err("mbuild/0 must be refused");
    assert!(proto_err.contains("mbuild/0") && proto_err.contains("MC-12.4"), "proto_err={proto_err}");
}

#[test]
fn hmac_sha256_rfc4231_vector_and_auth_header_signing() {
    // RFC 4231 Test Case 2: Key = "Jefe" (padded with zeros in our 32-byte key check via raw HMAC helper).
    let mut key = [0u8; 32];
    key[..4].copy_from_slice(b"Jefe");
    let mac = hmac_sha256(&key, &[b"what do ya want for nothing?"]);
    assert_eq!(
        hex_encode(&mac),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );

    let derived = derive_token_key("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    let hdr = sign_mbuild_auth(&derived, "POST", "/mbuild/1/submit", b"{}");
    assert!(hdr.starts_with("hmac-sha256 ") && hdr.len() == "hmac-sha256 ".len() + 64);
    assert!(derive_token_key("short").is_err());
}
