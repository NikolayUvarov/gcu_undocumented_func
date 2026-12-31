#![no_std]
#![no_main]
// The updater (351-UPD-0007, idl/update.wit, docs/update/updater.md; MC-9.2–9.4, MC-3.11): turns a published release
// into a staged, verified slot and nothing more. It takes each key file as the next version of the one it trusts, signed
// by that one's root and its own, the first by the root keys built into it, keeps the highest in system/updater and
// refuses a lower one (351-UPD-0026, 351-UPD-0027); it checks a channel's signatures, a slot's kept one included, with the
// release keys of the key file it trusts, a manifest's with the boot key, and every file it stages by size and SHA-256;
// the parser service reads the metadata (MC-11.11). It writes only the slot that did not boot and the boot records
// (vfs_server's update zone) and its key file, and confirms a trial boot on the disk once the kernel's deadline has passed
// without a restart. The Effector gateway may hand
// it a release as a bundle (751-UPD-0032), which it checks as any source. It keeps the running, the last known good and
// a staged release in the block store, pinned by its own owner, and a rollback writes the last known good back into a
// damaged slot from there (351-UPD-0033, kept.rs). Holds: its endpoint, the clock, the boot disk's client badged for the
// update zone and its private directory, the parser, init's client badged for a restart, the log, the flow grant the
// policy gives it, the TLS client and the block store's client badged OWNER_UPDATER.
extern crate alloc;

#[allow(dead_code)]
#[path = "../../bootloader/src/slots.rs"]
mod slots;
// The bootloader's check of a slot's key files, which the updater makes of a slot it writes (351-UPD-0029).
#[path = "../../bootloader/src/keychain.rs"]
mod keychain;
mod plan;
mod source;
mod bundle;
mod kept;
mod rights;
mod store;
mod keys { include!(concat!(env!("OUT_DIR"), "/keys.rs")); }

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ed25519_dalek::{Signature, VerifyingKey};
use mind::abi::*;
use mind::fs::{Dir, File, MODE_CREATE, MODE_WRITE};
use mind::idl::update::{self as api, Error, Metadata, Offer, Plan, State};
use mind::idl::codec::{List, Text};
use mind::idl::{init, wire};
use mind::ipc::Endpoint;
use mind::parse::{read_channel, read_keys, read_manifest, read_order, read_timestamp, Refused, Session};
use mind::release::{self, Channel, Keys, Order, Step, Timestamp, CHANNEL_MAX, KEYS_MAX, MANIFEST_MAX, ORDER_MAX, TIMESTAMP_MAX};
use mind::zip; // the names a bundle may hold (bundle.rs)
use mind::{cid, dag, tree}; // kept.rs names them as crate::cid, crate::dag and crate::tree, as the host tests build it
use cid::Cid;
use dag::{Builder, CHUNK};
use slots::{Record, RECORD};
use plan::Kind;
use source::{as_listed, copy, opened, read_at, sha256, waited, write_at, Bundle, Source};
use store::Store;

#[cfg(target_arch = "x86_64")]
const ARCH: &str = "x86_64";
#[cfg(target_arch = "aarch64")]
const ARCH: &str = "aarch64";
// The loader as a manifest lists it for this processor; a slot carries its copy (351-UPD-0010).
#[cfg(target_arch = "x86_64")]
const LOADER: &str = "EFI/BOOT/BOOTX64.EFI";
#[cfg(target_arch = "aarch64")]
const LOADER: &str = "EFI/BOOT/BOOTAA64.EFI";
const CONFIG: &str = "update.txt";
// The cable's directory, which link writes as rel/ (801-LNK-0044): a source always, whatever update.txt says (801-UPD-0039).
const CABLE: &str = "data/link/rel";
const STORE_MS: usize = 10_000; // a block store that did not answer is asked again after this (801-UPD-0065)
const CABLE_MS: usize = 20_000; // how often its channel's timestamp is looked at
const RECORDS: [&str; 2] = ["MIND/BOOT0", "MIND/BOOT1"];
// The last trial init refused, and why (801-UPD-0037): in the updater's own directory, which every slot's updater reads.
const REFUSED: &str = "system/updater/refused";
const REFUSED_MAX: usize = 512;
// The newer record whose fallback this slot took (801-UPD-0046): a later boot with it does not ask again.
const FELL_BACK: &str = "system/updater/fell-back";
const WATCHDOG_WHY: &str = "THE PLATFORM'S WATCHDOG RESTARTED THE TRIAL: IT STOPPED ANSWERING";
// How long a fallback's start waits for init to say how the trial before it ended (801-UPD-0044): init answers once it
// started the boot services.
const FAULT_WAIT_MS: usize = 120_000;
const PARSE: Endpoint = Endpoint(SLOT_PARSE);
const ASK_MS: usize = 1000; // while a trial waits, init is asked this often how the boot went (init.wit 1.4, 351-UPD-0021)
const TRIES_MAX: u8 = 9;
const RETRY_MS: usize = 30_000; // an automatic run the source did not answer is tried again after this
const HELD_MS: usize = 61_000; // the store gives no block's room back for a minute after its start (its leases, 351-UPD-0072)
const RECEIVED: usize = 9; // the buffer of an install call (update.wit 1.3) lands here
// A bundle the gateway hands over lies in the other slot's INSTALL directory, which neither the bootloader nor a fetch
// reads, until it is staged or dropped (751-UPD-0032).
const INSTALL: &str = "INSTALL";
const BUNDLE_MAX: u64 = 256 << 20;
// The blobs of kept releases read at most, to find those a release shares with them (351-UPD-0033).
const BLOBS_MAX: u64 = 4096;
// The key file it trusts (351-UPD-0027), in its private directory: written whole beside it, then put in its place, and
// read back from either.
const TRUSTED_DIR: &str = "system/updater";
const TRUSTED: &str = "system/updater/keys";
const TRUSTED_NEW: &str = "system/updater/keys.new";
// The highest timestamp version it took for its channel (351-UPD-0028): `<channel> <version>`, kept the same way.
const STAMP: &str = "system/updater/timestamp";
const STAMP_NEW: &str = "system/updater/timestamp.new";
// Every recovery order applied (351-UPD-0030): a line `<channel> <sequence> <version> <floor> <its SHA-256>` each.
const ORDERS: &str = "system/updater/recovery";
const ORDERS_NEW: &str = "system/updater/recovery.new";
const ORDERS_MAX: usize = 16384;
// The key files taken that changed the root (351-UPD-0029), `roots/<version>`: a slot carries those below its own key
// file as KEYS.1, KEYS.2, …, so that the bootloader follows its root from the one built in.
const ROOTS: &str = "system/updater/roots";

// About 110 KiB: kept here rather than on the stack; only `builder` takes it, and no call of it is reentrant.
static mut BUILDER: Builder = Builder::new();
fn builder() -> &'static mut Builder { unsafe { &mut *core::ptr::addr_of_mut!(BUILDER) } }

fn chunk() -> alloc::boxed::Box<[u8; CHUNK]> { alloc::vec![0u8; CHUNK].into_boxed_slice().try_into().unwrap() }

/// What the updater does by itself, from update.txt.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Automatic { None, Check, Fetch, Apply }

struct Config { source: Option<Source>, channel: String, automatic: Automatic, every_ms: usize, tries: u8 }

// update.txt: `source URL-OR-DIRECTORY`, `pin HEX`, `channel NAME`, `automatic none|check|fetch|apply`, `every SECONDS`,
// `tries N`; `#` starts a comment. A line it does not know is logged and left out.
fn config() -> Config {
    let mut config = Config { source: None, channel: String::from("stable"), automatic: Automatic::None, every_ms: 0, tries: 3 };
    let Ok(file) = File::open(CONFIG) else { mind::println!("[UPDATER] NO {}: IT ACTS BY ITSELF ONLY ON THE CABLE'S {}", CONFIG, CABLE); return config };
    let mut text = alloc::vec![0u8; file.size().min(4096)];
    if file.read_at(0, &mut text).is_err() { return config; }
    let (mut url, mut pin) = (None, None);
    for line in String::from_utf8_lossy(&text).lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut words = line.split_whitespace();
        let (Some(key), Some(value), None) = (words.next(), words.next(), words.next()) else {
            if !line.is_empty() { mind::println!("[UPDATER] {}: LINE LEFT OUT: {}", CONFIG, line); }
            continue;
        };
        let known = match key {
            "source" => { url = Some(String::from(value)); true }
            "pin" => match hex::<32>(value.as_bytes()) { Some(key) => { pin = Some(key); true } None => false },
            "channel" => { config.channel = String::from(value); release::Text::<{ release::NAME_MAX }>::new(value.as_bytes()).is_some() }
            "automatic" => match value { "none" => { config.automatic = Automatic::None; true } "check" => { config.automatic = Automatic::Check; true }
                                         "fetch" => { config.automatic = Automatic::Fetch; true } "apply" => { config.automatic = Automatic::Apply; true } _ => false },
            "every" => value.parse::<usize>().map(|seconds| config.every_ms = seconds.saturating_mul(1000)).is_ok(),
            "tries" => value.parse::<u8>().ok().filter(|t| (1..=TRIES_MAX).contains(t)).map(|t| config.tries = t).is_some(),
            _ => false,
        };
        if !known { mind::println!("[UPDATER] {}: LINE LEFT OUT: {}", CONFIG, line); }
    }
    config.source = url.map(|url| if url.starts_with("https://") { Source::Https { base: url, pin } } else { Source::Directory(url) });
    if pin.is_some() && !matches!(config.source, Some(Source::Https { .. })) { mind::println!("[UPDATER] {}: A PIN IS FOR AN https:// SOURCE", CONFIG); }
    config
}

fn hex<const N: usize>(text: &[u8]) -> Option<[u8; N]> {
    if text.len() != 2 * N { return None; }
    let digit = |c: u8| (c as char).to_digit(16);
    let mut out = [0u8; N];
    for (i, pair) in text.chunks_exact(2).enumerate() { out[i] = (digit(pair[0])? * 16 + digit(pair[1])?) as u8; }
    Some(out)
}

/// The first `max` bytes of `text`, cut at a character's edge (the state's failure, update.wit 2.0).
fn head(text: &str, max: usize) -> &str { let mut end = text.len().min(max); while !text.is_char_boundary(end) { end -= 1; } &text[..end] }

fn short(digest: &[u8; 32]) -> String { digest[..8].iter().map(|b| format!("{:02x}", b)).collect() }

fn verified(key: &[u8; 32], message: &[u8], signature: &[u8]) -> bool {
    let (Ok(key), Ok(signature)) = (VerifyingKey::from_bytes(key), <[u8; 64]>::try_from(signature)) else { return false };
    key.verify_strict(message, &Signature::from_bytes(&signature)).is_ok()
}

/// Whether a boot key of `keys` signed `manifest` (351-UPD-0029): its boot role's, which asks for the one signature a
/// manifest carries.
fn boot_signed(keys: &Keys, manifest: &[u8], signature: &[u8]) -> bool {
    keys.role("boot").is_some_and(|boot| boot.threshold == 1 && boot.keys().iter().any(|key| verified(key, manifest, signature)))
}

/// The key files taken that changed the root, below version `below`, in order: those a slot carries before its own.
fn kept_roots(below: u64) -> Vec<Vec<u8>> {
    let mut versions = Vec::new();
    let _ = mind::fs::list(ROOTS, |entry| if let Ok(v) = entry.name_str().parse::<u64>() { if !entry.is_dir && v < below { versions.push(v); } });
    versions.sort_unstable();
    versions.iter().filter_map(|v| {
        let file = File::open(&format!("{}/{}", ROOTS, v)).ok().filter(|f| f.size() <= KEYS_MAX)?;
        let mut data = alloc::vec![0u8; file.size()];
        (file.read_at(0, &mut data) == Ok(data.len())).then_some(data)
    }).collect()
}

/// Key file `file` of `version`, which changed the root, kept for the slots it writes.
fn keep_root(version: u64, file: &[u8]) -> Result<(), mind::fs::Error> {
    match mind::fs::mkdir(TRUSTED_DIR) { Ok(()) | Err(mind::fs::Error::Exists) => {} Err(e) => return Err(e) }
    match mind::fs::mkdir(ROOTS) { Ok(()) | Err(mind::fs::Error::Exists) => {} Err(e) => return Err(e) }
    put_kept(&format!("{}/{}", ROOTS, version), &format!("{}/{}.new", ROOTS, version), file)
}

/// A slot's key files checked as the bootloader checks them (keychain.rs): under the root keys built in, its key file
/// not below `held`, the records' version. Its key file, or why not.
fn slot_keys(slot: &str, held: u64, parser: Endpoint) -> Result<Keys, keychain::Refusal> {
    let root = keychain::built_in(&keys::ROOT_KEYS, keys::ROOT_THRESHOLD);
    let read = |name: &str, buffer: &mut [u8]| -> Result<usize, &'static str> {
        let file = File::open(&format!("MIND/{}/{}", slot, name)).map_err(|_| "file not found")?;
        if file.size() >= buffer.len() { return Err("file larger than its buffer"); }
        if file.read_at(0, &mut buffer[..file.size()]) != Ok(file.size()) { return Err("read error"); }
        Ok(file.size())
    };
    keychain::check(root, held, read, |file| read_keys(parser, file).ok(), verify).map(|checked| checked.keys)
}

fn refused(why: Refused) -> Error { match why { Refused::Service => Error::NoParser, Refused::Malformed | Refused::Lied => Error::Malformed } }

/// A parser of the check's own, which the loader starts as a helper holding nothing but its endpoint, and which ends
/// when the check does (109-NET-0010). Only with a loader client in SLOT_LOADER (`init`'s, 109-KRN-0117); the shared
/// service without one, or where the loader starts none (logged with the reason).
fn parser() -> Session {
    if mind::dev::cap_info(SLOT_LOADER).0 != CAP_KIND_ENDPOINT { return Session::shared(PARSE); }
    Session::own(Endpoint::LOADER).unwrap_or_else(|why| { mind::println!("[UPDATER] PARSER: THE SHARED SERVICE ({:?})", why); Session::shared(PARSE) })
}

fn verify(key: &[u8; 32], body: &[u8], signature: &[u8; 64]) -> bool { verified(key, body, signature) }

/// A channel file whose fields `parser` read and which at least the threshold of the release keys `keys` names signed:
/// each key counted once, a line of any other key passed over (351-UPD-0026), so a key `keys` no longer names counts for
/// nothing (351-UPD-0027).
fn channel_of(file: &[u8], keys: &Keys, parser: Endpoint) -> Result<Channel, Error> {
    let (channel, signed) = read_channel(parser, file).map_err(refused)?;
    let role = keys.role("release").ok_or(Error::Signature)?;
    if !release::signed_by(role.keys(), role.threshold, &file[..signed.body], &signed, &verify) { return Err(Error::Signature); }
    Ok(channel)
}

/// The key file kept in system/updater (351-UPD-0027): of `keys` and `keys.new`, the highest version that its own root's
/// threshold signed, with its bytes and path; None without one.
fn kept_keys(parser: Endpoint) -> Option<(Keys, Vec<u8>, &'static str)> {
    [TRUSTED, TRUSTED_NEW].into_iter().filter_map(|path| {
        let file = File::open(path).ok().filter(|f| f.size() <= KEYS_MAX)?;
        let mut data = alloc::vec![0u8; file.size()];
        if file.read_at(0, &mut data) != Ok(data.len()) { return None; }
        let (keys, signed) = read_keys(parser, &data).ok()?;
        let root = keys.root();
        release::signed_by(root.keys(), root.threshold, &data[..signed.body], &signed, &verify).then_some((keys, data, path))
    }).max_by_key(|(keys, _, _)| keys.version)
}

/// `data` kept in system/updater as `path`: written whole as `new` beside it, then put in its place.
fn put_kept(path: &str, new: &str, data: &[u8]) -> Result<(), mind::fs::Error> {
    match mind::fs::mkdir(TRUSTED_DIR) { Ok(()) | Err(mind::fs::Error::Exists) => {} Err(e) => return Err(e) }
    let mut file = File::create(new)?;
    if file.write_at(0, data)? != data.len() { return Err(mind::fs::Error::Io); }
    file.flush()?;
    drop(file);
    match mind::fs::remove(path) { Ok(()) | Err(mind::fs::Error::NotFound) => {} Err(e) => return Err(e) }
    mind::fs::rename(new, path)
}

/// Key file `file` kept as the one trusted.
fn keep_keys(file: &[u8]) -> Result<(), mind::fs::Error> { put_kept(TRUSTED, TRUSTED_NEW, file) }

/// The account of the recovery orders applied (351-UPD-0030), as kept: `recovery`, else `recovery.new`.
fn kept_orders() -> String {
    [ORDERS, ORDERS_NEW].into_iter().find_map(|path| {
        let file = File::open(path).ok().filter(|f| f.size() <= ORDERS_MAX)?;
        let mut data = alloc::vec![0u8; file.size()];
        (file.read_at(0, &mut data) == Ok(data.len())).then(|| String::from_utf8(data).ok()).flatten()
    }).unwrap_or_default()
}

/// The highest sequence of a recovery order applied for channel `channel`, in the account `text`; 0 with none.
fn order_applied(text: &str, channel: &str) -> u64 {
    text.lines().filter_map(|line| {
        let mut words = line.split(' ');
        (words.next()? == channel).then(|| words.next()?.parse::<u64>().ok()).flatten()
    }).max().unwrap_or(0)
}

/// The highest timestamp version kept for channel `channel` (351-UPD-0028): of `timestamp` and `timestamp.new`, 0 without one.
fn kept_stamp(channel: &str) -> u64 {
    [STAMP, STAMP_NEW].into_iter().filter_map(|path| {
        let file = File::open(path).ok().filter(|f| f.size() <= 64)?;
        let mut data = alloc::vec![0u8; file.size()];
        if file.read_at(0, &mut data) != Ok(data.len()) { return None; }
        let text = core::str::from_utf8(&data).ok()?;
        let (name, version) = text.strip_suffix('\n')?.split_once(' ')?;
        (name == channel).then(|| version.parse::<u64>().ok()).flatten()
    }).max().unwrap_or(0)
}

/// The files of a manifest a slot holds, by name, size and SHA-256: the kernel, the services the bootloader loads, its
/// loader (351-UPD-0010) and the applications, which go with them (351-UPD-0023). The licences and data stay at the root.
fn slot_files(text: &[u8], parser: Endpoint) -> Result<Vec<release::File>, Error> {
    let mut files = Vec::new();
    read_manifest(parser, text, |file| files.push(*file)).map_err(refused)?;
    files.retain(|f| kind(f.path.as_str()) != Kind::Shared);
    // The bootloader loads neither a slot without these.
    if !["kernel.elf", "init.elf"].iter().all(|name| files.iter().any(|f| f.path.as_str() == *name)) { return Err(Error::Malformed); }
    Ok(files)
}

fn kind(path: &str) -> Kind { plan::kind(path, &BOOT_FILES, LOADER) }

fn slot_name(slot: u8) -> &'static str { if slot == b'A' { "A" } else { "B" } }

// A trial's refusal kept in system/updater/refused (801-UPD-0037): its first line and its reason.
fn refusal() -> Option<(String, String)> {
    let file = File::open(REFUSED).ok()?;
    let mut data = [0u8; REFUSED_MAX];
    let n = file.read_at(0, &mut data).unwrap_or(0).min(file.size());
    let text = core::str::from_utf8(&data[..n]).unwrap_or("");
    Some((String::from(text.lines().next().unwrap_or("")), String::from(text.lines().find_map(|l| l.strip_prefix("why ")).unwrap_or(""))))
}

// The version a trial refused, from that first line (801-UPD-0055); 0 when none or not a number.
fn refused_version() -> u64 {
    refusal().and_then(|(what, _)| what.strip_prefix("refused version ")?.split(' ').next()?.parse().ok()).unwrap_or(0)
}

// A trial's refusal for the slot before to report (801-UPD-0037): the refused version, its slot and the fallback, why,
// and the trial's log; whether it was written.
fn keep_refusal(version: &str, slot: u8, fallback: u8, why: &str, log: &str) -> bool {
    let text = format!("refused version {} in slot {}, falling back to slot {}\nwhy {}\nlog {}\n", version, slot_name(slot), slot_name(fallback), why, log);
    let made = matches!(mind::fs::mkdir(TRUSTED_DIR), Ok(()) | Err(mind::fs::Error::Exists));
    made && File::create(REFUSED).is_ok_and(|mut file| file.write_at(0, &text.as_bytes()[..text.len().min(REFUSED_MAX)]).is_ok())
}

/// The sequence of the newer record whose fallback was taken, from `FELL_BACK`.
fn fell_back_taken() -> Option<u64> {
    let file = File::open(FELL_BACK).ok().filter(|f| f.size() <= 64)?;
    let mut data = [0u8; 64];
    let n = file.read_at(0, &mut data).ok()?.min(file.size());
    core::str::from_utf8(&data[..n]).ok()?.strip_prefix("record ")?.trim_end().parse().ok()
}

fn keep_fell_back(sequence: u64) -> bool {
    let text = format!("record {}\n", sequence);
    let made = matches!(mind::fs::mkdir(TRUSTED_DIR), Ok(()) | Err(mind::fs::Error::Exists));
    made && File::create(FELL_BACK).is_ok_and(|mut file| file.write_at(0, text.as_bytes()).is_ok())
}

struct Updater {
    config: Config,
    /// The running slot (`A`, `B`, or 0 booted from the root), whether it booted on trial, its manifest's digest.
    slot: u8, trial: bool, manifest: [u8; 32],
    /// The running version (0: not known), the version staged in the other slot (0: none), the minimum last seen.
    running: u64, staged: u64, minimum: u64,
    /// The channel it holds (351-UPD-0025): the last one read from the source, else the running slot's; and which.
    held: Option<(Channel, Held)>,
    failure: String,
    /// The bundle the gateway is handing over, and the last handle given.
    install: Option<Install>, handles: u32,
    /// The block store, where it keeps releases (351-UPD-0033): None without one that outlives a reset.
    store: Option<Store>,
    /// The key file it trusts and its bytes (351-UPD-0027): the highest version it took; None before the first.
    trusted: Option<(Keys, Vec<u8>)>,
    /// The highest timestamp version it took for its channel (351-UPD-0028): a lower one is refused.
    stamp_seen: u64,
    /// The highest recovery order applied for its channel (351-UPD-0030), and the last one refused, said once.
    order_seen: u64, order_refused: Option<(u64, String)>,
    /// The SHA-256 of the cable's timestamp last looked at (801-UPD-0039): a release is taken again only once it changes.
    cable_seen: [u8; 32],
    /// The refused version a check by itself last left alone, said once (801-UPD-0055).
    refused_said: u64,
    /// The last apply a person asked for and got refused, since the release reads another store layout: its version and
    /// when (310-UPD-0066), and what `update` says about it while a second request counts.
    layout_asked: Option<(u64, usize)>,
    layout_why: String,
    /// When a block store that did not answer is asked again, and whether the log said that it did not (801-UPD-0065).
    store_at: Option<usize>,
    store_said: bool,
    /// Whether the running release found no room in the store beside an older one (351-UPD-0072).
    crowded: bool,
    /// When the store answered first.
    store_since: usize,
}

/// Where the channel the updater holds came from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held { Source, Bundle, Slot(u8) }

/// A bundle begun (`install-begin`): its size and SHA-256 as the gateway named them, the gateway's command, its file
/// in the staging and the bytes written so far.
struct Install { handle: u32, size: u64, sha256: [u8; 32], command: String, file: File, written: u64 }

/// Whether a channel's expiry has passed, or the clock cannot be read (MC-9.4).
fn expired(channel: &Channel) -> bool { plan::expired(release::expires_unix(&channel.expires), mind::rtc::unix_time()) }
fn keys_expired(keys: &Keys) -> bool { plan::expired(release::expires_unix(&keys.expires), mind::rtc::unix_time()) }

// A small file of a slot, at most `limit` bytes.
fn slot_file(slot: &str, name: &str, limit: usize) -> Option<Vec<u8>> {
    let file = File::open(&format!("MIND/{}/{}", slot, name)).ok().filter(|f| f.size() <= limit)?;
    let mut data = alloc::vec![0u8; file.size()];
    (file.read_at(0, &mut data) == Ok(data.len())).then_some(data)
}

impl Updater {
    /// Both boot records, none where a file holds no record of this format. A file that cannot be read is an error: taken
    /// for an empty one, the next record would go over it, and it may be the confirmed one (100005-UPD-0070). `patient`: a
    /// silent drive is waited for.
    fn records_read(&self, patient: bool) -> Result<[Option<Record>; 2], Error> {
        let mut records = [None; 2];
        for (record, path) in records.iter_mut().zip(RECORDS) {
            let read = || match File::open(path) {
                Ok(file) => {
                    let mut data = [0u8; RECORD];
                    file.read_at(0, &mut data).map(|n| (n == RECORD && file.size() == RECORD).then(|| Record::parse(&data)).flatten())
                }
                Err(mind::fs::Error::NotFound) => Ok(None),
                Err(e) => Err(e),
            };
            *record = if patient { waited(path, "READING THE RECORD", read)? } else { read().map_err(|_| Error::Write)? };
        }
        Ok(records)
    }

    /// The records for the state alone; nothing is written or allowed by them.
    fn records(&self) -> [Option<Record>; 2] { self.records_read(false).unwrap_or_default() }

    // Records of another format are not read (351-UPD-0024): said once at start; the next write replaces one.
    fn say_other_formats(&self) {
        for path in RECORDS {
            let Ok(file) = File::open(path) else { continue };
            let mut data = [0u8; RECORD];
            if file.size() != RECORD || file.read_at(0, &mut data) != Ok(RECORD) { continue; }
            if let Some(format) = Record::other_format(&data) { mind::println!("[UPDATER] RECORD {} OF FORMAT {}, NOT READ: WRITE THE DISK AGAIN", path, format); }
        }
    }

    // A record written whole into its file, in place, and read back.
    fn write_record(&self, (file, record): (usize, Record), patient: bool) -> Result<(), Error> {
        let data = record.encode();
        let path = RECORDS[file];
        let write = || match File::open_mode(path, MODE_WRITE)?.write_at(0, &data) { Ok(RECORD) => Ok(()), Ok(_) => Err(mind::fs::Error::Invalid), Err(e) => Err(e) };
        let read = || { let mut back = [0u8; RECORD]; File::open(path)?.read_at(0, &mut back).map(|n| (n == RECORD).then_some(back)) };
        // A silent drive is waited for (100005-UPD-0070), but not for a confirmation, which the main loop asks for again.
        let back = if patient { waited(path, "WRITING THE RECORD", write)?; waited(path, "READING THE RECORD", read)? }
            else { write().and_then(|()| read()).map_err(|_| Error::Write)? };
        if back.and_then(|back| Record::parse(&back)) != Some(record) { return Err(Error::Write); }
        mind::println!("[UPDATER] RECORD {} SEQUENCE {}: SLOT {}, FALLBACK {}, {} TRIES, {}, FLOOR {}, KEY FILE {}", RECORDS[file], record.sequence, record.slot as char,
            if record.fallback == 0 { '-' } else { record.fallback as char }, record.tries, if record.confirmed { "CONFIRMED" } else { "NOT CONFIRMED" }, record.floor, record.keys);
        Ok(())
    }

    fn other(&self) -> &'static str { slot_name(plan::other(self.slot)) }

    /// The version of the key file it trusts (0: none) and the root that signs the next: that file's root role, else
    /// the root keys built in.
    fn root(&self) -> (u64, &[[u8; 32]], u8) {
        match &self.trusted { Some((k, _)) => (k.version, k.root().keys(), k.root().threshold), None => (0, &keys::ROOT_KEYS, keys::ROOT_THRESHOLD) }
    }

    /// Key file `file`, from `from`, taken as the one it trusts when it is the next version of the one trusted, signed by
    /// that one's root and its own (`release::step`, 351-UPD-0027), and kept in system/updater; the same one again is
    /// taken as it is. Otherwise refused, and said in the log unless `quiet`: a lower version brings revoked keys back.
    fn take(&mut self, file: &[u8], from: &str, quiet: bool, parser: Endpoint) -> Result<Keys, Error> {
        let (next, signed) = read_keys(parser, file).map_err(refused)?;
        let (held, keys, threshold) = self.root();
        let (refusal, error) = match release::step(held, keys, threshold, &next, &file[..signed.body], &signed, verify) {
            Step::Next => (None, Error::Signature),
            Step::Same if self.trusted.as_ref().is_some_and(|(k, _)| *k == next) => return Ok(next),
            Step::Same => (Some(String::from("ANOTHER FILE OF THE VERSION TAKEN BEFORE")), Error::Signature),
            Step::Lower => (Some(format!("BELOW VERSION {}, TAKEN BEFORE: IT WOULD BRING REVOKED KEYS BACK", held)), Error::Older),
            Step::Skips => (Some(format!("NOT THE NEXT OF VERSION {}", held)), Error::Missing),
            Step::Unsigned if !release::signed_by(keys, threshold, &file[..signed.body], &signed, &verify) =>
                (Some(if held == 0 { format!("FEWER THAN {} OF THE ROOT KEYS SIGNED IT", threshold) } else { format!("FEWER THAN {} OF VERSION {}'S ROOT KEYS SIGNED IT", threshold, held) }), Error::Signature),
            Step::Unsigned => (Some(format!("FEWER THAN {} OF ITS OWN ROOT KEYS SIGNED IT", next.root().threshold)), Error::Signature),
        };
        if let Some(why) = refusal {
            if !quiet { mind::println!("[UPDATER] KEY FILE VERSION {} REFUSED ({}): {}", next.version, from, why); }
            return Err(error);
        }
        // A file that changes the root, the one built in or the one before, is kept for the slots (351-UPD-0029).
        let before = self.trusted.as_ref().map_or(keychain::built_in(&keys::ROOT_KEYS, keys::ROOT_THRESHOLD), |(k, _)| *k.root());
        let rotated = before != *next.root();
        self.trusted = Some((next, Vec::from(file)));
        let kept = match keep_keys(file) { Ok(()) => format!("KEPT IN {}", TRUSTED), Err(e) => format!("NOT KEPT ({:?}): HELD UNTIL THE UPDATER ENDS", e) };
        let root = match rotated.then(|| keep_root(next.version, file)) {
            None => String::new(),
            Some(Ok(())) => format!(" AND {}", ROOTS),
            Some(Err(e)) => format!("; NOT IN {} ({:?}): A SLOT WRITTEN UNDER IT IS NOT BOOTED", ROOTS, e),
        };
        mind::println!("[UPDATER] KEY FILE VERSION {} TAKEN ({}){}, {}{}", next.version, from, if rotated { ", THE ROOT ROTATED" } else { "" }, kept, root);
        Ok(next)
    }

    /// The key file it trusts at start (351-UPD-0027): the one kept in system/updater, put in its place if a restart cut
    /// its write; then a slot's key file, the running one's first, when it is the next version (an image as written
    /// holds version 1 there).
    fn trust_kept(&mut self, parser: Endpoint) {
        match kept_keys(parser) {
            Some((keys, file, path)) => {
                mind::println!("[UPDATER] KEY FILE VERSION {} FROM {}, TAKEN BEFORE", keys.version, path);
                if path == TRUSTED_NEW { let _ = keep_keys(&file); }
                self.trusted = Some((keys, file));
            }
            None => mind::println!("[UPDATER] NO KEY FILE KEPT IN {}: THE ROOT KEYS BUILT IN SIGN THE FIRST", TRUSTED_DIR),
        }
        if self.slot == 0 { return; }
        for slot in [slot_name(self.slot), self.other()] {
            if let Some(file) = slot_file(slot, "KEYS", KEYS_MAX) { let _ = self.take(&file, &format!("SLOT {}", slot), true, parser); }
        }
    }

    /// Timestamp file `file` of the channel update.txt names (351-UPD-0028), if the timestamp keys of `keys` signed it to
    /// their threshold, its version is not below the one seen before and it has not expired; refused and said otherwise.
    fn timestamp_of(&self, file: &[u8], keys: &Keys, parser: Endpoint) -> Result<Timestamp, Error> {
        let (stamp, signed) = read_timestamp(parser, file).map_err(refused)?;
        let role = keys.role("timestamp").ok_or(Error::Signature)?;
        let refusal = if !release::signed_by(role.keys(), role.threshold, &file[..signed.body], &signed, &verify) {
            Some((format!("FEWER THAN {} OF THE TIMESTAMP KEYS OF KEY FILE VERSION {} SIGNED IT", role.threshold, keys.version), Error::Signature))
        } else if stamp.channel.as_str() != self.config.channel {
            Some((format!("IT IS CHANNEL {}'S", stamp.channel.as_str()), Error::Malformed))
        } else if stamp.version < self.stamp_seen {
            Some((format!("BELOW VERSION {}, TAKEN BEFORE", self.stamp_seen), Error::Older))
        } else if plan::expired(release::expires_unix(&stamp.expires), mind::rtc::unix_time()) {
            Some((format!("EXPIRED AT {}, OR THE CLOCK CANNOT BE READ", core::str::from_utf8(&stamp.expires).unwrap_or("")), Error::Expired))
        } else {
            None
        };
        if let Some((why, error)) = refusal {
            mind::println!("[UPDATER] TIMESTAMP VERSION {} REFUSED: {}", stamp.version, why);
            return Err(error);
        }
        Ok(stamp)
    }

    /// The recovery order `source` holds for the channel, `recovery/<channel>` (351-UPD-0030): applied when the recovery
    /// keys of `keys` signed it to their threshold, it is this channel's, its sequence is above the last one applied, it
    /// has not expired, the running slot is not on trial, and the other slot holds its version, checked as the
    /// bootloader will check it. Then it is kept in the account first, the floor lowered to its own and that slot booted
    /// on trial through init's restart. A refusal is said once and the check goes on; without an order, nothing.
    fn recovery(&mut self, source: &Source, keys: &Keys, parser: &mut Session) -> Result<(), Error> {
        let file = match source.small(&format!("recovery/{}", self.config.channel), ORDER_MAX, parser) {
            Ok(file) => file, Err(Error::Missing) => return Ok(()), Err(error) => return Err(error),
        };
        let (order, signed) = read_order(parser.endpoint(), &file).map_err(refused)?;
        let role = keys.role("recovery").ok_or(Error::Signature)?;
        let expires = core::str::from_utf8(&order.expires).unwrap_or("");
        let refusal = if !release::signed_by(role.keys(), role.threshold, &file[..signed.body], &signed, &verify) {
            Some(format!("FEWER THAN {} OF THE RECOVERY KEYS OF KEY FILE VERSION {} SIGNED IT", role.threshold, keys.version))
        } else if order.channel.as_str() != self.config.channel {
            Some(format!("IT IS CHANNEL {}'S", order.channel.as_str()))
        } else if order.sequence <= self.order_seen {
            Some(format!("NOT ABOVE ORDER {}, APPLIED BEFORE", self.order_seen))
        } else if plan::expired(release::expires_unix(&order.expires), mind::rtc::unix_time()) {
            Some(format!("EXPIRED AT {}, OR THE CLOCK CANNOT BE READ", expires))
        } else if self.may_stage().is_err() {
            Some(String::from("THE RUNNING SLOT IS ON TRIAL, OR NO SLOT RUNS"))
        } else {
            match self.verify_other() {
                Ok(channel) if channel.version == order.version => None,
                Ok(channel) => Some(format!("SLOT {} HOLDS VERSION {}, NOT {}", self.other(), channel.version, order.version)),
                Err(error) => Some(format!("SLOT {} IS NOT AS ITS MANIFEST LISTS IT ({:?})", self.other(), error)),
            }
        };
        if let Some(why) = refusal {
            if self.order_refused.as_ref() != Some(&(order.sequence, why.clone())) {
                mind::println!("[UPDATER] RECOVERY ORDER {} REFUSED: {}", order.sequence, why);
                self.order_refused = Some((order.sequence, why));
            }
            return Ok(());
        }
        let records = self.records_read(true)?;
        let write = plan::recover(records, self.slot, order.floor).ok_or(Error::Write)?;
        // The account first: an order a restart cuts is applied once, never again.
        self.keep_order(&order, &file)?;
        let floor = plan::floor(records);
        mind::println!("[UPDATER] RECOVERY ORDER {} OF CHANNEL {} APPLIED: VERSION {} IN SLOT {} ON TRIAL, THE FLOOR {} LOWERED TO {}; SIGNED BY THE RECOVERY KEYS OF KEY FILE VERSION {}, EXPIRES {}",
                       order.sequence, order.channel.as_str(), order.version, self.other(), floor, order.floor, keys.version, expires);
        self.write_record(write, true)?;
        self.restart()
    }

    /// The account of recovery orders with `order` added, kept in system/updater before the order acts.
    fn keep_order(&mut self, order: &Order, file: &[u8]) -> Result<(), Error> {
        let mut text = kept_orders();
        let digest: String = mind::sha256::digest(file).iter().map(|b| format!("{:02x}", b)).collect();
        text.push_str(&format!("{} {} {} {} {}\n", order.channel.as_str(), order.sequence, order.version, order.floor, digest));
        if text.len() > ORDERS_MAX { return Err(Error::Write); }
        put_kept(ORDERS, ORDERS_NEW, text.as_bytes()).map_err(|e| { mind::println!("[UPDATER] RECOVERY ORDER {} NOT KEPT ({:?}): NOT APPLIED", order.sequence, e); Error::Write })?;
        self.order_seen = order.sequence;
        Ok(())
    }

    /// The timestamp version taken, kept when it is above the one seen.
    fn keep_stamp(&mut self, stamp: &Timestamp) {
        if stamp.version <= self.stamp_seen { return; }
        self.stamp_seen = stamp.version;
        let text = format!("{} {}\n", stamp.channel.as_str(), stamp.version);
        if let Err(e) = put_kept(STAMP, STAMP_NEW, text.as_bytes()) { mind::println!("[UPDATER] TIMESTAMP VERSION {} NOT KEPT ({:?})", stamp.version, e); }
    }

    /// The key file `source` holds as `keys/current`, taken as the one it trusts (351-UPD-0027): first each version
    /// between the one trusted and it, from `keys/<version>`, each the next of the one before; then its expiry. With
    /// the file as read.
    fn trust_source(&mut self, source: &Source, parser: &mut Session) -> Result<(Keys, Vec<u8>), Error> {
        let current = source.small("keys/current", KEYS_MAX, parser)?;
        let (keys, _) = read_keys(parser.endpoint(), &current).map_err(refused)?;
        for version in self.root().0.saturating_add(1)..keys.version {
            let path = format!("keys/{}", version);
            let file = source.small(&path, KEYS_MAX, parser)?;
            if self.take(&file, &path, false, parser.endpoint())?.version != version { return Err(Error::Malformed); }
        }
        let keys = self.take(&current, "keys/current", false, parser.endpoint())?;
        if keys_expired(&keys) { mind::println!("[UPDATER] KEY FILE VERSION {} EXPIRED", keys.version); return Err(Error::Expired); }
        Ok((keys, current))
    }

    /// The channel kept in a slot, if the release keys of the key file it trusts signed it (351-UPD-0027: a slot whose
    /// channel only a key that file no longer names signed is no fallback, and its version is not known), and it names,
    /// for this architecture, the manifest `digest` (None: read the slot's MANIFEST); its version is the slot's. The
    /// caller's parser reads them, so that one session serves several reads (109-KRN-0133).
    fn kept(&self, slot: &str, digest: Option<[u8; 32]>, parser: Endpoint) -> Option<Channel> {
        let bytes = slot_file(slot, "CHANNEL", CHANNEL_MAX)?;
        let Some((keys, _)) = &self.trusted else { mind::println!("[UPDATER] SLOT {}: NO KEY FILE TRUSTED: ITS CHANNEL IS NOT READ", slot); return None };
        let channel = match channel_of(&bytes, keys, parser) {
            Ok(channel) => channel,
            Err(Error::Signature) => {
                let role = keys.role("release").map_or(0, |r| r.threshold);
                mind::println!("[UPDATER] SLOT {}: ITS CHANNEL IS SIGNED BY FEWER THAN {} OF THE RELEASE KEYS OF KEY FILE VERSION {}: NOT A FALLBACK", slot, role, keys.version);
                return None;
            }
            Err(_) => return None,
        };
        let digest = digest.or_else(|| {
            let manifest = File::open(&format!("MIND/{}/MANIFEST", slot)).ok()?;
            (manifest.size() <= MANIFEST_MAX).then(|| sha256(&manifest, "MANIFEST").ok()).flatten()
        });
        (digest.is_some() && channel.manifest(ARCH) == digest).then_some(channel)
    }

    /// The period the running slot's release carries (351-UPD-0036) in place of update.txt's: its period.txt as the
    /// manifest booted lists it, holding `every` alone. Otherwise update.txt's stays, and the log says why.
    fn slot_period(&mut self, parser: Endpoint) {
        let slot = slot_name(self.slot);
        let root = self.config.every_ms / 1000;
        let read = |name: &str, limit: usize| -> Option<Vec<u8>> {
            let file = File::open(&format!("MIND/{}/{}", slot, name)).ok().filter(|f| f.size() <= limit)?;
            let mut data = alloc::vec![0u8; file.size()];
            (file.read_at(0, &mut data) == Ok(data.len())).then_some(data)
        };
        // The manifest the bootloader checked and booted: its digest is the launch record's.
        let Some(manifest) = read("MANIFEST", MANIFEST_MAX).filter(|m| mind::sha256::digest(m) == self.manifest) else {
            return mind::println!("[UPDATER] SLOT {}'S MANIFEST IS NOT THE ONE BOOTED: {}'S PERIOD ({} S) KEPT", slot, CONFIG, root);
        };
        let mut listed = None;
        if read_manifest(parser, &manifest, |f| if kind(f.path.as_str()) == Kind::Period { listed = Some(*f) }).is_err() {
            return mind::println!("[UPDATER] SLOT {}'S MANIFEST NOT READ: {}'S PERIOD ({} S) KEPT", slot, CONFIG, root);
        }
        let Some(f) = listed else { return };
        let Some(text) = read(plan::PERIOD, 4096).filter(|t| t.len() as u64 == f.size && mind::sha256::digest(t) == f.digest) else {
            return mind::println!("[UPDATER] SLOT {}: {} IS NOT AS THE MANIFEST LISTS IT: {}'S PERIOD ({} S) KEPT", slot, plan::PERIOD, CONFIG, root);
        };
        match plan::period(&String::from_utf8_lossy(&text)) {
            Ok(seconds) => {
                self.config.every_ms = (seconds as usize).saturating_mul(1000);
                mind::println!("[UPDATER] EVERY {} S, BY SLOT {}'S {} ({}'S: {} S)", seconds, slot, plan::PERIOD, CONFIG, root);
            }
            Err(line) => mind::println!("[UPDATER] SLOT {}: {} REFUSED ({}): {}'S PERIOD ({} S) KEPT", slot, plan::PERIOD, line, CONFIG, root),
        }
    }

    /// Holds `channel`, and says so in the log when it is another one or came from elsewhere.
    fn hold(&mut self, channel: Channel, from: Held) {
        if self.held == Some((channel, from)) { return; }
        self.held = Some((channel, from));
        let from = match from {
            Held::Source => String::from("FROM THE SOURCE"), Held::Bundle => String::from("FROM THE GATEWAY'S BUNDLE"),
            Held::Slot(slot) => format!("KEPT IN SLOT {}", slot as char),
        };
        let (expires, clock) = (core::str::from_utf8(&channel.expires).unwrap_or(""), mind::rtc::unix_time());
        mind::println!("[UPDATER] METADATA: CHANNEL {} VERSION {}, MINIMUM {}, EXPIRES {}, {}{}", channel.name.as_str(), channel.version,
            channel.minimum, expires, from, match clock {
                None => "; THE CLOCK CANNOT BE READ: FETCH AND APPLY WAIT FOR A CURRENT CHANNEL",
                Some(_) if expired(&channel) => "; EXPIRED: FETCH AND APPLY WAIT FOR A CURRENT CHANNEL",
                Some(_) => "",
            });
    }

    fn metadata(&self) -> Metadata {
        let Some((channel, from)) = self.held else { return Metadata::default() };
        Metadata { channel: Text::new(channel.name.as_str()).unwrap_or_default(), version: channel.version, minimum: channel.minimum,
                   expires: Text::new(core::str::from_utf8(&channel.expires).unwrap_or("")).unwrap_or_default(), expired: expired(&channel),
                   checked: !matches!(from, Held::Slot(_)) }
    }

    fn state(&self) -> State {
        let recorded = plan::newest(self.records());
        State { slot: self.slot, trial: self.trial, running: self.running, recorded: recorded.map_or(0, |(_, r)| r.slot), confirmed: recorded.is_some_and(|(_, r)| r.confirmed),
                staged: self.staged, failure: Text::new(head(&self.failure, 256)).unwrap_or_default() }
    }

    fn fail<T>(&mut self, step: &str, error: Error) -> Result<T, Error> {
        mind::println!("[UPDATER] {}: REFUSED: {:?}", step.to_ascii_uppercase(), error);
        self.failure = format!("{}: {:?}", step, error);
        Err(error)
    }

    /// The source update.txt names, lent to `f` and put back.
    fn with_source<T>(&mut self, f: impl FnOnce(&mut Self, &Source) -> Result<T, Error>) -> Result<T, Error> {
        let Some(source) = self.config.source.take() else { return Err(Error::NoSource) };
        let result = f(self, &source);
        self.config.source = Some(source);
        result
    }

    /// The channel update.txt names as `source` holds it: the key file first, taken as the next of the one trusted, and
    /// its expiry (351-UPD-0026, 351-UPD-0027); then the channel's timestamp, and the channel file it names by SHA-256
    /// (351-UPD-0028); then the channel's release signatures, form and expiry, the shorter of its own and its
    /// timestamp's, and its version against the running one; with the channel's file and the key file as read.
    fn read_channel(&mut self, source: &Source, from: Held, parser: &mut Session) -> Result<(Channel, Vec<u8>, Vec<u8>), Error> {
        let (keys, keys_file) = self.trust_source(source, parser)?;
        // A recovery order for the channel first (351-UPD-0030): the authority's word over what the channel says.
        self.recovery(source, &keys, parser)?;
        let stamp_file = source.small(&format!("timestamps/{}", self.config.channel), TIMESTAMP_MAX, parser)?;
        let stamp = self.timestamp_of(&stamp_file, &keys, parser.endpoint())?;
        let bytes = source.small(&format!("channels/{}", self.config.channel), CHANNEL_MAX, parser)?;
        if mind::sha256::digest(&bytes) != stamp.digest {
            mind::println!("[UPDATER] TIMESTAMP VERSION {} NAMES ANOTHER FILE THAN channels/{}", stamp.version, self.config.channel);
            return Err(Error::Digest);
        }
        let mut channel = channel_of(&bytes, &keys, parser.endpoint())?;
        if channel.name.as_str() != self.config.channel { return Err(Error::Malformed); }
        self.keep_stamp(&stamp);
        // A channel is current for as long as its timestamp, at most (351-UPD-0028).
        if release::expires_unix(&stamp.expires) < release::expires_unix(&channel.expires) { channel.expires = stamp.expires; }
        self.hold(channel, from);
        // A clock that cannot be read cannot show the channel current (MC-9.4: expiry handled by a set policy).
        if expired(&channel) { return Err(Error::Expired); }
        self.minimum = self.minimum.max(channel.minimum);
        self.raise_floor();
        Ok((channel, bytes, keys_file))
    }

    fn check(&mut self) -> Result<Offer, Error> {
        let mut parser = parser();
        let (channel, _, _) = match self.with_source(|u, source| u.read_channel(source, Held::Source, &mut parser)) { Ok(read) => read, Err(error) => return self.fail("check", error) };
        let expires = core::str::from_utf8(&channel.expires).unwrap_or("");
        mind::println!("[UPDATER] CHECK {}: VERSION {}, MINIMUM {}, EXPIRES {}; RUNNING {}{}", channel.name.as_str(), channel.version, channel.minimum, expires,
            self.running, if self.running != 0 && self.running < channel.minimum { " (BELOW THE MINIMUM)" } else { "" });
        let offer = Offer { channel: Text::new(channel.name.as_str()).unwrap_or_default(), version: channel.version, minimum: channel.minimum,
                            expires: Text::new(expires).unwrap_or_default(), running: self.running };
        if channel.version <= self.running { return self.fail("check", Error::Older); }
        self.failure.clear();
        Ok(offer)
    }

    /// Whether the other slot may be written now.
    fn may_stage(&self) -> Result<(), Error> {
        if self.slot == 0 { return Err(Error::NoSlot); }
        if !plan::may_stage(self.records_read(true)?, self.slot, self.trial) { return Err(Error::Trial); }
        Ok(())
    }

    fn fetch(&mut self) -> Result<u64, Error> { self.fetch_version(None) }

    /// `fetch`, or with `expect` only while the channel names that version (2.2, 351-UPD-0062): the user's yes stages
    /// what the user saw, never a release the channel named after.
    fn fetch_version(&mut self, expect: Option<u64>) -> Result<u64, Error> {
        match self.with_source(|u, source| u.stage(source, Held::Source, expect)) { Ok(version) => { self.failure.clear(); Ok(version) } Err(error) => self.fail("fetch", error) }
    }

    /// What `version` of the channel would stage (2.2, 351-UPD-0062): the channel read and checked as `check` reads it,
    /// then its manifest for this architecture, checked against the channel; `changed` when the channel names another.
    fn plan(&mut self, version: u64) -> Result<Plan, Error> {
        let planned = self.with_source(|u, source| {
            let mut parser = parser();
            let (channel, _, _) = u.read_channel(source, Held::Source, &mut parser)?;
            if channel.version <= u.running { return Err(Error::Older); }
            if !plan::as_named(Some(version), channel.version) { return Err(Error::Changed); }
            let digest = channel.manifest(ARCH).ok_or(Error::Missing)?;
            let manifest = source.small(&format!("releases/{}/{}/MANIFEST", version, ARCH), MANIFEST_MAX, &mut parser)?;
            if mind::sha256::digest(&manifest) != digest { return Err(Error::Digest); }
            let files = slot_files(&manifest, parser.endpoint())?;
            let bytes = files.iter().map(|f| f.size).sum::<u64>();
            let expires = core::str::from_utf8(&channel.expires).unwrap_or("");
            let changes_store = !plan::same_layout(u.slot_layout(slot_name(u.slot)), plan::manifest_store(&manifest));
            mind::println!("[UPDATER] PLAN: VERSION {}: {} FILES, {} BYTES AT MOST, MINIMUM {}, EXPIRES {}{}", version, files.len(), bytes, channel.minimum, expires, if changes_store { ", ANOTHER STORE LAYOUT" } else { "" });
            Ok(Plan { version, minimum: channel.minimum, expires: Text::new(expires).unwrap_or_default(), files: files.len() as u32, bytes, changes_store })
        });
        match planned { Ok(plan) => { self.failure.clear(); Ok(plan) } Err(error) => self.fail("plan", error) }
    }

    /// The newer release `source` holds, checked and staged in the other slot; `from` names the source in the log. Then
    /// kept in the block store, and the releases it no longer keeps let go (351-UPD-0033).
    fn stage(&mut self, source: &Source, from: Held, expect: Option<u64>) -> Result<u64, Error> {
        self.may_stage()?;
        let step = if from == Held::Bundle { "INSTALL" } else { "FETCH" };
        let mut parser = parser();
        let (channel, channel_file, keys_file) = self.read_channel(source, from, &mut parser)?;
        if channel.version <= self.running { return Err(Error::Older); }
        if !plan::as_named(expect, channel.version) {
            mind::println!("[UPDATER] {}: THE CHANNEL NAMES VERSION {}, NOT {}: CHANGED, NOTHING STAGED", step, channel.version, expect.unwrap_or(0));
            return Err(Error::Changed);
        }
        drop(parser);
        self.keep_ahead();
        let mut parser = self::parser();
        let (fetched, manifest, signature, files) = self.write_slot(source, step, &channel, &channel_file, &keys_file, &mut parser)?;
        drop(parser);
        self.staged = channel.version;
        mind::println!("[UPDATER] {}: VERSION {} STAGED IN SLOT {}: {} FILES, {} BYTES {}", step, channel.version, self.other(), files.len(), fetched,
                       if from == Held::Bundle { "FROM THE BUNDLE" } else { "FETCHED" });
        self.keep(self.other(), &channel, &channel_file, &keys_file, &manifest, &signature, &files);
        self.trim();
        Ok(channel.version)
    }

    /// Release `channel` as `source` holds it written into the other slot: its manifest checked against the channel and
    /// the boot key, then every file it lists for a slot by size and SHA-256, then the manifest, its signature, the key
    /// file and the channel. Returns the bytes `source` gave, the manifest, its signature and the files.
    fn write_slot(&mut self, source: &Source, step: &str, channel: &Channel, channel_file: &[u8], keys_file: &[u8], parser: &mut Session)
        -> Result<(u64, Vec<u8>, Vec<u8>, Vec<release::File>), Error> {
        let digest = channel.manifest(ARCH).ok_or(Error::Missing)?;
        let release = format!("releases/{}/{}", channel.version, ARCH);
        let manifest = source.small(&format!("{}/MANIFEST", release), MANIFEST_MAX, parser)?;
        if mind::sha256::digest(&manifest) != digest { return Err(Error::Digest); }
        let signature = source.small(&format!("{}/MANIFEST.SIG", release), 64, parser)?;
        // Signed by a boot key of the key file it trusts, which goes into the slot with the root changes before it.
        let (keys, _) = self.trusted.as_ref().ok_or(Error::Signature)?;
        if !boot_signed(keys, &manifest, &signature) {
            mind::println!("[UPDATER] {}: VERSION {}: ITS MANIFEST IS SIGNED BY NO BOOT KEY OF KEY FILE VERSION {}", step, channel.version, keys.version);
            return Err(Error::Signature);
        }
        let roots = kept_roots(keys.version);
        let files = slot_files(&manifest, parser.endpoint())?;
        let slot = self.other();
        let applications = files.iter().filter(|f| kind(f.path.as_str()) == Kind::Application).count();
        let period = files.iter().any(|f| kind(f.path.as_str()) == Kind::Period);
        mind::println!("[UPDATER] {}: VERSION {} INTO SLOT {}: {} BOOT FILES AND {} APPLICATIONS{}, MANIFEST {}", step, channel.version, slot,
                       files.len() - applications - period as usize, applications, if period { ", ITS period.txt" } else { "" }, short(&digest));
        // The channel goes first and comes back last: a slot holds one only once all of it is there. A boot file the
        // manifest does not list goes too (the bootloader refuses a slot with one); a listed one is resumed. A directory
        // stays: INSTALL holds the bundle being read.
        let top = format!("MIND/{}", slot);
        let dir = waited(&top, "OPENING", || Dir::create(&top))?;
        self.staged = 0;
        let mut stale = Vec::new();
        waited(&top, "LISTING", || { stale.clear(); dir.list(|entry| if !entry.is_dir { stale.push(String::from(entry.name_str())); }) })?;
        let listed = |name: &str| files.iter().any(|f| plan::in_slot(f.path.as_str()).eq_ignore_ascii_case(name));
        for name in stale.iter().filter(|name| ["CHANNEL", "KEYS", "MANIFEST", "MANIFEST.SIG"].iter().any(|kept| kept.eq_ignore_ascii_case(name)) || !listed(name)) {
            waited(&format!("{}/{}", top, name), "REMOVING", || match dir.remove(name) { Err(mind::fs::Error::NotFound) => Ok(()), removed => removed })?;
        }
        let mut fetched = 0;
        for (index, f) in files.iter().enumerate() {
            let started = mind::time::uptime_ms();
            let path = format!("MIND/{}/{}", slot, plan::in_slot(f.path.as_str()));
            let mut file = waited(&path, "OPENING", || File::open_mode(&path, MODE_WRITE | MODE_CREATE))?;
            // Read back from the disk; one that cannot be read keeps what was written, for the next fetch.
            let whole = |file: &File| as_listed(file, f.size, &f.digest, &path);
            // An application the volume holds as the manifest lists it is copied whole, not fetched (351-UPD-0023).
            if kind(f.path.as_str()) == Kind::Application && !whole(&file)? {
                if let Some((from, held)) = self.held(f) {
                    waited(&path, "SHORTENING", || file.truncate(0))?;
                    if copy(&held, &mut file, 0, f.size as usize, &path).is_ok() && waited(&path, "FLUSHING", || file.flush()).is_ok() && whole(&file)? {
                        mind::println!("[UPDATER] {}: {} OF {}: {}, {} BYTES COPIED FROM {} IN {} MS", step, index + 1, files.len(), f.path.as_str(), f.size, from,
                                       mind::time::uptime_ms() - started);
                        continue;
                    }
                    waited(&path, "SHORTENING", || file.truncate(0))?;
                }
            }
            let blob = format!("blobs/{}", f.digest.iter().map(|b| format!("{:02x}", b)).collect::<String>());
            let resumed = file.size() > 0;
            fetched += source.file(&blob, &mut file, f.size, parser)?;
            // What was there before may be another file's start: fetched again whole, once.
            if !whole(&file)? && resumed {
                waited(&path, "SHORTENING", || file.truncate(0))?;
                fetched += source.file(&blob, &mut file, f.size, parser)?;
            }
            if !whole(&file)? {
                // Not the file: the next fetch starts it again.
                let _ = file.truncate(0);
                mind::println!("[UPDATER] {}: {} IS NOT AS THE MANIFEST LISTS IT", step, f.path.as_str());
                return Err(Error::Digest);
            }
            waited(&path, "FLUSHING", || file.flush())?;
            // Each file in the log, so that a slow or stalled fetch shows how far it got (351-UPD-0018).
            mind::println!("[UPDATER] {}: {} OF {}: {}, {} BYTES IN {} MS", step, index + 1, files.len(), f.path.as_str(), f.size, mind::time::uptime_ms() - started);
        }
        let names: Vec<&str> = keychain::ROTATIONS.iter().take(roots.len()).copied().collect();
        if roots.len() > names.len() { mind::println!("[UPDATER] {}: MORE ROOT CHANGES THAN A SLOT HOLDS", step); return Err(Error::Signature); }
        let signed = [("MANIFEST", &manifest[..]), ("MANIFEST.SIG", &signature[..])].into_iter();
        let chain = names.iter().zip(&roots).map(|(name, data)| (*name, &data[..])).chain([("KEYS", keys_file), ("CHANNEL", channel_file)]);
        for (name, data) in signed.chain(chain) {
            let path = format!("MIND/{}/{}", slot, name);
            let mut file = waited(&path, "OPENING", || File::create(&path))?;
            if !write_at(&mut file, 0, data, &path) { return Err(Error::Write); }
            waited(&path, "FLUSHING", || file.flush())?;
        }
        Ok((fetched, manifest, signature, files))
    }

    /// A copy of file `f` the volume holds as the manifest lists it, the running slot's or the root's, and which it is.
    fn held(&self, f: &release::File) -> Option<(&'static str, File)> {
        let running = (self.slot != 0).then(|| (if self.slot == b'A' { "SLOT A" } else { "SLOT B" }, format!("MIND/{}/{}", slot_name(self.slot), f.path.as_str())));
        running.into_iter().chain([("THE ROOT", String::from(f.path.as_str()))]).find_map(|(from, path)| {
            let file = File::open(&path).ok()?;
            as_listed(&file, f.size, &f.digest, &path).is_ok_and(|same| same).then_some((from, file))
        })
    }

    /// The other slot checked as the bootloader will check it, and the channel kept there.
    fn verify_other(&self) -> Result<Channel, Error> {
        let slot = self.other();
        let read = |name: &str, limit: usize| -> Result<Vec<u8>, Error> {
            let path = format!("MIND/{}/{}", slot, name);
            let file = opened(&path)?.filter(|f| f.size() <= limit).ok_or(Error::NotStaged)?;
            let mut data = alloc::vec![0u8; file.size()];
            if read_at(&file, 0, &mut data, &path)? != data.len() { return Err(Error::NotStaged); }
            Ok(data)
        };
        let (manifest, signature) = (read("MANIFEST", MANIFEST_MAX)?, read("MANIFEST.SIG", 64)?);
        // The metadata first: a session's own parser ends after 30 s without a request, less than hashing a slot takes
        // on a slow machine (parse's IDLE_MS).
        let parser = parser();
        // Its key files as the bootloader checks them, and its manifest signed by a boot key they name (351-UPD-0029).
        let held = plan::keys(self.records_read(true)?);
        let checked = slot_keys(slot, held, parser.endpoint()).or_else(|refusal| match self.refresh_keys(slot, &manifest, &signature) {
            true => slot_keys(slot, held, parser.endpoint()),
            false => Err(refusal),
        });
        match checked {
            Ok(keys) if boot_signed(&keys, &manifest, &signature) => {}
            Ok(keys) => { mind::println!("[UPDATER] SLOT {}: ITS MANIFEST IS SIGNED BY NO BOOT KEY OF ITS KEY FILE, VERSION {}", slot, keys.version); return Err(Error::Signature); }
            Err(refusal) => { mind::println!("[UPDATER] SLOT {}: {}: {}", slot, refusal, refusal.reason()); return Err(Error::Signature); }
        }
        let files = slot_files(&manifest, parser.endpoint())?;
        let shown = self.kept(slot, Some(mind::sha256::digest(&manifest)), parser.endpoint());
        drop(parser);
        for name in BOOT_FILES.iter().chain(["kernel.elf"].iter()) {
            let path = format!("MIND/{}/{}", slot, name);
            match (files.iter().find(|f| f.path.as_str() == *name), opened(&path)?) {
                (Some(f), Some(file)) if as_listed(&file, f.size, &f.digest, &path)? => {}
                // A boot file the manifest does not list must not be there: the bootloader refuses the slot.
                (None, None) => {}
                _ => { mind::println!("[UPDATER] SLOT {}: {} IS NOT AS THE MANIFEST LISTS IT", slot, name); return Err(Error::Digest); }
            }
        }
        // Its loader as the manifest lists it, and none it does not list (351-UPD-0010): the bootloader starts no other.
        // A slot staged before holds none, and the loader at EFI/BOOT/ loads it.
        let loader = files.iter().find(|f| kind(f.path.as_str()) == Kind::Loader);
        match (loader, opened(&format!("MIND/{}/{}", slot, plan::in_slot(LOADER)))?) {
            (Some(f), Some(file)) if as_listed(&file, f.size, &f.digest, LOADER)? => {}
            (_, None) => {}
            _ => { mind::println!("[UPDATER] SLOT {}: {} IS NOT AS THE MANIFEST LISTS IT", slot, plan::in_slot(LOADER)); return Err(Error::Digest); }
        }
        // Its period as the manifest lists it, and none it does not list (351-UPD-0036): a release refused by its
        // period is not booted.
        let period = files.iter().find(|f| kind(f.path.as_str()) == Kind::Period);
        let period_path = format!("MIND/{}/{}", slot, plan::PERIOD);
        let period_text = match opened(&period_path)?.filter(|file| file.size() <= 4096) {
            Some(file) => { let mut data = alloc::vec![0u8; file.size()]; (read_at(&file, 0, &mut data, &period_path)? == data.len()).then_some(data) }
            None => None,
        };
        match (period, period_text) {
            (Some(f), Some(text)) if text.len() as u64 == f.size && mind::sha256::digest(&text) == f.digest => {
                if let Err(line) = plan::period(&String::from_utf8_lossy(&text)) {
                    mind::println!("[UPDATER] SLOT {}: {} REFUSED ({})", slot, plan::PERIOD, line);
                    return Err(Error::Malformed);
                }
            }
            (None, None) => {}
            _ => { mind::println!("[UPDATER] SLOT {}: {} IS NOT AS THE MANIFEST LISTS IT", slot, plan::PERIOD); return Err(Error::Digest); }
        }
        // A slot that holds applications holds every one the manifest lists, and none it does not (351-UPD-0023). One
        // staged before holds none, and the root's serve it.
        let mut held = Vec::new();
        waited(&format!("MIND/{}", slot), "LISTING", || {
            held.clear();
            Dir::open(&format!("MIND/{}", slot))?.list(|entry| if !entry.is_dir && kind(entry.name_str()) == Kind::Application { held.push(String::from(entry.name_str())); })
        })?;
        if !held.is_empty() {
            let listed = |name: &str| files.iter().find(|f| kind(f.path.as_str()) == Kind::Application && f.path.as_str().eq_ignore_ascii_case(name));
            if let Some(name) = held.iter().find(|name| listed(name).is_none()) {
                mind::println!("[UPDATER] SLOT {}: {} IS NOT IN THE MANIFEST", slot, name);
                return Err(Error::Digest);
            }
            for f in files.iter().filter(|f| kind(f.path.as_str()) == Kind::Application) {
                let path = format!("MIND/{}/{}", slot, f.path.as_str());
                let same = match opened(&path)? { Some(file) => as_listed(&file, f.size, &f.digest, &path)?, None => false };
                if !same {
                    mind::println!("[UPDATER] SLOT {}: {} IS NOT AS THE MANIFEST LISTS IT", slot, f.path.as_str());
                    return Err(Error::Digest);
                }
            }
        }
        shown.ok_or(Error::NotStaged)
    }

    // Asks init to restart the machine; init answers first.
    fn restart(&self) -> Result<(), Error> {
        mind::println!("[UPDATER] ASKING INIT TO RESTART THE MACHINE");
        match init::reboot(Endpoint(SLOT_LIFECYCLE)) { Ok(Ok(())) => Ok(()), _ => Err(Error::Denied) }
    }

    /// The store layout slot `slot`'s manifest names (310-UPD-0066).
    fn slot_layout(&self, slot: &str) -> Option<u16> { slot_file(slot, "MANIFEST", MANIFEST_MAX).and_then(|text| plan::manifest_store(&text)) }

    // Whether the staged release `version` may be applied though its programs read another store layout than the running
    // ones, or the refusal said in the log and in the state's failure.
    fn layout_allows(&mut self, version: u64, asker: plan::Asker) -> Result<(), String> {
        let (running, staged, now) = (self.slot_layout(slot_name(self.slot)), self.slot_layout(self.other()), mind::time::uptime_ms());
        let named = |layout: Option<u16>| layout.map_or(String::from("NOT NAMED"), |l| format!("{}", l));
        let change = format!("RELEASE {} READS STORE LAYOUT {}, THE RUNNING ONE {}", version, named(staged), named(running));
        if plan::layout_allows(running, staged, asker, self.layout_asked, version, now) {
            if running != staged { mind::println!("[UPDATER] {}: APPLIED ALL THE SAME, ASKED AGAIN AT THE SHELL", change); }
            return Ok(());
        }
        mind::println!("[UPDATER] {}: NOT APPLIED {}; THE STORE WOULD BE WRITTEN AGAIN BY HAND", change, if asker == plan::Asker::Person { "AT FIRST" } else { "UNATTENDED" });
        if asker == plan::Asker::Person { self.layout_asked = Some((version, now)); }
        Err(format!("apply: {}: the store would have to be written again by hand and what it keeps lost; `update apply` at the shell again within 10 min applies it all the same", change))
    }

    fn apply(&mut self, tries: u8, asker: plan::Asker) -> Result<(), Error> { self.apply_version(tries, None, asker) }

    /// `apply`, or with `expect` only when the other slot holds that version (2.2, 351-UPD-0062).
    fn apply_version(&mut self, tries: u8, expect: Option<u64>, asker: plan::Asker) -> Result<(), Error> {
        let mut layout = None;
        let result = (|| {
            if !(1..=TRIES_MAX).contains(&tries) { return Err(Error::NotStaged); }
            self.may_stage()?;
            // A staged slot not as its manifest lists it is written again from the store's copy (351-UPD-0034).
            let channel = match self.verify_other() { Ok(channel) => channel, Err(why) => self.restage(why)? };
            let version = channel.version;
            if version <= self.running { return Err(Error::Older); }
            if !plan::as_named(expect, version) {
                mind::println!("[UPDATER] APPLY: SLOT {} HOLDS VERSION {}, NOT {}: CHANGED, NOTHING APPLIED", self.other(), version, expect.unwrap_or(0));
                return Err(Error::Changed);
            }
            // Past its channel's expiry, or the timestamp's of the same channel as last read (351-UPD-0028), a staged release
            // waits for a current one (351-UPD-0025); a rollback does not.
            let stamped = self.held.is_some_and(|(c, from)| matches!(from, Held::Source | Held::Bundle) && c.version == version && expired(&c));
            if expired(&channel) || stamped { return Err(Error::Expired); }
            if let Err(why) = self.layout_allows(version, asker) { layout = Some(why); return Err(Error::Denied); }
            let write = plan::trial_of_other(self.records_read(true)?, self.slot, tries).ok_or(Error::Write)?;
            mind::println!("[UPDATER] APPLY: VERSION {} IN SLOT {} ON TRIAL WITH {} TRIES, FALLING BACK TO {}", version, self.other(), tries, slot_name(self.slot));
            self.write_record(write, true)?;
            self.restart()
        })();
        result.or_else(|error| {
            let failed = self.fail("apply", error);
            if let Some(why) = layout { (self.failure, self.layout_why) = (why.clone(), why); }
            failed
        })
    }

    fn rollback(&mut self) -> Result<(), Error> {
        let result = (|| {
            self.may_stage()?;
            // A slot not as its manifest lists it is written again from the store's last known good (351-UPD-0033).
            let version = match self.verify_other() { Ok(channel) => channel.version, Err(why) => self.restore(why)? };
            if version < self.minimum { return Err(Error::NoFallback); }
            let write = plan::trial_of_other(self.records_read(true)?, self.slot, 1).ok_or(Error::Write)?;
            mind::println!("[UPDATER] ROLLBACK: VERSION {} IN SLOT {} ON TRIAL, FALLING BACK TO {}", version, self.other(), slot_name(self.slot));
            self.write_record(write, true)?;
            self.restart()
        })();
        result.or_else(|error| self.fail("rollback", error))
    }

    /// The releases the block store keeps for the updater: each pin's id and root, and the version its tree holds. A pin
    /// that holds no release is logged and left as it is.
    fn stored(&self) -> Vec<(u32, Cid, u64)> {
        let Some(store) = &self.store else { return Vec::new() };
        let pins = match store.pins() { Ok(pins) => pins, Err(e) => { mind::println!("[UPDATER] STORE: ITS PINS NOT READ ({:?})", e); return Vec::new() } };
        let mut buffer = chunk();
        pins.into_iter().filter_map(|(id, root, _)| match kept::version(&mut Store, &root, ARCH, &mut buffer) {
            Ok(version) => Some((id, root, version)),
            Err(e) => { mind::println!("[UPDATER] STORE: PIN {} HOLDS NO RELEASE ({:?}): LEFT AS IT IS", id, e); None }
        }).collect()
    }

    /// File `f` of slot `slot` put into the store as an object, checked by size and SHA-256 as it is read: the slot's
    /// copy, with the root fallback for pre-351-UPD-0023 applications allowed only on the first pass.
    /// An error says why, and whether it was the store's room that lacked.
    fn put_file(&self, slot: &str, f: &release::File, slot_only: bool) -> Result<kept::Blob, (String, bool)> {
        let mut buffer = alloc::vec![0u8; mind::fs::CHUNK];
        let slot_path = format!("MIND/{}/{}", slot, plan::in_slot(f.path.as_str()));
        for path in core::iter::once(slot_path.as_str()).chain((!slot_only).then_some(f.path.as_str())) {
            let Ok(file) = File::open(path) else { continue };
            if file.size() as u64 != f.size { continue; }
            let builder = builder();
            builder.reset();
            let refused = |e| (format!("THE STORE REFUSED A BLOCK OF {} ({:?})", path, e), e == mind::dag::Error::Full);
            let (mut hash, mut at) = (mind::sha256::Sha256::new(), 0);
            while at < file.size() {
                let got = file.read_at(at, &mut buffer).map_err(|_| (format!("{} NOT READ", path), false))?;
                if got == 0 { return Err((format!("{} NOT READ", path), false)); }
                hash.update(&buffer[..got]);
                builder.write(&mut Store, &buffer[..got]).map_err(refused)?;
                at += got;
            }
            if hash.finish() != f.digest { continue; }
            let (cid, size) = builder.finish(&mut Store).map_err(refused)?;
            return Ok(kept::Blob { digest: f.digest, size, cid });
        }
        Err((format!("{} IS NOT AS THE MANIFEST LISTS IT", f.path.as_str()), false))
    }

    /// Release `channel` of slot `slot` kept in the block store, pinned, unless it is already (351-UPD-0033): each file
    /// its manifest lists for a slot put from the slot (`put_file`), or taken from a kept release that holds its blob.
    /// Logged; a failure changes nothing else. Whether it is the store's room that lacked (351-UPD-0072).
    fn keep(&mut self, slot: &str, channel: &Channel, channel_file: &[u8], keys_file: &[u8], manifest: &[u8], signature: &[u8], files: &[release::File]) -> bool {
        let Some(store) = &self.store else { return false };
        let (started, releases) = (mind::time::uptime_ms(), self.stored());
        if releases.iter().any(|r| r.2 == channel.version) { return false; }
        let (mut buffer, mut known) = (chunk(), BTreeMap::new());
        let mut left = BLOBS_MAX;
        for (_, root, _) in &releases {
            if let Err(e) = kept::blobs(&mut Store, root, &mut buffer, &mut left, |b| { known.insert(b.digest, (b, true)); }) {
                mind::println!("[UPDATER] STORE: THE BLOBS OF {} NOT READ ({:?})", root, e);
            }
        }
        // One that cannot lie beside what the store keeps is not written at all, at every boot anew.
        let new: BTreeMap<[u8; 32], u64> = files.iter().filter(|f| !known.contains_key(&f.digest)).map(|f| (f.digest, f.size)).collect();
        if store.outgrown(new.values().sum()) {
            mind::println!("[UPDATER] STORE: VERSION {} NOT KEPT: THE STORE'S DISK IS SMALLER THAN IT AND WHAT IS KEPT", channel.version);
            return true;
        }
        let (mut blobs, mut put, mut taken) = (Vec::with_capacity(files.len()), 0u64, 0);
        let mut reused = false;
        for f in files {
            if let Some(&(b, retained)) = known.get(&f.digest).filter(|(b, _)| b.size == f.size) {
                reused |= retained;
                blobs.push(b);
                taken += 1;
                continue;
            }
            match self.put_file(slot, f, false) {
                Ok(b) => { put += b.size; known.insert(b.digest, (b, false)); blobs.push(b); }
                Err((why, full)) => { mind::println!("[UPDATER] STORE: VERSION {} NOT KEPT: {}", channel.version, why); return full; }
            }
        }
        let release = kept::Release { keys_file, channel: channel.name.as_str(), channel_file, version: channel.version, arch: ARCH, manifest, signature };
        use mind::idl::blockstore::Error as StoreError;
        enum Failure { Pin(Option<StoreError>), Other(String, bool) }
        let mut rebuilt = None;
        let result = kept::pin_with_retry(&mut Store, &mut blobs, reused, |blocks, blobs| {
            let root = kept::put(blocks, builder(), &release, blobs, &mut buffer)
                .map_err(|e| Failure::Other(format!("ITS TREE REFUSED ({:?})", e), e == mind::dag::Error::Full))?;
            store.pin(&root).map(|id| (id, root)).map_err(Failure::Pin)
        }, |e| matches!(e, Failure::Pin(Some(StoreError::Incomplete))), |_, i| {
            if i == 0 {
                mind::println!("[UPDATER] STORE: VERSION {} PIN INCOMPLETE AFTER REUSE, PUTTING ALL FILES FROM SLOT {} ONCE", channel.version, slot);
                put = 0;
                taken = 0;
            }
            let count = rebuilt.get_or_insert(0);
            let b = self.put_file(slot, &files[i], true).map_err(|(why, full)| Failure::Other(why, full))?;
            put += b.size;
            *count += 1;
            Ok(b)
        });
        if let Some(rebuilt) = rebuilt {
            mind::println!("[UPDATER] STORE: VERSION {} PUT {} OF {} FILES AGAIN FROM SLOT {}", channel.version, rebuilt, files.len(), slot);
        }
        match &result {
            Ok((id, root)) => mind::println!("[UPDATER] STORE: VERSION {} KEPT AS PIN {}, ROOT {}: {} FILES, {} BYTES PUT FROM SLOT {}, {} TAKEN FROM A KEPT RELEASE, IN {} MS",
                                             channel.version, id, root, files.len(), put, slot, taken, mind::time::uptime_ms() - started),
            Err(Failure::Other(why, _)) => mind::println!("[UPDATER] STORE: VERSION {} NOT KEPT: {}", channel.version, why),
            Err(Failure::Pin(Some(StoreError::Quota))) => mind::println!("[UPDATER] STORE: VERSION {} NOT KEPT: STORE FULL, THE PIN REFUSED FOR THE UPDATER'S QUOTA", channel.version),
            Err(Failure::Pin(e)) => mind::println!("[UPDATER] STORE: VERSION {} NOT KEPT: THE PIN REFUSED ({:?})", channel.version, e),
        }
        matches!(result, Err(Failure::Pin(Some(StoreError::Full | StoreError::Quota)) | Failure::Other(_, true)))
    }

    /// The running release kept in the store if it is not yet: its slot's manifest the one booted and signed by the
    /// boot key, and its channel signed by the release keys of the key file it trusts, naming it (351-UPD-0033,
    /// 351-UPD-0027). Not on trial: the confirmation comes first.
    fn keep_running(&mut self) {
        if self.store.is_none() || self.may_stage().is_err() || self.running == 0 || self.stored().iter().any(|r| r.2 == self.running) { return; }
        let slot = slot_name(self.slot);
        let read = |name: &str, limit: usize| slot_file(slot, name, limit);
        let (Some(manifest), Some(signature), Some(channel_file), Some(keys_file)) =
            (read("MANIFEST", MANIFEST_MAX), read("MANIFEST.SIG", 64), read("CHANNEL", CHANNEL_MAX), read("KEYS", KEYS_MAX)) else {
            return mind::println!("[UPDATER] STORE: SLOT {} LACKS ITS MANIFEST, SIGNATURE, CHANNEL OR KEY FILE: VERSION {} NOT KEPT", slot, self.running);
        };
        let parser = parser();
        let booted = slot_keys(slot, 0, parser.endpoint()).is_ok_and(|keys| boot_signed(&keys, &manifest, &signature));
        if mind::sha256::digest(&manifest) != self.manifest || !booted {
            return mind::println!("[UPDATER] STORE: SLOT {}'S MANIFEST IS NOT THE ONE BOOTED: VERSION {} NOT KEPT", slot, self.running);
        }
        let checked = self.trusted.as_ref().and_then(|(keys, _)| channel_of(&channel_file, keys, parser.endpoint()).ok())
            .filter(|c| c.version == self.running && c.manifest(ARCH) == Some(self.manifest))
            .map(|c| (c, slot_files(&manifest, parser.endpoint())));
        drop(parser);
        match checked {
            Some((channel, Ok(files))) => {
                self.crowded = self.keep(slot, &channel, &channel_file, &keys_file, &manifest, &signature, &files);
                if self.crowded && !self.older().is_empty() {
                    mind::println!("[UPDATER] STORE: NO ROOM FOR A SECOND RELEASE: VERSION {} TAKES THE OLDER ONE'S PLACE BEFORE THE NEXT FETCH", self.running);
                }
            }
            _ => mind::println!("[UPDATER] STORE: SLOT {}'S CHANNEL OR MANIFEST NOT READ: VERSION {} NOT KEPT", slot, self.running),
        }
    }

    // The pins of the kept releases below the running one, and their versions.
    fn older(&self) -> Vec<(u32, u64)> { self.stored().iter().filter(|r| r.2 < self.running).map(|r| (r.0, r.2)).collect() }

    // Whether the store started so lately that letting a release go would give no room for another.
    fn held_still(&self) -> bool { mind::time::uptime_ms() < self.store_since + HELD_MS }

    /// Before a fetch writes over the other slot, in a store without room for two releases: the running one, which the fetch
    /// makes the last known good, takes the older one's place (351-UPD-0072). Not when the other slot is not whole: then
    /// the older one in the store is the only one to go back to, and stays.
    fn keep_ahead(&mut self) {
        if !self.crowded || self.stored().iter().any(|r| r.2 == self.running) { return; }
        let older = self.older();
        if older.is_empty() { return; }
        if self.held_still() { return mind::println!("[UPDATER] STORE: THE OLDER RELEASE STAYS: ITS ROOM IS NOT GIVEN BACK IN THE STORE'S FIRST MINUTE"); }
        if let Err(why) = self.verify_other() {
            return mind::println!("[UPDATER] STORE: SLOT {} IS NOT WHOLE ({:?}): THE OLDER RELEASE STAYS, VERSION {} IS NOT KEPT", self.other(), why, self.running);
        }
        for (id, version) in older {
            let Some(store) = &self.store else { return };
            match store.unpin(id) {
                Ok(()) => mind::println!("[UPDATER] STORE: VERSION {} LET GO (PIN {}) FOR THE RUNNING VERSION {}", version, id, self.running),
                Err(e) => return mind::println!("[UPDATER] STORE: VERSION {}: PIN {} NOT ENDED ({:?})", version, id, e),
            }
        }
        self.keep_running();
    }

    /// The pins of the releases the store no longer keeps ended (`plan::keeps`): the running one, the last known good
    /// and a staged one stay. Never while the running slot is on trial, since the other one is then its fallback.
    fn trim(&mut self) {
        if self.store.is_none() || self.may_stage().is_err() { return; }
        let releases = self.stored();
        let versions: Vec<u64> = releases.iter().map(|r| r.2).collect();
        let Ok(records) = self.records_read(true) else { return };
        let minimum = self.minimum.max(plan::floor(records));
        let mut held: Vec<u64> = Vec::new();
        for &(id, _, version) in &releases {
            if plan::keeps(version, &versions, self.running, minimum, self.staged) && !held.contains(&version) { held.push(version); continue; }
            let Some(store) = &self.store else { return };
            match store.unpin(id) {
                Ok(()) => mind::println!("[UPDATER] STORE: VERSION {} LET GO (PIN {})", version, id),
                Err(e) => mind::println!("[UPDATER] STORE: VERSION {}: PIN {} NOT ENDED ({:?})", version, id, e),
            }
        }
        held.sort_unstable_by(|a, b| b.cmp(a));
        let listed: Vec<String> = held.iter().map(|v| format!("{}", v)).collect();
        mind::println!("[UPDATER] STORE KEEPS {}", if listed.is_empty() { String::from("NO RELEASE") } else { format!("VERSIONS {}", listed.join(", ")) });
    }

    /// The last known good release the store keeps written into the other slot, as a fetch writes a source's, since
    /// that slot is not as its manifest lists it (`why`); its version, once the slot checks as the bootloader will
    /// check it (351-UPD-0033). `no-fallback` without such a release.
    fn restore(&mut self, why: Error) -> Result<u64, Error> {
        if self.store.is_none() { return Err(Error::NoFallback); }
        let releases = self.stored();
        let versions: Vec<u64> = releases.iter().map(|r| r.2).collect();
        let version = plan::last_good(&versions, self.running, self.minimum.max(plan::floor(self.records_read(true)?))).ok_or(Error::NoFallback)?;
        let root = releases.iter().find(|r| r.2 == version).map(|r| r.1).ok_or(Error::NoFallback)?;
        mind::println!("[UPDATER] RESTORE: SLOT {} IS NOT AS ITS MANIFEST LISTS IT ({:?}): VERSION {} FROM THE STORE, ROOT {}", self.other(), why, version, root);
        self.from_store(&root, version, "RESTORE")?;
        self.verify_other().map(|c| c.version)
    }

    /// The release staged in the other slot written there again from the block store, since that slot is not as its
    /// manifest lists it (`why`): only the version staged, above the running one and kept by the store (351-UPD-0034).
    /// Its channel once the slot checks as the bootloader will check it; `why` again without such a release.
    fn restage(&mut self, why: Error) -> Result<Channel, Error> {
        let version = self.staged;
        if self.store.is_none() || version <= self.running { return Err(why); }
        let Some(root) = self.stored().iter().find(|r| r.2 == version).map(|r| r.1) else { return Err(why) };
        mind::println!("[UPDATER] APPLY: SLOT {} IS NOT AS ITS MANIFEST LISTS IT ({:?}): VERSION {} FROM THE STORE, ROOT {}", self.other(), why, version, root);
        self.from_store(&root, version, "APPLY")?;
        self.staged = version;
        self.verify_other()
    }

    /// Release `version`, kept in the store at `root`, written into the other slot as a fetch writes a source's: its
    /// channel the one kept with it, signed by the release keys of the key file it trusts (351-UPD-0027), and that key
    /// file beside it; every file checked by size and SHA-256; `step` names it in the log.
    fn from_store(&mut self, root: &Cid, version: u64, step: &str) -> Result<(), Error> {
        let name = kept::channel(&mut Store, root, &mut chunk()).map_err(|_| Error::Digest)?;
        let source = Source::Store(*root);
        let mut parser = parser();
        let (keys, keys_file) = self.trusted.clone().ok_or(Error::Signature)?;
        let channel_file = source.small(&format!("channels/{}", name), CHANNEL_MAX, &mut parser)?;
        let channel = channel_of(&channel_file, &keys, parser.endpoint())?;
        if channel.version != version || channel.name.as_str() != name { return Err(Error::Digest); }
        let (read, _, _, files) = self.write_slot(&source, step, &channel, &channel_file, &keys_file, &mut parser)?;
        drop(parser);
        mind::println!("[UPDATER] {}: VERSION {} WRITTEN INTO SLOT {} AGAIN: {} FILES, {} BYTES FROM THE STORE", step, version, self.other(), files.len(), read);
        Ok(())
    }

    /// The releases the block store keeps, newest first, at most 8 (update.wit 1.5 `kept`): each one's bytes those of
    /// its blobs, each counted once; 0 when its tree is not read, which the log says.
    fn releases_kept(&self) -> Vec<api::KeptRelease> {
        let mut releases = self.stored();
        releases.sort_unstable_by(|a, b| b.2.cmp(&a.2));
        let mut buffer = chunk();
        releases.into_iter().take(8).map(|(pin, root, version)| {
            let (mut left, mut seen, mut bytes) = (BLOBS_MAX, BTreeMap::new(), 0u64);
            let read = kept::blobs(&mut Store, &root, &mut buffer, &mut left, |b| if seen.insert(b.digest, ()).is_none() { bytes += b.size; });
            if let Err(e) = read { mind::println!("[UPDATER] STORE: THE BLOBS OF {} NOT READ ({:?})", root, e); bytes = 0; }
            api::KeptRelease { version, pin, root: List::from_slice(&root.to_bytes()).unwrap_or_default(), bytes }
        }).collect()
    }

    fn bundle_dir(&self) -> String { format!("MIND/{}/{}", self.other(), INSTALL) }

    /// The bundle in the staging and its directory removed; `why` in the log when there was one.
    fn drop_bundle(&mut self, why: &str) {
        self.install = None;
        let (dir, path) = (self.bundle_dir(), format!("{}/BUNDLE.ZIP", self.bundle_dir()));
        let had = File::open(&path).is_ok();
        let _ = mind::fs::remove(&path);
        let _ = mind::fs::remove(&dir);
        if had && !why.is_empty() { mind::println!("[UPDATER] INSTALL: THE BUNDLE IN {} REMOVED: {}", dir, why); }
    }

    /// A bundle of `size` bytes with SHA-256 `sha256` begun in the staging, for the gateway's command `command`.
    fn install_begin(&mut self, size: u64, sha256: &str, command: &str) -> Result<u32, Error> {
        let result = (|| {
            self.may_stage()?;
            let sha256 = hex::<32>(sha256.as_bytes()).ok_or(Error::Malformed)?;
            if size == 0 || size > BUNDLE_MAX { return Err(Error::Malformed); }
            self.drop_bundle("ANOTHER BEGUN");
            let (dir, path) = (self.bundle_dir(), format!("{}/BUNDLE.ZIP", self.bundle_dir()));
            waited(&dir, "OPENING", || Dir::create(&format!("MIND/{}", self.other())).and_then(|_| Dir::create(&dir)))?;
            let file = waited(&path, "OPENING", || File::create(&path))?;
            self.handles = self.handles.wrapping_add(1).max(1);
            mind::println!("[UPDATER] INSTALL: A BUNDLE OF {} BYTES, SHA-256 {}, FOR THE GATEWAY'S COMMAND {}: HANDLE {}", size, short(&sha256), command, self.handles);
            self.install = Some(Install { handle: self.handles, size, sha256, command: String::from(command), file, written: 0 });
            Ok(self.handles)
        })();
        result.or_else(|error| self.fail("install", error))
    }

    /// The bundle's bytes at `offset`, at most the bytes written so far: what lay at and past it goes.
    fn install_write(&mut self, handle: u32, offset: u64, bytes: &[u8]) -> Result<(), Error> {
        let result = (|| {
            let install = self.install.as_mut().filter(|i| i.handle == handle).ok_or(Error::Malformed)?;
            if offset > install.written || offset + bytes.len() as u64 > install.size { return Err(Error::Malformed); }
            if offset < install.written {
                mind::println!("[UPDATER] INSTALL: WRITTEN AGAIN FROM BYTE {} OF {}", offset, install.size);
                waited("INSTALL: THE BUNDLE", "SHORTENING", || install.file.truncate(offset as usize))?;
            }
            if !write_at(&mut install.file, offset as usize, bytes, "INSTALL: THE BUNDLE") { return Err(Error::Write); }
            install.written = offset + bytes.len() as u64;
            Ok(())
        })();
        result.or_else(|error| self.fail("install", error))
    }

    /// The bundle checked by size and SHA-256, its release staged as `fetch` stages a source's, and the bundle removed.
    fn install_commit(&mut self, handle: u32) -> Result<u64, Error> {
        if !self.install.as_ref().is_some_and(|i| i.handle == handle) { return self.fail("install", Error::Malformed); }
        let Some(install) = self.install.take() else { return self.fail("install", Error::Malformed) };
        let result = (|| {
            let _ = waited("INSTALL: THE BUNDLE", "FLUSHING", || install.file.flush());
            let whole = install.written == install.size && sha256(&install.file, "INSTALL: THE BUNDLE")? == install.sha256;
            mind::println!("[UPDATER] INSTALL: COMMAND {}: {} OF {} BYTES{}", install.command, install.written, install.size,
                           if whole { ", SHA-256 AS BEGUN" } else { ": NOT THE SIZE OR SHA-256 BEGUN" });
            drop(install.file);
            if !whole { return Err(Error::Digest); }
            let bundle = Bundle::open(&format!("{}/BUNDLE.ZIP", self.bundle_dir()))?;
            mind::println!("[UPDATER] INSTALL: THE BUNDLE HOLDS {} FILES", bundle.len());
            self.stage(&Source::Bundle(bundle), Held::Bundle, None)
        })();
        self.drop_bundle("");
        match result { Ok(version) => { self.failure.clear(); Ok(version) } Err(error) => self.fail("install", error) }
    }

    /// On a trial boot the kernel restarts the machine at its deadline unless init confirmed the boot: once init says it
    /// did, or past that deadline, the record says so on the disk; `why` says which.
    // A trial init refused (801-UPD-0037): its reason kept in system/updater/refused for the slot before to report (S2), the
    // trial spent on the disk so that the next boot falls back to that slot at once, and init asked to restart.
    fn refused(&mut self, boot: &init::Boot) {
        let why = if boot.why.as_str().is_empty() { "NO REASON GIVEN" } else { boot.why.as_str() };
        mind::println!("[UPDATER] INIT REFUSED THE TRIAL BOOT: {}", why);
        let read = self.records_read(true);
        let records = read.unwrap_or_default();
        let fallback = plan::newest(records).map_or(0, |(_, r)| r.fallback);
        let version = if self.running == 0 { String::from("not known") } else { format!("{}", self.running) };
        let log = if boot.log == 0 { String::from("none") } else { format!("log:boot{:04}.log", boot.log) };
        let kept = keep_refusal(&version, self.slot, fallback, why, &log);
        mind::println!("[UPDATER] THE REASON {} {} (VERSION {}, THIS BOOT'S LOG {})", if kept { "KEPT IN" } else { "NOT WRITTEN TO" }, REFUSED, version, log);
        match plan::spend(records, self.slot) {
            Some(write) => match self.write_record(write, true) {
                Ok(()) => mind::println!("[UPDATER] SLOT {} SPENT: THE NEXT BOOT FALLS BACK TO SLOT {}", slot_name(self.slot), slot_name(fallback)),
                Err(_) => mind::println!("[UPDATER] SLOT {} NOT SPENT, ITS RECORD NOT WRITTEN: THE BOOTLOADER COUNTS ITS TRIES", slot_name(self.slot)),
            },
            None if read.is_err() => mind::println!("[UPDATER] SLOT {} NOT SPENT, THE RECORDS NOT READ: THE BOOTLOADER COUNTS ITS TRIES", slot_name(self.slot)),
            None => mind::println!("[UPDATER] SLOT {}: NO TRY LEFT TO SPEND", slot_name(self.slot)),
        }
        let _ = self.restart();
    }

    /// Slot `other`'s trial fell back to this one (801-UPD-0044): when the kernel stopped it on a fault or at its deadline,
    /// init holds the kernel's record; when the platform's watchdog restarted it, init holds its mark (801-UPD-0045). Either
    /// is kept here as that trial's refusal the way init's are (801-UPD-0037), so that the agent reports it until a trial
    /// is confirmed (801 S2). Asked before any request is served, so that the state names it from the first answer on.
    /// `version` is the other slot's (0: not known).
    /// Whether `init` answered: else a later boot asks again.
    fn fell_back(&mut self, version: u64, restarted: bool) -> bool {
        let (other, asked) = (plan::other(self.slot), mind::time::uptime_ms());
        let fault = loop {
            match wire::with_timeout(ASK_MS as u32, || init::last_fault(Endpoint(SLOT_LIFECYCLE))) {
                Err(mind::sys::Error::Other(ERR_TIMEOUT)) if mind::time::uptime_ms() - asked < FAULT_WAIT_MS => continue,
                Ok(Ok(fault)) => break Some(fault),
                Ok(Err(_)) => break None,
                Err(error) => { mind::println!("[UPDATER] SLOT {}'S TRIAL FELL BACK TO THIS SLOT; INIT DID NOT SAY HOW IT ENDED ({:?})", slot_name(other), error); return false }
            }
        };
        use init::FaultKind::*;
        let (slot, why) = match fault {
            Some(fault) => {
                let how = match fault.kind { Panic => "IN ITS PANIC", Exception => "ON AN EXCEPTION IN THE KERNEL", InitExited => "AS INIT EXITED", Unexpected => "ON AN INTERRUPT WITH NO HANDLER",
                                             Deadline => "AT ITS DEADLINE", Unknown => "ON A FAULT OF A KIND NOT NAMED" };
                (fault.slot, format!("THE KERNEL STOPPED THE TRIAL {}: {}", how, fault.line.as_str()))
            }
            // No record: a run the watchdog restarted, by the slot its mark names.
            None => match wire::with_timeout(ASK_MS as u32, || init::last_run(Endpoint(SLOT_LIFECYCLE))) {
                Ok(Ok(run)) if run.watchdog => (run.slot, String::from(WATCHDOG_WHY)),
                // No mark: the run restarted was the boot before this first one after the fallback, the trial's (801-UPD-0046).
                Ok(Err(init::Error::NotFound)) if restarted => ((if other == b'A' { BOOT_SLOT_A } else { BOOT_SLOT_B }) as u8, String::from(WATCHDOG_WHY)),
                _ => { mind::println!("[UPDATER] SLOT {}'S TRIAL FELL BACK TO THIS SLOT; THE KERNEL RECORDED NO FAULT OF ITS RUN, NOR THE WATCHDOG A RESTART", slot_name(other)); return true }
            },
        };
        if slot as u32 != if other == b'A' { BOOT_SLOT_A } else { BOOT_SLOT_B } {
            mind::println!("[UPDATER] SLOT {}'S TRIAL FELL BACK TO THIS SLOT; WHAT ENDED THE LAST RUN WAS ANOTHER SLOT'S: NOT ITS REASON", slot_name(other));
            return true;
        }
        let version = if version == 0 { String::from("not known") } else { format!("{}", version) };
        let kept = keep_refusal(&version, other, self.slot, &why, "not known");
        self.failure = format!("version {} in slot {}, falling back to slot {}: {}", version, slot_name(other), slot_name(self.slot), why);
        mind::println!("[UPDATER] SLOT {}'S TRIAL OF VERSION {} FELL BACK TO THIS SLOT: {}; {} {}", slot_name(other), version, why, if kept { "KEPT IN" } else { "NOT WRITTEN TO" }, REFUSED);
        true
    }

    // A trial refused before (801-UPD-0037): said at start, and the update state's failure until a trial is confirmed.
    fn refused_before(&mut self) {
        let Some((what, why)) = refusal() else { return };
        mind::println!("[UPDATER] A TRIAL REFUSED BEFORE ({}): {}; {}", REFUSED, what, why);
        self.failure = format!("{}: {}", what.strip_prefix("refused ").unwrap_or(&what), why);
    }

    /// The block store for kept releases, opened once, then the running release kept. A store that does not answer, for one
    /// while it mounts, is asked again from the loop every STORE_MS, and the updater serves meanwhile (801-UPD-0065).
    /// The releases it no longer keeps go first, so that their share of the quota is free for the running one (351-UPD-0061).
    fn keep_store(&mut self) {
        // At first it may still be starting; asked again, a store that is up answers at once, and no client waits long.
        let patience = if self.store_at.take().is_none() { 3_000 } else { 250 };
        if self.store.is_none() {
            match Store::open(patience) {
                Ok(store) => {
                    mind::println!("[UPDATER] STORE: RELEASES ARE KEPT IN THE BLOCK STORE");
                    (self.store, self.store_since) = (Some(store), mind::time::uptime_ms());
                }
                Err(store::Closed::Silent) => return self.store_silent(),
                Err(store::Closed::Never(why)) => mind::println!("[UPDATER] STORE: {}: NO RELEASE IS KEPT THERE", why),
            }
        }
        if !self.stored().iter().any(|r| r.2 == self.running) { self.trim(); }
        self.keep_running();
        self.trim();
        if store::silent() { self.store_silent(); }
    }

    // The store did not answer: closed until the loop asks it again; said once until it was open again.
    fn store_silent(&mut self) {
        if self.store.take().is_some() || !self.store_said { mind::println!("[UPDATER] STORE: NOT ANSWERING YET; RELEASES ARE KEPT ONCE IT DOES"); }
        (self.store_said, self.store_at) = (true, Some(mind::time::uptime_ms() + STORE_MS));
    }

    /// Whether the record on the disk is as init's word asks, so that nothing is left to do. One that could not be read
    /// or written is tried again by the main loop, the slot on trial until then; said once (`said`, 100005-UPD-0070).
    fn confirm(&mut self, why: &str, said: bool) -> bool {
        let written = self.records_read(false).and_then(|records| {
            if plan::confirm(records, self.slot, 0).is_none() { return Ok(None); }
            let keys = self.keys_to_hold(records);
            let Some(write) = plan::confirm(records, self.slot, keys) else { return Ok(None) };
            self.write_record(write, false).map(|()| Some((keys, records)))
        });
        match written {
            Ok(None) => {
                mind::println!("[UPDATER] SLOT {}: THE RECORD NEEDS NO CONFIRMATION", slot_name(self.slot));
                self.keep_store();
                true
            }
            Ok(Some((keys, records))) => {
                if said { self.failure.clear(); }
                mind::println!("[UPDATER] SLOT {} CONFIRMED ON THE DISK: {}", slot_name(self.slot), why);
                // A trial refused before is answered by this one (801-UPD-0037).
                if mind::fs::remove(REFUSED).is_ok() { mind::println!("[UPDATER] {} REMOVED: A TRIAL WAS CONFIRMED SINCE", REFUSED); }
                if keys > plan::keys(records) { mind::println!("[UPDATER] KEY FILE VERSION {} IN THE RECORDS: A SLOT WITH A LOWER ONE IS NOT BOOTED (MC-9.6)", keys); }
                self.raise_floor();
                self.keep_store();
                true
            }
            Err(error) => {
                if !said { let _ = self.fail::<()>("confirm", error); mind::println!("[UPDATER] SLOT {} NOT CONFIRMED ON THE DISK YET: TRIED AGAIN EVERY {} S", slot_name(self.slot), plan::CONFIRM_AGAIN_MS / 1000); }
                false
            }
        }
    }

    /// The key file version the confirmation writes into the records (351-UPD-0029): the running slot's, never lower
    /// than theirs. When it rises, the other slot gets the key files the updater trusts first if a boot key they name
    /// signed its manifest, and stays a fallback; otherwise it is not booted from then on, which the log says.
    fn keys_to_hold(&self, records: [Option<Record>; 2]) -> u64 {
        let held = plan::keys(records);
        let parser = parser();
        let running = match slot_keys(slot_name(self.slot), 0, parser.endpoint()) {
            Ok(keys) => keys.version,
            Err(refusal) => { mind::println!("[UPDATER] SLOT {}: {}: THE RECORDS' KEY FILE VERSION STAYS", slot_name(self.slot), refusal); return held; }
        };
        if running <= held { return held; }
        let other = self.other();
        if slot_keys(other, running, parser.endpoint()).is_err() {
            let read = |name: &str, limit: usize| slot_file(other, name, limit);
            if let (Some(manifest), Some(signature)) = (read("MANIFEST", MANIFEST_MAX), read("MANIFEST.SIG", 64)) {
                if !self.refresh_keys(other, &manifest, &signature) {
                    mind::println!("[UPDATER] SLOT {}: SIGNED BY NO BOOT KEY OF KEY FILE VERSION {}: NOT A FALLBACK FROM NOW ON", other, running);
                }
            }
        }
        running
    }

    /// The version floor raised (351-UPD-0024), as `plan::raise` says: a record of its own, written like the others.
    fn raise_floor(&self) {
        if self.slot == 0 { return; }
        // The running slot's version as its manifest names it, the one the bootloader compares: never a floor above it.
        let version = File::open(&format!("MIND/{}/MANIFEST", slot_name(self.slot))).ok().filter(|f| f.size() <= MANIFEST_MAX).and_then(|f| {
            let mut text = alloc::vec![0u8; f.size()];
            (f.read_at(0, &mut text) == Ok(text.len()) && mind::sha256::digest(&text) == self.manifest).then(|| plan::manifest_version(&text))
        }).unwrap_or(0);
        let Ok(records) = self.records_read(false) else { mind::println!("[UPDATER] VERSION FLOOR: THE RECORDS NOT READ"); return };
        let Some(write) = plan::raise(records, self.slot, self.minimum, version) else { return };
        match self.write_record(write, false) {
            Ok(()) => mind::println!("[UPDATER] VERSION FLOOR {} RAISED TO {}: A SLOT BELOW IT IS NOT BOOTED (MC-9.4)", plan::floor(records), write.1.floor),
            Err(_) => mind::println!("[UPDATER] VERSION FLOOR: NOT WRITTEN"),
        }
    }

    /// The key files the updater trusts written into `slot` over its own (351-UPD-0029), when a boot key they name signed
    /// its manifest: the root changes before it, then the key file. Whether they were.
    fn refresh_keys(&self, slot: &str, manifest: &[u8], signature: &[u8]) -> bool {
        let Some((keys, file)) = &self.trusted else { return false };
        if !boot_signed(keys, manifest, signature) { return false; }
        let roots = kept_roots(keys.version);
        if roots.len() > keychain::ROTATIONS_MAX { return false; }
        let write = |name: &str, data: &[u8]| File::create(&format!("MIND/{}/{}", slot, name)).is_ok_and(|mut f| f.write_at(0, data) == Ok(data.len()) && f.flush().is_ok());
        let written = keychain::ROTATIONS.iter().zip(&roots).all(|(name, data)| write(name, data)) && write("KEYS", file);
        for name in &keychain::ROTATIONS[roots.len()..] { let _ = mind::fs::remove(&format!("MIND/{}/{}", slot, name)); }
        if written { mind::println!("[UPDATER] SLOT {}: KEY FILE VERSION {} WRITTEN THERE, A BOOT KEY OF WHICH SIGNED ITS MANIFEST", slot, keys.version); }
        written
    }

    /// Whether `version` is the one a trial refused (801-UPD-0055): a check by itself, automatic or the cable's, stages and
    /// applies it no more, so the slot it fell back to does not try it again at each boot; a newer one is taken, and
    /// `update apply` still applies it. Said once.
    fn refused_again(&mut self, version: u64) -> bool {
        if version == 0 || version != refused_version() { return false; }
        // The check found it and cleared the state's failure: the refusal stays the failure until a trial is confirmed.
        if let Some((what, why)) = refusal() { self.failure = format!("{}: {}", what.strip_prefix("refused ").unwrap_or(&what), why); }
        if self.refused_said != version {
            mind::println!("[UPDATER] VERSION {} WAS REFUSED ON TRIAL ({}): NOT STAGED OR APPLIED AGAIN BY ITSELF; A NEWER RELEASE IS", version, REFUSED);
            self.refused_said = version;
        }
        true
    }

    /// Why a person's request was refused stays what `update` says while a second one counts, whatever a check by itself
    /// found meanwhile: without a network each ends in a failure of its own, twice a minute (310-UPD-0066).
    fn still_asked(&mut self) {
        if self.layout_asked.is_some_and(|(v, at)| plan::may_ask_again(at, mind::time::uptime_ms()) && v == self.staged) { self.failure = self.layout_why.clone(); }
    }

    // What update.txt asks it to do by itself; whether to try again soon, since the source did not answer. The cable's
    // directory, if update.txt names it, is taken by `cable` instead, whatever `automatic` says.
    fn automatic(&mut self) -> bool {
        let what = self.config.automatic;
        if what == Automatic::None || self.config.source.is_none() { return false; }
        if matches!(&self.config.source, Some(Source::Directory(dir)) if dir.trim_end_matches('/') == CABLE) { return false; }
        let unanswered = |result: Result<(), Error>| matches!(result, Err(Error::Network | Error::NoParser));
        let checked = self.check();
        let version = checked.as_ref().map_or(0, |offer| offer.version);
        let checked = checked.map(drop);
        if checked.is_err() || what == Automatic::Check { return unanswered(checked); }
        if self.refused_again(version) { return false; }
        // In a crowded store the release running now takes the older one's place first: a minute after its start (351-UPD-0072).
        if self.crowded && self.held_still() { return true; }
        let fetched = self.fetch().map(drop);
        if fetched.is_err() || what == Automatic::Fetch { return unanswered(fetched); }
        let tries = self.config.tries;
        let _ = self.apply(tries, plan::Asker::Unattended);
        false
    }

    /// The cable's directory (801-UPD-0039, the maintainer's decision of 2026-11-14: the cable updates all code with no
    /// permission word): once its channel's timestamp changed since the last look, its release is staged and applied with
    /// every check of any source's (MC-9.2–9.4), whatever update.txt says. A directory with no timestamp costs one open; a
    /// refused release is said once, until its timestamp changes.
    fn cable(&mut self) {
        let Ok(file) = File::open(&format!("{}/timestamps/{}", CABLE, self.config.channel)) else { return };
        let mut bytes = alloc::vec![0u8; file.size().min(TIMESTAMP_MAX)];
        if file.read_at(0, &mut bytes) != Ok(bytes.len()) { return; }
        let digest = mind::sha256::digest(&bytes);
        if digest == self.cable_seen { return; }
        self.cable_seen = digest;
        mind::println!("[UPDATER] THE CABLE'S {}: A NEW TIMESTAMP OF CHANNEL {}", CABLE, self.config.channel);
        // Checked, fetched and applied as an automatic run is, with the cable's directory lent as the source: the same lines.
        let own = self.config.source.replace(Source::Directory(String::from(CABLE)));
        let staged = match self.check() { Ok(offer) if self.refused_again(offer.version) => Err(Error::Older), Ok(_) => self.fetch(), Err(error) => Err(error) };
        self.config.source = own;
        match staged {
            Ok(_) => { let tries = self.config.tries; let _ = self.apply(tries, plan::Asker::Unattended); }
            // A release still being put (a file missing or short) is looked at again at the next turn.
            Err(Error::Missing | Error::Digest | Error::Network) => self.cable_seen = [0; 32],
            Err(_) => {}
        }
    }
}

// Who asks: the shell's own client (badge 0) for the person before it, any other for nobody there (310-UPD-0066).
fn asker(badge: u16) -> plan::Asker { if badge == 0 { plan::Asker::Person } else { plan::Asker::Unattended } }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    // A live system (352-UPD-0047): its volume is the installer's medium, read-only in memory, so no slot is filled there.
    let live = info.boot_volume.kind == VOLUME_ELTORITO;
    let slot = match info.boot_slot.slot { _ if live => 0, BOOT_SLOT_A => b'A', BOOT_SLOT_B => b'B', _ => 0 };
    let mut updater = Updater { config: config(), slot, trial: info.boot_slot.trial != 0, manifest: info.boot_slot.manifest, running: 0, staged: 0, minimum: 0, held: None,
                                failure: String::new(), install: None, handles: 0, store: None, trusted: None, stamp_seen: 0,
                                order_seen: 0, order_refused: None, cable_seen: [0; 32], refused_said: 0, layout_asked: None, layout_why: String::new(), store_at: None, store_said: false, crowded: false, store_since: 0 };
    // The highest timestamp version taken before (351-UPD-0028): a lower one is refused.
    updater.stamp_seen = kept_stamp(&updater.config.channel);
    // The recovery orders applied before (351-UPD-0030): one not above them is refused.
    updater.order_seen = order_applied(&kept_orders(), &updater.config.channel);
    if updater.order_seen > 0 { mind::println!("[UPDATER] RECOVERY ORDER {} OF CHANNEL {} APPLIED BEFORE ({})", updater.order_seen, updater.config.channel, ORDERS); }
    if updater.stamp_seen > 0 { mind::println!("[UPDATER] TIMESTAMP VERSION {} OF CHANNEL {} FROM {}, TAKEN BEFORE", updater.stamp_seen, updater.config.channel, STAMP); }
    if keys::ROOT_TEST_KEYS {
        mind::println!("[UPDATER] KEYS: THE TEST ROOT KEYS");
    }
    // The trial is confirmed on the disk only once init says it confirmed the boot, asked every ASK_MS: while init holds
    // it for the Effector server's word, and when init cannot say, it stays a trial (801-UPD-0037).
    let (mut waiting, mut ask_at) = (false, None);
    if slot == 0 {
        if live { mind::println!("[UPDATER] A LIVE SYSTEM: ITS VOLUME IS READ-ONLY IN MEMORY, NO SLOT TO FILL"); }
        else { mind::println!("[UPDATER] BOOTED FROM THE VOLUME'S ROOT: NO SLOT TO FILL"); }
        // The key file kept, read only when there is one: a boot from the root starts no parser for nothing.
        if [TRUSTED, TRUSTED_NEW].iter().any(|path| File::open(path).is_ok()) { updater.trust_kept(parser().endpoint()); }
    } else {
        // Both slots' channels through one parser: a session's helper may hold the updater's one endpoint for a moment
        // after it ends (109-KRN-0133).
        let parser = parser();
        updater.trust_kept(parser.endpoint());
        let kept = updater.kept(slot_name(slot), Some(updater.manifest), parser.endpoint());
        updater.slot_period(parser.endpoint());
        let (running, minimum) = kept.map_or((0, 0), |c| (c.version, c.minimum));
        updater.running = running; updater.minimum = minimum;
        let other = updater.kept(updater.other(), None, parser.endpoint()).map_or(0, |c| c.version);
        drop(parser);
        updater.staged = if other > running { other } else { 0 };
        updater.say_other_formats();
        let records = updater.records_read(true).unwrap_or_default();
        let recorded = plan::newest(records);
        mind::println!("[UPDATER] SLOT {}{}, VERSION {}; THE NEWER RECORD: {}", slot_name(slot), if updater.trial { " ON TRIAL" } else { "" },
            if running == 0 { String::from("NOT KNOWN") } else { format!("{}", running) },
            recorded.map_or(String::from("NONE"), |(_, r)| format!("SLOT {} {}, FLOOR {}", r.slot as char, if r.confirmed { "CONFIRMED" } else { "NOT CONFIRMED" }, plan::floor(records))));
        if let Some(channel) = kept { updater.hold(channel, Held::Slot(slot)); }
        updater.raise_floor();
        // A transfer a restart cut is not resumed: the gateway begins it again.
        updater.drop_bundle("LEFT BY A RESTART");
        // 351-UPD-0033: releases kept in the block store, once the running slot is confirmed; a trial opens it at its confirmation (000-UPD-0054).
        if !updater.trial { updater.keep_store(); }
        updater.refused_before();
        // The newer record names the other slot's trial, unconfirmed, falling back to this one: it ended here.
        // It is taken at the first boot after it, so that a later restart of this slot's own run is not taken for the trial's.
        match plan::newest(updater.records_read(true).unwrap_or_default()) {
            Some((_, r)) if !updater.trial && r.slot == plan::other(slot) && !r.confirmed && r.fallback == slot => {
                if fell_back_taken() == Some(r.sequence) {
                    mind::println!("[UPDATER] SLOT {}'S TRIAL FELL BACK TO THIS SLOT AT AN EARLIER BOOT (RECORD {}): WHAT ENDED IT WAS ASKED THEN", slot_name(r.slot), r.sequence);
                } else {
                    let asked = updater.fell_back(other, info.boot_flags & BOOT_WATCHDOG_RESTARTED != 0);
                    if asked && !keep_fell_back(r.sequence) { mind::println!("[UPDATER] {} NOT WRITTEN: A LATER BOOT ASKS AGAIN HOW THE TRIAL ENDED", FELL_BACK); }
                }
            }
            _ => {}
        }
        if updater.trial {
            mind::println!("[UPDATER] TRIAL BOOT: CONFIRMED ON THE DISK ONLY ONCE INIT CONFIRMS IT");
            (waiting, ask_at) = (true, Some(0));
        }
    }
    let (mut next_automatic, mut said, mut unconfirmed) = (Some(0), false, false);
    // The cable's directory, looked at from the start in a slot (801-UPD-0039).
    let mut next_cable = (slot != 0).then_some(0);
    if slot != 0 { mind::println!("[UPDATER] SOURCE {} (THE CABLE'S, 801-LNK-0044): ALWAYS, AUTOMATIC APPLY", CABLE); }
    let mut scratch: alloc::boxed::Box<[u8; api::REQUEST_MAX]> = alloc::vec![0u8; api::REQUEST_MAX].into_boxed_slice().try_into().unwrap();
    loop {
        let now = mind::time::uptime_ms();
        // init answers at once (init.wit 1.13): confirmed, refused, or deciding while it waits for the Effector server.
        if ask_at.is_some_and(|at| now >= at) {
            ask_at = None;
            match wire::with_timeout(ASK_MS as u32, || init::boot(Endpoint(SLOT_LIFECYCLE))) {
                Ok(Ok(boot)) if boot.trial && boot.confirmed => {
                    (waiting, unconfirmed) = if updater.confirm("INIT CONFIRMED THE TRIAL BOOT", unconfirmed) { (false, false) } else { (true, true) };
                    if waiting { ask_at = Some(now + plan::CONFIRM_AGAIN_MS); }
                }
                Ok(Ok(boot)) if boot.trial && boot.deciding => {
                    if !said { said = true; mind::println!("[UPDATER] INIT HOLDS THE TRIAL BOOT FOR THE EFFECTOR SERVER'S WORD: NOT CONFIRMED UNTIL THEN"); }
                    ask_at = Some(now + ASK_MS);
                }
                // Refused: the trial spent, its reason kept, and the machine restarted into the slot before.
                Ok(Ok(boot)) if boot.trial => { (waiting, next_automatic) = (false, None); updater.refused(&boot); }
                Ok(Ok(_)) => { waiting = false; updater.keep_store(); }
                Err(mind::sys::Error::Other(ERR_TIMEOUT)) => ask_at = Some(now + ASK_MS),
                other => {
                    if !said { said = true; mind::println!("[UPDATER] INIT DOES NOT SAY HOW THE BOOT WENT ({:?}): NOT CONFIRMED, ASKED AGAIN", other.map(|r| r.map(|b| (b.trial, b.confirmed)))); }
                    ask_at = Some(now + ASK_MS * 10);
                }
            }
        }
        // Nothing automatic while the trial waits: the other slot is its fallback until then.
        if !waiting && next_automatic.is_some_and(|at| now >= at) {
            let again = updater.automatic().then_some(RETRY_MS);
            updater.still_asked();
            let every = (updater.config.every_ms > 0).then_some(updater.config.every_ms);
            next_automatic = [again, every].into_iter().flatten().min().map(|ms| mind::time::uptime_ms() + ms);
        }
        // The cable's directory (801-UPD-0039), never while the trial waits.
        if !waiting && next_cable.is_some_and(|at| now >= at) {
            updater.cable();
            updater.still_asked();
            next_cable = Some(mind::time::uptime_ms() + CABLE_MS);
        }
        // A store that did not answer (801-UPD-0065), or that left a call of the last request or check unanswered.
        if store::silent() && updater.store.is_some() { updater.store_silent(); }
        if !waiting && updater.store_at.is_some_and(|at| now >= at) { updater.keep_store(); }
        let wake = [ask_at, if waiting { None } else { next_automatic }, if waiting { None } else { next_cable }, if waiting { None } else { updater.store_at }].into_iter().flatten().min();
        let wait = wake.map_or(0, |at| at.saturating_sub(mind::time::uptime_ms()).clamp(1, u32::MAX as usize) as u32);
        // Requests are checked against idl/update.wit before they are served (MC-2.4).
        let Ok(request) = Endpoint::SERVICE.recv_timeout(RECEIVED, wait) else { continue };
        // A call is answered as its badge allows (rights.rs): the Effector gateway's client (BADGE_UPDATE_GATEWAY, update.wit
        // 1.2) stages, activates or hands over a release only while init's remote-update counts, asked at each such request
        // so that the owner's change holds at once (751-KRN-0185); the reading client (BADGE_UPDATE_READ, 2.1) asks status,
        // metadata and kept alone (100003-UPD-0052).
        use rights::Call::{Bundle, Change, Check};
        let rule = |call| rights::rule(call, request.badge, mind::process::BADGE_UPDATE_GATEWAY);
        let may = |call, what: &str| -> Result<(), Error> {
            match rule(call) {
                rights::Rule::Answer => Ok(()),
                rights::Rule::Deny => {
                    let why = if call == Bundle && request.badge == 0 { "ONLY THE EFFECTOR GATEWAY HANDS OVER A BUNDLE (MC-12.6)" }
                        else { "THIS CLIENT MAY ONLY READ THE UPDATER'S STATE (MC-3.11)" };
                    mind::println!("[UPDATER] {} REFUSED (BADGE {}, PID {}): {}", what, request.badge, request.sender, why);
                    Err(Error::Denied)
                }
                rights::Rule::WhileRemoteUpdate => match wire::with_timeout(ASK_MS as u32, || init::mode(Endpoint(SLOT_LIFECYCLE))) {
                    Ok(Ok(modes)) if modes.remote_update => Ok(()),
                    other => {
                        let why = if matches!(other, Ok(Ok(_))) { "REMOTE-UPDATE IS OFF" } else { "INIT DID NOT SAY" };
                        mind::println!("[UPDATER] {} REFUSED TO THE EFFECTOR GATEWAY (PID {}): {} (MC-12.6)", what, request.sender, why);
                        Err(Error::Denied)
                    }
                },
            }
        };
        let _ = match api::decode(&request, RECEIVED, &mut scratch) {
            Ok((api::Request::Check, call)) => { let offer = may(Check, "CHECK").and_then(|()| updater.check()); api::reply_check(call, offer.as_ref().map_err(|e| *e)) }
            Ok((api::Request::Fetch, call)) => api::reply_fetch(call, may(Change, "FETCH").and_then(|()| updater.fetch())),
            Ok((api::Request::Apply { tries }, call)) => api::reply_apply(call, may(Change, "APPLY").and_then(|()| updater.apply(tries, asker(request.badge)))),
            Ok((api::Request::Rollback, call)) => api::reply_rollback(call, may(Change, "ROLLBACK").and_then(|()| updater.rollback())),
            Ok((api::Request::Status, call)) => api::reply_status(call, &updater.state()),
            Ok((api::Request::Metadata, call)) => api::reply_metadata(call, &updater.metadata()),
            Ok((api::Request::Kept, call)) => api::reply_kept(call, &updater.releases_kept()),
            Ok((api::Request::InstallBegin { size, sha256, command }, call)) =>
                api::reply_install_begin(call, may(Bundle, "INSTALL-BEGIN").and_then(|()| updater.install_begin(size, sha256.as_str(), command.as_str()))),
            Ok((api::Request::InstallWrite { handle, offset, bytes }, call)) => {
                // The gateway's word is asked at begin and at commit, not at each piece.
                let written = if rule(Bundle) == rights::Rule::Deny { Err(Error::Denied) } else { updater.install_write(handle, offset, bytes) };
                api::reply_install_write(call, written)
            }
            Ok((api::Request::InstallCommit { handle }, call)) =>
                api::reply_install_commit(call, may(Bundle, "INSTALL-COMMIT").and_then(|()| updater.install_commit(handle))),
            // 2.2 (351-UPD-0062): the version the user said yes to, named at each step.
            Ok((api::Request::Plan { version }, call)) => { let plan = may(Check, "PLAN").and_then(|()| updater.plan(version)); api::reply_plan(call, plan.as_ref().map_err(|e| *e)) }
            Ok((api::Request::FetchVersion { version }, call)) => api::reply_fetch_version(call, may(Change, "FETCH").and_then(|()| updater.fetch_version(Some(version)))),
            Ok((api::Request::ApplyVersion { staged }, call)) => api::reply_apply_version(call, may(Change, "APPLY").and_then(|()| updater.apply_version(staged.tries, Some(staged.version), asker(request.badge)))),
            Err(reason) if request.is_call => wire::reject(reason),
            Err(_) => Ok(()),
        };
    }
}
