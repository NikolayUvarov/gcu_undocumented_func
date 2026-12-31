//! Host tests of the signed application package check (750-UPD-0019, 264-UPD-0058): a package that
//! scripts/app_package.py signed with the test key (tests/fixture) passes; format 3 bounds (`FILES_MAX = 4096`,
//! `MANIFEST_MAX = 512 KiB`, `HELPERS_MAX = 64`), formats 1 and 2 refused by name (205-UPD-0069), both request words read, and `helper`
//! line rules (sorted, every helper naming a file the package holds) are checked.
use apppkg::{
    key_id, parse, verify, verify_prefixed, Arch, Error, Installed, Trusted,
    FILES_MAX, FORMAT_LINE, HELPERS_MAX, MANIFEST_MAX, PREFIX,
};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

const FIXTURE: &[u8] = include_bytes!("fixture/MANIFEST");
const FIXTURE_SIG: &[u8; 64] = include_bytes!("fixture/MANIFEST.SIG");
const HELLO: &[u8] = include_bytes!("fixture/bin/hello");
const GREETING: &[u8] = include_bytes!("fixture/data/greeting.txt");

// The test key of scripts/app_package.py: public text, never trusted on a device.
fn test_key() -> SigningKey { SigningKey::from_bytes(&Sha256::digest(b"MIND Core test application key: public, never for a real package").into()) }
fn other_key() -> SigningKey { SigningKey::from_bytes(&[7; 32]) }
fn trust(key: &SigningKey, name: &'static str) -> Trusted<'static> { Trusted { key: key.verifying_key().to_bytes(), name } }

fn manifest_with_helpers(key: &SigningKey, name: &str, version: u64, arch: &str, system: u64, files: &[&str], helpers: &[&str]) -> Vec<u8> {
    let id: String = key_id(&key.verifying_key().to_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let mut text = format!("{FORMAT_LINE}\nkey {id}\nname {name}\nversion {version}\narch {arch}\nsystem {system}\n");
    for file in files { text.push_str(file); text.push('\n'); }
    for helper in helpers { text.push_str("helper "); text.push_str(helper); text.push('\n'); }
    text.into_bytes()
}

fn manifest(key: &SigningKey, name: &str, version: u64, arch: &str, system: u64, files: &[&str]) -> Vec<u8> {
    manifest_with_helpers(key, name, version, arch, system, files, &[])
}

fn line(path: &str, data: &[u8]) -> String {
    let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    format!("file {path} {} {hash} 00000000 00000000 0", data.len())
}

fn signed(key: &SigningKey, manifest: &[u8]) -> [u8; 64] { key.sign(&[PREFIX, manifest].concat()).to_bytes() }

fn package(version: u64) -> (Vec<u8>, [u8; 64]) {
    let key = test_key();
    let text = manifest(&key, "hello", version, "x86_64", 7, &[&line("bin/hello", HELLO), &line("data/greeting.txt", GREETING)]);
    let signature = signed(&key, &text);
    (text, signature)
}

#[test]
fn the_tools_package_passes_and_its_files_match() {
    let checked = verify(FIXTURE, FIXTURE_SIG, &[trust(&test_key(), "hello")], Arch::X86_64, 7, None, false).expect("the tool's package");
    assert_eq!((checked.name, checked.version, checked.arch, checked.system, checked.count(), checked.helper_count()), ("hello", 3, Arch::X86_64, 7, 2, 0));
    let files: Vec<_> = checked.files().collect();
    assert_eq!(files.iter().map(|f| f.path).collect::<Vec<_>>(), ["bin/hello", "data/greeting.txt"]);
    assert!(files[0].matches(HELLO) && files[1].matches(GREETING));
    assert_eq!(package(3).0, FIXTURE);
    let mut changed = GREETING.to_vec();
    changed[0] ^= 1;
    assert!(!files[1].matches(&changed) && !files[1].matches(&GREETING[..GREETING.len() - 1]));
}

#[test]
fn an_earlier_format_is_refused_with_its_name() {
    let key = test_key();
    let id: String = key_id(&key.verifying_key().to_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    for format in [1u8, 2] {
        let old = format!("MIND-APP-MANIFEST {format}\nkey {id}\nname hello\nversion 3\narch x86_64\nsystem 7\n{}\n", line("bin/hello", HELLO)).into_bytes();
        let err = parse(&old).unwrap_err();
        assert_eq!(err, Error::Replaced(format));
        let name = format!("MIND-APP-MANIFEST {format} is unsupported; MIND-APP-MANIFEST 3 is required");
        assert!(err.describe().starts_with(&name) && err.to_string().starts_with(&name), "{err}");
        // Through verify too, whether signed with this format's prefix or its own.
        let trusted = [trust(&key, "hello")];
        assert_eq!(verify(&old, &signed(&key, &old), &trusted, Arch::X86_64, 7, None, false).unwrap_err(), Error::Replaced(format));
        let prefixed = [format!("MIND application package {format}\0").as_bytes(), &old].concat();
        assert_eq!(verify_prefixed(&prefixed, &key.sign(&prefixed).to_bytes(), &trusted, Arch::X86_64, 7, None, false).unwrap_err(), Error::Replaced(format));
    }
}

#[test]
fn both_request_words_and_the_memory_are_read_in_their_order() {
    let hash = "0".repeat(64);
    let text = manifest(&test_key(), "hello", 3, "x86_64", 0, &[&format!("file a 1 {hash} 00000021 00000004 160")]);
    let file = parse(&text).unwrap().files().next().unwrap();
    assert_eq!((file.requests, file.more, file.memory), (0x21, 4, 160));
}

#[test]
fn helpers_must_be_sorted_and_name_files_in_the_package() {
    let key = test_key();
    let f_a = line("bin/imagedecoder.elf", b"img");
    let f_b = line("bin/ladybird.elf", b"main");
    let f_c = line("bin/requestserver.elf", b"req");
    let f_d = line("bin/webcontent.elf", b"web");
    let text = manifest_with_helpers(
        &key,
        "ladybird",
        1,
        "x86_64",
        0,
        &[&f_a, &f_b, &f_c, &f_d],
        &["bin/imagedecoder.elf", "bin/requestserver.elf", "bin/webcontent.elf"],
    );
    let sig = signed(&key, &text);
    let checked = verify(&text, &sig, &[trust(&key, "ladybird")], Arch::X86_64, 0, None, false).expect("valid helpers");
    assert_eq!(checked.helper_count(), 3);
    assert_eq!(checked.helpers().collect::<Vec<_>>(), ["bin/imagedecoder.elf", "bin/requestserver.elf", "bin/webcontent.elf"]);
    assert!(checked.has_helper("bin/webcontent.elf") && !checked.has_helper("bin/ladybird.elf"));

    // A helper line naming a file that the package does not hold is refused.
    let missing_middle = manifest_with_helpers(
        &key,
        "ladybird",
        1,
        "x86_64",
        0,
        &[&f_a, &f_d],
        &["bin/imagedecoder.elf", "bin/missing.elf"],
    );
    let err = parse(&missing_middle).unwrap_err();
    assert_eq!(err, Error::MissingHelper(10));
    assert!(err.to_string().contains("names a file the package does not hold"), "{}", err);

    let missing_before_all = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[&f_d], &["bin/aaa.elf"]);
    assert_eq!(parse(&missing_before_all).unwrap_err(), Error::MissingHelper(8));

    let missing_after_all = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[&f_a], &["bin/zzz.elf"]);
    assert_eq!(parse(&missing_after_all).unwrap_err(), Error::MissingHelper(8));

    // Unsorted or duplicate helper lines, a helper before any file, or a file after a helper is refused.
    let unsorted = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[&f_a, &f_d], &["bin/webcontent.elf", "bin/imagedecoder.elf"]);
    assert_eq!(parse(&unsorted).unwrap_err(), Error::Malformed(10));
    let duplicate = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[&f_a, &f_d], &["bin/imagedecoder.elf", "bin/imagedecoder.elf"]);
    assert_eq!(parse(&duplicate).unwrap_err(), Error::Malformed(10));
    let helper_first = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[], &["bin/imagedecoder.elf"]);
    assert_eq!(parse(&helper_first).unwrap_err(), Error::Malformed(7));
    let mut file_after_helper = manifest_with_helpers(&key, "ladybird", 1, "x86_64", 0, &[&f_a], &["bin/imagedecoder.elf"]);
    file_after_helper.extend_from_slice(format!("{f_d}\n").as_bytes());
    assert_eq!(parse(&file_after_helper).unwrap_err(), Error::Malformed(9));
}

#[test]
fn a_changed_manifest_or_a_signature_without_the_prefix_is_refused() {
    let key = test_key();
    let (text, signature) = package(3);
    let mut changed = text.clone();
    let at = changed.windows(9).position(|w| w == b"version 3").unwrap() + 8;
    changed[at] = b'4';
    assert_eq!(verify(&changed, &signature, &[trust(&key, "hello")], Arch::X86_64, 7, None, false).unwrap_err(), Error::Signature);
    let bare = key.sign(&text).to_bytes();
    assert_eq!(verify(&text, &bare, &[trust(&key, "hello")], Arch::X86_64, 7, None, false).unwrap_err(), Error::Signature);
}

#[test]
fn a_key_is_trusted_only_for_its_names() {
    let (text, signature) = package(3);
    let trusted = |list: &[Trusted]| verify(&text, &signature, list, Arch::X86_64, 7, None, false).map(|m| m.version);
    assert_eq!(trusted(&[trust(&other_key(), "hello")]), Err(Error::Untrusted));
    assert_eq!(trusted(&[trust(&test_key(), "other")]), Err(Error::Untrusted));
    assert_eq!(trusted(&[]), Err(Error::Untrusted));
    assert_eq!(trusted(&[trust(&test_key(), "*")]), Ok(3));
    let forged = manifest(&test_key(), "hello", 3, "x86_64", 7, &[&line("a", b"x")]);
    let by_other = signed(&other_key(), &forged);
    assert_eq!(verify(&forged, &by_other, &[trust(&test_key(), "hello")], Arch::X86_64, 7, None, false).unwrap_err(), Error::Signature);
}

#[test]
fn architecture_release_and_version_are_checked() {
    let (text, signature) = package(3);
    let trusted = [trust(&test_key(), "hello")];
    let check = |arch, system, installed, downgrade| verify(&text, &signature, &trusted, arch, system, installed, downgrade).map(|m| m.version);
    assert_eq!(check(Arch::Aarch64, 7, None, false), Err(Error::Arch));
    assert_eq!(check(Arch::X86_64, 6, None, false), Err(Error::System));
    assert_eq!(check(Arch::X86_64, 8, None, false), Ok(3));
    let installed = |version, manifest: &[u8]| Some(Installed { version, manifest: Sha256::digest(manifest).into() });
    let (newer, _) = package(4);
    assert_eq!(check(Arch::X86_64, 7, installed(4, &newer), false), Err(Error::Older), "a lower version");
    assert_eq!(check(Arch::X86_64, 7, installed(4, &newer), true), Ok(3), "the owner allows a downgrade of this name");
    assert_eq!(check(Arch::X86_64, 7, installed(3, &text), false), Ok(3), "the same package again");
    assert_eq!(check(Arch::X86_64, 7, installed(3, b"other bytes"), false), Err(Error::Older), "the same version, other bytes");
    assert_eq!(check(Arch::X86_64, 7, installed(2, b"older"), false), Ok(3));
}

#[test]
fn only_the_one_encoding_parses() {
    let key = test_key();
    let ok = line("a", b"x");
    let malformed = |text: &[u8]| parse(text).map(|m| m.version).unwrap_err();
    let base = |name: &str, version: &str, arch: &str, system: &str, files: &[&str]| {
        let id: String = key_id(&key.verifying_key().to_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let mut t = format!("{FORMAT_LINE}\nkey {id}\nname {name}\nversion {version}\narch {arch}\nsystem {system}\n");
        for f in files { t.push_str(f); t.push('\n'); }
        t.into_bytes()
    };
    assert!(parse(&base("hello", "3", "x86_64", "0", &[&ok])).is_ok());
    assert_eq!(malformed(b"MIND-APP-MANIFEST 4\n"), Error::Malformed(1));
    for (name, version, arch, system, line_no) in [("Hello", "3", "x86_64", "0", 3), ("-hello", "3", "x86_64", "0", 3), ("", "3", "x86_64", "0", 3),
                                                    ("hello", "0", "x86_64", "0", 4), ("hello", "03", "x86_64", "0", 4), ("hello", "18446744073709551616", "x86_64", "0", 4),
                                                    ("hello", "3", "x86", "0", 5), ("hello", "3", "x86_64", "-1", 6)] {
        assert_eq!(malformed(&base(name, version, arch, system, &[&ok])), Error::Malformed(line_no), "{name} {version} {arch} {system}");
    }
    assert_eq!(malformed(&base(&"a".repeat(33), "3", "x86_64", "0", &[&ok])), Error::Malformed(3));
    assert_eq!(malformed(&base("hello", "3", "x86_64", "0", &[])), Error::Malformed(7));
    assert_eq!(malformed(&base("hello", "3", "x86_64", "0", &[&line("b", b"x"), &line("a", b"x")])), Error::Malformed(8));
    assert_eq!(malformed(&base("hello", "3", "x86_64", "0", &[&ok, &ok])), Error::Malformed(8));
    for path in ["../a", "a/../b", "/a", "a/", "a//b", "./a", "A", "a b", "MANIFEST", &"a".repeat(129)] {
        assert_eq!(malformed(&base("hello", "3", "x86_64", "0", &[&line(path, b"x")])), Error::Malformed(7), "{path:?}");
    }
    let hash = "0".repeat(64);
    for file in [format!("file a 01 {hash} 00000000 00000000 0"), format!("file a 1 {} 00000000 00000000 0", "A".repeat(64)), format!("file a 1 {hash} 0000000 0"),
                 format!("file a 1 {hash} 00000000 00000000 0 extra"), format!("file a 1 {hash} 00000000"), format!("file a 1 {hash} 00000000 0"), format!("file a 1 {hash} 00000000 4 0"), format!("dir a 1 {hash} 00000000 00000000 0")] {
        assert_eq!(malformed(&base("hello", "3", "x86_64", "0", &[&file])), Error::Malformed(7), "{file}");
    }
    let good = base("hello", "3", "x86_64", "0", &[&ok]);
    assert!(matches!(parse(&good[..good.len() - 1]), Err(Error::Malformed(_))));
    let mut crlf = good.clone();
    crlf.splice(19..19, *b"\r");
    assert!(matches!(parse(&crlf), Err(Error::Malformed(_))));
    let mut extra = good.clone();
    extra.splice(20..20, b"comment here\n".iter().copied());
    assert_eq!(malformed(&extra), Error::Malformed(2));
    assert_eq!(malformed(&good.iter().copied().skip(1).collect::<Vec<_>>()), Error::Malformed(1));
}

#[test]
fn the_format_at_its_bounds_is_read_and_past_them_is_refused() {
    let key = test_key();
    assert_eq!((MANIFEST_MAX, FILES_MAX, HELPERS_MAX), (512 * 1024, 4096, 64));
    // Exact FILES_MAX (4096 files) and HELPERS_MAX (64 helpers) pass; FILES_MAX + 1 or HELPERS_MAX + 1 is TooLarge.
    let files: Vec<String> = (0..=FILES_MAX).map(|i| line(&format!("f{i:04}"), b"x")).collect();
    let refs: Vec<&str> = files.iter().map(String::as_str).collect();
    let helpers: Vec<String> = (0..=HELPERS_MAX).map(|i| format!("f{i:04}")).collect();
    let helper_refs: Vec<&str> = helpers.iter().map(String::as_str).collect();

    assert_eq!(parse(&manifest(&key, "hello", 3, "x86_64", 0, &refs)).unwrap_err(), Error::TooLarge);
    let at_max_counts = manifest_with_helpers(&key, "hello", 3, "x86_64", 0, &refs[..FILES_MAX], &helper_refs[..HELPERS_MAX]);
    let parsed = parse(&at_max_counts).expect("4096 files and 64 helpers");
    assert_eq!((parsed.count(), parsed.helper_count()), (FILES_MAX, HELPERS_MAX));
    let too_many_helpers = manifest_with_helpers(&key, "hello", 3, "x86_64", 0, &refs[..FILES_MAX], &helper_refs);
    assert_eq!(parse(&too_many_helpers).unwrap_err(), Error::TooLarge);

    // Exact MANIFEST_MAX (524,288 bytes) valid manifest passes; MANIFEST_MAX + 1 is TooLarge.
    let id: String = key_id(&key.verifying_key().to_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let header = format!("{FORMAT_LINE}\nkey {id}\nname hello\nversion 3\narch x86_64\nsystem 0\n");
    let hash = "0".repeat(64);
    let mut exact = header.into_bytes();
    let mut idx = 0usize;
    // Leave room for one final adjusted line so total length equals MANIFEST_MAX exactly.
    while MANIFEST_MAX - exact.len() > 279 {
        let entry = format!("file p{idx:04}/{} 1 {hash} 00000000 00000000 0\n", "a".repeat(80));
        exact.extend_from_slice(entry.as_bytes());
        idx += 1;
    }
    let rem = MANIFEST_MAX - exact.len();
    // Line template without filler: `file z0000/` (11) + filler + ` 1 ` (3) + hash (64) + ` 00000000 00000000 0\n` (21) = 99 + filler.
    // Adjust if rem < 100 by adding one short line first when needed.
    if rem > 227 {
        let half = rem - 120;
        let filler1 = "a".repeat(half - 99);
        exact.extend_from_slice(format!("file y0000/{filler1} 1 {hash} 00000000 00000000 0\n").as_bytes());
    }
    let rem = MANIFEST_MAX - exact.len();
    assert!((100..=227).contains(&rem), "rem={rem}");
    let filler = "a".repeat(rem - 99);
    exact.extend_from_slice(format!("file z0000/{filler} 1 {hash} 00000000 00000000 0\n").as_bytes());
    assert_eq!(exact.len(), MANIFEST_MAX);
    assert!(parse(&exact).is_ok(), "manifest of exact MANIFEST_MAX bytes must parse");

    let mut over = exact;
    over.push(b'\n');
    assert_eq!(parse(&over).unwrap_err(), Error::TooLarge);
}
