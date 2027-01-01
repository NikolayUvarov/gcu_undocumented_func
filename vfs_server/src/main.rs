#![no_std]
#![no_main]
// vfs_server v2 (idl/vfs.wit): FAT volumes from the block drivers — the boot disk, its log partition `log` and the RAM
// disk `ram` — read and written through handles, and the model disk `models` (251), read only. A handle belongs to the
// client that opened it (PID and badge) and carries a zone: what it may change. A client's badge decides the zone of a
// root: applications get read-only roots; the user's badge (the shell's client) writes on `ram` outside `system/`, on `log` and
// in the boot disk's `data` directory only, so boot files and models are never writable. A handle opened from another
// never has a wider zone (MC-3.4); `..` is refused (paths stay below a handle). On the boot and RAM disks `system/` holds the
// private directories of services (351-NET-0005): only the client with the directory's badge may open, read or write
// it. The updater's badge may fill the slot the system did not boot from and write the boot records in place (351-UPD-0008,
// zone.rs). Each boot's system log goes to the log volume (journal.rs).
extern crate alloc;
mod disk;
mod fat;
mod handles;
mod install;
mod installer;
mod cadence;
mod journal;
mod zone;

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use disk::{Disk, Io, Shared};
use fat::{Node, Volume};
use handles::Handles;
use journal::Journal;
use zone::{Zone, PRIVATE, RECORD};
use mind::abi::*;
use mind::fs::{BADGE_EFFECTOR, BADGE_EFFECTOR_GW, BADGE_INSTALL, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_OWNERS, BADGE_TIMED, BADGE_UPDATE, BADGE_USER, ENTRY_ARCHIVE, ENTRY_DIR, ENTRY_HIDDEN, ENTRY_READ_ONLY, ENTRY_SYSTEM, MODE_CREATE, MODE_NEW, MODE_TRUNCATE, MODE_WRITE};
use mind::idl::codec::Text;
use mind::idl::vfs::{self, Error, Request};
use mind::idl::install as inst;
use mind::idl::wire::Call;
use mind::idl::{rtc, wire};
use mind::ipc::{self, Endpoint};

const RECEIVED: usize = 9;
const MODELS_LABEL: &str = "MIND MODELS";
const HANDLES: usize = 96;

struct Handle { owner: u64, badge: u16, volume: usize, node: Node, name: String, zone: Zone }

struct Mounted { name: &'static str, volume: Volume<Shared> }

// A client confined to one directory (`scope`): the capability vfs_server minted with the scope's badge stays here, so
// ending the scope revokes every copy of it. The first task that opens a root with the badge is its only user, or the
// task its maker names (`adopt`, 2.5).
struct Scope { badge: u16, volume: usize, node: Node, name: String, zone: Zone, user: Option<u64>, made_ms: u64, cap: usize, maker: u64 }

// `inactive`: the slot the updater may fill, None on a system booted from its volume's root.
// `live`: on a live boot, the installer's disks (352-KRN-0269).
struct Server { volumes: Vec<Mounted>, handles: Handles<Handle>, scopes: Vec<Option<Scope>>, next_badge: u16, journal: Option<(usize, Journal)>, inactive: Option<&'static str>, live: Option<installer::Live> }

const SCOPES: usize = 64; // the loader's programs' own directories (000-KRN-0170) beside the launchers' scopes
const FILL_WINDOW: usize = 64 << 20; // `fill` maps the lent object this much at a time, within the shared-mapping limit
const SCOPE_UNUSED_MS: u64 = 60_000; // a scope nobody took up ends after a minute
// Badges of scoped clients start here (below: applications 0, the user 1).
const SCOPE_BADGE_FIRST: u16 = 0x100;
const INIT_PID: u64 = 1; // the kernel's first task: the kernel names the sender of a request
// The label of the boot disk's log partition, which every computer can read and write (211-PRT-0006).
const LOG_LABEL: &str = "MIND LOG";
// A data partition or disk for large signed application packages off the 504 MiB FAT16 boot volume (264-UPD-0058).
const APPS_LABEL: &str = "MIND APPS";

fn error(e: fat::Error) -> Error {
    match e {
        fat::Error::NotFound => Error::NotFound, fat::Error::Exists => Error::Exists, fat::Error::NotEmpty => Error::NotEmpty, fat::Error::Invalid => Error::Invalid,
        fat::Error::NoSpace => Error::NoSpace, fat::Error::ReadOnly => Error::ReadOnly, fat::Error::Io => Error::Io, fat::Error::Name => Error::Name,
        fat::Error::NotDirectory => Error::NotDirectory, fat::Error::IsDirectory => Error::IsDirectory,
    }
}

// The checked parts of a relative path: no `.` or `..`, nothing empty but separators.
fn parts(path: &str) -> Result<Vec<&str>, Error> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.iter().any(|p| *p == "." || *p == "..") { return Err(Error::Invalid); }
    Ok(parts)
}

// Calendar time for new and changed entries, from the RTC (none: 2000-01-01).
fn now() -> u32 {
    let rtc = Endpoint(SLOT_VFS_RTC);
    let days = rtc::date(rtc).ok().flatten().unwrap_or(0);
    let seconds = rtc::now(rtc).ok().flatten().unwrap_or(0);
    fat::stamp(days, seconds)
}

impl Server {
    // The system log's new records to this boot's file, when due (or `now`, at a flush); open handles of the file see
    // its new size.
    fn save_journal(&mut self, now: bool) {
        let now_ms = mind::time::uptime_ms() as u64;
        let Some((index, journal)) = self.journal.as_mut() else { return };
        if !now && now_ms < journal.due { return; }
        let index = *index;
        // Looked at every SAVE_MS, saved as cadence.rs says (211-KRN-0223); a save that failed is tried at RETRY_MS.
        if !now && !journal.failing && !journal.wanted(Endpoint(SLOT_LOG), now_ms) { journal.due = now_ms + journal::SAVE_MS; return; }
        let saved = journal.save(&mut self.volumes[index].volume, Endpoint(SLOT_LOG), self::now(), now_ms);
        // A drive that is gone is not asked every SAVE_MS: requests would wait behind each try (211-KRN-0050).
        journal.due = now_ms + if journal.failing { journal::RETRY_MS } else { journal::SAVE_MS };
        if let Some(node) = saved { self.refresh(index, node); }
    }

    // A volume held in the middle of a change says why, once (100005-KRN-0465).
    fn tell_doubts(&mut self) {
        for m in self.volumes.iter_mut() {
            let Some((sector, what)) = m.volume.take_doubt() else { continue };
            mind::println!("[VFS] FAT{} AT LBA {}: FAT SECTOR {} READ WRONG: {}. NOT WRITTEN BACK; HELD READ-ONLY UNTIL THE NEXT START", m.volume.bits(), m.volume.start(), sector, what);
        }
    }

    // The log saved, every volume written and closed to changes; the log's file is not written after it either.
    fn settle(&mut self) -> Result<(), Error> {
        self.save_journal(true);
        self.journal = None;
        let mut result = Ok(());
        for v in self.volumes.iter_mut() { if let Err(e) = v.volume.settle() { result = result.and(Err(error(e))); } }
        result
    }

    fn get(&self, id: u32, sender: u64, badge: u16) -> Result<&Handle, Error> {
        self.handles.get(id).filter(|h| h.owner == sender && h.badge == badge).ok_or(Error::Invalid)
    }

    fn add(&mut self, handle: Handle) -> Result<u32, Error> {
        // Handles of dead clients are freed when the table is full.
        if self.handles.full() { self.handles.close_all(|h| !mind::process::alive(h.owner)); }
        self.handles.add(handle).ok_or(Error::Handles)
    }

    // From directory node `node` (zone `zone`) along `parts`; `create` makes missing directories where allowed.
    fn walk(&mut self, volume: usize, mut node: Node, mut zone: Zone, parts: &[&str], create: bool, badge: u16) -> Result<(Node, Zone), Error> {
        for part in parts {
            let next = zone.below(part, badge, self.inactive);
            if next == Zone::Hidden { return Err(Error::Denied); }
            let v = &mut self.volumes[volume].volume;
            node = match v.find(&node, part) {
                Ok(entry) if entry.node.is_dir() => entry.node,
                Ok(_) => return Err(Error::NotDirectory),
                Err(fat::Error::NotFound) if create => {
                    // `system` itself is made by the first service that makes its private directory.
                    let owner = matches!(next, Zone::System | Zone::RamSystem) && PRIVATE.iter().any(|&(_, b)| b == badge);
                    if next != Zone::Writable && !owner { return Err(if v.writable() { Error::Denied } else { Error::ReadOnly }); }
                    // Keep a single FAT name for the reserved directory even on a mixed-case first open.
                    let name = if next == Zone::RamSystem { "system" } else { part };
                    v.create(&node, name, true, now()).map_err(error)?
                }
                Err(e) => return Err(error(e)),
            };
            zone = next;
        }
        Ok((node, zone))
    }

    // The directory of `path` below handle `dir` and the last name of the path.
    fn parent<'p>(&mut self, dir: u32, sender: u64, badge: u16, path: &'p str) -> Result<(usize, Node, Zone, &'p str), Error> {
        let parts = parts(path)?;
        let (&name, folders) = parts.split_last().ok_or(Error::Invalid)?;
        let h = self.get(dir, sender, badge)?;
        let (volume, node, zone) = (h.volume, h.node, h.zone);
        if !node.is_dir() { return Err(Error::NotDirectory); }
        let (node, zone) = self.walk(volume, node, zone, folders, false, badge)?;
        Ok((volume, node, zone, name))
    }

    // After a change to a file, other handles of the same entry see its new size and clusters.
    fn refresh(&mut self, volume: usize, node: Node) {
        for h in self.handles.iter_mut() { if h.volume == volume && node.entry.is_some() && h.node.entry == node.entry { h.node = node; } }
    }

    fn scope_of(&self, badge: u16) -> Option<usize> {
        if badge < SCOPE_BADGE_FIRST { return None; }
        self.scopes.iter().position(|s| s.as_ref().is_some_and(|s| s.badge == badge))
    }

    fn end_scope(&mut self, index: usize) {
        if let Some(scope) = self.scopes[index].take() {
            let _ = ipc::revoke(scope.cap);
            let _ = ipc::drop_cap(scope.cap);
            mind::println!("[VFS] SCOPE {:#x} ENDED", scope.badge);
        }
    }

    // Scopes whose task has ended, or that nobody took up, are revoked.
    fn sweep_scopes(&mut self) {
        let now = mind::time::uptime_ms() as u64;
        for index in 0..self.scopes.len() {
            let over = self.scopes[index].as_ref().is_some_and(|s| match s.user { Some(pid) => !mind::process::alive(pid), None => now.saturating_sub(s.made_ms) > SCOPE_UNUSED_MS });
            if over { self.end_scope(index); }
        }
    }

    fn writable(&self, zone: Zone, volume: usize) -> Result<(), Error> {
        if !self.volumes[volume].volume.writable() { return Err(Error::ReadOnly); }
        if zone != Zone::Writable { return Err(Error::Denied); }
        Ok(())
    }

    // The installer's calls (idl/install.wit), from the shell's client badged BADGE_INSTALL; nothing else is served meanwhile.
    fn serve_install(&mut self, request: inst::Request, call: Call, info: &BootInfo) -> mind::Result<()> {
        let volumes = &self.volumes;
        let mounted = |disk: &Shared| volumes.iter().any(|m| m.volume.disk.same(disk));
        match request {
            inst::Request::Disks => {
                let result = self.live.as_ref().map(|live| live.disks(&mounted)).ok_or(inst::Error::NotLive);
                inst::reply_disks(call, result.as_deref().map_err(|e| *e))
            }
            inst::Request::Install { number, typed, erase } => {
                let seed = (mind::time::uptime_ms() as u64) << 32 ^ now() as u64;
                let check = |volume: &mut Volume<Shared>, signature: [u8; 4]| installer::holds_manifest(volume, signature, info);
                let result = match self.live.as_mut() { Some(live) => live.install(number, typed.as_str(), erase, now(), seed, &mounted, &check), None => Err(inst::Error::NotLive) };
                inst::reply_install(call, result.as_ref().map_err(|e| *e))
            }
        }
    }

    fn serve(&mut self, request: Request, call: Call, sender: u64, badge: u16) -> mind::Result<()> {
        let user = badge == BADGE_USER;
        match request {
            Request::Root { name } => {
                let name = name.as_str();
                let result = (|| {
                    // A scoped client's root of its volume is the scope's directory; other roots are refused.
                    if badge >= SCOPE_BADGE_FIRST {
                        let index = self.scope_of(badge).ok_or(Error::Denied)?;
                        let scope = self.scopes[index].as_mut().unwrap();
                        match scope.user { None => scope.user = Some(sender), Some(pid) if pid != sender => return Err(Error::Denied), _ => {} }
                        let (volume, node, zone, dir_name) = (scope.volume, scope.node, scope.zone, scope.name.clone());
                        if !self.volumes[volume].name.eq_ignore_ascii_case(name) { return Err(Error::Denied); }
                        return self.add(Handle { owner: sender, badge, volume, node, name: dir_name, zone });
                    }
                    let volume = self.volumes.iter().position(|m| m.name.eq_ignore_ascii_case(name)).ok_or(Error::NotFound)?;
                    let zone = Zone::root(self.volumes[volume].name, user);
                    let node = self.volumes[volume].volume.root();
                    self.add(Handle { owner: sender, badge, volume, node, name: String::new(), zone })
                })();
                vfs::reply_root(call, result)
            }
            Request::OpenDir { dir, path, create } => {
                let result = (|| {
                    let parts = parts(path.as_str())?;
                    let h = self.get(dir, sender, badge)?;
                    let (volume, node, zone, name) = (h.volume, h.node, h.zone, h.name.clone());
                    if !node.is_dir() { return Err(Error::NotDirectory); }
                    let (node, zone) = self.walk(volume, node, zone, &parts, create, badge)?;
                    // A directory made here reaches the medium now, as a remove and a rename do (000-KRN-0212).
                    if create && self.volumes[volume].volume.changed() { self.volumes[volume].volume.flush().map_err(error)?; }
                    let name = parts.last().map_or(name, |p| String::from(*p));
                    self.add(Handle { owner: sender, badge, volume, node, name, zone })
                })();
                vfs::reply_open_dir(call, result)
            }
            Request::Open { dir, path, mode } => {
                let result = (|| {
                    let (volume, parent, zone, name) = self.parent(dir, sender, badge, path.as_str())?;
                    let zone = zone.below(name, badge, self.inactive);
                    if zone == Zone::Hidden { return Err(Error::Denied); }
                    let write = mode & (MODE_WRITE | MODE_CREATE | MODE_TRUNCATE) != 0;
                    // A boot record is only written in place: never made, emptied or replaced.
                    if write && zone == Zone::Record {
                        if mode & (MODE_CREATE | MODE_TRUNCATE | MODE_NEW) != 0 { return Err(Error::Denied); }
                        if !self.volumes[volume].volume.writable() { return Err(Error::ReadOnly); }
                    } else if write { self.writable(zone, volume)?; }
                    let v = &mut self.volumes[volume].volume;
                    let mut node = match v.find(&parent, name) {
                        Ok(_) if mode & MODE_NEW != 0 => return Err(Error::Exists),
                        Ok(entry) => entry.node,
                        Err(fat::Error::NotFound) if mode & MODE_CREATE != 0 => v.create(&parent, name, false, now()).map_err(error)?,
                        Err(e) => return Err(error(e)),
                    };
                    if node.is_dir() { return Err(if zone == Zone::Record { Error::Denied } else { Error::IsDirectory }); }
                    if zone == Zone::Record && mode & MODE_WRITE != 0 && node.size != RECORD { return Err(Error::Invalid); }
                    if mode & MODE_TRUNCATE != 0 && node.size != 0 { v.truncate(&mut node, 0, now()).map_err(error)?; }
                    let zone = if mode & MODE_WRITE != 0 { zone } else { Zone::ReadOnly };
                    let id = self.add(Handle { owner: sender, badge, volume, node, name: String::from(name), zone })?;
                    self.refresh(volume, node);
                    Ok(id)
                })();
                vfs::reply_open(call, result)
            }
            Request::Read { file, offset, length } => {
                let mut data = Vec::new();
                let result = (|| {
                    let h = self.get(file, sender, badge)?;
                    let (volume, node) = (h.volume, h.node);
                    data.resize((length as usize).min(mind::fs::CHUNK), 0);
                    let n = self.volumes[volume].volume.read(&node, offset, &mut data).map_err(error)?;
                    data.truncate(n);
                    Ok(())
                })();
                vfs::reply_read(call, result.map(|_| &data[..]))
            }
            Request::Write { file, offset, data } => {
                let result = (|| {
                    let h = self.get(file, sender, badge)?;
                    let (volume, mut node, zone) = (h.volume, h.node, h.zone);
                    // A boot record: the whole record in its sector, then flushed (docs/update/slots.md).
                    if zone == Zone::Record {
                        if offset != 0 || data.len() != RECORD as usize || node.size != RECORD { return Err(Error::Invalid); }
                        let v = &mut self.volumes[volume].volume;
                        v.overwrite(&node, 0, data).map_err(error)?;
                        v.flush().map_err(error)?;
                        return Ok(RECORD);
                    }
                    self.writable(zone, volume)?;
                    let n = self.volumes[volume].volume.write(&mut node, offset, data, now()).map_err(error)?;
                    self.refresh(volume, node);
                    Ok(n as u32)
                })();
                vfs::reply_write(call, result)
            }
            Request::Truncate { file, size } => {
                let result = (|| {
                    let h = self.get(file, sender, badge)?;
                    let (volume, mut node, zone) = (h.volume, h.node, h.zone);
                    self.writable(zone, volume)?;
                    self.volumes[volume].volume.truncate(&mut node, size, now()).map_err(error)?;
                    self.refresh(volume, node);
                    Ok(())
                })();
                vfs::reply_truncate(call, result)
            }
            Request::Stat { handle } => {
                let result = self.get(handle, sender, badge).map(|h| entry(&h.name, &h.node));
                vfs::reply_stat(call, result.as_ref().map_err(|e| *e))
            }
            Request::List { dir, start } => {
                let result = (|| {
                    let h = self.get(dir, sender, badge)?;
                    let (volume, node, zone) = (h.volume, h.node, h.zone);
                    if !node.is_dir() { return Err(Error::NotDirectory); }
                    let mut all = self.volumes[volume].volume.list(&node).map_err(error)?;
                    // Filter before applying the client's page offset.
                    if zone == Zone::RamSystem { all.retain(|e| zone.visible(&e.name, badge)); }
                    Ok(all)
                })();
                // At most 16 entries from `start` (vfs.wit `list<entry, 16>`).
                let items: Result<Vec<vfs::Entry>, Error> = result.map(|all| all.iter().skip(start as usize).take(16).map(|e| entry(&e.name, &e.node)).collect());
                vfs::reply_list(call, items.as_deref().map_err(|e| *e))
            }
            Request::Remove { dir, path } => {
                let result = (|| {
                    let (volume, parent, zone, name) = self.parent(dir, sender, badge, path.as_str())?;
                    self.writable(zone.below(name, badge, self.inactive), volume)?;
                    let v = &mut self.volumes[volume].volume;
                    let entry = v.find(&parent, name).map_err(error)?;
                    v.remove(&parent, name).map_err(error)?;
                    // A scope of the removed directory ends.
                    for index in 0..self.scopes.len() {
                        if self.scopes[index].as_ref().is_some_and(|s| s.volume == volume && entry.node.cluster >= 2 && s.node.cluster == entry.node.cluster) { self.end_scope(index); }
                    }
                    // Handles of the removed entry are closed: its clusters may be reused.
                    self.handles.close_all(|h| h.volume == volume && (h.node.entry == entry.node.entry || (entry.node.cluster >= 2 && h.node.cluster == entry.node.cluster)));
                    // Only directory entries and the FAT changed, which no close flushes: a pulled disk keeps the removal (000-KRN-0212).
                    self.volumes[volume].volume.flush().map_err(error)
                })();
                vfs::reply_remove(call, result)
            }
            Request::Rename { dir, from, target, to } => {
                let result = (|| {
                    let (volume, source, source_zone, name) = self.parent(dir, sender, badge, from.as_str())?;
                    let (target_volume, destination, target_zone, new_name) = self.parent(target, sender, badge, to.as_str())?;
                    if volume != target_volume { return Err(Error::Invalid); }
                    self.writable(source_zone.below(name, badge, self.inactive), volume)?;
                    self.writable(target_zone.below(new_name, badge, self.inactive), volume)?;
                    let v = &mut self.volumes[volume].volume;
                    let old = v.find(&source, name).map_err(error)?.node;
                    let moved = v.rename(&source, name, &destination, new_name).map_err(error)?;
                    for h in self.handles.iter_mut() { if h.volume == volume && old.entry.is_some() && h.node.entry == old.entry { h.node = moved; h.name = String::from(new_name); } }
                    // As a removal: a pulled disk keeps the new name, not the old file's removal alone (000-KRN-0212).
                    self.volumes[volume].volume.flush().map_err(error)
                })();
                vfs::reply_rename(call, result)
            }
            Request::Volume { handle } => {
                let result = (|| {
                    let h = self.get(handle, sender, badge)?;
                    let (volume, zone) = (h.volume, h.zone);
                    let m = &mut self.volumes[volume];
                    let free = m.volume.free_clusters().map_err(error)? as u64 * m.volume.cluster_bytes() as u64;
                    Ok((m.name, m.volume.label(), m.volume.bits(), m.volume.total_bytes(), free, m.volume.cluster_bytes(), m.volume.writable() && matches!(zone, Zone::Writable | Zone::BootRoot | Zone::RamRoot)))
                })();
                let volume = result.map(|r| vfs::Volume { name: text(r.0), label: text(&r.1), fat_bits: r.2, bytes: r.3, free: r.4, cluster: r.5, writable: r.6 });
                vfs::reply_volume(call, volume.as_ref().map_err(|e| *e))
            }
            Request::Check { handle } => {
                // A check reads the whole FAT and directory tree; any client may ask (it changes nothing).
                let result = self.get(handle, sender, badge).map(|h| h.volume).and_then(|volume| self.volumes[volume].volume.check().map_err(error));
                let report = result.map(|r| vfs::Report { files: r.files, directories: r.directories, used: r.used, free: r.free, lost: r.lost,
                    lost_chains: r.lost_chains, cross_linked: r.cross_linked, bad_chains: r.bad_chains, sizes: r.sizes, bad_entries: r.bad_entries, dirty: r.dirty,
                    first: text(&r.first) });
                vfs::reply_check(call, report.as_ref().map_err(|e| *e))
            }
            Request::Scope { dir, writable } => {
                let result = (|| {
                    let h = self.get(dir, sender, badge)?;
                    if !h.node.is_dir() { return Err(Error::NotDirectory); }
                    let zone = h.zone.scope(writable);
                    let (volume, node, name) = (h.volume, h.node, h.name.clone());
                    self.sweep_scopes();
                    let index = self.scopes.iter().position(Option::is_none).ok_or(Error::Handles)?;
                    let badge = loop {
                        let next = self.next_badge;
                        self.next_badge = if next == u16::MAX { SCOPE_BADGE_FIRST } else { next + 1 };
                        if self.scope_of(next).is_none() { break next; }
                    };
                    let cap = ipc::mint_badged(SLOT_SERVICE, CAP_WRITE | CAP_GRANT, badge).map_err(|_| Error::Handles)?;
                    mind::println!("[VFS] SCOPE {:#x} FOR {}:/{} ({})", badge, self.volumes[volume].name, name, if matches!(zone, Zone::Writable | Zone::RamRoot) { "WRITABLE" } else { "READ-ONLY" });
                    self.scopes[index] = Some(Scope { badge, volume, node, name, zone, user: None, made_ms: mind::time::uptime_ms() as u64, cap, maker: sender });
                    Ok(cap)
                })();
                vfs::reply_scope(call, result)
            }
            Request::Format { handle, label } => {
                let result = (|| {
                    let h = self.get(handle, sender, badge)?;
                    let volume = h.volume;
                    if self.volumes[volume].name != "ram" || h.zone != Zone::RamRoot || !user { return Err(Error::Denied); }
                    if h.node.entry.is_some() || !h.node.is_dir() { return Err(Error::Invalid); }
                    // A volume-wide format would discard another badge's private state.
                    let root = h.node;
                    match self.volumes[volume].volume.find(&root, "system") {
                        Ok(_) => return Err(Error::Denied),
                        Err(fat::Error::NotFound) => {}
                        Err(e) => return Err(error(e)),
                    }
                    let label = label.as_str();
                    if !label.bytes().all(|b| b.is_ascii_graphic() || b == b' ') { return Err(Error::Name); }
                    // Handles below the root and scopes on the volume end; root handles stay valid (clients cache them).
                    self.handles.close_all(|h| h.volume == volume && h.node.entry.is_some());
                    for index in 0..self.scopes.len() { if self.scopes[index].as_ref().is_some_and(|s| s.volume == volume) { self.end_scope(index); } }
                    let label = if label.trim().is_empty() { "MIND RAM" } else { label };
                    self.volumes[volume].volume.reformat(label, now()).map_err(error)?;
                    let root = self.volumes[volume].volume.root();
                    for h in self.handles.iter_mut().filter(|h| h.volume == volume) { h.node = root; }
                    mind::println!("[VFS] FORMATTED RAM: AS {} (FAT{})", self.volumes[volume].volume.label(), self.volumes[volume].volume.bits());
                    Ok(())
                })();
                vfs::reply_format(call, result)
            }
            Request::Adopt { scope, task } => {
                // The loader names the program it started with the scope (000-KRN-0170): only the scope's maker may.
                let result = match self.scope_of(scope).and_then(|index| self.scopes[index].as_mut()) {
                    Some(s) if s.maker == sender && s.user.is_none_or(|user| user == task) => { s.user = Some(task); Ok(()) }
                    Some(_) => Err(Error::Denied),
                    None => Err(Error::NotFound),
                };
                vfs::reply_adopt(call, result)
            }
            Request::Settle => {
                let result = if sender == INIT_PID { self.settle() } else { Err(Error::Denied) };
                vfs::reply_settle(call, result)
            }
            Request::Fill { file, offset, target } => {
                // The lent object is mapped a window at a time (a child capability of each part), so vfs_server never
                // holds more of it than one window and the bytes stay the client's (262-KRN-0162).
                let result = (|| {
                    let h = self.get(file, sender, badge)?;
                    let (volume, node) = (h.volume, h.node);
                    if node.is_dir() { return Err(Error::IsDirectory); }
                    let size = mind::mem::size(target).ok_or(Error::Invalid)?;
                    let mut done = 0;
                    while done < size {
                        let Ok(at) = u32::try_from(offset + done as u64) else { break };
                        let window = (size - done).min(FILL_WINDOW);
                        let part = ipc::mint(target, CAP_READ | CAP_WRITE, done, window).map_err(|_| Error::Denied)?;
                        let read = mind::mem::Mapping::new(part).map_err(|_| Error::Denied)
                            .and_then(|mut map| self.volumes[volume].volume.read(&node, at, map.as_mut_slice()).map_err(error));
                        let _ = ipc::drop_cap(part);
                        let n = read?;
                        done += n;
                        if n < window { break; }
                    }
                    Ok(done as u64)
                })();
                vfs::reply_fill(call, result)
            }
            Request::Flush { handle } => {
                // A volume root's flush (the shell's sync, init's before a restart) saves the system log first and leaves
                // its volume clean too (211-KRN-0223); a file's flushes its own volume only, so a writer waits for no save.
                let result = self.get(handle, sender, badge).map(|h| (h.volume, h.node.entry.is_none())).and_then(|(volume, root)| {
                    if root {
                        self.save_journal(true);
                        if let Some(log) = self.journal.as_ref().map(|(index, _)| *index).filter(|&log| log != volume) { let _ = self.volumes[log].volume.flush(); }
                    }
                    self.volumes[volume].volume.flush().map_err(error)
                });
                vfs::reply_flush(call, result)
            }
            Request::Close { handle } => {
                // Closing a file opened for writing flushes its volume.
                let result = self.get(handle, sender, badge).map(|h| (h.volume, h.zone == Zone::Writable && !h.node.is_dir()));
                let result = result.and_then(|(volume, wrote)| {
                    self.handles.close(handle);
                    if wrote { self.volumes[volume].volume.flush().map_err(error) } else { Ok(()) }
                });
                vfs::reply_close(call, result)
            }
        }
    }
}

// Text of at most N bytes of UTF-8 (a longer one is cut at a character).
fn text<const N: usize>(text: &str) -> Text<N> { let mut end = text.len().min(N); while !text.is_char_boundary(end) { end -= 1; } Text::new(&text[..end]).unwrap_or_default() }

fn entry(name: &str, node: &Node) -> vfs::Entry {
    let a = node.attributes;
    let attributes = node.is_dir() as u8 * ENTRY_DIR | if a & fat::ATTR_HIDDEN != 0 { ENTRY_HIDDEN } else { 0 } | if a & fat::ATTR_SYSTEM != 0 { ENTRY_SYSTEM } else { 0 }
        | if a & fat::ATTR_READ_ONLY != 0 { ENTRY_READ_ONLY } else { 0 } | if a & fat::ATTR_ARCHIVE != 0 { ENTRY_ARCHIVE } else { 0 };
    vfs::Entry { name: text(name), size: node.size, modified: node.modified, attributes, directory: node.is_dir() }
}

// This boot's log file on the log volume, when vfs_server may read the system log (init gives it logd's read badge).
// A volume its last writer left dirty is checked before anything is written to it; one with damage a write could
// spread is held, every write refused, and the log says why (000-KRN-0215).
fn checked_if_dirty(volume: &mut Volume<Shared>) {
    if !volume.left_dirty() { return; }
    let (bits, start) = (volume.bits(), volume.start());
    mind::println!("[VFS] FAT{} AT LBA {} WAS LEFT DIRTY: CHECKING", bits, start);
    let report = volume.check_at_mount();
    if let Ok(Some((kept, gone))) = report.as_ref().map(|r| r.renamed.as_ref()) { mind::println!("[VFS] LBA {}: A RENAME CUT SHORT, ONE FILE UNDER TWO NAMES: {} KEPT, {} DROPPED", start, kept, gone); }
    if let Ok(Some((sectors, first))) = report.as_ref().map(|r| r.behind) { mind::println!("[VFS] LBA {}: THE SECOND FAT WAS BEHIND THE FIRST IN {} SECTORS FROM SECTOR {}: BROUGHT UP", start, sectors, first); }
    match report {
        Ok(r) => mind::println!("[VFS] CHECK OF LBA {}: {} FILES, {} DIRECTORIES, {} LOST CLUSTERS, {} CROSS-LINKED, {} BAD CHAINS, {} BAD ENTRIES, {} SIZES{}{}",
                                start, r.files, r.directories, r.lost, r.cross_linked, r.bad_chains, r.bad_entries, r.sizes, if r.first.is_empty() { "" } else { "; FIRST: " }, r.first),
        Err(e) => mind::println!("[VFS] CHECK OF LBA {}: NOT FINISHED ({:?})", start, e),
    }
    if volume.held() { mind::println!("[VFS] FAT{} AT LBA {} IS HELD READ-ONLY: A WRITE COULD SPREAD THE DAMAGE; REPAIR IT FROM ANOTHER SYSTEM", bits, start); }
    else { mind::println!("[VFS] FAT{} AT LBA {}: NO DAMAGE A WRITE COULD SPREAD, WRITABLE", bits, start); }
}

fn start_journal(volumes: &mut [Mounted]) -> Option<(usize, Journal)> {
    let index = volumes.iter().position(|m| m.name == "log" && m.volume.writable())?;
    if !matches!(mind::idl::log::state(Endpoint(SLOT_LOG)), Ok(Ok(_))) { mind::println!("[VFS] LOG: NOT KEPT, THE SYSTEM LOG CANNOT BE READ"); return None; }
    let rtc = Endpoint(SLOT_VFS_RTC);
    let (date, seconds) = (rtc::date(rtc).ok().flatten().map(mind::rtc::civil_from_days), rtc::now(rtc).ok().flatten());
    let mut header = String::from("MIND CORE: THE SYSTEM LOG OF ONE BOOT (211-KRN-0019). [SECONDS SINCE BOOT] TASK(PID) LINE\n");
    if let (Some((y, m, d)), Some(s)) = (date, seconds) { let _ = core::fmt::Write::write_fmt(&mut header, format_args!("STARTED {:04}-{:02}-{:02} {:02}:{:02}:{:02} BY THE MACHINE'S CLOCK\n", y, m, d, s / 3600, s / 60 % 60, s % 60)); }
    let journal = Journal::start(&mut volumes[index].volume, &header, now())?;
    mind::println!("[VFS] LOG: THIS BOOT'S SYSTEM LOG GOES TO LOG:{}", journal.name);
    Some((index, journal))
}

// Whether `volume` is the one the bootloader read the system from: on the partition the firmware named (an MBR disk's
// signature and the start; a GPT partition's start), holding the boot manifest the bootloader verified. `signature` is
// its disk's MBR signature.
fn is_boot_volume(volume: &mut Volume<Shared>, signature: [u8; 4], info: &BootInfo) -> bool {
    let identity = &info.boot_volume;
    let start = volume.start() as u64;
    let place = match identity.kind { VOLUME_MBR => signature == identity.signature[..4] && start == identity.start, VOLUME_GPT => start == identity.start, _ => true };
    if !place { return false; }
    let expected = info.boot_slot.manifest;
    if expected == [0; 32] { return true; }
    let path = match info.boot_slot.slot { BOOT_SLOT_A => "MIND/A/MANIFEST", BOOT_SLOT_B => "MIND/B/MANIFEST", _ => "MANIFEST" };
    let root = volume.root();
    let Ok(node) = volume.lookup(&root, path) else { return false };
    let mut hash = mind::sha256::Sha256::new();
    let (mut at, mut chunk) = (0u32, [0u8; 4096]);
    while at < node.size {
        let Ok(n) = volume.read(&node, at, &mut chunk) else { return false };
        if n == 0 { return false; }
        hash.update(&chunk[..n]);
        at += n as u32;
    }
    hash.finish() == expected
}

// The boot volume as the bootloader named it.
fn describe(identity: &BootVolume) -> String {
    let s = &identity.signature;
    match identity.kind {
        VOLUME_MBR => alloc::format!("MBR DISK {:02X}{:02X}{:02X}{:02X}, PARTITION {} AT LBA {}", s[3], s[2], s[1], s[0], identity.partition, identity.start),
        VOLUME_GPT => alloc::format!("GPT PARTITION {} AT LBA {}", identity.partition, identity.start),
        // A live boot (352-KRN-0268): the volume the loader read into memory, served by ramdisk#2.
        VOLUME_ELTORITO => alloc::format!("EL TORITO ENTRY {} AT BLOCK {} OF ITS MEDIUM, READ INTO MEMORY", identity.partition, identity.start),
        _ => String::from("A VOLUME THE FIRMWARE DID NOT NAME"),
    }
}

// A disk vfs_server mounts from: whole or through windows, its MBR signature (sector 0's bytes 440 to 443), and where
// volumes may start on it.
struct Found { disk: Shared, whole: bool, signature: [u8; 4], starts: Vec<u32> }

// The partitioned disks init gives as windows in SLOT_VFS_PARTS_FIRST.. (307-KRN-0229), from its arguments: `parts`, then
// for each disk its MBR signature in hex and its windows' first sectors, `S:F,F`, in slot order, and `whole` for a disk
// given whole past the slots for those (352-KRN-0473). Each windowed disk: its signature and its windows' first sectors
// with their slots; then the whole disks' slots.
type Windowed = Vec<([u8; 4], Vec<(u64, usize)>)>;
fn windowed(args: &str) -> (Windowed, Vec<usize>) {
    let (mut disks, mut whole) = (Vec::new(), Vec::new());
    let mut words = args.split_ascii_whitespace();
    if words.next() != Some("parts") { return (disks, whole); }
    let mut slot = SLOT_VFS_PARTS_FIRST;
    for word in words {
        if word == "whole" { if slot < SLOT_VFS_PARTS_FIRST + VFS_PARTS { whole.push(slot); } slot += 1; continue; }
        let (signature, firsts) = word.split_once(':').unwrap_or(("", ""));
        let mut windows = Vec::new();
        for first in firsts.split(',') {
            if let (Ok(first), true) = (first.parse(), slot < SLOT_VFS_PARTS_FIRST + VFS_PARTS) { windows.push((first, slot)); }
            slot += 1;
        }
        if let Ok(signature) = u32::from_str_radix(signature, 16) { disks.push((signature.to_le_bytes(), windows)); }
    }
    (disks, whole)
}

fn device_name(kind: usize) -> &'static str { match kind { BLOCK_KIND_ATA => "ATA", BLOCK_KIND_AHCI => "AHCI", BLOCK_KIND_USB => "USB", BLOCK_KIND_VIRTIO => "VIRTIO", BLOCK_KIND_NVME => "NVME", BLOCK_KIND_MMC => "MMC", mind::block::KIND_RAM => "RAM", _ => "?" } }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let mut volumes = Vec::new();
    // The disks and where volumes may start on them: on a whole one (no partition table, or one init could not read),
    // the starts its MBR lists and the GPT start the firmware named; on a partitioned one, seen through its windows at
    // their places (307-KRN-0229), each window's first sector. One cache for each disk, as before.
    let mut disks = Vec::new();
    let (windowed, past) = windowed(mind::process::args_str());
    for slot in (SLOT_BLOCK_FIRST..SLOT_BLOCK_FIRST + BLOCK_DEVICES).chain(past) {
        if mind::dev::cap_info(slot).0 != CAP_KIND_ENDPOINT { continue; }
        let Some(disk) = mind::block::Device::open(Endpoint(slot)).ok().map(Io::Whole).and_then(Disk::new).map(Shared::new) else { continue };
        let mut first = [0u8; fat::SECTOR];
        if !fat::Sectors::read(&mut disk.clone(), 0, &mut first) { continue; }
        // A GPT partition is found by the start the firmware named; MBR ones are listed in the table.
        let gpt = (info.boot_volume.kind == VOLUME_GPT).then(|| u32::try_from(info.boot_volume.start).ok()).flatten();
        let starts = gpt.into_iter().chain(fat::fat_starts(&mut disk.clone()).into_iter().flatten()).collect();
        disks.push(Found { disk, whole: true, signature: [first[440], first[441], first[442], first[443]], starts });
    }
    for (signature, windows) in windowed {
        let devices: Vec<(u64, mind::block::Device)> = windows.iter().filter(|&&(_, slot)| mind::dev::cap_info(slot).0 == CAP_KIND_ENDPOINT)
            .filter_map(|&(first, slot)| mind::block::Device::open(Endpoint(slot)).ok().map(|device| (first, device))).collect();
        let starts = devices.iter().filter_map(|&(first, _)| u32::try_from(first).ok()).collect();
        let Some(disk) = (!devices.is_empty()).then(|| Disk::new(Io::Windows(devices))).flatten().map(Shared::new) else { continue };
        disks.push(Found { disk, whole: false, signature, starts });
    }
    // The boot volume: the one the bootloader read the system from, on whichever drive shows it (211-KRN-0012).
    let mut boot_disk = None;
    'disks: for (index, found) in disks.iter().enumerate() {
        // A file-backed live start must never select a physical disk even if that disk holds the very same manifest.
        if cfg!(feature = "usb-installer") && info.boot_volume.kind == VOLUME_ELTORITO && found.disk.kind() != mind::block::KIND_RAM { continue; }
        for &start in &found.starts {
            let Ok(mut volume) = Volume::mount_at(found.disk.clone(), start) else { continue };
            if !is_boot_volume(&mut volume, found.signature, info) { continue; }
            mind::println!("[VFS] MOUNTED FAT{} FROM {} AT LBA {}{}", volume.bits(), device_name(volume.disk.kind()), volume.start(),
                           if volume.writable() { " (DEVICE WRITABLE)" } else { " (READ-ONLY DEVICE)" });
            mind::println!("[VFS] THE BOOT VOLUME: {}, AND THE MANIFEST THE BOOTLOADER VERIFIED", describe(&info.boot_volume));
            volumes.push(Mounted { name: "", volume });
            // The log and application partitions on the same disk, by their labels (211-KRN-0019, 264-UPD-0058).
            let others: Vec<u32> = if found.whole { fat::fat_starts(&mut found.disk.clone()).into_iter().flatten().collect() } else { found.starts.clone() };
            for other in others.into_iter().filter(|&other| other != start) {
                let Ok(extra) = Volume::mount_at(found.disk.clone(), other) else { continue };
                if extra.label().eq_ignore_ascii_case(LOG_LABEL) && !volumes.iter().any(|m| m.name == "log") {
                    mind::println!("[VFS] MOUNTED FAT{} AT LBA {} AS LOG: ({} KB){}", extra.bits(), other, extra.total_bytes() / 1024, if extra.writable() { "" } else { " (READ-ONLY DEVICE)" });
                    volumes.push(Mounted { name: "log", volume: extra });
                } else if extra.label().eq_ignore_ascii_case(APPS_LABEL) && !volumes.iter().any(|m| m.name == "apps") {
                    mind::println!("[VFS] MOUNTED FAT{} AT LBA {} AS APPS: ({} MB){}", extra.bits(), other, extra.total_bytes() >> 20, if extra.writable() { "" } else { " (READ-ONLY DEVICE)" });
                    volumes.push(Mounted { name: "apps", volume: extra });
                }
            }
            // What was read so far, the manifest's sectors among them, tells this medium from another (000-KRN-0079).
            found.disk.mounted();
            // Checked after that: what a check reads is no part of the medium's identity.
            for m in volumes.iter_mut() { checked_if_dirty(&mut m.volume); }
            boot_disk = Some(index);
            break 'disks;
        }
    }
    // Another volume would give programs and data/ of another system: none is mounted in its place.
    if volumes.is_empty() { mind::println!("[VFS] THE BOOT VOLUME ({}) IS ON NO BLOCK DEVICE: NONE MOUNTED", describe(&info.boot_volume)); }
    let isolated = cfg!(feature = "usb-installer") && info.boot_volume.kind == VOLUME_ELTORITO;
    // A volume labelled MIND MODELS on another drive is the model disk (251): `models`, read-only for every client. A
    // whole disk's first FAT volume, or any window of a partitioned one.
    for found in disks.iter().enumerate().filter(|&(index, _)| !isolated && Some(index) != boot_disk).map(|(_, found)| found) {
        let mounted = if found.whole { Volume::mount(found.disk.clone()).ok() } else { found.starts.iter().filter_map(|&start| Volume::mount_at(found.disk.clone(), start).ok()).find(|v| v.label() == MODELS_LABEL) };
        let Some(volume) = mounted.filter(|volume| volume.label() == MODELS_LABEL) else { continue };
        volume.disk.mounted();
        mind::println!("[VFS] MOUNTED FAT{} FROM {} AS MODELS: ({} MB, READ-ONLY)", volume.bits(), device_name(volume.disk.kind()), volume.total_bytes() >> 20);
        volumes.push(Mounted { name: "models", volume });
        break;
    }
    // A volume labelled MIND APPS on another drive holds large signed application packages off the boot volume (264-UPD-0058).
    if !volumes.iter().any(|m| m.name == "apps") {
        for found in disks.iter().enumerate().filter(|&(index, _)| !isolated && Some(index) != boot_disk).map(|(_, found)| found) {
            let mounted = if found.whole {
                Volume::mount(found.disk.clone()).ok().filter(|v| v.label().eq_ignore_ascii_case(APPS_LABEL))
                    .or_else(|| found.starts.iter().filter_map(|&start| Volume::mount_at(found.disk.clone(), start).ok()).find(|v| v.label().eq_ignore_ascii_case(APPS_LABEL)))
            } else {
                found.starts.iter().filter_map(|&start| Volume::mount_at(found.disk.clone(), start).ok()).find(|v| v.label().eq_ignore_ascii_case(APPS_LABEL))
            };
            let Some(mut volume) = mounted else { continue };
            volume.disk.mounted();
            checked_if_dirty(&mut volume);
            mind::println!("[VFS] MOUNTED FAT{} FROM {} AS APPS: ({} MB){}", volume.bits(), device_name(volume.disk.kind()), volume.total_bytes() >> 20,
                           if volume.writable() { "" } else { " (READ-ONLY DEVICE)" });
            volumes.push(Mounted { name: "apps", volume });
            break;
        }
    }
    // On a live boot the installer keeps every whole disk but the boot volume's, the RAM disks left out (352-KRN-0269).
    let live = (info.boot_volume.kind == VOLUME_ELTORITO).then(|| volumes.iter().find(|m| m.name.is_empty()).map(|m| m.volume.disk.clone())).flatten().map(|source| {
        let held = disks.iter().enumerate().filter(|&(index, found)| Some(index) != boot_disk && found.whole && found.disk.kind() != mind::block::KIND_RAM).map(|(_, found)| found.disk.clone()).collect();
        let live = installer::Live::new(held, source);
        let mounted = |disk: &Shared| volumes.iter().any(|m| m.volume.disk.same(disk));
        mind::println!("[VFS] INSTALLER: A LIVE BOOT, {} DISKS HELD FOR THE SHELL'S INSTALL", live.count());
        for d in live.disks(&mounted) { mind::println!("[VFS] INSTALLER: DISK {}: {}, {:?}", d.number, d.words.as_str(), d.refusal); }
        live
    });
    drop(disks); // a disk no volume holds lets its driver client go
    // The RAM disk: formatted when blank (its contents never outlive the boot).
    if mind::dev::cap_info(SLOT_RAMDISK).0 == CAP_KIND_ENDPOINT {
        if let Some(mut disk) = mind::block::Device::open(Endpoint(SLOT_RAMDISK)).ok().map(Io::Whole).and_then(Disk::new) {
            let mut probe = [0u8; fat::SECTOR];
            let blank = fat::Sectors::read(&mut disk, 0, &mut probe) && probe[510..512] != [0x55, 0xAA];
            if blank && fat::format(&mut disk, "MIND RAM", now()).is_err() { mind::println!("[VFS] CANNOT FORMAT THE RAM DISK"); }
            match Volume::mount(Shared::new(disk)) {
                Ok(volume) => { mind::println!("[VFS] MOUNTED FAT{} FROM RAM AS RAM: ({} KB)", volume.bits(), volume.total_bytes() / 1024); volumes.push(Mounted { name: "ram", volume }); }
                Err(_) => mind::println!("[VFS] NO FAT VOLUME ON THE RAM DISK"),
            }
        }
    }
    let journal = start_journal(&mut volumes);
    // The update zone (351-UPD-0008): the slot that did not boot, on a volume booted from a slot.
    // None on a live boot: its volume is read-only in memory (352-KRN-0269).
    let inactive = match info.boot_slot.slot { _ if live.is_some() => None, BOOT_SLOT_A => Some("B"), BOOT_SLOT_B => Some("A"), _ => None };
    match inactive {
        _ if live.is_some() => mind::println!("[VFS] NO UPDATE ZONE: A LIVE BOOT, ITS VOLUME READ-ONLY IN MEMORY"),
        Some(slot) if !volumes.is_empty() => mind::println!("[VFS] UPDATE ZONE: MIND/{} AND THE BOOT RECORDS, FOR THE UPDATER'S BADGE", slot),
        _ => mind::println!("[VFS] NO UPDATE ZONE: THE SYSTEM DID NOT BOOT FROM A SLOT"),
    }
    let mut server = Server { volumes, handles: Handles::new(HANDLES), scopes: (0..SCOPES).map(|_| None).collect(), next_badge: SCOPE_BADGE_FIRST, journal, inactive, live };
    // The private copy of each request (MC-2.11); the data of a write is decoded in place from it.
    let mut scratch: Box<[u8; vfs::REQUEST_MAX]> = alloc::vec![0u8; vfs::REQUEST_MAX].into_boxed_slice().try_into().unwrap();
    loop {
        // The system log is saved between requests, at least every journal::SAVE_MS.
        let request = match server.journal.as_ref() {
            Some((_, journal)) => Endpoint::SERVICE.recv_timeout(RECEIVED, journal.due.saturating_sub(mind::time::uptime_ms() as u64).clamp(1, journal::RETRY_MS) as u32),
            None => Endpoint::SERVICE.recv(RECEIVED),
        };
        server.save_journal(false);
        server.tell_doubts();
        let Ok(request) = request else { continue };
        let _ = if request.badge == BADGE_INSTALL {
            match inst::decode(&request, RECEIVED) {
                Ok((decoded, call)) => server.serve_install(decoded, call, info),
                Err(reason) => if request.is_call { wire::reject(reason) } else { Ok(()) },
            }
        } else {
            match vfs::decode(&request, RECEIVED, &mut scratch) {
                Ok((decoded, call)) => server.serve(decoded, call, request.sender, request.badge),
                Err(reason) => if request.is_call { wire::reject(reason) } else { Ok(()) },
            }
        };
        server.tell_doubts();
    }
}
