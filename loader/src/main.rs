#![no_std]
#![no_main]
// loader: reads application ELFs from disk via vfs_server and starts them (SPAWN) at the request of the shell or
// programs; the kernel stores no application images. The loader decides which client capabilities an application gets.
#[path = "../../common/page.rs"]
mod page;
use page::Page;
#[path = "../../common/words.rs"]
mod words;
use words::{Pace, Window, Word, Words};
#[path = "../../common/images.rs"]
mod images;
use core::fmt::Write;
use mind::abi::*;
use mind::fs::{self, File};
use mind::idl::codec::{List, Text};
use mind::idl::{loader, wire};
use mind::ipc::{self, Endpoint};
use mind::mem::Pages;
use mind::process::{grant, grant_moved, Image, Quota};
use mind::sys::Error;
use mind::util::FixedBuf;

const RECEIVED_CAP: usize = 9;
const APP_ENDPOINTS: u16 = 4; // endpoints an application may create: loader's policy for each program
const PKG_ENDPOINTS: u16 = 32; // endpoints an installed package whose manifest names helpers may create (264-KRN-0358)
const APP_MEMORY_MAX: u32 = 1024; // MiB of private memory a program may ask for (the frame pool limits it further)
const WORKERS_QUOTA: u16 = 255; // the task quota of a program named there: the kernel allows one worker per online CPU, two on one
// Loader's own slots (granted by init): its endpoint, client endpoints passed on to applications, spawn privilege.
const OWN_RTC: usize = 2; const OWN_VFS: usize = 3; const OWN_AUDIO: usize = 4; const OWN_TTS: usize = 6;
const OWN_DIRS: usize = 7; // vfs_server's client badged BADGE_OWNERS: it alone opens system/own/ (000-KRN-0170)
const OWN_ROOT: &str = "system/own"; // the programs' own directories, one by name
const OWN_STORE: usize = 10; // storefs's client badged BADGE_OWNERS: it alone opens the volume mind::fs::OWN_VOLUME (311-KRN-0237)
const STORE_TXT: &str = "store.txt"; // the owner's word that they are in the store: a line `own store`
const OWN_SECRETS: usize = 8; // keystore's client badged BADGE_KEY_LOADER: it asks for each program's secrets client (000-KRN-0182)
// Helpers (1.8, 109-KRN-0096): programs that serve one caller and hold nothing but its endpoint.
const HELPER_MEMORY_MIB: u16 = 5; // `parse`'s whole .bss (4.04 MiB) and room: past 2 MiB it is lazy and the helper's own to pay (000-KRN-0431)
const HELPERS_EACH: usize = 4; // live helpers a caller may have at once
const HELPERS: usize = 32;
// Package helpers (1.13, 264-KRN-0358): programs inside a caller's own signed package, charged to that caller.
const PKG_HELPERS_EACH: usize = 16;
const PKG_HELPERS: usize = 64;
// Programs the loader started, by caller, that the caller may end (1.11, 800-KRN-0138): the last STARTED that live.
const STARTED: usize = 64;
const RUNNING: usize = 128;

// Program name -> file: "clock" -> clock.elf; a path with a dot or directory is used as is.
fn path_for(name: &[u8], path: &mut FixedBuf<64>) -> Result<(), Error> {
    let text = core::str::from_utf8(name).map_err(|_| Error::Invalid)?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_graphic()) { return Err(Error::Invalid); }
    let _ = if text.contains('.') || text.contains('/') { write!(path, "{}", text) } else { write!(path, "{}.elf", text) };
    Ok(())
}

// Task name for ps: file name without directory and .elf extension, lowercased.
fn task_name(path: &[u8]) -> FixedBuf<NAME_MAX> {
    let file = path.rsplit(|&b| b == b'/').next().unwrap_or(path);
    let stem = if file.len() > 4 && file[file.len() - 4..].eq_ignore_ascii_case(b".elf") { &file[..file.len() - 4] } else { file };
    let mut name = FixedBuf::new();
    for &byte in stem.iter().take(NAME_MAX) { let _ = name.write_char(byte.to_ascii_lowercase() as char); }
    name
}

// Whole-file threshold below which `.mind_request` section fallback is permitted for crates without PT_NOTE (262-KRN-0356).
const IMAGE_SECTION_FALLBACK_MAX: usize = 8 * 1024 * 1024;

// What the program asks for: its ELF64 PT_NOTE `MINDREQ2` (`mind::request!`, 262-KRN-0356, 100005-KRN-0416); `MINDREQ1`
// and malformed notes are refused by name. Whole-file `< 8 MiB` images without PT_NOTE fall back to `.mind_request`.
fn request_flags(read: &mut dyn FnMut(usize, &mut [u8]) -> usize, allow_small_section_fallback: bool) -> Result<(u32, u32, u32), &'static str> {
    mind::process::elf_requests_with_fallback(read, allow_small_section_fallback)
}

// Whether debug mode is on, asked at every launch; the log says when it changes.
fn debug_mode() -> bool {
    use core::sync::atomic::{AtomicU8, Ordering};
    static SEEN: AtomicU8 = AtomicU8::new(0); // 0: not looked at yet, 1: off, 2: on
    let on = mind::debug::check();
    let now = if on { 2 } else { 1 };
    let before = SEEN.swap(now, Ordering::Relaxed);
    if before != now && (on || before != 0) {
        mind::println!("[LOADER] DEBUG MODE {} ({}): {}", if on { "ON" } else { "OFF" }, mind::debug::FILE,
                       if on { "WHAT PROGRAMS PRINT GOES TO THE SYSTEM LOG" } else { "PROGRAMS LOG AS BEFORE" });
    }
    on
}

// A file error as the loader reports it: a drive that does not answer stays ERR_IO, not an invalid program (211-KRN-0050).
fn file_error(error: fs::Error) -> Error { if error == fs::Error::Io { Error::Other(ERR_IO) } else { error.into() } }

// Applications installed under data/apps/ (750-KRN-0169, 750-UPD-0019): only the version `data/apps/<name>/current`
// names runs, and only as its signed MANIFEST lists it under a key the owner trusts for that name.
const APPS: &str = "data/apps/"; // mind::effector::APPS_DIR and its separator
const _: () = assert!(APPS.len() == mind::effector::APPS_DIR.len() + 1);
#[cfg(target_arch = "x86_64")] const APP_ARCH: apppkg::Arch = apppkg::Arch::X86_64;
#[cfg(target_arch = "aarch64")] const APP_ARCH: apppkg::Arch = apppkg::Arch::Aarch64;
const APP_KEYS: usize = 16; // trusted keys taken for one name

// An installed program: its application's name, its file in the package, and the version's directory.
#[derive(Clone, Copy)]
struct Installed { name: FixedBuf<32>, file: FixedBuf<128>, dir: FixedBuf<64>, version: u64 }

fn identity_for(task: &str, app: Option<&Installed>) -> FixedBuf<64> {
    let mut out = FixedBuf::new();
    if let Some(app) = app {
        let file = app.file.as_str();
        let stem = if file.len() > 4 && file.as_bytes()[file.len() - 4..].eq_ignore_ascii_case(b".elf") { &file[..file.len() - 4] } else { file };
        let _ = write!(out, "{}/", app.name.as_str());
        for b in stem.bytes() { let _ = out.write_char(b.to_ascii_lowercase() as char); }
    } else {
        let _ = write!(out, "{}", task);
    }
    out
}

fn refused(path: &str, why: &str) -> Error { mind::println!("[LOADER] {}: NOT RUN: {}", path, why); Error::Rights }

// What a path under apps: (264-UPD-0058) or data/apps/ stands for: `<name>/<file>` is the current version's,
// `<name>/<version>/<file>` must be it. When `apps:` (MIND APPS) is mounted, installed packages live on `apps:` alone.
fn installed(path: &str) -> Result<Option<Installed>, Error> {
    let from_apps_vol = path.starts_with("apps:");
    let Some(rest) = path.strip_prefix("apps:").or_else(|| path.strip_prefix(APPS)) else { return Ok(None) };
    let on_apps = fs::Dir::root("apps").is_ok();
    if from_apps_vol && !on_apps { return Err(refused(path, "NO apps: VOLUME")); }
    let base = if on_apps { "apps:" } else { APPS };
    let (name, rest) = rest.split_once('/').ok_or_else(|| refused(path, "NOT data/apps/<name>/<file>"))?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (version, file) = match rest.split_once('/') { Some((v, f)) if digits(v) => (Some(v), f), _ => (None, rest) };
    let name_ok = !name.is_empty() && name.len() <= apppkg::NAME_MAX && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !name_ok || file.is_empty() || file.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return Err(refused(path, "NOT data/apps/<name>/<file>"));
    }
    let mut current_path = FixedBuf::<64>::new();
    let _ = write!(current_path, "{}{}/current", base, name);
    let mut text = [0u8; 24];
    let read = File::open(current_path.as_str()).ok().and_then(|f| f.read_at(0, &mut text).ok()).unwrap_or(0);
    let current = core::str::from_utf8(&text[..read]).unwrap_or("").trim();
    let number = current.parse::<u64>().ok().filter(|_| digits(current)).ok_or_else(|| refused(path, "NO current VERSION"))?;
    if version.is_some_and(|v| v != current) { return Err(refused(path, "NOT THE CURRENT VERSION")); }
    if base.len() + name.len() + current.len() + file.len() + 2 > 63 { return Err(refused(path, "PATH TOO LONG")); }
    let mut app = Installed { name: FixedBuf::new(), file: FixedBuf::new(), dir: FixedBuf::new(), version: number };
    let _ = (write!(app.name, "{}", name), write!(app.file, "{}", file), write!(app.dir, "{}{}/{}/", base, name, current));
    Ok(Some(app))
}

// A whole file of at most `max` bytes into pages, after `before` (the signed prefix); None if it cannot be read whole.
fn read_whole(path: &str, max: usize, before: &[u8]) -> Option<(Pages, usize)> {
    let file = File::open(path).ok()?;
    let size = file.size();
    if size == 0 || size > max { return None; }
    let mut pages = Pages::new(before.len() + size)?;
    pages.as_mut_slice()[..before.len()].copy_from_slice(before);
    (file.read_at(0, &mut pages.as_mut_slice()[before.len()..before.len() + size]).ok()? == size).then_some((pages, before.len() + size))
}

// Verifies an installed package's MANIFEST and MANIFEST.SIG against the owner's policy and its `current` version.
fn with_manifest<R>(path: &str, app: &Installed, f: impl FnOnce(&apppkg::Manifest<'_>) -> Result<R, Error>) -> Result<R, Error> {
    let base = if app.dir.as_str().starts_with("apps:") { "apps:" } else { APPS };
    let mut current_path = FixedBuf::<64>::new();
    let _ = write!(current_path, "{}{}/current", base, app.name.as_str());
    let mut text = [0u8; 24];
    let read = File::open(current_path.as_str()).ok().and_then(|f| f.read_at(0, &mut text).ok()).unwrap_or(0);
    let current = core::str::from_utf8(&text[..read]).unwrap_or("").trim();
    if current.is_empty() || !current.bytes().all(|b| b.is_ascii_digit()) || current.parse::<u64>().ok() != Some(app.version) {
        return Err(refused(path, "NOT THE CURRENT VERSION"));
    }
    let at = |name: &str| { let mut p = FixedBuf::<96>::new(); let _ = write!(p, "{}{}", app.dir.as_str(), name); p };
    let mut signature = [0u8; 64];
    let signed_ok = File::open(at("MANIFEST.SIG").as_str()).ok().filter(|f| f.size() == 64).and_then(|f| f.read_at(0, &mut signature).ok()) == Some(64);
    if !signed_ok { return Err(refused(path, "NO MANIFEST.SIG OF 64 BYTES")); }
    let (signed, length) = read_whole(at("MANIFEST").as_str(), apppkg::MANIFEST_MAX, apppkg::PREFIX).ok_or_else(|| refused(path, "NO MANIFEST"))?;
    // The owner's policy, read whole or not at all: a policy that does not parse trusts no key.
    let policy = read_whole(mind::effector::POLICY_FILE, mind::effector::policy::FILE_MAX, &[])
        .and_then(|(pages, n)| mind::effector::policy::Policy::parse(&pages.as_slice()[..n]).ok())
        .ok_or_else(|| refused(path, "THE OWNER'S POLICY CANNOT BE READ: NO KEY IS TRUSTED"))?;
    let mut trusted = [apppkg::Trusted { key: [0; 32], name: app.name.as_str() }; APP_KEYS];
    let mut count = 0;
    for key in policy.keys_for(app.name.as_str()).take(APP_KEYS) { trusted[count].key = *key; count += 1; }
    let manifest = apppkg::verify_prefixed(&signed.as_slice()[..length], &signature, &trusted[..count], APP_ARCH, u64::MAX, None, false).map_err(|e| {
        let mut why = FixedBuf::<96>::new();
        match e {
            apppkg::Error::Replaced(_) => { let _ = write!(why, "MANIFEST REFUSED ({})", e); }
            other => { let _ = write!(why, "MANIFEST REFUSED ({:?})", other); }
        }
        refused(path, why.as_str())
    })?;
    if manifest.name != app.name.as_str() || manifest.version != app.version { return Err(refused(path, "MANIFEST OF ANOTHER NAME OR VERSION")); }
    f(&manifest)
}

// Whether a program's note asks for something its file line does not list, in either word (205-UPD-0069), or more memory.
fn asks_more(line: &apppkg::File, flags: u32, more: u32, memory: u32) -> bool {
    flags & !line.requests != 0 || more & !line.more != 0 || memory as u64 > line.memory
}

// The check before an installed program runs: its MANIFEST signed by a key the owner's policy trusts for its name, of
// this architecture and the current version, the program as its file line lists it, and no more asked than the line says.
// Returns whether the package's manifest names any helper programs (264-KRN-0358).
fn check_installed(path: &str, app: &Installed, image: &[u8], flags: u32, memory: u32, more: u32) -> Result<(bool, [u8; images::DIGEST]), Error> {
    with_manifest(path, app, |manifest| {
        let line = manifest.files().find(|f| f.path == app.file.as_str()).ok_or_else(|| refused(path, "NOT IN ITS MANIFEST"))?;
        if !line.matches(image) { return Err(refused(path, "NOT AS ITS MANIFEST LISTS IT")); }
        if asks_more(&line, flags, more, memory) { return Err(refused(path, "ASKS FOR MORE THAN ITS MANIFEST LINE")); }
        Ok((manifest.helper_count() > 0, line.sha256))
    })
}

// The number the kernel shares this content's read-only segments by (000-KRN-0434). The loader has one thread.
fn image_number(digest: &[u8; images::DIGEST]) -> u32 {
    static mut IMAGES: images::Images<64> = images::Images::new();
    unsafe { (*core::ptr::addr_of_mut!(IMAGES)).number(digest) }
}

#[derive(Clone, Copy)]
struct CallerPkg { name: FixedBuf<32>, dir: FixedBuf<64>, version: u64 }

// Resolves `helper` inside `caller`'s package against its signed MANIFEST's `helper` lines (264-KRN-0358, MC-3.11).
fn resolve_installed_helper(caller: &CallerPkg, helper: &str) -> Result<Installed, loader::Error> {
    if helper.is_empty() || helper.len() > apppkg::PATH_MAX || !helper.bytes().all(|b| b.is_ascii_graphic()) || helper.contains(':') || helper.starts_with('/')
        || helper.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return Err(loader::Error::Invalid);
    }
    let mut lower = FixedBuf::<128>::new();
    for b in helper.bytes() { let _ = lower.write_char(b.to_ascii_lowercase() as char); }
    let mut shown = FixedBuf::<192>::new();
    let _ = write!(shown, "{}{}", caller.dir.as_str(), lower.as_str());
    let as_app = Installed { name: caller.name, file: FixedBuf::new(), dir: caller.dir, version: caller.version };
    with_manifest(shown.as_str(), &as_app, |manifest| {
        let mut with_elf = FixedBuf::<128>::new();
        let chosen = if manifest.has_helper(lower.as_str()) {
            lower.as_str()
        } else if !lower.as_str().rsplit('/').next().unwrap_or("").contains('.') && lower.as_bytes().len() + 4 <= apppkg::PATH_MAX {
            let _ = write!(with_elf, "{}.elf", lower.as_str());
            if manifest.has_helper(with_elf.as_str()) { with_elf.as_str() } else { return Err(refused(shown.as_str(), "NOT NAMED AS A HELPER IN ITS MANIFEST")); }
        } else {
            return Err(refused(shown.as_str(), "NOT NAMED AS A HELPER IN ITS MANIFEST"));
        };
        let mut file = FixedBuf::<128>::new();
        let _ = write!(file, "{}", chosen);
        Ok(Installed { name: caller.name, file, dir: caller.dir, version: caller.version })
    }).map_err(|error| if error == Error::Rights { loader::Error::Rights } else { loader::Error::Invalid })
}

// The program file of `name` and its task name; boot services and the kernel are not applications. A bare name is the
// booted slot's when that slot holds applications (351-KRN-0151); a path names its file as it is, an installed
// application's (data/apps/) the current version's.
fn open(name: &[u8]) -> Result<(File, FixedBuf<NAME_MAX>, Option<Installed>), Error> {
    let mut path = FixedBuf::<64>::new();
    if !name.contains(&b'/') && !name.contains(&b':') { let _ = write!(path, "{}", apps_dir()); }
    path_for(name, &mut path)?;
    let app = installed(path.as_str())?;
    if let Some(app) = &app { path = FixedBuf::new(); let _ = write!(path, "{}{}", app.dir.as_str(), app.file.as_str()); }
    let task = task_name(path.as_bytes());
    // Services are started by init from bootloader images; the kernel itself is not runnable as a program.
    if task.as_bytes() == b"kernel" || BOOT_SERVICES.iter().any(|s| s.as_bytes() == task.as_bytes()) { return Err(Error::NotFound); }
    Ok((File::open(core::str::from_utf8(path.as_bytes()).unwrap()).map_err(file_error)?, task, app))
}

// Starts `name` with the standard client endpoints and the capabilities `extra` (handles in this task, moved into the
// child's slots). A program that asked to be a console program gets no screen, nor one its launcher starts in a window
// (a broker client in SLOT_WINDOW, issue 088): it draws into the window's surface; a window manager keeps its screen.
// With `front`, a program with a screen starts in front for that task, which must have the focus (issue 160). With `fed`,
// it gets a text input whose writer's handle comes back beside its PID (1.9, 000-KRN-0094), else 0.
// `linux` (2.1, 000-LNK-0064): 1 runs it under linuxrt, 2 with the runtime's list of capabilities first.
fn load(name: &[u8], args: &[u8], extra: &[(u8, usize)], front: Option<u64>, fed: bool, linux: u8) -> Result<(u64, usize, Option<Installed>, FixedBuf<64>), Error> {
    let (file, task, app) = open(name)?;
    let (image, size) = read_image(&file)?;
    let shown = core::str::from_utf8(name).unwrap_or("?");
    // The kernel would refuse it without a word of what it is (205-UPD-0068).
    if let Some(wanted) = mind::process::elf_interpreter(&image.as_slice()[..size]).filter(|_| linux == 0) {
        mind::println!("[LOADER] {}: NOT RUN: A PROGRAM FOR ANOTHER SYSTEM, WHICH ASKS FOR {}", shown, &wanted[..wanted.len().min(80)]);
        return Err(Error::Invalid);
    }
    let note = {
        let bytes = &image.as_slice()[..size];
        request_flags(
            &mut |at, out: &mut [u8]| {
                let n = out.len().min(bytes.len().saturating_sub(at));
                out[..n].copy_from_slice(&bytes[at..at + n]);
                n
            },
            size <= IMAGE_SECTION_FALLBACK_MAX,
        )
    };
    let (flags, memory, more) = note.map_err(|why| refused(shown, why))?;
    let (has_helpers, digest) = match &app {
        Some(app) => check_installed(shown, app, &image.as_slice()[..size], flags, memory, more)?,
        None => (false, mind::sha256::digest(&image.as_slice()[..size])),
    };
    // Read before anything is shared or made for the program: without linuxrt on the disk nothing is left held.
    let runtime = if linux != 0 { Some(runtime_image()?) } else { None };
    // A program that asks for it (REQUEST_OWN), run by its name (the booted slot's or the root's) or installed in
    // data/apps/, owns system/own/<name>/; one run by any other path has no identity to own one by (000-KRN-0170).
    let asks = flags & mind::process::REQUEST_OWN != 0;
    let named = !name.contains(&b'/') || app.is_some();
    let own = if asks && named { own_dir(task.as_str()) } else { None };
    // So is a client of its own secrets in keystore (REQUEST_SECRETS, 000-KRN-0182).
    let secrets = if flags & mind::process::REQUEST_SECRETS != 0 && named { secrets_client(task.as_str()) } else { None };
    let cap = match image.share() {
        Ok(cap) => cap,
        Err(error) => { if let Some(((_, handle), _)) = &runtime { let _ = ipc::drop_cap(*handle); } return Err(error.into()); }
    };
    let client = CAP_WRITE | CAP_GRANT;
    let mut grants = [Grant::default(); SPAWN_GRANTS_MAX];
    let standard = [grant(SLOT_RTC, OWN_RTC, client), grant(SLOT_VFS, OWN_VFS, client), grant(SLOT_AUDIO, OWN_AUDIO, client),
                    grant(SLOT_LOADER, SLOT_SERVICE, client), grant(SLOT_TTS, OWN_TTS, client)];
    grants[..5].copy_from_slice(&standard);
    let mut count = 5;
    for &(child, handle) in extra { grants[count] = grant_moved(child as usize, handle, u8::MAX); count += 1; }
    // Debug mode (log:debug.txt, 211-KRN-0053): a program its launcher gave no log client gets a copy of the loader's,
    // so what it prints reaches the system log and this boot's log file.
    if debug_mode() && !extra.iter().any(|&(child, _)| child as usize == SLOT_LOG) && count < grants.len() { grants[count] = grant(SLOT_LOG, SLOT_LOG, client); count += 1; }
    if let Some((handle, ..)) = own.filter(|_| count < grants.len()) { grants[count] = grant_moved(SLOT_OWN, handle, u8::MAX); count += 1; }
    if let Some((handle, _)) = secrets.filter(|_| count < grants.len()) { grants[count] = grant_moved(SLOT_SECRETS, handle, u8::MAX); count += 1; }
    // Under linuxrt the arguments are its own (`--caps`), then the program's path, its argv[0], then the program's.
    let mut under = FixedBuf::<ARGS_MAX>::new();
    if linux != 0 { let _ = write!(under, "{}{} {}", if linux == 2 { "--caps " } else { "" }, core::str::from_utf8(name).unwrap_or("?"), core::str::from_utf8(args).unwrap_or("")); }
    let args = if linux != 0 { under.as_bytes().trim_ascii_end() } else { args };
    // SPAWN takes `name\0arguments`.
    let mut text = [0u8; NAME_MAX + 1 + ARGS_MAX];
    let args = &args[..args.len().min(ARGS_MAX)];
    text[..task.as_bytes().len()].copy_from_slice(task.as_bytes());
    let mut len = task.as_bytes().len();
    if !args.is_empty() { text[len + 1..len + 1 + args.len()].copy_from_slice(args); len += 1 + args.len(); }
    let windowed = extra.iter().any(|&(slot, _)| slot as usize == SLOT_WINDOW) && flags & mind::process::REQUEST_WINDOW_MANAGER == 0;
    let console = mind::process::console_run(flags, core::str::from_utf8(args).unwrap_or("")); // `clock --line` too (issue u016)
    let screen = if console || windowed || linux != 0 { 0 } else { SPAWN_SCREEN };
    // Each application may create a few endpoints (taken from loader's quota) and cannot spawn by itself.
    // The memory a program asks for, up to APP_MEMORY_MAX MiB; its use is charged to loader's quota too (issue 150).
    // A program the owner names in data/memory.conf gets its line's MiB instead, and may start workers (262-KRN-0163); one
    // that asks for a worker gets the right to one, charged to its memory (more::WORKER, 000-KRN-0448).
    let named = owners_memory(task.as_bytes());
    let memory_mib = named.unwrap_or(memory.min(APP_MEMORY_MAX) as u16);
    let one = mind::process::more::WORKER.in_word(more) && linux == 0;
    let (tasks, workers) = if named.is_some() && linux == 0 { (WORKERS_QUOTA, SPAWN_WORKERS) } else if one { (1, SPAWN_WORKERS) } else { (0, 0) };
    let endpoints = if has_helpers { PKG_ENDPOINTS } else { APP_ENDPOINTS };
    let image = Image::Memory { cap, len: size, number: image_number(&digest) };
    let spawn = |memory_mib: u16| {
        let quota = Quota { tasks, endpoints, memory_mib };
        if let Some((runtime, runtime_len)) = &runtime {
            return mind::process::spawn_with_runtime(&text[..len], image, &grants[..count], if fed { SPAWN_TEXT } else { 0 }, quota, runtime.1, *runtime_len);
        }
        match (front.filter(|_| screen != 0), fed) {
            (front, true) => mind::process::spawn_fed(&text[..len], image, &grants[..count], (if front.is_some() { 0 } else { screen }) | workers, quota, front.unwrap_or(0)),
            (Some(owner), false) => mind::process::spawn_in_front_with(&text[..len], image, &grants[..count], workers, quota, owner).map(|pid| (pid, 0)),
            (None, false) => mind::process::spawn_raw(&text[..len], image, &grants[..count], screen | workers, quota).map(|pid| (pid, 0)),
        }
    };
    // What the launcher lent may have ended while the program was read (000-KRN-0488): the kernel would refuse the start
    // for a capability it cannot name.
    let gone = extra.iter().find(|&&(_, handle)| mind::dev::cap_info(handle).0 == CAP_KIND_NONE);
    if let Some((slot, _)) = gone { mind::println!("[LOADER] {}: NOT STARTED: WHAT ITS LAUNCHER LENT FOR SLOT {} ENDED WHILE IT WAS READ", shown, slot); }
    let mut result = if gone.is_none() { spawn(memory_mib) } else { Err(Error::Other(ERR_IO)) };
    // More than loader's quota (the frame pool) asked: the kernel refuses before it moves a grant, and the program gets
    // all of loader's quota instead, which the frame pool limits further anyway (000-KRN-0134).
    if memory_mib as usize > HEAP_MAX_BYTES >> 20 && matches!(result, Err(Error::Other(ERR_LIMIT))) {
        // The second start's own error is the one to tell: the first was about the memory alone.
        result = spawn(SPAWN_MEMORY_ALL as u16);
        if result.is_ok() { mind::println!("[LOADER] {}: {} MiB ASKED, MORE THAN LOADER'S QUOTA: GIVEN ALL OF IT", core::str::from_utf8(task.as_bytes()).unwrap_or("?"), memory_mib); }
    }
    let _ = ipc::drop_cap(cap); // the kernel has already copied the image; the buffer is freed when the function returns
    if let Some(((_, handle), _)) = runtime { let _ = ipc::drop_cap(handle); }
    // The scope is the program's alone for as long as it runs, whenever it first opens it; unused, it would end.
    if let Some((handle, badge, files)) = own {
        match result {
            Ok((pid, _)) => { if !matches!(mind::idl::vfs::adopt(files, badge, pid), Ok(Ok(()))) { mind::println!("[LOADER] {}: ITS OWN DIRECTORY NOT KEPT FOR PID {}", task.as_str(), pid); } }
            Err(_) => { let _ = ipc::drop_cap(handle); }
        }
    }
    // The secrets client is the program's alone too, from its start.
    if let Some((handle, badge)) = secrets {
        match result {
            Ok((pid, _)) => { if !matches!(mind::idl::keystore::secrets_adopt(Endpoint(OWN_SECRETS), badge, pid), Ok(Ok(()))) { mind::println!("[LOADER] {}: ITS SECRETS CLIENT NOT KEPT FOR PID {}", task.as_str(), pid); } }
            Err(_) => { let _ = ipc::drop_cap(handle); }
        }
    }
    let identity = identity_for(task.as_str(), app.as_ref());
    result.map(|(pid, writer)| (pid, writer, app, identity))
}

// Starts a package helper `app` for `owner` (264-KRN-0358): no standard clients, no screen, no log, no own dir or
// secrets — only `extra`, the capabilities `owner` lent on the session (MC-3.4) — charged to `owner`'s memory and CPU
// quotas through SPAWN_CHARGED (MC-3.13).
fn load_package_helper(owner: u64, cfg: &HelperLaunch, args: &[u8], extra: &[(u8, usize)], fed: bool) -> Result<(u64, usize, FixedBuf<64>), Error> {
    let mut full = FixedBuf::<192>::new();
    let _ = write!(full, "{}{}", cfg.app.dir.as_str(), cfg.app.file.as_str());
    let task = task_name(cfg.app.file.as_bytes());
    if task.as_bytes() == b"kernel" || BOOT_SERVICES.iter().any(|s| s.as_bytes() == task.as_bytes()) { return Err(Error::Rights); }
    let file = File::open(full.as_str()).map_err(file_error)?;
    let (image, size) = read_image(&file)?;
    let (flags, elf_memory, more) = {
        let bytes = &image.as_slice()[..size];
        request_flags(
            &mut |at, out: &mut [u8]| {
                let n = out.len().min(bytes.len().saturating_sub(at));
                out[..n].copy_from_slice(&bytes[at..at + n]);
                n
            },
            size <= IMAGE_SECTION_FALLBACK_MAX,
        )
        .map_err(|why| refused(full.as_str(), why))?
    };
    let digest = with_manifest(full.as_str(), &cfg.app, |manifest| {
        if !manifest.has_helper(cfg.app.file.as_str()) { return Err(refused(full.as_str(), "NOT NAMED AS A HELPER IN ITS MANIFEST")); }
        let line = manifest.files().find(|f| f.path == cfg.app.file.as_str()).ok_or_else(|| refused(full.as_str(), "NOT IN ITS MANIFEST"))?;
        if !line.matches(&image.as_slice()[..size]) { return Err(refused(full.as_str(), "NOT AS ITS MANIFEST LISTS IT")); }
        if asks_more(&line, flags, more, elf_memory) { return Err(refused(full.as_str(), "ASKS FOR MORE THAN ITS MANIFEST LINE")); }
        Ok(line.sha256)
    })?;
    let cap = image.share()?;
    let mut grants = [Grant::default(); SPAWN_GRANTS_MAX];
    let mut count = 0;
    for &(child, handle) in extra { grants[count] = grant_moved(child as usize, handle, u8::MAX); count += 1; }
    let mut text = [0u8; NAME_MAX + 1 + ARGS_MAX];
    let args = &args[..args.len().min(ARGS_MAX)];
    text[..task.as_bytes().len()].copy_from_slice(task.as_bytes());
    let mut len = task.as_bytes().len();
    if !args.is_empty() { text[len + 1..len + 1 + args.len()].copy_from_slice(args); len += 1 + args.len(); }
    let memory_mib = if cfg.memory_mib != 0 { cfg.memory_mib } else { elf_memory.min(APP_MEMORY_MAX) as u16 };
    let quota = Quota { tasks: 0, endpoints: APP_ENDPOINTS, memory_mib };
    let image = Image::Memory { cap, len: size, number: image_number(&digest) };
    let result = if fed {
        mind::process::spawn_charged_fed(&text[..len], image, &grants[..count], 0, quota, owner)
    } else {
        mind::process::spawn_charged(&text[..len], image, &grants[..count], 0, quota, owner).map(|pid| (pid, 0))
    };
    let _ = ipc::drop_cap(cap);
    if let (Ok((pid, _)), Some((budget_us, period_us))) = (result, cfg.budget.filter(|&(b, _)| b != 0)) {
        let _ = mind::control::sched_set(pid, budget_us as u64, period_us as u64, BAND_KEEP);
    }
    let identity = identity_for(task.as_str(), Some(&cfg.app));
    result.map(|(pid, writer)| (pid, writer, identity))
}

// A client of keystore for program `task`'s secrets, named for it, and its badge; None (logged) when keystore refuses.
fn secrets_client(task: &str) -> Option<(usize, u16)> {
    use mind::idl::keystore;
    let keys = Endpoint(OWN_SECRETS);
    let mut why = FixedBuf::<48>::new();
    let made = (|| -> Option<(usize, u16)> {
        match keystore::secrets_client(keys, RECEIVED_CAP) { Ok(Ok(())) => {} other => { let _ = write!(why, "THE CLIENT: {:?}", other); return None; } }
        let handle = ipc::mint(RECEIVED_CAP, u8::MAX, 0, 0);
        let _ = ipc::drop_cap(RECEIVED_CAP);
        let Ok(handle) = handle else { let _ = write!(why, "NO SLOT"); return None };
        let badge = mind::dev::cap_info(handle).1 as u16;
        match keystore::secrets_name(keys, badge, task) {
            Ok(Ok(())) => Some((handle, badge)),
            other => { let _ = ipc::drop_cap(handle); let _ = write!(why, "ITS NAME: {:?}", other); None }
        }
    })();
    if made.is_none() { mind::println!("[LOADER] {}: NO SECRETS CLIENT ({})", task, why.as_str()); }
    made
}

// A writable scope of the program's own directory, made if missing, its badge and the service it is of: vfs_server's
// system/own/<task>/, or storefs's own:<task>/ where the owner says so. None (logged) when the service refuses: never the
// other one's, or a program would keep its files in two places (311-KRN-0237).
fn own_dir(task: &str) -> Option<(usize, u16, Endpoint)> {
    use mind::idl::vfs;
    let stored = own_in_store();
    let files = Endpoint(if stored { OWN_STORE } else { OWN_DIRS });
    let made = (|| -> core::result::Result<(usize, u16, Endpoint), &'static str> {
        let parent = if stored {
            vfs::root(files, mind::fs::OWN_VOLUME).ok().and_then(|r| r.ok()).ok_or("store.txt SAYS `own store`: THE STORE'S VOLUME own NOT OPENED")?
        } else {
            let root = vfs::root(files, "").ok().and_then(|r| r.ok()).ok_or("NO BOOT VOLUME")?;
            let parent = vfs::open_dir(files, root, OWN_ROOT, true);
            let _ = vfs::close(files, root);
            parent.ok().and_then(|r| r.ok()).ok_or("system/own NOT OPENED")?
        };
        let dir = vfs::open_dir(files, parent, task, true);
        let _ = vfs::close(files, parent);
        let dir = dir.ok().and_then(|r| r.ok()).ok_or("ITS DIRECTORY NOT MADE")?;
        let scoped = vfs::scope(files, dir, true, RECEIVED_CAP);
        let _ = vfs::close(files, dir);
        scoped.ok().and_then(|r| r.ok()).ok_or("NO SCOPE")?;
        let handle = ipc::mint(RECEIVED_CAP, u8::MAX, 0, 0);
        let _ = ipc::drop_cap(RECEIVED_CAP);
        let handle = handle.map_err(|_| "NO SLOT")?;
        Ok((handle, mind::dev::cap_info(handle).1 as u16, files))
    })();
    made.inspect_err(|why| mind::println!("[LOADER] {}: NO OWN DIRECTORY ({})", task, why)).ok()
}

// Whether the owner's store.txt has the line `own store`, read at each run of a program that asks.
fn own_in_store() -> bool {
    let mut text = [0u8; 256];
    File::open(STORE_TXT).ok().and_then(|file| file.read_at(0, &mut text).ok()).is_some_and(|n| mind::partition::own_in_store(&text[..n]))
}

// The MiB the owner's data/memory.conf gives program `task`, read at each run; None without the file or a line for it
// (262-KRN-0160, 0163).
fn owners_memory(task: &[u8]) -> Option<u16> {
    let file = File::open(mind::memconf::FILE).ok()?;
    let mut text = [0u8; mind::memconf::MAX];
    let n = file.read_at(0, &mut text).ok()?;
    mind::memconf::mib(core::str::from_utf8(&text[..n]).ok()?, core::str::from_utf8(task).ok()?)
}

// linuxrt, beside the applications (the booted slot, or the disk root), read as a program is (000-LNK-0064).
fn runtime_file() -> Result<File, Error> {
    let mut path = FixedBuf::<64>::new();
    let _ = write!(path, "{}", apps_dir());
    path_for(b"linuxrt", &mut path)?;
    File::open(path.as_str()).map_err(file_error)
}
fn runtime_image() -> Result<((Pages, usize), usize), Error> {
    if !cfg!(target_arch = "x86_64") { return Err(Error::Invalid); }
    let (image, size) = read_image(&runtime_file()?)?;
    let cap = image.share()?;
    Ok(((image, cap), size))
}

// A program file read whole into memory, if it is an ELF of a size the loader takes.
fn read_image(file: &File) -> Result<(Pages, usize), Error> {
    let size = file.size();
    if size < 64 || size > IMAGE_MAX { return Err(Error::Invalid); } // the kernel's bound (ABI 40, 262-KRN-0292)
    let mut image = Pages::new(size).ok_or(Error::NoMemory)?;
    if file.read_at(0, &mut image.as_mut_slice()[..size]).map_err(file_error)? != size || &image.as_slice()[..4] != b"\x7fELF" { return Err(Error::Invalid); }
    Ok((image, size))
}

// Starts helper `name` (1.8, 109-KRN-0096) with the endpoint in RECEIVED_CAP moved into its SLOT_INIT and nothing else:
// no standard clients, no screen, no log even in debug mode, no tasks or endpoints of its own. `--session` tells it so.
// A helper is a boot service: on a disk with boot slots its file is the booted slot's, the copy the bootloader verified
// against the manifest (109-KRN-0133).
fn spawn_helper(name: &str) -> Result<u64, Error> {
    let mut path = FixedBuf::<64>::new();
    let _ = write!(path, "{}", slot_dir());
    path_for(name.as_bytes(), &mut path)?;
    let file = File::open(core::str::from_utf8(path.as_bytes()).unwrap()).map_err(file_error)?;
    let (image, size) = read_image(&file)?;
    let number = image_number(&mind::sha256::digest(&image.as_slice()[..size]));
    let cap = image.share()?;
    let mut text = [0u8; NAME_MAX + 1 + 16];
    let len = name.len() + 1 + b"--session".len();
    text[..name.len()].copy_from_slice(name.as_bytes());
    text[name.len() + 1..len].copy_from_slice(b"--session");
    let quota = Quota { tasks: 0, endpoints: 0, memory_mib: HELPER_MEMORY_MIB };
    let result = mind::process::spawn_raw(&text[..len], Image::Memory { cap, len: size, number }, &[grant_moved(SLOT_INIT, RECEIVED_CAP, u8::MAX)], 0, quota);
    let _ = ipc::drop_cap(cap);
    result
}

#[derive(Clone, Copy)]
struct HelperLaunch { app: Installed, memory_mib: u16, budget: Option<(u32, u32)> }

#[derive(Clone, Copy)]
struct RunningTask { pid: u64, pkg: Option<CallerPkg>, identity: FixedBuf<64> }

// A launch in progress (idl/loader.wit): who started it, what to run, the capabilities lent for the program's slots,
// and where its exit notice goes (`watch`, 1.11); `helper` is set on a `begin-helper` session (1.13, 264-KRN-0358).
struct Session { id: u32, owner: u64, name: [u8; 64], name_len: usize, linux: u8, helper: Option<HelperLaunch>, args: [u8; ARGS_MAX], args_len: usize, grants: [(u8, usize); SESSION_GRANTS], count: usize, notices: Option<usize> }

// Every launch slot and SLOT_FIRMWARE at once (000-KRN-0101): with the standard five and the debug log, 24 of SPAWN's 32.
const SESSION_GRANTS: usize = LAUNCH_SLOTS.len() + 1;
const _: () = assert!(5 + SESSION_GRANTS + 1 <= SPAWN_GRANTS_MAX);

impl Session {
    fn drop_grants(&mut self) {
        for &(_, handle) in &self.grants[..self.count] { let _ = ipc::drop_cap(handle); }
        self.count = 0;
        if let Some(handle) = self.notices.take() { let _ = ipc::drop_cap(handle); }
    }
}

const SESSIONS: usize = 4;

struct Launcher {
    sessions: [Option<Session>; SESSIONS], next: u32,
    helpers: [Option<(u64, u64)>; HELPERS],
    pkg_helpers: [Option<(u64, u64)>; PKG_HELPERS],
    started: [Option<(u64, u64)>; STARTED], oldest: usize,
    running: [Option<RunningTask>; RUNNING], oldest_running: usize,
}

impl Launcher {
    fn find(&mut self, id: u32, owner: u64) -> Option<usize> { self.sessions.iter().position(|s| s.as_ref().is_some_and(|s| s.id == id && s.owner == owner)) }

    fn open_session(&mut self, owner: u64, args: &str) -> Result<usize, loader::Error> {
        if args.len() > ARGS_MAX { return Err(loader::Error::Invalid); }
        if self.sessions.iter().all(Option::is_some) {
            for slot in self.sessions.iter_mut() { if slot.as_ref().is_some_and(|s| !mind::process::alive(s.owner)) { if let Some(mut s) = slot.take() { s.drop_grants(); } } }
        }
        let index = self.sessions.iter().position(Option::is_none).ok_or(loader::Error::Sessions)?;
        self.next = self.next.wrapping_add(1).max(1);
        let mut session = Session { id: self.next, owner, name: [0; 64], name_len: 0, linux: 0, helper: None, args: [0; ARGS_MAX], args_len: args.len(), grants: [(0, 0); SESSION_GRANTS], count: 0, notices: None };
        session.args[..args.len()].copy_from_slice(args.as_bytes());
        self.sessions[index] = Some(session);
        Ok(index)
    }

    fn begin(&mut self, owner: u64, name: &str, args: &str) -> Result<u32, loader::Error> {
        if name.is_empty() || name.len() > 64 { return Err(loader::Error::Invalid); }
        let index = self.open_session(owner, args)?;
        let session = self.sessions[index].as_mut().unwrap();
        session.name_len = name.len();
        session.name[..name.len()].copy_from_slice(name.as_bytes());
        Ok(session.id)
    }

    fn begin_helper(&mut self, owner: u64, helper: &str, args: &str, memory_mib: u16) -> Result<u32, loader::Error> {
        if args.len() > ARGS_MAX { return Err(loader::Error::Invalid); }
        let Some(caller) = self.caller_package(owner) else {
            mind::println!("[LOADER] PID {}: begin-helper {}: REFUSED: CALLER IS NOT AN INSTALLED PACKAGE", owner, helper);
            return Err(loader::Error::Rights);
        };
        let app = resolve_installed_helper(&caller, helper)?;
        let index = self.open_session(owner, args)?;
        let session = self.sessions[index].as_mut().unwrap();
        session.helper = Some(HelperLaunch { app, memory_mib, budget: None });
        Ok(session.id)
    }

    fn limit_cpu(&mut self, owner: u64, id: u32, budget_us: u32, period_us: u32) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        let Some(cfg) = self.sessions[index].as_mut().unwrap().helper.as_mut() else { return Err(loader::Error::Invalid) };
        if budget_us != 0 && (period_us < 10_000 || budget_us > period_us) { return Err(loader::Error::Invalid); }
        cfg.budget = (budget_us != 0).then_some((budget_us, period_us));
        Ok(())
    }

    fn caller_package(&self, pid: u64) -> Option<CallerPkg> {
        if pid == 0 || !mind::process::alive(pid) { return None; }
        self.running.iter().flatten().find(|r| r.pid == pid).and_then(|r| r.pkg)
    }

    fn program_of(&self, pid: u64) -> Result<&str, loader::Error> {
        if pid == 0 || !mind::process::alive(pid) { return Err(loader::Error::NotFound); }
        self.running.iter().flatten().find(|r| r.pid == pid).map(|r| r.identity.as_str()).ok_or(loader::Error::NotFound)
    }

    fn note_running(&mut self, pid: u64, app: Option<Installed>, identity: FixedBuf<64>) {
        let pkg = app.map(|a| CallerPkg { name: a.name, dir: a.dir, version: a.version });
        if let Some(existing) = self.running.iter_mut().flatten().find(|r| r.pid == pid) {
            *existing = RunningTask { pid, pkg, identity };
            return;
        }
        let index = self.running.iter().position(|e| e.is_none_or(|r| !mind::process::alive(r.pid)))
            .unwrap_or_else(|| { let at = self.oldest_running; self.oldest_running = (at + 1) % RUNNING; at });
        self.running[index] = Some(RunningTask { pid, pkg, identity });
    }

    fn grant(&mut self, owner: u64, id: u32, slot: u8) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        let is_helper = self.sessions[index].as_ref().unwrap().helper.is_some();
        let slot_ok = if is_helper { (1..SLOT_DYNAMIC).contains(&(slot as usize)) && slot as usize != SLOT_FIRMWARE } else { LAUNCH_SLOTS.contains(&(slot as usize)) };
        if !slot_ok { return Err(loader::Error::Invalid); }
        self.keep(owner, id, slot)
    }

    // The capability arrived in the receive slot; keep a copy in a slot of our own until the program starts.
    fn keep(&mut self, owner: u64, id: u32, slot: u8) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        let handle = ipc::mint(RECEIVED_CAP, u8::MAX, 0, 0).map_err(|_| loader::Error::NoMemory)?;
        let session = self.sessions[index].as_mut().unwrap();
        if let Some(existing) = session.grants[..session.count].iter_mut().find(|g| g.0 == slot) { let _ = ipc::drop_cap(existing.1); existing.1 = handle; return Ok(()); }
        if session.count == session.grants.len() { let _ = ipc::drop_cap(handle); return Err(loader::Error::Limit); }
        session.grants[session.count] = (slot, handle); session.count += 1;
        Ok(())
    }

    // A memory capability: on a `begin` session, read-only in SLOT_DISPLAY alone (1.3, issue u014); on a `begin-helper`
    // session, any memory lease the caller holds in any fixed slot 1..SLOT_DYNAMIC except SLOT_FIRMWARE (1.13, 264-KRN-0358).
    fn grant_memory(&mut self, owner: u64, id: u32, slot: u8) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        if self.sessions[index].as_ref().unwrap().helper.is_some() {
            if !(1..SLOT_DYNAMIC).contains(&(slot as usize)) || slot as usize == SLOT_FIRMWARE { return Err(loader::Error::Invalid); }
            return self.keep(owner, id, slot);
        }
        if slot as usize != SLOT_DISPLAY { return Err(loader::Error::Invalid); }
        if mind::dev::cap_info(RECEIVED_CAP).1 & CAP_WRITE as usize != 0 { return Err(loader::Error::Rights); }
        self.keep(owner, id, slot)
    }

    // The firmware variable privilege (1.6): only in SLOT_FIRMWARE; the IDL has checked its kind (351-KRN-0027).
    fn grant_firmware(&mut self, owner: u64, id: u32) -> Result<(), loader::Error> { self.keep(owner, id, SLOT_FIRMWARE as u8) }

    // The endpoint the program's exit notice goes to (1.11): it must carry the right to receive, as TASK_WATCH asks.
    fn watch(&mut self, owner: u64, id: u32) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        if mind::dev::cap_info(RECEIVED_CAP).2 & CAP_READ as usize == 0 { return Err(loader::Error::Rights); }
        let handle = ipc::mint(RECEIVED_CAP, u8::MAX, 0, 0).map_err(|_| loader::Error::NoMemory)?;
        if let Some(old) = self.sessions[index].as_mut().unwrap().notices.replace(handle) { let _ = ipc::drop_cap(old); }
        Ok(())
    }

    // A program started for `owner`, which it may end (`stop`): a free or ended entry, else the oldest one.
    fn record(&mut self, owner: u64, pid: u64) {
        let index = self.started.iter().position(|e| e.is_none_or(|(_, pid)| !mind::process::alive(pid))).unwrap_or_else(|| { let at = self.oldest; self.oldest = (at + 1) % STARTED; at });
        self.started[index] = Some((owner, pid));
    }

    // `run` (no session): the program gets only the standard grants.
    fn run(&mut self, owner: u64, name: &str, args: &str) -> Result<u64, Error> {
        let (pid, _, app, identity) = load(name.as_bytes(), args.as_bytes(), &[], None, false, 0)?;
        self.record(owner, pid);
        self.note_running(pid, app, identity);
        Ok(pid)
    }

    // Ends a program the loader started for `owner` (1.11): the kernel lets a task end its descendants.
    fn stop(&mut self, owner: u64, pid: u64) -> Result<(), loader::Error> {
        let index = self.started.iter().position(|&e| e == Some((owner, pid))).ok_or(loader::Error::NotFound)?;
        self.started[index] = None;
        for entry in self.pkg_helpers.iter_mut() { if *entry == Some((owner, pid)) { *entry = None; } }
        mind::control::kill(pid).map_err(|error| if error == Error::NotFound { loader::Error::NotFound } else { loader::Error::Invalid })
    }

    // `front`: in front for the owner (commit-in-front); refused while the owner is not in front, the session kept.
    // `fed`: with a text input (commit-with-input); the PID and the writer's handle.
    fn commit(&mut self, owner: u64, id: u32, front: bool, fed: bool) -> Result<(u64, usize), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        if front && self.sessions[index].as_ref().unwrap().helper.is_some() { return Err(loader::Error::Rights); }
        let mut session = self.sessions[index].take().unwrap();
        let result = if let Some(cfg) = session.helper {
            for entry in self.pkg_helpers.iter_mut() { if entry.is_some_and(|(_, pid)| !mind::process::alive(pid)) { *entry = None; } }
            if self.pkg_helpers.iter().flatten().filter(|&&(o, _)| o == owner).count() >= PKG_HELPERS_EACH || !self.pkg_helpers.iter().any(Option::is_none) {
                Err(Error::Other(ERR_LIMIT))
            } else {
                load_package_helper(owner, &cfg, &session.args[..session.args_len], &session.grants[..session.count], fed)
                    .map(|(pid, writer, identity)| (pid, writer, Some(cfg.app), identity, true))
            }
        } else {
            load(&session.name[..session.name_len], &session.args[..session.args_len], &session.grants[..session.count], front.then_some(owner), fed, session.linux)
                .map(|(pid, writer, app, identity)| (pid, writer, app, identity, false))
        };
        if let Err(Error::Other(ERR_FOCUS)) = result { self.sessions[index] = Some(session); return Err(loader::Error::Rights); }
        match result {
            Ok((pid, writer, app, identity, is_pkg_helper)) => {
                if is_pkg_helper {
                    if let Some(free) = self.pkg_helpers.iter().position(Option::is_none) { self.pkg_helpers[free] = Some((owner, pid)); }
                }
                self.record(owner, pid);
                self.note_running(pid, app, identity);
                // Set at once: the kernel keeps a notice for a child that ended before it is watched (800-KRN-0138).
                if let Some(handle) = session.notices.take() { let _ = mind::process::watch(pid, Endpoint(handle)); let _ = ipc::drop_cap(handle); }
                Ok((pid, writer))
            }
            Err(error) => {
                session.drop_grants();
                Err(match error {
                    Error::NotFound => loader::Error::NotFound, Error::NoMemory => loader::Error::NoMemory, Error::Rights => loader::Error::Rights,
                    Error::Other(ERR_LIMIT) => loader::Error::Limit, Error::Other(ERR_BUSY) => loader::Error::Busy, Error::Other(ERR_IO) => loader::Error::Unreadable,
                    _ => loader::Error::Invalid,
                })
            }
        }
    }

    // A helper for `owner` (1.8): the endpoint it serves must carry the right to receive; at most HELPERS_EACH live at once.
    fn helper(&mut self, owner: u64, which: loader::HelperKind) -> Result<u64, loader::Error> {
        let name = match which { loader::HelperKind::Parse => "parse" };
        if mind::dev::cap_info(RECEIVED_CAP).2 & CAP_READ as usize == 0 { return Err(loader::Error::Rights); } // an endpoint's rights
        for entry in self.helpers.iter_mut() { if entry.is_some_and(|(_, pid)| !mind::process::alive(pid)) { *entry = None; } }
        if self.helpers.iter().flatten().filter(|&&(o, _)| o == owner).count() >= HELPERS_EACH { return Err(loader::Error::Limit); }
        let free = self.helpers.iter().position(Option::is_none).ok_or(loader::Error::Limit)?;
        let pid = spawn_helper(name).map_err(|error| match error {
            Error::NotFound => loader::Error::NotFound, Error::NoMemory => loader::Error::NoMemory,
            Error::Other(ERR_LIMIT) => loader::Error::Limit, Error::Other(ERR_IO) => loader::Error::Unreadable, _ => loader::Error::Invalid,
        })?;
        self.helpers[free] = Some((owner, pid));
        Ok(pid)
    }

    // The session's program runs under linuxrt (2.1, 000-LNK-0064); x86_64 only, never a package's helper.
    fn linux(&mut self, owner: u64, id: u32, list: bool) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        let session = self.sessions[index].as_mut().unwrap();
        if !cfg!(target_arch = "x86_64") || session.helper.is_some() { return Err(loader::Error::Invalid); }
        // The line `load` will write must fit whole: a cut one could name another file.
        let own = (if list { "--caps ".len() } else { 0 }) + session.name_len + 1;
        if session.args_len != 0 && own + session.args_len > ARGS_MAX { return Err(loader::Error::Invalid); }
        // Asked for before the launch goes on: a missing runtime is not a missing program.
        runtime_file().map_err(|error| if error == Error::NotFound { loader::Error::NotFound } else { loader::Error::Unreadable })?;
        session.linux = 1 + list as u8;
        Ok(())
    }

    fn abort(&mut self, owner: u64, id: u32) -> Result<(), loader::Error> {
        let index = self.find(id, owner).ok_or(loader::Error::NotFound)?;
        self.sessions[index].take().unwrap().drop_grants();
        Ok(())
    }
}

// The raw request words of program `name`: REQUEST_* and the second word (mind::process::more, 1.13).
fn request_words(name: &str) -> Result<(u32, u32), loader::Error> {
    let (file, _, _) = open(name.as_bytes()).map_err(|error| match error { Error::NotFound => loader::Error::NotFound, Error::Other(ERR_IO) => loader::Error::Unreadable, _ => loader::Error::Invalid })?;
    let (note, answered) = note_of(&file);
    if !answered { return Err(loader::Error::Unreadable); }
    let (flags, _, more) = note.map_err(|why| { refused(name, why); loader::Error::Invalid })?;
    Ok((flags, more))
}

// The request note of an open program file, and whether its drive answered every read.
fn note_of(file: &File) -> (Result<(u32, u32, u32), &'static str>, bool) {
    let (mut window, mut answered) = (Window::new(), true);
    let mut read = |at: usize, out: &mut [u8]| window.read(at, out, |at, bytes| file.read_at(at, bytes).unwrap_or_else(|_| { answered = false; 0 }));
    let note = request_flags(&mut read, file.size() <= IMAGE_SECTION_FALLBACK_MAX);
    (note, answered)
}

fn requests(name: &str) -> Result<u32, loader::Error> { request_words(name).map(|words| words.0) }

fn inspect(name: &str) -> Result<loader::Needs, loader::Error> {
    let flags = requests(name)?;
    use mind::process::*;
    Ok(loader::Needs { console: flags & REQUEST_CONSOLE != 0, sysinfo: flags & REQUEST_SYSINFO != 0, file: flags & REQUEST_FILE != 0, lifecycle: flags & REQUEST_LIFECYCLE != 0, log: flags & REQUEST_LOG != 0, files: flags & REQUEST_FILES != 0 })
}

// The programs' request words as the lists give them (2.0, 000-KRN-0433).
type Kept = Words<512>;

// Each *.elf program where applications are (the disk root, or the booted slot), except the kernel; services are marked,
// and need no word. A pass keeps `kept` to what the directory holds.
fn each_program(kept: &mut Kept, mut visit: impl FnMut(loader::Program)) {
    kept.begin();
    let whole = fs::list(apps_dir().trim_end_matches('/'), |entry| {
        if entry.is_dir || entry.name.len() < 5 || !entry.name[entry.name.len() - 4..].eq_ignore_ascii_case(b".elf") { return; }
        let name = task_name(entry.name);
        if name.as_bytes() == b"kernel" { return; }
        let service = BOOT_SERVICES.iter().any(|s| s.as_bytes() == name.as_bytes());
        let Some(name) = Text::new(core::str::from_utf8(name.as_bytes()).unwrap_or("?")) else { return };
        let size = entry.size as u64;
        let (note, requests) = match kept.meet(name.as_str().as_bytes(), size, if service { Word::None } else { Word::Unread }) {
            Word::Unread => (loader::Note::Unread, 0), Word::Read(word) => (loader::Note::Read, word), Word::None => (loader::Note::None, 0),
        };
        visit(loader::Program { name, size, service, note, requests });
    });
    kept.end(whole.is_ok());
}

// The word of program `name` for the lists. `Unread` when its drive does not answer or the file is another by now.
fn word_of(name: &[u8], size: u64) -> Word {
    let file = match open(name) { Ok((file, _, _)) => file, Err(Error::NotFound) => return Word::None, Err(_) => return Word::Unread };
    if file.size() as u64 != size { return Word::Unread; }
    match note_of(&file) {
        (_, false) => Word::Unread,
        (Ok((flags, _, _)), _) => Word::Read(flags),
        (Err(why), _) => { refused(core::str::from_utf8(name).unwrap_or("?"), why); Word::None }
    }
}

// Whether a turn between two requests has something to read.
fn unread(kept: &Kept) -> bool { !kept.listed() || kept.next().is_some() }

// That turn: the first one reads the directory, each other one program's note. The words are for the lists alone: a
// launch and `inspect*` read the file (MC-3.11). `first`: when the reading began and its longest turn, which is what a
// request may wait for it, for one line of the log.
fn read_next(kept: &mut Kept, pace: &mut Pace, first: &mut Option<(usize, usize)>) {
    let began = mind::time::uptime_ms();
    match kept.next() {
        None => each_program(kept, |_| {}),
        Some((name, len, size)) => kept.put(&name[..len], size, word_of(&name[..len], size)),
    }
    let now = mind::time::uptime_ms();
    if let Some((_, longest)) = first { *longest = (*longest).max(now - began); }
    pace.turn(began, now);
    if unread(kept) { return; }
    let (read, none) = kept.counts();
    if let Some((since, longest)) = first.take() { mind::println!("[LOADER] REQUEST WORDS OF {} PROGRAMS READ IN {} MS, {} WITHOUT ONE; THE LONGEST TURN {} MS", read, now - since, none, longest); }
}

// `list`: the first 128 the directory gives; a cut list is logged once, as `list-after` gives every one (000-KRN-0339).
fn programs(kept: &mut Kept) -> List<loader::Program, 128> {
    static CUT_SAID: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    let (mut list, mut left) = (List::default(), 0usize);
    each_program(kept, |program| if !list.push(program) { left += 1 });
    if left > 0 && !CUT_SAID.swap(true, core::sync::atomic::Ordering::Relaxed) {
        mind::println!("[LOADER] list: {} PROGRAMS ON THE DISK, THE FIRST 128 GIVEN; list-after GIVES EVERY ONE", 128 + left);
    }
    list
}

// `list-after`: the first 64 programs after (`name`, `size`) in the order of names, then sizes (000-KRN-0339).
fn programs_after(kept: &mut Kept, name: &str, size: u64) -> List<loader::Program, 64> {
    fn key(p: &loader::Program) -> (&[u8], u64) { (p.name.as_str().as_bytes(), p.size) }
    let mut page: Page<loader::Program, 64> = Page::new();
    each_program(kept, |p| if key(&p) > (name.as_bytes(), size) { page.offer(p, |a, b| key(a) < key(b)) });
    let mut list = List::default();
    for p in page.items() { list.push(p); }
    list
}

mind::entry!(main);
// The slot this boot runs from (BootInfo.boot_slot), for the helpers' files.
static BOOT_SLOT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(BOOT_SLOT_ROOT);
// Whether the booted slot holds applications, so that they come from it and not the root (351-KRN-0151, 351-UPD-0023).
static SLOT_APPS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

// The booted slot's directory, with its slash; "" on a disk without slots.
fn slot_dir() -> &'static str {
    match BOOT_SLOT.load(core::sync::atomic::Ordering::Relaxed) { BOOT_SLOT_A => "MIND/A/", BOOT_SLOT_B => "MIND/B/", _ => "" }
}
// Where applications are: the booted slot when it holds any, else the disk root.
fn apps_dir() -> &'static str { if SLOT_APPS.load(core::sync::atomic::Ordering::Relaxed) { slot_dir() } else { "" } }

// A slot holds applications when it holds any *.elf that is no boot file: the updater's own test before `apply`. A slot
// staged before 351-UPD-0023 holds none, and the root's run.
fn find_slot_apps() {
    let dir = slot_dir();
    if dir.is_empty() { return; }
    let mut found = false;
    let _ = fs::list(dir.trim_end_matches('/'), |entry| {
        let elf = !entry.is_dir && entry.name.len() > 4 && entry.name[entry.name.len() - 4..].eq_ignore_ascii_case(b".elf");
        let boot = entry.name.eq_ignore_ascii_case(b"kernel.elf") || BOOT_FILES.iter().any(|f| f.as_bytes().eq_ignore_ascii_case(entry.name));
        found |= elf && !boot;
    });
    SLOT_APPS.store(found, core::sync::atomic::Ordering::Relaxed);
    mind::println!("[LOADER] APPLICATIONS FROM {}", if found { dir } else { "THE ROOT: THE BOOTED SLOT HOLDS NONE" });
}

fn main(info: &'static BootInfo) {
    static mut LAUNCHER: Launcher = Launcher {
        sessions: [const { None }; SESSIONS], next: 0,
        helpers: [None; HELPERS], pkg_helpers: [None; PKG_HELPERS],
        started: [None; STARTED], oldest: 0,
        running: [const { None }; RUNNING], oldest_running: 0,
    };
    BOOT_SLOT.store(info.boot_slot.slot, core::sync::atomic::Ordering::Relaxed);
    let _ = fs::prepare();
    find_slot_apps();
    mind::println!("[LOADER] READY");
    let launcher = unsafe { &mut *core::ptr::addr_of_mut!(LAUNCHER) };
    static mut KEPT: Kept = Kept::new();
    let kept = unsafe { &mut *core::ptr::addr_of_mut!(KEPT) };
    let mut first = Some((mind::time::uptime_ms(), 0));
    let (mut pace, mut served) = (Pace::new(mind::time::uptime_ms()), false);
    loop {
        if core::mem::take(&mut served) { pace.asked(mind::time::uptime_ms()); }
        // While words are left to read, a request that waits goes first, and a turn without one reads a program's; one
        // that waited too long beside requests goes before the next of them (`Pace`).
        let reading = unread(kept);
        let wait = if reading { pace.wait(mind::time::uptime_ms()) } else { 0 };
        if reading && wait == 0 { read_next(kept, &mut pace, &mut first); }
        let request = match Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, if reading { wait.max(1) } else { 0 }) {
            Ok(request) => request,
            Err(_) => { if reading && wait > 0 { read_next(kept, &mut pace, &mut first); } continue }
        };
        served = reading;
        let owner = request.sender;
        // A helpers-only client (the updater's, 109-KRN-0117) may list, inspect and start helpers, and start no program.
        let refuse = request.badge == mind::process::BADGE_HELPERS_ONLY;
        let denied = loader::Error::Rights;
        // Requests in idl/loader.wit; a message that is not a call is dropped with its capability.
        let _ = match loader::decode(&request, RECEIVED_CAP) {
            Ok((loader::Request::Run { .. }, call)) if refuse => loader::reply_run(call, Err(Error::Rights)),
            Ok((loader::Request::Begin { .. }, call)) if refuse => loader::reply_begin(call, Err(denied)),
            Ok((loader::Request::BeginHelper { .. }, call)) if refuse => loader::reply_begin_helper(call, Err(denied)),
            Ok((loader::Request::LimitCpu { .. }, call)) if refuse => loader::reply_limit_cpu(call, Err(denied)),
            Ok((loader::Request::Grant { .. }, call)) if refuse => { let _ = ipc::drop_cap(RECEIVED_CAP); loader::reply_grant(call, Err(denied)) }
            Ok((loader::Request::GrantMemory { .. }, call)) if refuse => { let _ = ipc::drop_cap(RECEIVED_CAP); loader::reply_grant_memory(call, Err(denied)) }
            Ok((loader::Request::GrantFirmware { .. }, call)) if refuse => { let _ = ipc::drop_cap(RECEIVED_CAP); loader::reply_grant_firmware(call, Err(denied)) }
            Ok((loader::Request::Commit { .. }, call)) if refuse => loader::reply_commit(call, Err(denied)),
            Ok((loader::Request::CommitInFront { .. }, call)) if refuse => loader::reply_commit_in_front(call, Err(denied)),
            Ok((loader::Request::CommitWithInput { .. }, call)) if refuse => loader::reply_commit_with_input(call, Err(denied)),
            Ok((loader::Request::Abort { .. }, call)) if refuse => loader::reply_abort(call, Err(denied)),
            Ok((loader::Request::Linux { .. }, call)) if refuse => loader::reply_linux(call, Err(denied)),
            Ok((loader::Request::Watch { .. }, call)) if refuse => { let _ = ipc::drop_cap(RECEIVED_CAP); loader::reply_watch(call, Err(denied)) }
            Ok((loader::Request::Stop { .. }, call)) if refuse => loader::reply_stop(call, Err(denied)),
            Ok((loader::Request::List, call)) => loader::reply_list(call, programs(kept).as_slice()),
            Ok((loader::Request::ListAfter { name, size }, call)) => loader::reply_list_after(call, programs_after(kept, name.as_str(), size).as_slice()),
            Ok((loader::Request::Run { name, args }, call)) => loader::reply_run(call, launcher.run(owner, name.as_str(), args.as_str())),
            Ok((loader::Request::Begin { name, args }, call)) => loader::reply_begin(call, launcher.begin(owner, name.as_str(), args.as_str())),
            Ok((loader::Request::BeginHelper { helper, args, memory_mib }, call)) => loader::reply_begin_helper(call, launcher.begin_helper(owner, helper.as_str(), args.as_str(), memory_mib)),
            Ok((loader::Request::LimitCpu { session, budget_us, period_us }, call)) => loader::reply_limit_cpu(call, launcher.limit_cpu(owner, session, budget_us, period_us)),
            Ok((loader::Request::ProgramOf { pid }, call)) => loader::reply_program_of(call, launcher.program_of(pid)),
            Ok((loader::Request::Grant { session, slot, .. }, call)) => loader::reply_grant(call, launcher.grant(owner, session, slot)),
            Ok((loader::Request::GrantMemory { session, slot, .. }, call)) => loader::reply_grant_memory(call, launcher.grant_memory(owner, session, slot)),
            Ok((loader::Request::GrantFirmware { session, .. }, call)) => loader::reply_grant_firmware(call, launcher.grant_firmware(owner, session)),
            Ok((loader::Request::Commit { session }, call)) => loader::reply_commit(call, launcher.commit(owner, session, false, false).map(|(pid, _)| pid)),
            Ok((loader::Request::CommitInFront { session }, call)) => loader::reply_commit_in_front(call, launcher.commit(owner, session, true, false).map(|(pid, _)| pid)),
            Ok((loader::Request::CommitWithInput { session, front }, call)) => {
                let started = launcher.commit(owner, session, front, true);
                let sent = loader::reply_commit_with_input(call, started.map(|(_, writer)| writer));
                // Moved with the reply; one the caller did not take is dropped, so the program's input ends.
                if let Ok((_, writer)) = started { let _ = ipc::drop_cap(writer); }
                sent
            }
            Ok((loader::Request::Abort { session }, call)) => loader::reply_abort(call, launcher.abort(owner, session)),
            Ok((loader::Request::Linux { session, list_capabilities }, call)) => loader::reply_linux(call, launcher.linux(owner, session, list_capabilities)),
            Ok((loader::Request::Watch { session, .. }, call)) => loader::reply_watch(call, launcher.watch(owner, session)),
            Ok((loader::Request::Stop { pid }, call)) => loader::reply_stop(call, launcher.stop(owner, pid)),
            Ok((loader::Request::Inspect { name }, call)) => loader::reply_inspect(call, inspect(name.as_str()).as_ref().map_err(|e| *e)),
            Ok((loader::Request::InspectRequests { name }, call)) => loader::reply_inspect_requests(call, requests(name.as_str())),
            Ok((loader::Request::InspectMoreRequests { name }, call)) => loader::reply_inspect_more_requests(call, request_words(name.as_str()).map(|words| words.1)),
            Ok((loader::Request::Helper { which, .. }, call)) => {
                let started = launcher.helper(owner, which);
                if started.is_err() { let _ = ipc::drop_cap(RECEIVED_CAP); } // not moved into a helper
                loader::reply_helper(call, started)
            }
            Err(reason) => if request.is_call { wire::reject(reason) } else { Ok(()) },
        };
    }
}
