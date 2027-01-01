//! Host tests of the FAT writer (vfs_server/src/fat.rs) against the standard tools: images made by `mkfs.fat`
//! (FAT12, FAT16, FAT32) and by `format`, changed through the writer — long and Cyrillic names, files across clusters,
//! overwrite, truncate, rename and move, remove, directories — then checked with `fsck.fat -n` and read back with
//! mtools. A random sequence of operations is compared with a model. Skipped if the tools are missing. (mtools reads
//! non-ASCII long names as Latin-1 here, so files with Cyrillic names are fetched by their 8.3 alias and their long
//! names are checked by mounting again.)
#![allow(dead_code)]
extern crate alloc;
#[path = "../vfs_server/src/fat.rs"]
mod fat;

use fat::{Error, Node, Report, Sectors, Volume, SECTOR};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Image { data: Vec<u8>, writable: bool, flushes: usize }
impl Sectors for Image {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        match self.data.get(at..at + SECTOR) { Some(s) => { out.copy_from_slice(s); true } None => false }
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        match self.data.get_mut(at..at + SECTOR) { Some(s) if self.writable => { s.copy_from_slice(data); true } _ => false }
    }
    fn flush(&mut self) -> bool { self.flushes += 1; true }
    fn sectors(&self) -> u64 { (self.data.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { self.writable }
}

fn tools() -> bool {
    let ok = ["mkfs.fat", "fsck.fat", "mtype", "mdir", "mcopy"].iter().all(|t| Command::new("sh").args(["-c", &format!("command -v {}", t)]).output().is_ok_and(|o| o.status.success()));
    if !ok { eprintln!("SKIP: mkfs.fat, fsck.fat and mtools are needed"); }
    ok
}

// A directory of its own for each call: tests that run at once ask for the same name (000-ASR-0018).
fn temp(name: &str) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("mind-fat-{}-{call}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("disk.img")
}

fn mkfs(path: &Path, bits: u32, mib: u64) -> Image {
    let file = std::fs::File::create(path).unwrap();
    file.set_len(mib << 20).unwrap();
    let out = Command::new("mkfs.fat").args(["-F", &bits.to_string(), "-n", "TESTVOL", path.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{:?}", out);
    Image { data: std::fs::read(path).unwrap(), writable: true, flushes: 0 }
}

fn fsck(path: &Path) {
    let out = Command::new("fsck.fat").args(["-n", "-v", path.to_str().unwrap()]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && !text.contains("Dirty bit"), "fsck.fat -n failed:\n{}", text);
}

fn mtype(path: &Path, file: &str) -> Vec<u8> {
    let out = Command::new("mtype").env("MTOOLS_SKIP_CHECK", "1").args(["-i", path.to_str().unwrap(), &format!("::/{}", file)]).output().unwrap();
    assert!(out.status.success(), "mtype {}: {}", file, String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn mdir(path: &Path, dir: &str) -> String {
    let out = Command::new("mdir").env("MTOOLS_SKIP_CHECK", "1").env("LC_ALL", "C.UTF-8").args(["-b", "-i", path.to_str().unwrap(), &format!("::/{}", dir)]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).to_string()
}

// The path of 8.3 aliases for `path`, as mtools can open it whatever the long names are.
fn alias(v: &mut Volume<Image>, path: &str) -> String {
    let mut node = v.root();
    let mut out = Vec::new();
    for part in path.split('/') {
        let entry = v.find(&node, part).unwrap();
        let base: String = entry.short[..8].iter().map(|&c| c as char).collect::<String>().trim_end().into();
        let ext: String = entry.short[8..].iter().map(|&c| c as char).collect::<String>().trim_end().into();
        out.push(if ext.is_empty() { base } else { format!("{}.{}", base, ext) });
        node = entry.node;
    }
    out.join("/")
}

fn save(volume: &mut Volume<Image>, path: &Path) { volume.flush().unwrap(); std::fs::write(path, &volume.disk.data).unwrap(); }

fn content(seed: u32, len: usize) -> Vec<u8> { (0..len).map(|i| (i as u32).wrapping_mul(2654435761).wrapping_add(seed).rotate_left(7) as u8).collect() }

const STAMP: u32 = ((2026 - 1980) << 9 | 10 << 5 | 4) << 16 | (12 << 11 | 34 << 5 | 28);

fn exercise(bits: u32, mib: u64) {
    let path = temp(&format!("fat{}", bits));
    let image = mkfs(&path, bits, mib);
    let mut v = Volume::mount(image).ok().expect("mount");
    assert_eq!(v.bits() as u32, bits);
    assert_eq!(v.label(), "TESTVOL");
    let root = v.root();
    let free = v.free_clusters().unwrap();
    // Names: a plain 8.3 name, a long one, Cyrillic, one that needs an alias with ~2.
    let docs = v.create(&root, "Документы", true, STAMP).unwrap();
    let mut plain = v.create(&root, "notes.txt", false, STAMP).unwrap();
    let mut long = v.create(&docs, "A rather long file name.markdown", false, STAMP).unwrap();
    let mut first = v.create(&docs, "Отчёт за октябрь.txt", false, STAMP).unwrap();
    let mut second = v.create(&docs, "Отчёт за ноябрь.txt", false, STAMP).unwrap();
    assert_eq!(v.create(&root, "NOTES.TXT", false, STAMP).unwrap_err(), Error::Exists, "names ignore case");
    assert_eq!(v.create(&root, "bad:name", false, STAMP).unwrap_err(), Error::Name);
    // Data across clusters, an overwrite in the middle, a gap that reads as zeros.
    let per = v.cluster_bytes() as usize;
    let big = content(1, per * 3 + 700);
    v.write(&mut long, 0, &big, STAMP).unwrap();
    v.write(&mut long, (per + 10) as u32, b"PATCH", STAMP).unwrap();
    let mut expected_long = big.clone();
    expected_long[per + 10..per + 15].copy_from_slice(b"PATCH");
    v.write(&mut plain, 0, "Привет, мир\n".as_bytes(), STAMP).unwrap();
    v.write(&mut first, 100, b"tail", STAMP).unwrap();
    let mut expected_first = vec![0u8; 100]; expected_first.extend_from_slice(b"tail");
    v.write(&mut second, 0, &content(2, per * 2), STAMP).unwrap();
    v.truncate(&mut second, 10, STAMP).unwrap();
    let mut back = vec![0u8; expected_long.len() + 10];
    assert_eq!(v.read(&long, 0, &mut back).unwrap(), expected_long.len());
    assert_eq!(&back[..expected_long.len()], &expected_long[..]);
    // Directories: nested, moved, renamed; a directory cannot move into itself.
    let sub = v.create(&docs, "old", true, STAMP).unwrap();
    let deep = v.create(&sub, "deeper", true, STAMP).unwrap();
    assert_eq!(v.rename(&docs, "old", &deep, "loop").unwrap_err(), Error::Invalid);
    v.rename(&docs, "old", &root, "Archive 2026", ).unwrap();
    v.rename(&root, "notes.txt", &root, "Notes.TXT").unwrap(); // a change of case
    v.rename(&docs, "Отчёт за ноябрь.txt", &sub, "ноябрь.txt").unwrap();
    assert_eq!(v.remove(&root, "Archive 2026").unwrap_err(), Error::NotEmpty);
    let temp_file = v.create(&root, "temp.bin", false, STAMP).unwrap();
    let mut temp_node = temp_file;
    v.write(&mut temp_node, 0, &content(3, per * 4), STAMP).unwrap();
    v.remove(&root, "temp.bin").unwrap();
    // Many entries make the directory grow past one cluster.
    for i in 0..(per / 32 + 8) { v.create(&deep, &format!("entry number {:03}", i), false, STAMP).unwrap(); }
    save(&mut v, &path);
    fsck(&path);
    // What the standard tools see.
    assert_eq!(mtype(&path, "Notes.TXT"), "Привет, мир\n".as_bytes());
    let paths = ["Документы/A rather long file name.markdown", "Документы/Отчёт за октябрь.txt", "Archive 2026/ноябрь.txt"].map(|p| alias(&mut v, p));
    assert_eq!(mtype(&path, &paths[0]), expected_long);
    assert_eq!(mtype(&path, &paths[1]), expected_first);
    assert_eq!(mtype(&path, &paths[2]), content(2, 10));
    assert!(mdir(&path, &alias(&mut v, "Документы")).contains("A rather long file name.markdown"));
    let listing = mdir(&path, "Archive 2026/deeper");
    assert!(listing.contains(&format!("entry number {:03}", per / 32 + 7)), "{}", listing);
    assert!(!mdir(&path, "").contains("temp.bin"));
    // Read back through the writer after a fresh mount.
    let image = Image { data: std::fs::read(&path).unwrap(), writable: false, flushes: 0 };
    let mut v = Volume::mount(image).ok().unwrap();
    let root = v.root();
    let names: Vec<String> = v.list(&root).unwrap().into_iter().map(|e| e.name).collect();
    assert!(names.contains(&"Документы".to_string()) && names.contains(&"Notes.TXT".to_string()) && names.contains(&"Archive 2026".to_string()), "{:?}", names);
    let node = v.lookup(&root, "документы/отчёт ЗА октябрь.txt").unwrap();
    assert_eq!(node.modified, STAMP);
    assert_eq!(v.create(&root, "x", false, STAMP).unwrap_err(), Error::ReadOnly);
    // 251-KRN-0072: the count read a FAT sector at a time is the count entry by entry.
    let clusters = (v.total_bytes() / v.cluster_bytes() as u64) as u32;
    let by_entry = (2..clusters + 2).filter(|&c| v.fat(c).unwrap() == 0).count() as u32;
    assert_eq!(v.free_clusters().unwrap(), by_entry, "FAT{}: free clusters", bits);
    let _ = (free, docs);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn fat12() { if tools() { exercise(12, 2); } }
#[test]
fn fat16() { if tools() { exercise(16, 32); } }
#[test]
fn fat32() { if tools() { exercise(32, 64); } }

#[test]
fn reads_files_made_by_mtools() {
    if !tools() { return; }
    let path = temp("mcopy");
    mkfs(&path, 16, 16);
    let source = path.parent().unwrap().join("A File With A Long Name.txt");
    std::fs::write(&source, "содержимое").unwrap();
    let out = Command::new("mcopy").env("MTOOLS_SKIP_CHECK", "1").args(["-i", path.to_str().unwrap(), source.to_str().unwrap(), "::/"]).output().unwrap();
    assert!(out.status.success());
    let mut v = Volume::mount(Image { data: std::fs::read(&path).unwrap(), writable: false, flushes: 0 }).ok().unwrap();
    let root = v.root();
    let node = v.lookup(&root, "a file with a long NAME.TXT").unwrap();
    let mut data = vec![0u8; 64];
    let n = v.read(&node, 0, &mut data).unwrap();
    assert_eq!(&data[..n], "содержимое".as_bytes());
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn format_makes_a_volume_the_tools_accept() {
    if !tools() { return; }
    for mib in [1u64, 8, 64] {
        let path = temp(&format!("format{}", mib));
        let mut image = Image { data: vec![0u8; (mib << 20) as usize], writable: true, flushes: 0 };
        fat::format(&mut image, "mind ram", STAMP).unwrap();
        let mut v = Volume::mount(image).ok().unwrap();
        assert_eq!(v.label(), "MIND RAM");
        assert_eq!(v.bits(), if mib < 2 { 12 } else { 16 });
        let root = v.root();
        let mut file = v.create(&root, "hello.txt", false, STAMP).unwrap();
        v.write(&mut file, 0, b"hello", STAMP).unwrap();
        save(&mut v, &path);
        fsck(&path);
        assert_eq!(mtype(&path, "hello.txt"), b"hello");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}

#[test]
fn reformat_replaces_the_volume_in_place() {
    // The RAM disk's `format` request (vfs.wit 2.3): files and directories are gone, the label is new, the volume
    // works at once, and (with the tools) fsck.fat accepts the result.
    let mut image = Image { data: vec![0u8; 8 << 20], writable: true, flushes: 0 };
    fat::format(&mut image, "MIND RAM", STAMP).unwrap();
    let mut v = Volume::mount(image).ok().unwrap();
    let root = v.root();
    let dir = v.create(&root, "docs", true, STAMP).unwrap();
    let mut file = v.create(&dir, "note.txt", false, STAMP).unwrap();
    v.write(&mut file, 0, &content(1, 5000), STAMP).unwrap();
    let flushes = v.disk.flushes;
    v.reformat("scratch", STAMP).unwrap();
    assert!(v.disk.flushes > flushes, "the new volume is flushed");
    assert_eq!(v.label(), "SCRATCH");
    let root = v.root();
    assert!(v.list(&root).unwrap().is_empty(), "nothing of the old volume is left");
    assert!(v.lookup(&root, "docs/note.txt").is_err());
    let mut file = v.create(&root, "new.txt", false, STAMP).unwrap();
    v.write(&mut file, 0, b"fresh", STAMP).unwrap();
    assert_eq!(v.check().unwrap().lost, 0);
    if tools() {
        let path = temp("reformat");
        save(&mut v, &path);
        fsck(&path);
        assert_eq!(mtype(&path, "new.txt"), b"fresh");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
    // A read-only medium cannot be formatted.
    let mut image = Image { data: vec![0u8; 1 << 20], writable: true, flushes: 0 };
    fat::format(&mut image, "X", STAMP).unwrap();
    let mut v = Volume::mount(image).ok().unwrap();
    v.disk.writable = false;
    assert_eq!(v.reformat("Y", STAMP), Err(Error::ReadOnly));
}

#[test]
fn random_operations_match_a_model() {
    if !tools() { return; }
    for bits in [12u32, 16, 32] {
        let path = temp(&format!("random{}", bits));
        let image = mkfs(&path, bits, match bits { 32 => 40, 16 => 16, _ => 4 });
        let mut v = Volume::mount(image).ok().unwrap();
        let root = v.root();
        let dirs = ["", "a", "a/b", "c"];
        let mut nodes: BTreeMap<&str, Node> = BTreeMap::new();
        nodes.insert("", root);
        for d in &dirs[1..] {
            let (parent, name) = d.rsplit_once('/').unwrap_or(("", d));
            let node = v.create(&nodes[parent], name, true, STAMP).unwrap();
            nodes.insert(d, node);
        }
        let mut model: BTreeMap<(usize, String), Vec<u8>> = BTreeMap::new();
        let mut seed = 0x1234_5678u32 ^ bits;
        let mut next = || { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); seed >> 8 };
        let per = v.cluster_bytes();
        for step in 0..300 {
            let d = next() as usize % dirs.len();
            let name = format!("файл {}.dat", next() % 12);
            let dir = nodes[dirs[d]];
            let key = (d, name.clone());
            match next() % 5 {
                0 | 1 => {
                    let mut node = match v.lookup(&dir, &name) { Ok(n) => n, Err(Error::NotFound) => v.create(&dir, &name, false, STAMP).unwrap(), Err(e) => panic!("{:?}", e) };
                    let data = model.entry(key).or_default();
                    let offset = next() % (data.len() as u32 + per);
                    let chunk = content(step, (next() % (per * 3)) as usize);
                    v.write(&mut node, offset, &chunk, STAMP).unwrap();
                    if data.len() < offset as usize { data.resize(offset as usize, 0); }
                    let end = offset as usize + chunk.len();
                    if data.len() < end { data.resize(end, 0); }
                    data[offset as usize..end].copy_from_slice(&chunk);
                }
                2 => if let Ok(mut node) = v.lookup(&dir, &name) {
                    let size = next() % (per * 4);
                    v.truncate(&mut node, size, STAMP).unwrap();
                    model.get_mut(&key).unwrap().resize(size as usize, 0);
                },
                3 => if v.lookup(&dir, &name).is_ok() { v.remove(&dir, &name).unwrap(); model.remove(&key); },
                _ => if v.lookup(&dir, &name).is_ok() {
                    let t = next() as usize % dirs.len();
                    let new = format!("moved {}.dat", next() % 6);
                    if model.contains_key(&(t, new.clone())) { continue; }
                    v.rename(&dir, &name, &nodes[dirs[t]], &new).unwrap();
                    let data = model.remove(&key).unwrap();
                    model.insert((t, new), data);
                },
            }
        }
        save(&mut v, &path);
        fsck(&path);
        for ((d, name), data) in &model {
            let file = if dirs[*d].is_empty() { name.clone() } else { format!("{}/{}", dirs[*d], name) };
            let short = alias(&mut v, &file);
            assert_eq!(&mtype(&path, &short), data, "{} on FAT{}", file, bits);
            let node = v.lookup(&root, &file).unwrap();
            let mut back = vec![0u8; data.len()];
            assert_eq!(v.read(&node, 0, &mut back).unwrap(), data.len());
            assert_eq!(&back, data);
        }
        let listed: usize = dirs.iter().map(|d| v.list(&nodes[d]).unwrap().iter().filter(|e| !e.node.is_dir()).count()).sum();
        assert_eq!(listed, model.len(), "FAT{}", bits);
        let report = v.check().unwrap();
        assert!(report.clean() && !report.dirty, "FAT{}: {:?}", bits, report);
        assert_eq!((report.files as usize, report.directories), (model.len(), 3));
        assert_eq!(report.free, v.free_clusters().unwrap());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}

// Sets a FAT entry in every copy of the FAT of a bare (unpartitioned) image.
fn patch_fat(data: &mut [u8], bits: u32, cluster: u32, value: u32) {
    let u16_at = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]) as usize;
    let (reserved, fats) = (u16_at(14), data[16] as usize);
    let fat_size = if u16_at(22) != 0 { u16_at(22) } else { u32::from_le_bytes(data[36..40].try_into().unwrap()) as usize };
    for copy in 0..fats {
        let base = (reserved + copy * fat_size) * 512;
        match bits {
            12 => {
                let at = base + (cluster + cluster / 2) as usize;
                if cluster & 1 == 0 { data[at] = value as u8; data[at + 1] = (data[at + 1] & 0xF0) | ((value >> 8) as u8 & 0x0F); }
                else { data[at] = (data[at] & 0x0F) | (value << 4) as u8; data[at + 1] = (value >> 4) as u8; }
            }
            16 => data[base + cluster as usize * 2..][..2].copy_from_slice(&(value as u16).to_le_bytes()),
            _ => data[base + cluster as usize * 4..][..4].copy_from_slice(&value.to_le_bytes()),
        }
    }
}

// fsck.fat -n finds errors (exit code 1) in the image.
fn fsck_fails(path: &Path, data: &[u8]) -> bool {
    std::fs::write(path, data).unwrap();
    !Command::new("fsck.fat").args(["-n", path.to_str().unwrap()]).output().unwrap().status.success()
}

fn check_of(data: &[u8]) -> Report {
    let mut v = Volume::mount(Image { data: data.to_vec(), writable: false, flushes: 0 }).ok().unwrap();
    v.check().unwrap()
}

#[test]
fn check_finds_what_fsck_finds() {
    if !tools() { return; }
    for (bits, mib) in [(12u32, 2u64), (16, 16), (32, 40)] {
        let path = temp(&format!("check{}", bits));
        let mut v = Volume::mount(mkfs(&path, bits, mib)).ok().unwrap();
        let root = v.root();
        let per = v.cluster_bytes() as usize;
        let dir = v.create(&root, "каталог", true, STAMP).unwrap();
        let mut a = v.create(&root, "a.bin", false, STAMP).unwrap();
        let mut b = v.create(&root, "b.bin", false, STAMP).unwrap();
        let mut c = v.create(&dir, "c.txt", false, STAMP).unwrap();
        v.write(&mut a, 0, &content(1, per * 2 + 5), STAMP).unwrap();
        v.write(&mut b, 0, &content(2, per + 1), STAMP).unwrap();
        v.write(&mut c, 0, b"text", STAMP).unwrap();
        save(&mut v, &path);
        let report = v.check().unwrap();
        assert!(report.clean() && !report.dirty, "FAT{}: {:?}", bits, report);
        assert_eq!((report.files, report.directories, report.lost), (3, 1, 0));
        let total = v.total_bytes() as u32 / per as u32;
        assert_eq!(report.used + report.free, total, "FAT{}: {:?}", bits, report);
        let clean = v.disk.data.clone();
        let (a, b) = (v.lookup(&root, "a.bin").unwrap(), v.lookup(&root, "b.bin").unwrap());
        let a_second = v.fat(a.cluster).unwrap();
        let b_last = v.fat(b.cluster).unwrap();
        // A chain cut short: the rest of it is lost, the size no longer fits.
        let mut data = clean.clone();
        patch_fat(&mut data, bits, a_second, 0);
        let report = check_of(&data);
        assert_eq!((report.bad_chains, report.lost, report.lost_chains, report.sizes), (1, 1, 1, 1), "FAT{}: {:?}", bits, report);
        assert!(report.first.starts_with("a.bin: "), "{}", report.first);
        assert!(fsck_fails(&path, &data), "FAT{}: fsck.fat finds the cut chain", bits);
        // Two chains that join: b's end leads into a.
        let mut data = clean.clone();
        patch_fat(&mut data, bits, b_last, a.cluster);
        let report = check_of(&data);
        assert!(report.cross_linked == 1 && report.first.starts_with("b.bin: "), "FAT{}: {:?}", bits, report);
        assert!(fsck_fails(&path, &data), "FAT{}: fsck.fat finds the cross link", bits);
        // A cluster in use that nothing reaches.
        let mut data = clean.clone();
        let free = (2..total + 2).rev().find(|&cl| v.fat(cl).unwrap() == 0).unwrap();
        patch_fat(&mut data, bits, free, 0x0FFF_FFFF & match bits { 12 => 0xFFF, 16 => 0xFFFF, _ => 0x0FFF_FFFF });
        let report = check_of(&data);
        assert_eq!((report.lost, report.lost_chains, report.bad_chains, report.cross_linked), (1, 1, 0, 0), "FAT{}: {:?}", bits, report);
        assert!(fsck_fails(&path, &data), "FAT{}: fsck.fat finds the lost cluster", bits);
        // A file larger than its chain.
        let mut data = clean.clone();
        let at = b.entry.unwrap();
        let offset = at.lba as usize * 512 + at.offset as usize + 28;
        data[offset..offset + 4].copy_from_slice(&(per as u32 * 5).to_le_bytes());
        let report = check_of(&data);
        assert_eq!((report.sizes, report.bad_chains, report.lost), (1, 0, 0), "FAT{}: {:?}", bits, report);
        assert!(fsck_fails(&path, &data), "FAT{}: fsck.fat finds the size", bits);
        // A short name with a character FAT does not allow.
        let mut data = clean.clone();
        data[at.lba as usize * 512 + at.offset as usize + 1] = b'*';
        let report = check_of(&data);
        assert_eq!(report.bad_entries, 1, "FAT{}: {:?}", bits, report);
        // A volume that was not flushed after a change is dirty (not an error by itself).
        let mut v = Volume::mount(Image { data: clean.clone(), writable: true, flushes: 0 }).ok().unwrap();
        let root = v.root();
        v.create(&root, "new.txt", false, STAMP).unwrap();
        let report = v.check().unwrap();
        assert_eq!((report.dirty, report.clean()), (bits != 12, true), "FAT{}: {:?}", bits, report);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}

#[test]
fn stamps() {
    assert_eq!(fat::stamp(0, 0), (20 << 9 | 1 << 5 | 1) << 16); // 2000-01-01 00:00:00
    assert_eq!(fat::stamp(9773, 12 * 3600 + 34 * 60 + 56), STAMP); // 2026-10-04
    assert!(fat::valid_name("Отчёт.txt") && !fat::valid_name("a/b") && !fat::valid_name("trailing.") && !fat::valid_name(".."));
    assert!(fat::same_name("ДОКУМЕНТЫ", "документы"));
}

// A disk image file read in place (a model disk is hundreds of megabytes).
struct ImageFile(std::fs::File);
impl Sectors for ImageFile {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool { std::os::unix::fs::FileExt::read_exact_at(&self.0, out, lba as u64 * SECTOR as u64).is_ok() }
    fn write(&mut self, _lba: u32, _data: &[u8; SECTOR]) -> bool { false }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { self.0.metadata().map_or(0, |m| m.len() / SECTOR as u64) }
    fn writable(&self) -> bool { false }
}

#[test]
fn reads_a_model_disk_made_by_fat32_py() {
    // scripts/fat32.py writes the model disks of 251: our reader finds the partition and the label, reads every file
    // back byte for byte (nested, Cyrillic, spanning many clusters, a directory of many clusters), and finds no fault.
    if !Command::new("python3").arg("--version").output().is_ok_and(|o| o.status.success()) { eprintln!("SKIP: python3 is needed"); return; }
    let dir = temp("modeldisk");
    let tree = dir.join("tree");
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("MANIFEST.json".into(), b"{\"models\": []}\n".to_vec()),
        ("asr-ru-test/am-onnx/encoder.int8.onnx".into(), content(7, 5 << 20 | 123)),
        ("tts-ru-test/голос ирины.bin".into(), content(8, 9000)),
        ("tts-ru-test/empty.txt".into(), Vec::new()),
    ];
    files.extend((0..150).map(|i| (format!("many/a fairly long file name {:03}.txt", i), content(i, i as usize * 37))));
    for (path, data) in &files {
        let at = tree.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, data).unwrap();
    }
    let image = dir.join("models.img");
    let script = Path::new("scripts/fat32.py"); // tests run from the repository root
    let out = Command::new("python3").arg(&script).arg(&image).arg(&tree).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut v = Volume::mount(ImageFile(std::fs::File::open(&image).unwrap())).ok().unwrap();
    assert_eq!((v.label(), v.bits(), v.start()), ("MIND MODELS".into(), 32, 2048));
    let root = v.root();
    for (path, data) in &files {
        let node = v.lookup(&root, path).unwrap_or_else(|e| panic!("{}: {:?}", path, e));
        assert_eq!(node.size as usize, data.len(), "{}", path);
        let mut back = vec![0u8; data.len()];
        let mut at = 0;
        while at < back.len() { at += v.read(&node, at as u32, &mut back[at..]).unwrap(); }
        assert!(back == *data, "{} differs", path);
    }
    let many = v.lookup(&root, "many").unwrap();
    assert_eq!(v.list(&many).unwrap().len(), 150);
    let report = v.check().unwrap();
    assert!(report.clean() && report.lost == 0, "{:?}", report);
    std::fs::remove_dir_all(&dir).ok();
}

// 175-KRN-0047, 0048, 0049 (audit A02-A04): a refused or failed change leaves the volume as it was, and a volume reads
// clean only after a flush that succeeded.

// A medium behind a write-back cache like vfs_server's disk.rs: writes wait for a flush, which applies them in LBA
// order. `medium` is what survives a power loss after `budget` sectors; `fail_write` and `fail_flush` (counted from 1)
// fail once; a sector in `wrong` reads as those bytes.
struct Medium { view: Vec<u8>, medium: Vec<u8>, pending: BTreeMap<u32, [u8; SECTOR]>, budget: usize, applied: usize, writes: usize, fail_write: usize, flushes: usize, fail_flush: usize, wrong: BTreeMap<u32, [u8; SECTOR]> }
impl Medium {
    fn new(data: Vec<u8>) -> Self { Self { medium: data.clone(), view: data, pending: BTreeMap::new(), budget: usize::MAX, applied: 0, writes: 0, fail_write: 0, flushes: 0, fail_flush: 0, wrong: BTreeMap::new() } }
}
impl Sectors for Medium {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        if let Some(s) = self.wrong.get(&lba) { out.copy_from_slice(s); return true; } // other bytes, called done
        if let Some(s) = self.pending.get(&lba) { out.copy_from_slice(s); return true; }
        let at = lba as usize * SECTOR;
        match self.view.get(at..at + SECTOR) { Some(s) => { out.copy_from_slice(s); true } None => false }
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        self.writes += 1;
        if self.writes == self.fail_write || (lba as usize + 1) * SECTOR > self.view.len() { return false; }
        self.pending.insert(lba, *data);
        true
    }
    fn flush(&mut self) -> bool {
        self.flushes += 1;
        if self.flushes == self.fail_flush { return false; }
        for (lba, sector) in std::mem::take(&mut self.pending) {
            let at = lba as usize * SECTOR;
            self.view[at..at + SECTOR].copy_from_slice(&sector);
            if self.budget > 0 { self.budget -= 1; self.applied += 1; self.medium[at..at + SECTOR].copy_from_slice(&sector); }
        }
        true
    }
    fn sectors(&self) -> u64 { (self.view.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
}

// A volume made by `format` on `sectors` sectors (128: FAT12; 4400: FAT16 with about 4300 clusters).
fn formatted(sectors: usize) -> Vec<u8> {
    let mut m = Medium::new(vec![0; sectors * SECTOR]);
    fat::format(&mut m, "TEST", STAMP).unwrap();
    assert!(m.flush());
    m.view
}
fn mounted(data: &[u8]) -> Volume<Medium> { Volume::mount(Medium::new(data.to_vec())).ok().unwrap() }

fn contents_of(v: &mut Volume<Medium>, path: &str) -> Option<Vec<u8>> {
    let node = v.lookup(&v.root(), path).ok()?;
    let mut back = vec![0u8; node.size as usize];
    assert_eq!(v.read(&node, 0, &mut back).unwrap(), back.len());
    Some(back)
}

// After a refused or failed change: flushed and mounted again, the volume checks clean with `free` clusters free and
// `path` holding `contents`.
fn as_before(mut v: Volume<Medium>, path: &str, contents: &[u8], free: u32, what: &str) {
    v.flush().unwrap();
    let mut v = mounted(&v.disk.view);
    let report = v.check().unwrap();
    assert!(report.clean() && !report.dirty, "{}: {:?}", what, report);
    assert_eq!(v.free_clusters().unwrap(), free, "{}: free clusters", what);
    assert_eq!(contents_of(&mut v, path).as_deref(), Some(contents), "{}: contents", what);
}

// A file `log.dat` of `size` bytes, flushed; returns the volume and its contents.
fn with_file(sectors: usize, size: usize) -> (Volume<Medium>, Vec<u8>) {
    let mut v = mounted(&formatted(sectors));
    let root = v.root();
    let mut node = v.create(&root, "log.dat", false, STAMP).unwrap();
    let data = content(7, size);
    v.write(&mut node, 0, &data, STAMP).unwrap();
    v.flush().unwrap();
    (v, data)
}

#[test]
fn a_write_refused_for_space_gives_its_clusters_back() {
    for sectors in [128, 4400] {
        for size in [0usize, 700] {
            // A write past the free space, a write after a gap, and truncation upwards: each refused for space.
            for case in 0..3 {
                let (mut v, data) = with_file(sectors, size);
                let (root, per, free) = (v.root(), v.cluster_bytes(), v.free_clusters().unwrap());
                let mut node = v.lookup(&root, "log.dat").unwrap();
                let was = node;
                let too_much = (free + 1) * per;
                let result = match case {
                    0 => v.write(&mut node, size as u32, &vec![0x41; too_much as usize], STAMP).map(|_| ()),
                    1 => v.write(&mut node, size as u32 + too_much - 100, &[0x42; 200], STAMP).map(|_| ()),
                    _ => v.truncate(&mut node, size as u32 + too_much, STAMP),
                };
                let what = format!("{} sectors, a file of {} bytes, case {}", sectors, size, case);
                assert_eq!(result, Err(Error::NoSpace), "{}", what);
                assert_eq!(node, was, "{}: the node", what);
                assert_eq!(v.free_clusters().unwrap(), free, "{}: free clusters before the remount", what);
                as_before(v, "log.dat", &data, free, &what);
            }
        }
    }
}

#[test]
fn a_write_that_fails_on_the_medium_gives_its_clusters_back() {
    for size in [0usize, 700] {
        // The writes of a growing write that succeeds, then each of them failing once.
        let (mut v, _) = with_file(4400, size);
        let mut node = v.lookup(&v.root(), "log.dat").unwrap();
        let start = v.disk.writes;
        v.write(&mut node, size as u32, &content(9, 1800), STAMP).unwrap();
        let count = v.disk.writes - start;
        assert!(count > 5);
        for k in 1..=count {
            let (mut v, data) = with_file(4400, size);
            let free = v.free_clusters().unwrap();
            let mut node = v.lookup(&v.root(), "log.dat").unwrap();
            v.disk.fail_write = v.disk.writes + k;
            assert_eq!(v.write(&mut node, size as u32, &content(9, 1800), STAMP), Err(Error::Io), "write {} of {}", k, count);
            as_before(v, "log.dat", &data, free, &format!("a file of {} bytes, write {} of {} failing", size, k, count));
        }
    }
}

// `alpha.txt` (one slot) with contents, beside fillers of one slot each; a change of case to `AlPhA.txt` needs a long
// name: two slots.
fn alpha(v: &mut Volume<Medium>, dir: &Node) -> Vec<u8> {
    let mut node = v.create(dir, "alpha.txt", false, STAMP).unwrap();
    let data = b"must survive".to_vec();
    v.write(&mut node, 0, &data, STAMP).unwrap();
    data
}
fn fill(v: &mut Volume<Medium>, dir: &Node) -> u32 {
    let mut count = 0;
    loop {
        match v.create(dir, &format!("f{:07}", count), false, STAMP) { Ok(_) => count += 1, Err(Error::NoSpace) => return count, Err(e) => panic!("{:?}", e) }
    }
}
fn refused_case_change(mut v: Volume<Medium>, dir: &str, what: &str) {
    v.flush().unwrap();
    let parent = v.lookup(&v.root(), dir).unwrap_or(v.root());
    assert_eq!(v.rename(&parent, "alpha.txt", &parent, "AlPhA.txt").map(|_| ()), Err(Error::NoSpace), "{}", what);
    let path = if dir.is_empty() { "alpha.txt".to_string() } else { format!("{}/alpha.txt", dir) };
    let entry = v.find(&parent, "alpha.txt").unwrap();
    assert_eq!(entry.name, "alpha.txt", "{}: the old name", what);
    let free = v.free_clusters().unwrap();
    as_before(v, &path, b"must survive", free, what);
}

#[test]
fn a_refused_change_of_case_keeps_the_file() {
    // The fixed root full.
    let mut v = mounted(&formatted(4400));
    let root = v.root();
    alpha(&mut v, &root);
    fill(&mut v, &root);
    refused_case_change(v, "", "a full root");
    // The fixed root with free slots, none next to another.
    let mut v = mounted(&formatted(4400));
    alpha(&mut v, &root);
    let fillers = fill(&mut v, &root);
    for k in (1..fillers).step_by(2) { v.remove(&root, &format!("f{:07}", k)).unwrap(); }
    refused_case_change(v, "", "a fragmented root");
    // A subdirectory that cannot grow on a full volume.
    let mut v = mounted(&formatted(128));
    let dir = v.create(&root, "d", true, STAMP).unwrap();
    alpha(&mut v, &dir);
    let free = v.free_clusters().unwrap();
    let mut big = v.create(&root, "big", false, STAMP).unwrap();
    v.write(&mut big, 0, &vec![0; (free * v.cluster_bytes()) as usize], STAMP).unwrap();
    fill(&mut v, &dir);
    refused_case_change(v, "d", "a full volume's subdirectory");
}

#[test]
fn a_rename_that_fails_on_the_medium_keeps_one_name() {
    // A change of case in the root, and a move into a subdirectory under a long name: each write failing once.
    for (to_dir, new) in [("", "AlPhA.txt"), ("d", "Alpha moved here.txt")] {
        let setup = || {
            let mut v = mounted(&formatted(4400));
            let root = v.root();
            let data = alpha(&mut v, &root);
            v.create(&root, "d", true, STAMP).unwrap();
            v.flush().unwrap();
            (v, data)
        };
        let (mut v, _) = setup();
        let (root, target) = (v.root(), v.lookup(&v.root(), "d").unwrap());
        let target = if to_dir.is_empty() { root } else { target };
        let start = v.disk.writes;
        v.rename(&root, "alpha.txt", &target, new).unwrap();
        let count = v.disk.writes - start;
        for k in 1..=count {
            let (mut v, data) = setup();
            let target = if to_dir.is_empty() { root } else { v.lookup(&root, "d").unwrap() };
            v.disk.fail_write = v.disk.writes + k;
            let what = format!("to {:?} as {:?}, write {} of {} failing", to_dir, new, k, count);
            assert_eq!(v.rename(&root, "alpha.txt", &target, new).map(|_| ()), Err(Error::Io), "{}", what);
            let free = v.free_clusters().unwrap();
            v.flush().unwrap();
            let mut v = mounted(&v.disk.view);
            let report = v.check().unwrap();
            assert!(report.clean() && report.files == 1, "{}: {:?}", what, report);
            assert_eq!(v.free_clusters().unwrap(), free, "{}", what);
            assert_eq!(v.find(&root, "alpha.txt").unwrap().name, "alpha.txt", "{}: the old name", what);
            assert_eq!(contents_of(&mut v, "alpha.txt").unwrap(), data, "{}", what);
        }
    }
}

// The scenario of the dirty-bit tests: a file of three clusters made and flushed.
fn scenario(v: &mut Volume<Medium>) -> Result<(), Error> {
    let root = v.root();
    let mut node = v.create(&root, "new.dat", false, STAMP)?;
    let per = v.cluster_bytes() as usize;
    v.write(&mut node, 0, &content(3, per * 3), STAMP)?;
    v.flush()
}

// What a medium may hold after a power loss: if it reads clean, it holds either nothing of the scenario or all of it.
fn clean_only_when_whole(medium: &[u8], per: usize, what: &str) {
    let mut v = mounted(medium);
    let report = v.check().unwrap();
    if report.dirty { return; }
    assert!(report.clean(), "{}: reads clean but {:?}", what, report);
    match contents_of(&mut v, "new.dat") {
        None => {}
        Some(data) => assert_eq!(data, content(3, per * 3), "{}: reads clean with the file incomplete", what),
    }
}

fn dirty_until_flushed(image: &[u8], what: &str) {
    let mut v = mounted(image);
    let per = v.cluster_bytes() as usize;
    scenario(&mut v).unwrap();
    let total = v.disk.applied;
    assert!(total > 3);
    // The power lost after each sector that reaches the medium.
    for budget in 0..=total {
        let mut v = mounted(image);
        v.disk.budget = budget;
        scenario(&mut v).unwrap();
        clean_only_when_whole(&v.disk.medium, per, &format!("{}: power lost after {} of {} sectors", what, budget, total));
    }
    // Each flush failing once: the volume stays dirty until a flush succeeds, which leaves it clean and whole.
    let flushes = v.disk.flushes;
    for fail in 1..=flushes {
        let mut v = mounted(image);
        v.disk.fail_flush = fail;
        let what = format!("{}: flush {} of {} failing", what, fail, flushes);
        let failed = scenario(&mut v).is_err();
        assert!(failed, "{}", what);
        assert!(v.check().unwrap().dirty || v.lookup(&v.root(), "new.dat").is_err(), "{}: reads clean in memory", what);
        clean_only_when_whole(&v.disk.medium, per, &what);
        // Done again, the scenario completes.
        let root = v.root();
        if v.lookup(&root, "new.dat").is_ok() { v.remove(&root, "new.dat").unwrap(); }
        scenario(&mut v).unwrap();
        let mut v = mounted(&v.disk.medium);
        let report = v.check().unwrap();
        assert!(report.clean() && !report.dirty, "{}: after a good flush {:?}", what, report);
    }
}

#[test]
fn a_volume_reads_clean_only_after_a_good_flush() {
    dirty_until_flushed(&formatted(4400), "FAT16");
    if tools() {
        let path = temp("dirty32");
        let image = mkfs(&path, 32, 40);
        dirty_until_flushed(&image.data, "FAT32");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}

#[test]
fn the_first_fat_change_keeps_the_dirty_bit() {
    // The FAT's first sector changed first after a flush (clusters below 256 on FAT16): written out by the cache before
    // the volume's own flush, it must not carry the clean bit back.
    let (mut v, _) = with_file(4400, 0);
    let mut node = v.lookup(&v.root(), "log.dat").unwrap();
    v.write(&mut node, 0, b"unflushed data", STAMP).unwrap();
    assert!(node.cluster < 256);
    assert!(v.disk.flush()); // the cache evicts everything, the volume does not flush
    let report = mounted(&v.disk.medium).check().unwrap();
    assert!(report.dirty, "{:?}", report);
}

// Counts the reads that reach the medium.
struct Counted { image: Image, sectors: usize, runs: usize, writes: usize }
impl Sectors for Counted {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool { self.sectors += 1; self.image.read(lba, out) }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool { self.image.write(lba, data) }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { self.image.sectors() }
    fn writable(&self) -> bool { true }
    fn read_run(&mut self, lba: u32, out: &mut [u8]) -> bool {
        self.runs += 1;
        let at = lba as usize * SECTOR;
        match self.image.data.get(at..at + out.len()) { Some(s) => { out.copy_from_slice(s); true } None => false }
    }
    fn write_run(&mut self, lba: u32, data: &[u8]) -> bool {
        self.writes += 1;
        data.chunks_exact(SECTOR).enumerate().all(|(i, sector)| self.image.write(lba + i as u32, sector.try_into().unwrap()))
    }
}

// 000-KRN-0078: a file written in 16 KiB pieces, as `bench` writes, on 512-byte clusters, as `format` makes a RAM disk:
// its chain is walked once in all, not again for every piece.
#[test]
fn a_file_written_in_pieces_walks_its_chain_once() {
    let mut image = Image { data: vec![0; 16384 * SECTOR], writable: true, flushes: 0 };
    fat::format(&mut image, "RAM", STAMP).unwrap();
    let mut v = Volume::mount(Counted { image, sectors: 0, runs: 0, writes: 0 }).ok().unwrap();
    assert_eq!((v.bits(), v.cluster_bytes()), (16, 512));
    let root = v.root();
    let mut node = v.create(&root, "big.bin", false, STAMP).unwrap();
    let data = content(5, 2 << 20);
    let before = v.disk.sectors;
    for (i, piece) in data.chunks(16384).enumerate() { v.write(&mut node, (i * 16384) as u32, piece, STAMP).unwrap(); }
    let (reads, clusters) = (v.disk.sectors - before, data.len() / 512);
    // About four a cluster: found free, its entry in each FAT copy, the step to it (130 a cluster before 000-KRN-0078).
    assert!(reads <= 5 * clusters, "{} sector reads to write {} clusters", reads, clusters);
    // The data of each piece in one run: its clusters lie next to each other on a fresh volume.
    assert_eq!(v.disk.writes, data.len() / 16384);
    // An overwrite inside it and an append after a read elsewhere: the same bytes as a model.
    let mut model = data.clone();
    v.write(&mut node, 1000, &[9; 3000], STAMP).unwrap();
    model[1000..4000].fill(9);
    let mut other = v.create(&root, "other.bin", false, STAMP).unwrap();
    v.write(&mut other, 0, &content(6, 5000), STAMP).unwrap();
    v.write(&mut node, model.len() as u32, &[7; 700], STAMP).unwrap();
    model.extend([7; 700]);
    let node = v.lookup(&root, "big.bin").unwrap();
    let mut back = vec![0u8; model.len()];
    assert_eq!(v.read(&node, 0, &mut back).unwrap(), model.len());
    assert!(back == model);
    v.flush().unwrap();
    let report = v.check().unwrap();
    assert!(report.clean() && report.lost == 0, "{:?}", report);
}

#[test]
fn reads_in_runs_and_from_anywhere() {
    // Two files written a cluster at a time in turn (their chains interleave) and one written whole: read back in
    // pieces of every size, in order and from random offsets. In order, a file is read in runs of clusters and its
    // FAT is walked once, not again for every piece.
    if !tools() { return; }
    let path = temp("runs");
    let mut v = Volume::mount(Counted { image: mkfs(&path, 32, 40), sectors: 0, runs: 0, writes: 0 }).ok().unwrap();
    let root = v.root();
    let per = v.cluster_bytes() as usize;
    let (mut a, mut b) = (v.create(&root, "a.bin", false, STAMP).unwrap(), v.create(&root, "b.bin", false, STAMP).unwrap());
    let (da, db) = (content(1, per * 40 + 100), content(2, per * 37 + 9));
    for i in 0..41 {
        for (node, data) in [(&mut a, &da), (&mut b, &db)] {
            let at = (i * per).min(data.len());
            let end = ((i + 1) * per).min(data.len());
            if at < end { v.write(node, at as u32, &data[at..end], STAMP).unwrap(); }
        }
    }
    let dc = content(3, 4 << 20);
    let mut c = v.create(&root, "c.bin", false, STAMP).unwrap();
    v.write(&mut c, 0, &dc, STAMP).unwrap();
    let mut seed = 99u32;
    let mut next = || { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345); seed >> 8 };
    for (node, data) in [(a, &da), (b, &db), (c, &dc)] {
        for piece in [1usize, 511, 512, per + 7, 16384, data.len()] {
            let mut back = Vec::with_capacity(data.len());
            let mut buffer = vec![0u8; piece];
            loop {
                let got = v.read(&node, back.len() as u32, &mut buffer).unwrap();
                if got == 0 { break; }
                back.extend_from_slice(&buffer[..got]);
            }
            assert!(back == *data, "pieces of {} bytes", piece);
        }
        for _ in 0..200 {
            let offset = next() as usize % data.len();
            let len = next() as usize % (3 * per);
            let mut buffer = vec![0u8; len];
            let got = v.read(&node, offset as u32, &mut buffer).unwrap();
            assert_eq!(got, len.min(data.len() - offset));
            assert!(buffer[..got] == data[offset..offset + got], "{} bytes at {}", len, offset);
        }
    }
    // The contiguous file in 16 KiB pieces, as programs read: about one FAT lookup per cluster, one run per piece.
    let (sectors, runs) = (v.disk.sectors, v.disk.runs);
    let mut buffer = vec![0u8; 16384];
    let mut at = 0;
    while at < dc.len() { at += v.read(&c, at as u32, &mut buffer).unwrap(); }
    let clusters = dc.len() / per;
    assert!(v.disk.sectors - sectors <= clusters + 2, "{} sector reads for {} clusters", v.disk.sectors - sectors, clusters);
    assert_eq!(v.disk.runs - runs, dc.len() / 16384);
}

// FAT[1] with its clean bit clear: the volume's last writer left it dirty.
fn left_dirty(data: &mut [u8], bits: u32) { patch_fat(data, bits, 1, if bits == 16 { 0x7FFF } else { 0x07FF_FFFF }); }

// What a remove cut short between its FAT sectors and its directory sector leaves: `a.bin`'s entry kept, its two
// clusters free in the FAT, the volume dirty. Gives the image and the entry's first cluster.
fn cut_remove(image: Vec<u8>, bits: u32) -> (Vec<u8>, u32) {
    let mut v = Volume::mount(Image { data: image, writable: true, flushes: 0 }).ok().unwrap();
    let root = v.root();
    let per = v.cluster_bytes() as usize;
    let mut a = v.create(&root, "a.bin", false, STAMP).unwrap();
    v.write(&mut a, 0, &content(3, per * 2), STAMP).unwrap();
    v.flush().unwrap();
    let a = v.lookup(&root, "a.bin").unwrap();
    let second = v.fat(a.cluster).unwrap();
    let mut data = v.disk.data.clone();
    patch_fat(&mut data, bits, a.cluster, 0);
    patch_fat(&mut data, bits, second, 0);
    left_dirty(&mut data, bits);
    (data, a.cluster)
}

// FAT16 by `format`, and FAT32 by mkfs.fat when it is there.
fn dirty_cases(name: &str) -> Vec<(u32, Vec<u8>)> {
    let mut cases = vec![(16u32, formatted(4400))];
    if tools() { let path = temp(name); cases.push((32, mkfs(&path, 32, 40).data)); std::fs::remove_dir_all(path.parent().unwrap()).ok(); }
    cases
}

#[test]
fn a_volume_left_dirty_with_a_chain_into_free_clusters_is_held() {
    for (bits, image) in dirty_cases("held") {
        let (data, first) = cut_remove(image, bits);
        // Not checked, as before 000-KRN-0215: the next new file is given the cluster a.bin's entry points at.
        let mut v = Volume::mount(Image { data: data.clone(), writable: true, flushes: 0 }).ok().unwrap();
        let root = v.root();
        let mut b = v.create(&root, "b.bin", false, STAMP).unwrap();
        v.write(&mut b, 0, b"new", STAMP).unwrap();
        v.flush().unwrap();
        assert_eq!(v.lookup(&root, "b.bin").unwrap().cluster, first, "FAT{}", bits);
        assert!(v.check().unwrap().cross_linked > 0, "FAT{}: the write made a cross-link", bits);
        // Checked at the mount: held, every write refused, nothing written to the medium.
        let mut v = Volume::mount(Image { data: data.clone(), writable: true, flushes: 0 }).ok().unwrap();
        assert!(v.left_dirty(), "FAT{}", bits);
        let report = v.check_at_mount().unwrap();
        assert!(report.bad_chains == 1 && report.first.starts_with("a.bin: ") && report.spreads(), "FAT{}: {:?}", bits, report);
        assert!(v.held() && !v.writable(), "FAT{}", bits);
        let root = v.root();
        assert_eq!(v.create(&root, "b.bin", false, STAMP).err(), Some(Error::ReadOnly), "FAT{}", bits);
        let mut a = v.lookup(&root, "a.bin").unwrap();
        assert_eq!(v.write(&mut a, 0, b"x", STAMP).err(), Some(Error::ReadOnly), "FAT{}", bits);
        assert_eq!(v.remove(&root, "a.bin").err(), Some(Error::ReadOnly), "FAT{}", bits);
        v.flush().unwrap();
        assert!(v.disk.data == data, "FAT{}: a held volume is not written", bits);
    }
}

#[test]
fn a_volume_left_dirty_with_lost_clusters_only_is_written() {
    for (bits, image) in dirty_cases("lost") {
        let mut v = Volume::mount(Image { data: image, writable: true, flushes: 0 }).ok().unwrap();
        let total = v.total_bytes() as u32 / v.cluster_bytes();
        let free = (2..total + 2).rev().find(|&cl| v.fat(cl).unwrap() == 0).unwrap();
        let mut data = v.disk.data.clone();
        patch_fat(&mut data, bits, free, if bits == 16 { 0xFFFF } else { 0x0FFF_FFFF });
        left_dirty(&mut data, bits);
        let mut v = Volume::mount(Image { data, writable: true, flushes: 0 }).ok().unwrap();
        assert!(v.left_dirty(), "FAT{}", bits);
        let report = v.check_at_mount().unwrap();
        assert!(report.lost == 1 && !report.spreads(), "FAT{}: {:?}", bits, report);
        assert!(!v.held() && v.writable(), "FAT{}", bits);
        let root = v.root();
        let mut c = v.create(&root, "c.txt", false, STAMP).unwrap();
        v.write(&mut c, 0, b"written", STAMP).unwrap();
        v.flush().unwrap();
        let report = v.check().unwrap();
        assert!(report.lost == 1 && !report.spreads() && !report.dirty && report.files == 1, "FAT{}: {:?}", bits, report);
        assert_ne!(v.lookup(&root, "c.txt").unwrap().cluster, free, "FAT{}: a lost cluster is not given out", bits);
    }
}

#[test]
fn a_clean_volume_a_read_only_device_and_our_own_change_are_not_left_dirty() {
    let image = formatted(4400);
    let mut v = Volume::mount(Image { data: image.clone(), writable: true, flushes: 0 }).ok().unwrap();
    assert!(!v.left_dirty(), "a clean volume");
    let mut data = image.clone();
    left_dirty(&mut data, 16);
    let mut v = Volume::mount(Image { data, writable: false, flushes: 0 }).ok().unwrap();
    assert!(!v.left_dirty(), "a read-only device: nothing is written to it anyway");
    let mut v = Volume::mount(Image { data: image, writable: true, flushes: 0 }).ok().unwrap();
    let root = v.root();
    v.create(&root, "d.txt", false, STAMP).unwrap();
    assert!(!v.left_dirty(), "our own change, not a last writer's");
}

// 000-KRN-0456: the power lost after each sector that reaches the medium, during changes as programs make them. The
// volume that is left holds nothing a write could spread, so its mount check never holds it, and the files the change
// did not touch are whole. `lines`: the cache writes out everything it holds, in LBA order, once it holds that many.
// `flushed`: how long the log was at each flush of the drive.
struct Recorded { medium: Vec<u8>, pending: BTreeMap<u32, [u8; SECTOR]>, lines: usize, log: Vec<(u32, [u8; SECTOR])>, flushed: Vec<usize> }
impl Recorded {
    fn new(medium: Vec<u8>, lines: usize) -> Self { Self { medium, pending: BTreeMap::new(), lines, log: Vec::new(), flushed: Vec::new() } }
    fn out(&mut self) {
        for (lba, sector) in std::mem::take(&mut self.pending) {
            self.medium[lba as usize * SECTOR..(lba as usize + 1) * SECTOR].copy_from_slice(&sector);
            self.log.push((lba, sector));
        }
    }
}
impl Sectors for Recorded {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        match self.pending.get(&lba) { Some(s) => out.copy_from_slice(s), None => out.copy_from_slice(&self.medium[lba as usize * SECTOR..(lba as usize + 1) * SECTOR]) }
        true
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        if self.pending.len() >= self.lines { self.out(); }
        self.pending.insert(lba, *data);
        true
    }
    fn flush(&mut self) -> bool { self.out(); self.flushed.push(self.log.len()); true }
    fn sectors(&self) -> u64 { (self.medium.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
}

// Every medium a power loss may leave while `log` reaches the one in `medium`: after each of its sectors, first with all
// before it there, then `throws` times with each sector since the last flush there or not, as a drive that takes them in
// any order may leave it (000-KRN-0494). At a flush's own length it is not over yet. `each`: the medium and which it is.
fn cuts(medium: &mut Vec<u8>, log: &[(u32, [u8; SECTOR])], flushed: &[usize], throws: u32, mut each: impl FnMut(&Vec<u8>, &str)) {
    let put = |medium: &mut Vec<u8>, (lba, sector): &(u32, [u8; SECTOR])| medium[*lba as usize * SECTOR..(*lba as usize + 1) * SECTOR].copy_from_slice(sector);
    let mut sure = 0;
    for cut in 1..=log.len() {
        let whole = flushed.iter().rev().find(|&&f| f < cut).copied().unwrap_or(0);
        for entry in &log[sure..whole] { put(medium, entry); }
        sure = whole;
        for throw in 0..=throws {
            let there: Vec<usize> = (sure..cut).filter(|&k| throw == 0 || content(throw * 7919 + cut as u32, 1 + k - sure)[k - sure] & 1 == 1).collect();
            let old: Vec<(u32, [u8; SECTOR])> = there.iter().map(|&k| { let at = log[k].0 as usize * SECTOR; (log[k].0, medium[at..at + SECTOR].try_into().unwrap()) }).collect();
            // A sector written again is taken back with what it held before the first of them.
            for &k in &there { put(medium, &log[k]); }
            each(medium, &format!("power lost after {} of {} sectors, {} of the last {} there", cut, log.len(), there.len(), cut - sure));
            for entry in old.iter().rev() { put(medium, entry); }
        }
    }
}

// A medium as the power loss left it, and what its mount check writes: the later FAT copy alone (000-KRN-0474).
struct Left<'a> { medium: &'a [u8], written: Vec<(u32, [u8; SECTOR])> }
fn left(medium: &[u8]) -> Left<'_> { Left { medium, written: Vec::new() } }
impl Sectors for Left<'_> {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        if let Some((_, s)) = self.written.iter().rev().find(|w| w.0 == lba) { out.copy_from_slice(s); return true; }
        match self.medium.get(lba as usize * SECTOR..(lba as usize + 1) * SECTOR) { Some(s) => { out.copy_from_slice(s); true } None => false }
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool { self.written.push((lba, *data)); true }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { (self.medium.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
}

// The FAT of a medium: its first sector, the length of a copy, and FAT32's information sector (0: none).
fn fat_place(medium: &[u8]) -> (usize, usize, u32) {
    let word = |at: usize| u16::from_le_bytes([medium[at], medium[at + 1]]) as usize;
    if word(22) != 0 { (word(14), word(22), 0) } else { (word(14), word(36) | word(38) << 16, word(48) as u32) }
}

// After the mount check of a cut medium: whether the copies differed, and that they are equal now. Nothing else was
// written: the first copy only its mark in sector 0, no more than that when the check itself is cut at any sector.
fn copies_level(v: &Volume<Left<'_>>, behind: Option<(u32, u32)>, what: &str) -> bool {
    let (start, length, information) = fat_place(v.disk.medium);
    let copy = |data: &[u8], n: usize| data[(start + n * length) * SECTOR..(start + (n + 1) * length) * SECTOR].to_vec();
    let differed = copy(v.disk.medium, 0) != copy(v.disk.medium, 1);
    assert_eq!(behind.is_some(), differed, "{}: {:?}", what, behind);
    if !differed { assert!(v.disk.written.is_empty(), "{}: written with both copies equal", what); return false; }
    let mut fat = v.disk.medium[..(start + 2 * length) * SECTOR].to_vec();
    for (lba, sector) in &v.disk.written {
        let at = *lba as usize;
        assert!(at == start || at == information as usize && information != 0 || (start + length..start + 2 * length).contains(&at), "{}: sector {} written", what, lba);
        if at == start { assert_eq!(sector[8..], v.disk.medium[at * SECTOR + 8..(at + 1) * SECTOR], "{}: the first copy changed past its marks", what); }
        fat[at * SECTOR..(at + 1) * SECTOR].copy_from_slice(sector);
    }
    assert!(copy(&fat, 0) == copy(&fat, 1), "{}: the copies differ after the check", what);
    true
}

fn power_cut_change(v: &mut Volume<Recorded>, kind: &str) -> fat::Result<()> {
    let root = v.root();
    let dir = v.lookup(&root, "dir")?;
    for i in 0..3 {
        let name = format!("old{}.dat", i);
        for at in [root, dir] {
            match kind {
                "write" => { let mut n = v.create(&at, &format!("new{}.dat", i), false, STAMP)?; v.write(&mut n, 0, &content(3, 90 << 10), STAMP)?; }
                "append" => for _ in 0..3 { let mut n = v.lookup(&at, &name)?; let end = n.size; v.write(&mut n, end, &content(3, 70 << 10), STAMP)?; },
                "remove" => v.remove(&at, &name)?,
                "rewrite" => { let mut n = v.lookup(&at, &name)?; v.truncate(&mut n, 0, STAMP)?; v.write(&mut n, 0, &content(4, 30 << 10), STAMP)?; }
                "longer" => { let mut n = v.create(&at, &format!("new{}.dat", i), false, STAMP)?; v.truncate(&mut n, 30 << 10, STAMP)?; }
                "shorten" => { let mut n = v.lookup(&at, &name)?; v.truncate(&mut n, 5000, STAMP)?; }
                "replace" => { v.remove(&at, &name)?; let mut n = v.create(&at, &name, false, STAMP)?; v.write(&mut n, 0, &content(4, 30 << 10), STAMP)?; }
                "old entries" => if at.entry.is_none() { let d = v.lookup(&root, &format!("old{}", i))?; v.create(&d, "NEW.TXT", false, STAMP)?; },
                "directories" => { let d = v.create(&at, &format!("a new directory {}", i), true, STAMP)?; v.create(&d, "in it", true, STAMP)?; }
                _ => for k in if at.entry.is_some() { 0..12 } else { 0..0 } { v.create(&dir, &format!("a long name that fills the directory {} {}", i, k), false, STAMP)?; },
            }
            v.flush()?;
        }
    }
    Ok(())
}

fn power_cuts(empty: Vec<u8>, lines: usize, throws: u32, what: &str) {
    let start = |data: Vec<u8>| Volume::mount(Recorded::new(data, lines)).ok().unwrap();
    // The free clusters hold old directory entries: what a directory's new cluster shows until it is cleared.
    let base = {
        let mut v = start(empty);
        let root = v.root();
        let dir = v.create(&root, "dir", true, STAMP).unwrap();
        for at in [root, dir] {
            for i in 0..3 { let mut n = v.create(&at, &format!("old{}.dat", i), false, STAMP).unwrap(); v.write(&mut n, 0, &content(1, 50 << 10), STAMP).unwrap(); }
            let mut n = v.create(&at, "kept.dat", false, STAMP).unwrap(); v.write(&mut n, 0, &content(2, 20 << 10), STAMP).unwrap();
        }
        let names: Vec<u8> = (0..8192u32).flat_map(|i| { let mut e = [0u8; 32]; e[..11].copy_from_slice(format!("OLD{:05}TXT", i).as_bytes()); e[11] = 0x20; e[26..28].copy_from_slice(&(2 + i as u16).to_le_bytes()); e }).collect();
        let mut n = v.create(&root, "names", false, STAMP).unwrap(); v.write(&mut n, 0, &names, STAMP).unwrap();
        v.flush().unwrap();
        v.remove(&root, "names").unwrap();
        // Three directories as another system may leave them: the end where the next name fills its sector, old entries in the next.
        for i in 0..3 { let d = v.create(&root, &format!("old{}", i), true, STAMP).unwrap(); for k in 0..9 { v.create(&d, &format!("N{}{}.TXT", i, k), false, STAMP).unwrap(); } }
        v.flush().unwrap();
        let mut medium = v.disk.medium;
        for i in 0..3 {
            let at = |medium: &Vec<u8>, k: usize, place: usize| (0..medium.len() / SECTOR).find(|lba| medium[lba * SECTOR + place * 32..].starts_with(format!("N{}{}~1   TXT", i, k).as_bytes())).unwrap();
            let (last, next) = (at(&medium, 6, 15), at(&medium, 7, 1));
            medium[(last + 1) * SECTOR - 64..(last + 1) * SECTOR].fill(0);
            medium[next * SECTOR..(next + 1) * SECTOR].copy_from_slice(&names[..SECTOR]);
        }
        medium
    };
    let mut failed = Vec::new();
    for kind in ["write", "append", "remove", "rewrite", "longer", "shorten", "replace", "directories", "names", "old entries"] {
        let mut v = start(base.clone());
        power_cut_change(&mut v, kind).unwrap();
        assert!(Volume::mount(left(&v.disk.medium)).ok().unwrap().check().unwrap().clean());
        let Recorded { log, flushed, .. } = v.disk;
        let (mut held, mut behind, mut all) = (0, 0, 0);
        cuts(&mut base.clone(), &log, &flushed, throws, |medium, cut| {
            all += 1;
            let mut left = Volume::mount(left(medium)).ok().unwrap();
            let report = left.check_at_mount().unwrap();
            if !left.held() { behind += copies_level(&left, report.behind, &format!("{}, {} lines, {}, {}", what, lines, kind, cut)) as usize; }
            if report.spreads() || left.held() { held += 1; if held == 1 { println!("{}, {} lines, {}: {}: {:?}", what, lines, kind, cut, report); } return; }
            for path in ["kept.dat", "dir/kept.dat"] {
                let node = left.lookup(&left.root(), path).unwrap();
                let mut back = vec![0u8; node.size as usize];
                assert!(left.read(&node, 0, &mut back) == Ok(20 << 10) && back == content(2, 20 << 10), "{}: {}, {}", kind, path, cut);
            }
        });
        println!("{}, {} lines, {}: {} of {} cuts hold the volume, the second FAT behind after {}", what, lines, kind, held, all, behind);
        if held != 0 { failed.push((kind, held, all)); }
    }
    assert!(failed.is_empty(), "{}, {} lines: cuts that hold the volume: {:?}", what, lines, failed);
}

#[test]
fn a_power_loss_during_a_change_never_holds_the_volume() {
    for lines in [1, 3, 64] { power_cuts(formatted(4400), lines, 3, "FAT16"); }
}

#[test]
fn a_power_loss_during_a_change_never_holds_a_fat32_volume() {
    if !tools() { return; }
    let path = temp("cuts32");
    let image = mkfs(&path, 32, 40);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
    power_cuts(image.data, 64, 1, "FAT32");
}

// 100005-KRN-0459: what `init` asks for before vfs_server stops. A file half written is on the medium as far as it came,
// the volume reads clean, and nothing changes it any more.
#[test]
fn a_settled_volume_is_clean_and_takes_no_change() {
    let mut v = Volume::mount(Recorded::new(formatted(4400), 64)).ok().unwrap();
    let root = v.root();
    let mut kept = v.create(&root, "kept.dat", false, STAMP).unwrap();
    v.write(&mut kept, 0, &content(1, 20 << 10), STAMP).unwrap();
    let mut open = v.create(&root, "open.dat", false, STAMP).unwrap();
    v.write(&mut open, 0, &content(2, 5000), STAMP).unwrap();
    assert!(v.settle().is_ok());
    let sectors = v.disk.log.len();
    assert!(v.write(&mut open, 5000, &content(2, 5000), STAMP) == Err(Error::ReadOnly) && v.truncate(&mut kept, 10, STAMP) == Err(Error::ReadOnly));
    assert!(v.create(&root, "new.dat", false, STAMP).err() == Some(Error::ReadOnly) && v.create(&root, "new", true, STAMP).err() == Some(Error::ReadOnly));
    assert!(v.remove(&root, "kept.dat") == Err(Error::ReadOnly) && v.rename(&root, "kept.dat", &root, "gone.dat").err() == Some(Error::ReadOnly));
    // Closing the open file flushes its volume: nothing is left to write.
    assert!(v.flush().is_ok() && v.settle().is_ok() && v.disk.log.len() == sectors);
    let mut left = Volume::mount(left(&v.disk.medium)).ok().unwrap();
    assert!(!left.left_dirty() && left.check().unwrap().clean());
    for (name, seed, size) in [("kept.dat", 1, 20 << 10), ("open.dat", 2, 5000)] {
        let node = left.lookup(&left.root(), name).unwrap();
        let mut back = vec![0u8; node.size as usize];
        assert!(left.read(&node, 0, &mut back) == Ok(size) && back == content(seed, size));
    }
}

// 000-KRN-0457: the power lost after each sector of a move or a rename. After the mount check the file or directory is
// there whole under one of its names, the volume is not held, and nothing is lost or linked twice.
fn dotdot(medium: &[u8], bits: u32, cluster: u32) -> u32 {
    let u16_at = |at: usize| u16::from_le_bytes([medium[at], medium[at + 1]]) as u32;
    let fat_size = if bits == 32 { u32::from_le_bytes(medium[36..40].try_into().unwrap()) } else { u16_at(22) };
    let data = u16_at(14) + medium[16] as u32 * fat_size + (u16_at(17) * 32).div_ceil(512);
    let at = (data + (cluster - 2) * medium[13] as u32) as usize * SECTOR + 32;
    assert_eq!(&medium[at..at + 11], b"..         ");
    u16_at(at + 26) | if bits == 32 { u16_at(at + 20) << 16 } else { 0 }
}

// The renames of one kind: (directory and name before, directory and name after); a name ending in `/` is a directory.
fn renames(kind: &str) -> Vec<(String, String)> {
    (0..3).map(|i| match kind {
        "into a directory" => (format!("old{}.dat", i), format!("dir/a file moved in {}.dat", i)),
        "out of a directory" => (format!("dir/old{}.dat", i), format!("a file moved out {}.dat", i)),
        "to a short name" => (format!("dir/a file with a long name {}.dat", i), format!("dir/short{}.dat", i)),
        "to a long name" => (format!("dir/old{}.dat", i), format!("dir/a file that has a longer name now {}.dat", i)),
        "of the case" => (format!("dir/old{}.dat", i), format!("dir/OLD{}.dat", i)),
        "of a directory into another" => (format!("sub{}/", i), format!("dir/a directory moved in {}/", i)),
        _ => (format!("dir/sub{}/", i), format!("a directory moved out {}/", i)),
    }).collect()
}

fn split(path: &str) -> (&str, &str) { path.trim_end_matches('/').rsplit_once('/').unwrap_or(("", path.trim_end_matches('/'))) }

// Which of the two names the medium has; both as the change was cut (one more than a mount check leaves) is an error.
fn one_name(v: &mut Volume<Recorded>, from: &str, to: &str, content: &[u8], bits: u32, what: &str) -> bool {
    let root = v.root();
    let mut names = Vec::new();
    for path in [from, to] {
        let (dir, name) = split(path);
        let dir = v.lookup(&root, dir).unwrap();
        if let Some(entry) = v.list(&dir).unwrap().into_iter().find(|e| e.name == name) { names.push((dir, entry.node)); }
    }
    assert_eq!(names.len(), 1, "{}: {} or {}", what, from, to);
    let (dir, node) = names[0];
    let file = if from.ends_with('/') {
        assert_eq!(dotdot(&v.disk.medium, bits, node.cluster), if dir.entry.is_none() { 0 } else { dir.cluster }, "{}: `..` of {} or {}", what, from, to);
        v.lookup(&node, "in it.dat").unwrap()
    } else { node };
    let mut back = vec![0u8; file.size as usize];
    assert!(v.read(&file, 0, &mut back) == Ok(content.len()) && back == content, "{}: {} or {}", what, from, to);
    v.lookup(&root, split(to).0).unwrap() == dir && v.list(&dir).unwrap().iter().any(|e| e.name == split(to).1)
}

fn rename_cuts(empty: Vec<u8>, lines: usize, bits: u32, throws: u32) {
    let content = content(7, 9 << 10);
    let base = {
        let mut v = Volume::mount(Recorded::new(empty, lines)).ok().unwrap();
        let root = v.root();
        let dir = v.create(&root, "dir", true, STAMP).unwrap();
        for at in [root, dir] {
            for name in ["old", "sub", "a file with a long name "] {
                for i in 0..3 {
                    // Entries enough between them to lie in different sectors.
                    for k in 0..3 { v.create(&at, &format!("one of the names between the others {} {} {}", name, i, k), false, STAMP).unwrap(); }
                    let mut n = if name == "sub" { let d = v.create(&at, &format!("sub{}", i), true, STAMP).unwrap(); v.create(&d, "in it.dat", false, STAMP).unwrap() } else { v.create(&at, &format!("{}{}.dat", name, i), false, STAMP).unwrap() };
                    v.write(&mut n, 0, &content, STAMP).unwrap();
                }
            }
            // Free slots before the names, for an entry that moves up.
            for i in 0..3 { v.remove(&at, &format!("one of the names between the others old {} 0", i)).unwrap(); }
        }
        v.flush().unwrap();
        assert!(v.check().unwrap().clean());
        v.disk.medium
    };
    for kind in ["into a directory", "out of a directory", "to a short name", "to a long name", "of the case", "of a directory into another", "of a directory out of another"] {
        let (mut twins, mut all, mut after) = (0, 0, 0);
        let mut v = Volume::mount(Recorded::new(base.clone(), lines)).ok().unwrap();
        for (from, to) in renames(kind) {
            let mut medium = v.disk.medium.clone();
            (v.disk.log, v.disk.flushed) = (Vec::new(), Vec::new());
            let root = v.root();
            let (a, b) = (v.lookup(&root, split(&from).0).unwrap(), v.lookup(&root, split(&to).0).unwrap());
            v.rename(&a, split(&from).1, &b, split(&to).1).unwrap();
            v.flush().unwrap();
            cuts(&mut medium, &v.disk.log, &v.disk.flushed, throws, |medium, cut| {
                let what = format!("FAT{}, {} lines, a rename {}, {}", bits, lines, kind, cut);
                // The mount check, then again after each sector of what it wrote itself.
                let mut left = Volume::mount(Recorded::new(medium.clone(), lines)).ok().unwrap();
                let report = left.check_at_mount().unwrap();
                assert!(!left.held() && report.clean(), "{}: {:?}", what, report);
                all += 1;
                twins += report.renamed.is_some() as usize;
                let new = one_name(&mut left, &from, &to, &content, bits, &what);
                after += new as usize;
                // The file written right after the check took its other name off: that name does not come back beside it.
                if report.renamed.is_some() && !from.ends_with('/') {
                    let mut file = { let root = left.root(); left.lookup(&root, if new { &to } else { &from }).unwrap() };
                    left.write(&mut file, content.len() as u32, &content, STAMP).unwrap();
                    left.flush().unwrap();
                    cuts(&mut medium.clone(), &left.disk.log, &left.disk.flushed, throws, |medium, cut| {
                        let mut v = Volume::mount(self::left(medium)).ok().unwrap();
                        let report = v.check_at_mount().unwrap();
                        assert!(!v.held() && !report.spreads(), "{}, then the file written and {}: {:?}", what, cut, report);
                    });
                    left = Volume::mount(Recorded::new(medium.clone(), lines)).ok().unwrap();
                    left.check_at_mount().unwrap();
                }
                let mut again = medium.clone();
                for (lba, sector) in &left.disk.log {
                    again[*lba as usize * SECTOR..(*lba as usize + 1) * SECTOR].copy_from_slice(sector);
                    let mut left = Volume::mount(Recorded::new(again.clone(), lines)).ok().unwrap();
                    assert!(left.check_at_mount().unwrap().clean() && !left.held(), "{}, and again during the check", what);
                    one_name(&mut left, &from, &to, &content, bits, &what);
                }
            });
        }
        println!("FAT{}, {} lines, a rename {}: {} cuts, {} with both names, {} left with the new one", bits, lines, kind, all, twins, after);
    }
}

#[test]
fn a_power_loss_during_a_rename_keeps_one_name() {
    for lines in [1, 3, 64] { rename_cuts(formatted(4400), lines, 16, 3); }
}

#[test]
fn a_power_loss_during_a_rename_keeps_one_name_on_fat32() {
    if !tools() { return; }
    let path = temp("renames32");
    let image = mkfs(&path, 32, 40);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
    rename_cuts(image.data, 64, 32, 1);
}

// A FAT32 volume that says one copy alone is in use (byte 40, bit 7) keeps its other copy as it is (000-KRN-0474).
#[test]
fn a_fat32_volume_of_one_active_copy_keeps_the_other() {
    if !tools() { return; }
    let path = temp("active32");
    let mut medium = mkfs(&path, 32, 40).data;
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
    left_dirty(&mut medium, 32);
    let (start, length, _) = fat_place(&medium);
    medium[(start + length + 3) * SECTOR] ^= 1;
    for (flags, behind) in [(0u8, true), (0x80, false)] {
        medium[40] = flags;
        let mut v = Volume::mount(left(&medium)).ok().unwrap();
        let report = v.check_at_mount().unwrap();
        assert!(report.clean() && !v.held() && report.behind.is_some() == behind && v.disk.written.is_empty() != behind, "{:#x}: {:?}", flags, report);
    }
}

// Two entries at one chain that are not one file under two names (their sizes differ) hold the volume as before.
#[test]
fn a_cross_link_that_is_no_rename_still_holds_the_volume() {
    let mut v = Volume::mount(Recorded::new(formatted(4400), 64)).ok().unwrap();
    let root = v.root();
    for (name, size) in [("a.dat", 5000), ("b.dat", 6000)] { let mut n = v.create(&root, name, false, STAMP).unwrap(); v.write(&mut n, 0, &content(1, size), STAMP).unwrap(); }
    v.flush().unwrap();
    let (a, b) = (v.lookup(&root, "a.dat").unwrap(), v.lookup(&root, "b.dat").unwrap());
    let mut medium = v.disk.medium.clone();
    let at = b.entry.unwrap();
    let at = at.lba as usize * SECTOR + at.offset as usize;
    medium[at + 26..at + 28].copy_from_slice(&(a.cluster as u16).to_le_bytes());
    let mut left = Volume::mount(left(&medium)).ok().unwrap();
    let report = left.check_at_mount().unwrap();
    assert!(left.held() && report.cross_linked == 1 && report.renamed.is_none(), "{:?}", report);
}

// 100005-KRN-0465: what the POCO C40's card gave on boot 203: a FAT sector read as other bytes, called done.
fn garbage(seed: u32) -> [u8; SECTOR] { content(seed, SECTOR).try_into().unwrap() }

// A volume of each kind of FAT with a file of `clusters` clusters, flushed, and its image.
fn kinds(clusters: usize) -> Vec<(u32, Volume<Medium>)> {
    let mut cases = vec![(12u32, formatted(2048))];
    cases.extend(dirty_cases("doubt"));
    cases.into_iter().map(|(bits, image)| {
        let mut v = mounted(&image);
        assert_eq!(v.bits() as u32, bits);
        let (root, size) = (v.root(), v.cluster_bytes() as usize * clusters);
        let mut node = v.create(&root, "log.dat", false, STAMP).unwrap();
        v.write(&mut node, 0, &content(7, size), STAMP).unwrap();
        v.flush().unwrap();
        (bits, v)
    }).collect()
}

// Where the FATs start and how long each is, from the boot sector.
fn fats(image: &[u8]) -> (u32, u32) {
    let word = |at: usize| u16::from_le_bytes([image[at], image[at + 1]]) as u32;
    (word(14), if word(22) != 0 { word(22) } else { u32::from_le_bytes(image[36..40].try_into().unwrap()) })
}

#[test]
fn a_first_fat_sector_read_wrong_is_never_written_back() {
    for copy in 0..2 {
        for (what, wrong) in [("garbage", garbage(1)), ("0xFF", [0xFF; SECTOR]), ("0x00", [0; SECTOR])] {
            for (bits, v) in kinds(3) {
                let image = v.disk.medium.clone();
                let (first, size) = fats(&image);
                let mut v = mounted(&image);
                v.disk.wrong.insert(first + copy * size, wrong);
                let root = v.root();
                let what = format!("FAT{bits}, copy {copy}, {what}");
                let done = v.create(&root, "new.txt", false, STAMP).and_then(|mut n| v.write(&mut n, 0, b"x", STAMP));
                // FAT12 has no mark to set there: a cluster found free in another sector leaves this one alone.
                if bits == 12 && done.is_ok() { v.flush().unwrap(); assert!(v.disk.medium[(first + copy * size) as usize * SECTOR..][..SECTOR] == image[(first + copy * size) as usize * SECTOR..][..SECTOR], "{what}"); continue; }
                assert_eq!(done.err(), Some(Error::Io), "{what}");
                assert_eq!(v.take_doubt(), Some((first + copy * size, "ENTRY 0 IS NOT THE MEDIA BYTE")), "{what}");
                assert_eq!(v.take_doubt(), None, "{what}: told once");
                assert!(v.held() && !v.writable(), "{what}");
                assert_eq!(v.create(&root, "more.txt", false, STAMP).err(), Some(Error::ReadOnly), "{what}");
                v.flush().unwrap();
                // FAT12 has no mark, so its new entry came first; no FAT of any kind was written.
                let fat = first as usize * SECTOR..(first + 2 * size) as usize * SECTOR;
                assert!(v.disk.medium[fat.clone()] == image[fat], "{what}: a FAT was written");
                if bits != 12 { assert!(v.disk.medium == image, "{what}: the medium changed"); }
                // Read right again, the volume is whole.
                let mut v = mounted(&v.disk.medium);
                let report = v.check().unwrap();
                assert!(report.clean() && !report.dirty, "{what}: {report:?}");
            }
        }
    }
}

#[test]
fn a_later_fat_sector_that_names_no_cluster_is_never_written_back() {
    for (bits, v) in kinds(300) {
        if bits == 12 { continue; }
        let image = v.disk.medium.clone();
        let (first, size) = fats(&image);
        for copy in 0..2 {
            let mut v = mounted(&image);
            let root = v.root();
            // The sector with the entry of the file's last cluster, past the first: a longer file changes it.
            let mut last = v.lookup(&root, "log.dat").unwrap().cluster;
            while let next @ 2..=0xFFEF = v.fat(last).unwrap() { last = next; }
            let lba = first + copy * size + last * bits / 8 / 512;
            assert!(lba > first + copy * size);
            v.disk.wrong.insert(lba, garbage(5));
            let what = format!("FAT{bits}, copy {copy}");
            let end = v.lookup(&root, "log.dat").unwrap();
            let mut node = end;
            assert!(v.write(&mut node, end.size, &content(9, v.cluster_bytes() as usize), STAMP).is_err(), "{what}");
            assert_eq!(v.take_doubt(), Some((lba, "AN ENTRY NAMES A CLUSTER PAST THE LAST")), "{what}");
            v.flush().unwrap();
            let at = lba as usize * SECTOR;
            assert!(v.held() && v.disk.medium[at..at + SECTOR] == image[at..at + SECTOR], "{what}");
            // Left dirty, so the next mount checks it, and finds it writable.
            let mut v = mounted(&v.disk.medium);
            assert!(v.left_dirty(), "{what}");
            let report = v.check_at_mount().unwrap();
            assert!(!report.spreads() && v.writable(), "{what}: {report:?}");
            assert_eq!(contents_of(&mut v, "log.dat").unwrap(), content(7, end.size as usize), "{what}");
        }
    }
}

#[test]
fn fewer_free_clusters_than_counted_hold_the_volume_and_a_full_one_does_not() {
    for (bits, mut v) in kinds(3) {
        let (first, size) = fats(&v.disk.medium.clone());
        let (root, per) = (v.root(), v.cluster_bytes());
        // Truly full: the count and the search agree.
        let mut full = mounted(&v.disk.medium);
        let mut node = full.create(&root, "full.dat", false, STAMP).unwrap();
        let free = full.free_clusters().unwrap();
        full.write(&mut node, 0, &vec![1; (free * per) as usize], STAMP).unwrap();
        let mut more = full.lookup(&root, "log.dat").unwrap();
        let end = more.size;
        assert_eq!(full.write(&mut more, end, b"x", STAMP).err(), Some(Error::NoSpace), "FAT{bits}");
        assert!(!full.held() && full.take_doubt().is_none(), "FAT{bits}");
        // Counted, then read as full of ends of chains.
        v.free_clusters().unwrap();
        for index in 1..size { v.disk.wrong.insert(first + index, [0xFF; SECTOR]); }
        let mut node = v.lookup(&root, "log.dat").unwrap();
        let end = node.size;
        let ask = vec![2; per as usize * 1000];
        assert_eq!(v.write(&mut node, end, &ask, STAMP).err(), Some(Error::Io), "FAT{bits}");
        assert_eq!(v.take_doubt(), Some((first, "FEWER FREE CLUSTERS THAN COUNTED BEFORE")), "FAT{bits}");
        assert!(v.held(), "FAT{bits}");
    }
}
