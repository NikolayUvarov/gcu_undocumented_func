//! 351-ASR-0006: seeded fuzzing of what the updater and the bootloader read before they trust it, beside the key file's
//! and the channel's own (tests/release_keys_fuzz_host.rs) and the bootloader's manifest reader (tests/manifest_fuzz):
//! the boot records and every record the updater writes after them (bootloader/src/slots.rs, updater/src/plan.rs), a
//! channel's timestamp, a recovery order and a manifest (libmind/src/release.rs), a bundle's directory
//! (updater/src/bundle.rs), and a volume's chain of key files (bootloader/src/keychain.rs). MC-9.1, 9.3, 9.4, 12.2: a run is evidence of the inputs it made, not a proof.
//! MIND_FUZZ_SEED and MIND_FUZZ_ITERATIONS override the fixed seed and count.
#![allow(dead_code)] // the modules' other parts have tests of their own
extern crate alloc;
#[path = "../updater/src/bundle.rs"]
mod bundle;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../bootloader/src/keychain.rs"]
mod keychain;
#[path = "../updater/src/plan.rs"]
mod plan;
#[path = "../libmind/src/release.rs"]
mod release;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../bootloader/src/slots.rs"]
mod slots;
#[path = "../libmind/src/zip.rs"]
mod zip;

use release::{encode_keys, encode_file, encode_order, encode_timestamp, expires_unix, order_is, parse_keys, parse_order, parse_timestamp, timestamp_is, Keys, Manifest, Rebuild, Role, FILE_LINE_MAX, KEYS_MAX, MANIFEST_MAX, ORDER_MAX, TIMESTAMP_MAX};
use slots::{spent, Record, RECORD, SEQUENCE_LAST};
use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};

const SEED: u64 = 0x351A_0006;
const ITERATIONS: usize = 100_000;

fn number(name: &str) -> Option<u64> { std::env::var(name).ok().map(|s| s.parse().unwrap_or_else(|_| panic!("{name}={s}: a decimal number"))) }
fn seed() -> u64 { number("MIND_FUZZ_SEED").unwrap_or(SEED) }
fn iterations() -> usize { number("MIND_FUZZ_ITERATIONS").map_or(ITERATIONS, |n| n as usize) }

struct Rng(u64);
impl Rng {
    // Each test's own stream; never the all-zero state, which xorshift does not leave.
    fn of(test: u32) -> Self { Rng(seed().rotate_left(test) | 1) }
    fn next(&mut self) -> u64 { self.0 ^= self.0 >> 12; self.0 ^= self.0 << 25; self.0 ^= self.0 >> 27; self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
    fn one_in(&mut self, n: usize) -> bool { self.below(n) == 0 }
    fn slot(&mut self) -> u8 { [b'A', b'B'][self.below(2)] }
    // A number often at an edge of its range.
    fn edge(&mut self) -> u64 {
        [0, 1, 2, SEQUENCE_LAST - 2, SEQUENCE_LAST - 1, SEQUENCE_LAST, u64::MAX - 1, u64::MAX, 1 << 63][self.below(9)].wrapping_add(if self.one_in(2) { 0 } else { self.next() >> self.below(64) })
    }
}

// What went wrong, one example of each kind; `run` keeps the default hook from printing every panic it catches.
struct Findings(BTreeMap<String, String>);
impl Findings {
    fn add(&mut self, kind: impl Into<String>, example: impl FnOnce() -> String) { self.0.entry(kind.into()).or_insert_with(example); }
    fn guarded<T>(&mut self, what: &str, example: impl FnOnce() -> String, f: impl FnOnce() -> T) -> Option<T> {
        match panic::catch_unwind(AssertUnwindSafe(f)) {
            Ok(value) => Some(value),
            Err(e) => {
                let said = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                self.add(format!("{what} panicked: {said}"), example);
                None
            }
        }
    }
}

// The tests share one process and its panic hook, so they run one at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn run(what: &str, body: impl FnOnce(&mut Findings) -> String) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let mut findings = Findings(BTreeMap::new());
    let said = panic::catch_unwind(AssertUnwindSafe(|| body(&mut findings)));
    panic::set_hook(hook);
    println!("{what}: {} (seed {:#x})", said.unwrap_or_else(|e| panic::resume_unwind(e)), seed());
    assert!(findings.0.is_empty(), "{what}:\n{}", findings.0.iter().map(|(kind, example)| format!("  {kind}\n    {example:.600}")).collect::<Vec<_>>().join("\n"));
}

// A record the reader may take or refuse: any numbers, a real slot, a fallback of none or a slot.
fn record(rng: &mut Rng) -> Record {
    Record { sequence: rng.edge(), slot: rng.slot(), fallback: [0, b'A', b'B'][rng.below(3)], tries: [0, 1, 3, 255][rng.below(4)], confirmed: rng.one_in(2), floor: rng.edge(), keys: rng.edge() }
}

#[test]
fn a_boot_record_has_one_encoding() {
    run("boot records", |findings| {
        let (mut rng, mut taken) = (Rng::of(0), 0);
        for _ in 0..iterations() {
            // A record's bytes with the checksum made again after a change, so that the fields are reached; without it; any bytes.
            let mut data = if rng.one_in(5) { (0..rng.below(RECORD + 8)).map(|_| rng.next() as u8).collect() } else { record(&mut rng).encode().to_vec() };
            for _ in 0..rng.below(4) { if !data.is_empty() { let i = if rng.one_in(2) { rng.below(data.len().min(48)) } else { rng.below(data.len()) }; data[i] ^= 1 << rng.below(8); } }
            if data.len() == RECORD && !rng.one_in(4) { let crc = slots::crc32(&data[..RECORD - 4]); data[RECORD - 4..].copy_from_slice(&crc.to_le_bytes()); }
            let shown = || format!("{:02x?}", &data[..data.len().min(48)]);
            findings.guarded("other_format", shown, || Record::other_format(&data));
            let Some(Some(read)) = findings.guarded("parse", shown, || Record::parse(&data)) else { continue };
            taken += 1;
            if read.encode().as_slice() != data.as_slice() { findings.add("a record taken from bytes it does not encode to", || format!("{read:?} from {}", shown())); }
            if read.sequence > SEQUENCE_LAST { findings.add("a sequence taken that cannot count on", || format!("{read:?}")); }
        }
        format!("{} inputs, {taken} taken", iterations())
    });
}

// The records after `write` lands in its file, as the disk then reads.
fn after(mut records: [Option<Record>; 2], write: (usize, Record)) -> [Option<Record>; 2] {
    records[write.0] = Record::parse(&write.1.encode());
    records
}

// What every write owes the record before it: the other file, a higher sequence the reader takes, and a floor and key
// version no lower. `lowers`: a recovery order's, the one write that may lower the floor.
fn follows(findings: &mut Findings, what: &str, records: [Option<Record>; 2], write: (usize, Record), lowers: bool) {
    let example = || format!("{records:?} -> {write:?}");
    let next = after(records, write);
    if next[write.0] != Some(write.1) { findings.add(format!("{what}: the record written is refused by the reader"), example); return; }
    if let Some((file, current)) = plan::newest(records) {
        if write.0 != 1 - file { findings.add(format!("{what}: written over the record followed"), example); }
        if write.1.sequence <= current.sequence { findings.add(format!("{what}: not newer than the record followed"), example); }
        if write.1.keys < current.keys { findings.add(format!("{what}: the key file's version lowered"), example); }
        if write.1.floor < current.floor && !lowers { findings.add(format!("{what}: the floor lowered"), example); }
    }
    if plan::newest(next).map(|(file, _)| file) != Some(write.0) { findings.add(format!("{what}: the record written is not the one followed next"), example); }
}

#[test]
fn every_record_written_is_the_one_followed_and_a_trial_ends() {
    run("record writes", |findings| {
        let (mut rng, mut writes, mut trials) = (Rng::of(17), 0, 0);
        for _ in 0..iterations() {
            // As the disk gives them: what the reader refuses is missing.
            let mut read = || if rng.one_in(6) { None } else { Record::parse(&record(&mut rng).encode()) };
            let records = [read(), read()];
            let (running, tries, keys, minimum, version) = (rng.slot(), 1 + rng.below(4) as u8, rng.edge(), rng.edge(), rng.edge());
            let shown = || format!("{records:?}, running {}, tries {tries}, keys {keys}, minimum {minimum}, version {version}", running as char);
            let made = findings.guarded("a record of the updater", shown, || [
                ("confirm", plan::confirm(records, running, keys)), ("spend", plan::spend(records, running)), ("trial_of_other", plan::trial_of_other(records, running, tries)),
                ("recover", plan::recover(records, running, minimum)), ("raise", plan::raise(records, running, minimum, version))]);
            for (what, write) in made.into_iter().flatten() {
                let Some(write) = write else { continue };
                writes += 1;
                follows(findings, what, records, write, what == "recover");
                // Each leaves room for the bootloader's own two writes.
                if write.1.sequence > SEQUENCE_LAST - 2 { findings.add(format!("{what}: no room left for a trial's records"), shown); }
            }
            // The bootloader's boots on these records, none of them confirmed: a slot each time, and within the tries the
            // trial is over.
            let mut now = records;
            for boot in 0..=256 {
                let Some(p) = findings.guarded("plan", || format!("{now:?}"), || slots::plan(now)) else { break };
                if !matches!(p.order[0], b'A' | b'B') || !matches!(p.order[1], 0 | b'A' | b'B') || p.order[0] == p.order[1] { findings.add("plan: not a slot, then none or the other", || format!("{now:?} -> {p:?}")); }
                if (p.floor, p.keys) != (plan::floor(now), plan::keys(now)) { findings.add("plan: another floor or key version than the updater reads", || format!("{now:?} -> {p:?}")); }
                if p.trial != p.write.is_some() { findings.add("plan: a trial without its record, or a record without a trial", || format!("{now:?} -> {p:?}")); }
                let Some(write) = p.write else { break };
                if boot == 256 { findings.add("a trial of more boots than a record's tries", || format!("{records:?}")); }
                (writes, trials) = (writes + 1, trials + 1);
                follows(findings, "plan", now, write, false);
                if let Some(end) = findings.guarded("spent", || format!("{write:?}"), || spent(write)) {
                    follows(findings, "spent", after(now, write), end, false);
                }
                now = after(now, write);
                if boot > 4 { break; } // the count itself: `tries` one lower each time, checked below
            }
        }
        format!("{} pairs of records, {writes} writes, {trials} boots on trial", iterations())
    });
}

#[test]
fn an_unconfirmed_trial_of_any_length_falls_back() {
    // The updater's own trial, from any records it could write one after, boot by boot to its end.
    run("trials", |findings| {
        let (mut rng, mut boots) = (Rng::of(29), 0);
        for _ in 0..iterations() / 20 {
            let mut read = || if rng.one_in(6) { None } else { Record::parse(&record(&mut rng).encode()) };
            let records = [read(), read()];
            let (running, tries) = (rng.slot(), rng.below(256) as u8);
            let Some(write) = plan::trial_of_other(records, running, tries) else { continue };
            let mut now = after(records, write);
            for boot in 0u32.. {
                let p = slots::plan(now);
                boots += 1;
                if boot < tries as u32 {
                    if (p.trial, p.order[0]) == (true, plan::other(running)) { now = after(now, p.write.unwrap()); continue; }
                    // The sequence ran out: the trial may end early, never late.
                }
                if p.trial || p.order[0] != running { findings.add("a trial past its tries does not fall back to the slot before", || format!("{records:?}, running {}, tries {tries}, boot {boot}: {p:?}", running as char)); }
                break;
            }
        }
        format!("{} trials, {boots} boots", iterations() / 20)
    });
}

// Bytes the formats are made of, so that a change often stays near a form the parsers take.
const NEAR: &[u8] = b"0123456789abcdefABF\",:{}[]./+- \n\r\x00\x80\xffTZ";

fn mutate(rng: &mut Rng, input: &[u8], other: &[u8], longest: usize) -> Vec<u8> {
    let mut v = input.to_vec();
    for _ in 0..rng.below(4) {
        let at = rng.below(v.len() + 1);
        let i = at.min(v.len().saturating_sub(1));
        match rng.below(9) {
            0 if !v.is_empty() => v[i] = NEAR[rng.below(NEAR.len())],
            1 if !v.is_empty() => v[i] ^= 1 << rng.below(8),
            2 => v.insert(at, NEAR[rng.below(NEAR.len())]),
            3 => { let end = (at + 1 + rng.below(8)).min(v.len()); v.drain(at..end); }
            4 => { let from = rng.below(v.len() + 1); let to = (from + rng.below(120)).min(v.len()); let part = v[from..to].to_vec(); v.splice(at..at, part); }
            5 => { let from = rng.below(other.len() + 1); let to = (from + rng.below(120)).min(other.len()); let end = (at + rng.below(120)).min(v.len()); v.splice(at..end, other[from..to].iter().copied()); }
            6 if rng.one_in(4) => v.truncate(at),
            // A number made longer, to the edges of its type.
            7 if !v.is_empty() && v[i].is_ascii_digit() => { let n = 1 + rng.below(20); v.splice(i..i, std::iter::repeat(b'9').take(n)); }
            // A line repeated, dropped or moved.
            8 => {
                let mut lines: Vec<Vec<u8>> = v.split_inclusive(|&b| b == b'\n').map(<[u8]>::to_vec).collect();
                if !lines.is_empty() {
                    let (a, b) = (rng.below(lines.len()), rng.below(lines.len()));
                    match rng.below(3) { 0 => { let l = lines[a].clone(); lines.insert(b, l); } 1 => { lines.remove(a); } _ => lines.swap(a, b) }
                }
                v = lines.concat();
            }
            _ => {}
        }
    }
    if rng.one_in(500) { v.resize(longest + rng.below(3), b'\n'); }
    v
}

fn hex(byte: u8, bytes: usize) -> String { format!("{byte:02x}").repeat(bytes) }
fn signatures(n: u8) -> String { (1..=n).map(|i| format!("ed25519 {} {}\n", hex(i, 32), hex(0x40 + i, 64))).collect() }

#[test]
fn a_timestamp_and_an_order_have_one_encoding() {
    let stamp = format!("{{\"channel\":\"stable\",\"digest\":\"{}\",\"expires\":\"2026-12-31T00:00:00Z\",\"version\":7}}\n{}", hex(0xab, 32), signatures(1)).into_bytes();
    let order = format!("{{\"channel\":\"stable\",\"expires\":\"2028-02-29T23:59:59Z\",\"floor\":3,\"sequence\":1,\"version\":5}}\n{}", signatures(2)).into_bytes();
    assert!(parse_timestamp(&stamp).is_ok() && parse_order(&order).is_ok(), "the forms the inputs are made from are taken");
    run("timestamps and orders", |findings| {
        let (mut rng, mut taken) = (Rng::of(31), [0; 2]);
        for _ in 0..iterations() {
            let input = mutate(&mut rng, &stamp, &order, TIMESTAMP_MAX);
            let shown = || String::from_utf8_lossy(&input).into_owned();
            if let Some(Ok((read, signed))) = findings.guarded("parse_timestamp", shown, || parse_timestamp(&input)) {
                taken[0] += 1;
                let mut body = [0u8; TIMESTAMP_MAX];
                let whole = encode_timestamp(&read, &mut body).is_some_and(|n| body[..n] == input[..signed.body]) && timestamp_is(&input, &read, &signed);
                if !whole || read.version == 0 || input.len() > TIMESTAMP_MAX { findings.add("a timestamp taken in a form of another encoding", shown); }
                findings.guarded("expires_unix", shown, || expires_unix(&read.expires));
            }
            let input = mutate(&mut rng, &order, &stamp, ORDER_MAX);
            let shown = || String::from_utf8_lossy(&input).into_owned();
            if let Some(Ok((read, signed))) = findings.guarded("parse_order", shown, || parse_order(&input)) {
                taken[1] += 1;
                let mut body = [0u8; ORDER_MAX];
                let whole = encode_order(&read, &mut body).is_some_and(|n| body[..n] == input[..signed.body]) && order_is(&input, &read, &signed);
                if !whole || read.floor == 0 || read.floor > read.version || read.sequence == 0 || input.len() > ORDER_MAX { findings.add("an order taken in a form of another encoding, or outside its bounds", shown); }
                findings.guarded("expires_unix", shown, || expires_unix(&read.expires));
            }
        }
        format!("{} of each, {taken:?} taken", iterations())
    });
}

#[test]
fn a_manifest_taken_is_its_lines_and_no_path_leaves_the_volume() {
    let paths = ["EFI/BOOT/BOOTX64.EFI", "kernel.elf", "period.txt", "voice/model.bin", "voice.elf"];
    let manifest = format!("MIND-MANIFEST 1\nkey test\nversion 7\n{}", paths.iter().enumerate().map(|(i, p)| format!("file {p} {} {} 0000000{i} {i}\n", i * 4096, hex(i as u8, 32))).collect::<String>()).into_bytes();
    let other = b"MIND-MANIFEST 1\nfile ../../data/link.conf 1 00 00000000 0\nfile /etc/x 1 00 00000000 0\nfile a//b 1 00 0 0\nfile ./a 1 0 0 0\nversion 18446744073709551615\nversion 1\n".to_vec();
    assert!(Manifest::parse(&manifest).is_ok(), "the form the inputs are made from is taken");
    run("manifests", |findings| {
        let (mut rng, mut taken) = (Rng::of(43), 0);
        for _ in 0..iterations() {
            let input = mutate(&mut rng, &manifest, &other, MANIFEST_MAX);
            let shown = || String::from_utf8_lossy(&input).into_owned();
            // Read from the raw text too, by the updater, before its fields are checked.
            findings.guarded("manifest_version", shown, || plan::manifest_version(&input));
            let Some(Ok(read)) = findings.guarded("Manifest::parse", shown, || Manifest::parse(&input)) else { continue };
            taken += 1;
            let mut whole = Rebuild::new(&input);
            for i in 0..read.headers() { whole.line(read.header(i).unwrap_or(b"")); }
            let mut seen: Vec<String> = Vec::new();
            for i in 0..read.files() {
                let Some(file) = read.file(i) else { findings.add("a file line counted and not given", shown); break };
                whole.file(&file);
                let (path, mut line) = (file.path.as_str().to_string(), [0u8; FILE_LINE_MAX]);
                if encode_file(&file, &mut line).is_none() { findings.add("a file line longer than its longest", shown); }
                if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| matches!(part, "" | "." | "..")) || path.contains(['\\', ':']) { findings.add("a path taken that is not a plain relative one", || path.clone()); }
                if seen.contains(&path) { findings.add("a path taken twice", || path.clone()); }
                seen.push(path);
            }
            if !whole.done() { findings.add("a manifest taken that its fields do not make again", shown); }
        }
        format!("{} inputs, {taken} taken", iterations())
    });
}

// A bundle as scripts/release.py writes one: stored entries, the central directory, the end record.
fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    let le = |n: u32| n.to_le_bytes();
    for (name, data) in files {
        let local = out.len() as u32;
        let shared = [&[10, 0, 0, 0, 0, 0, 0, 0, 0x21, 0][..], &le(slots::crc32(data)), &le(data.len() as u32), &le(data.len() as u32), &(name.len() as u16).to_le_bytes(), &[0, 0]].concat();
        out.extend([&b"PK\x03\x04"[..], &shared, name.as_bytes(), data].concat());
        central.extend([&b"PK\x01\x02\x14\x00"[..], &shared, &[0; 10], &le(local), name.as_bytes()].concat());
    }
    let (at, n) = (out.len() as u32, (files.len() as u16).to_le_bytes());
    let end = [&b"PK\x05\x06\0\0\0\0"[..], &n, &n, &le(central.len() as u32), &le(at), &[0, 0]].concat();
    out.extend(central);
    out.extend(end);
    out
}

#[test]
fn a_bundles_entries_lie_inside_it_before_its_directory() {
    let files: [(&str, &[u8]); 5] = [("keys/current", b"{}\n"), ("channels/stable", b"{\"channel\":\"stable\"}\n"), ("releases/7/x86_64/MANIFEST", &[b'm'; 300]), ("blobs/00", &[0; 700]), ("blobs/01", b"one")];
    let valid = zip_of(&files);
    let directory = u32::from_le_bytes(valid[valid.len() - 6..valid.len() - 2].try_into().unwrap()) as usize;
    let read = |data: &[u8]| -> Option<Vec<(String, u64, u64, u64)>> {
        let tail = &data[data.len().saturating_sub(bundle::TAIL_MAX)..];
        let (at, size, count) = bundle::end(tail, data.len() as u64)?;
        let entries = bundle::entries(data.get(at as usize..at as usize + size)?, count, at)?;
        entries.iter().map(|e| {
            let header = data.get(e.local as usize..(e.local as usize + bundle::LOCAL_LEN + e.name.len()).min(data.len()))?;
            Some((e.name.clone(), bundle::start(header, e, at)?, e.size, at))
        }).collect()
    };
    assert_eq!(read(&valid).expect("the form the inputs are made from is taken").iter().map(|(name, start, size, _)| (name.as_str(), &valid[*start as usize..(start + size) as usize])).collect::<Vec<_>>(), files);
    run("bundles", |findings| {
        let (mut rng, mut taken) = (Rng::of(53), 0);
        for _ in 0..iterations() {
            let mut data = valid.clone();
            for _ in 0..1 + rng.below(3) {
                // A field of the headers more often than a file's bytes; a 16- or 32-bit one at an edge.
                let at = if rng.one_in(4) { rng.below(data.len()) } else { (directory + rng.below(valid.len() - directory)).min(data.len() - 1) };
                match rng.below(7) {
                    0 => data[at] ^= 1 << rng.below(8),
                    // The last entry's line made the one before it: a name twice, on the same bytes.
                    6 if data.len() == valid.len() => { let (n, end) = (46 + "blobs/00".len(), valid.len() - 22); data.copy_within(end - 2 * n..end - n, end - n); }
                    1 => { let n = [0u16, 1, 0xFFFE, 0xFFFF][rng.below(4)].to_le_bytes(); if at + 2 <= data.len() { data[at..at + 2].copy_from_slice(&n); } }
                    2 => { let n = [0u32, 1, 0x7FFF_FFFF, 0xFFFF_FFFE, 0xFFFF_FFFF, directory as u32][rng.below(6)].to_le_bytes(); if at + 4 <= data.len() { data[at..at + 4].copy_from_slice(&n); } }
                    3 => { data.insert(at, rng.next() as u8); }
                    4 => { data.truncate(at + 1); }
                    _ => { let end = (at + rng.below(60)).min(data.len()); let part = data[at..end].to_vec(); data.extend(part); }
                }
            }
            let shown = || format!("{} bytes, from the directory: {:02x?}", data.len(), &data[directory.min(data.len())..]);
            let Some(Some(entries)) = findings.guarded("a bundle's reader", shown, || read(&data)) else { continue };
            taken += 1;
            for (name, start, size, at) in &entries {
                if start.checked_add(*size).is_none_or(|end| end > *at || end > data.len() as u64) { findings.add("an entry past the directory or the file", || format!("{name}: {start} + {size}, directory {at}; {}", shown())); }
                if name.starts_with('/') || name.split('/').any(|part| matches!(part, "" | "." | "..")) || name.contains('\\') { findings.add("a name taken that is not a plain relative path", || name.clone()); }
            }
            if (1..entries.len()).any(|i| entries[..i].iter().any(|e| e.0 == entries[i].0)) { findings.add("a name taken twice", shown); }
        }
        format!("{} inputs, {taken} taken", iterations())
    });
}

// A stand-in for Ed25519 that a changed body, key or signature does not pass: two digests over both.
fn signed(key: &[u8; 32], body: &[u8]) -> [u8; 64] {
    let mut out = [0u8; 64];
    out[..32].copy_from_slice(&sha256::digest(&[&key[..], body].concat()));
    out[32..].copy_from_slice(&sha256::digest(&[body, &key[..]].concat()));
    out
}

// Key file `version` with `root` and its threshold, signed by `signers`.
fn key_file(version: u64, root: (&[[u8; 32]], u8), signers: &[[u8; 32]]) -> Vec<u8> {
    let other = keychain::built_in(&[sha256::digest(b"other roles")], 1);
    let mut roles = [other; release::ROLES.len()];
    roles[3] = keychain::built_in(root.0, root.1);
    let mut body = vec![0u8; KEYS_MAX];
    let n = encode_keys(&Keys { version, expires: *b"2027-12-31T00:00:00Z", roles }, &mut body).unwrap();
    body.truncate(n);
    let text = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let lines: String = signers.iter().map(|key| format!("ed25519 {} {}\n", text(key), text(&signed(key, &body)))).collect();
    [body, lines.into_bytes()].concat()
}

#[test]
fn no_directory_makes_a_key_file_that_the_roots_did_not_sign() {
    // Six versions; the root changes at 3 and at 5. Whoever has the disk has all of these, one key of the first root, whose
    // threshold is two, and keys of their own: they put any of these, changed or not, or files they signed with what they
    // have, under any of the names.
    let key = |n: u8| sha256::digest(&[n]);
    let (first, second, third) = ([key(1), key(2)], [key(3), key(4), key(5)], [key(6)]);
    let versions: Vec<Vec<u8>> = vec![
        key_file(1, (&first, 2), &first), key_file(2, (&first, 2), &first), key_file(3, (&second, 2), &[first[0], first[1], second[0], second[2]]),
        key_file(4, (&second, 2), &second), key_file(5, (&third, 1), &[second[0], second[1], third[0]]), key_file(6, (&third, 1), &third)];
    let own = key(66);
    let theirs: Vec<Vec<u8>> = (1..9).flat_map(|v| [key_file(v, (&[own], 1), &[own]), key_file(v, (&[own], 1), &[first[0], own]), key_file(v, (&first, 2), &[first[0], first[0], own])]).collect();
    let genuine: Vec<Keys> = versions.iter().map(|file| parse_keys(file).unwrap().0).collect();
    let built_in: Role = keychain::built_in(&first, 2);
    let check = |files: &BTreeMap<&str, Vec<u8>>, held: u64| {
        let read = |name: &str, buffer: &mut [u8]| { let file = files.get(name).ok_or("file not found")?; let n = file.len().min(buffer.len()); buffer[..n].copy_from_slice(&file[..n]); Ok(file.len()) };
        keychain::check(built_in, held, read, |file| parse_keys(file).ok(), |key, body, signature| signed(key, body) == *signature)
    };
    let whole = BTreeMap::from([("KEYS.1", versions[2].clone()), ("KEYS.2", versions[4].clone()), ("KEYS", versions[5].clone())]);
    assert_eq!(check(&whole, 6).unwrap().keys, genuine[5], "the directory the inputs are made from is taken");
    run("key files", |findings| {
        let (mut rng, mut taken) = (Rng::of(59), [0; 6]);
        for _ in 0..iterations() / 5 {
            let mut files = whole.clone();
            for _ in 0..rng.below(4) {
                let name = ["KEYS", "KEYS.1", "KEYS.2", "KEYS.3"][rng.below(4)];
                let from = if rng.one_in(3) { &theirs[rng.below(theirs.len())] } else { &versions[rng.below(versions.len())] };
                match rng.below(4) {
                    0 => { files.remove(name); }
                    1 | 2 => { files.insert(name, from.clone()); }
                    _ => { let changed = mutate(&mut rng, files.get(name).unwrap_or(from), from, KEYS_MAX); files.insert(name, changed); }
                }
            }
            let held = rng.below(8) as u64;
            let shown = || format!("held {held}: {:?}", files.iter().map(|(name, file)| (*name, String::from_utf8_lossy(&file[file.len().saturating_sub(300)..]).into_owned())).collect::<Vec<_>>());
            let Some(Ok(checked)) = findings.guarded("check", shown, || check(&files, held)) else { continue };
            match genuine.iter().position(|keys| *keys == checked.keys) {
                Some(i) => taken[i] += 1,
                None => findings.add("a key file taken that is none of those signed", shown),
            }
            if checked.keys.version < held { findings.add("a key file taken below the version the boot records name", shown); }
        }
        format!("{} directories, versions taken {taken:?}", iterations() / 5)
    });
}
