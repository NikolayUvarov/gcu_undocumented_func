//! Host tests of the file manager (fm/src): masks, paths with volumes, sorting, marking, navigation, run/view/quick
//! view/info/find and the menu, copy/move/mkdir/delete jobs with conflicts, failures and stops, and the built-in
//! editor, over a disk in memory (a boot disk whose `data/` is writable and a small `ram:`); every state is drawn on
//! small and large grids.
#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../libmind/src/keys.rs"]
mod keys;
#[path = "../libmind/src/util.rs"]
mod util;
#[path = "../libmind/src/tui/mod.rs"]
mod tui;
#[path = "../libmind/src/mask.rs"]
mod mask;
#[path = "../libmind/src/pattern.rs"]
mod pattern;
#[path = "../libmind/src/fs/volumes.rs"]
mod fs;
#[path = "../libmind/src/chooser.rs"]
mod chooser;
#[path = "../edit/src/buffer.rs"]
mod buffer;
#[path = "../edit/src/origin.rs"]
mod origin;
#[path = "../edit/src/document.rs"]
mod document;
#[path = "../edit/src/editor.rs"]
mod editor;
#[path = "../edit/src/across.rs"]
mod across;
#[path = "../edit/src/commands.rs"]
mod commands;
#[path = "../edit/src/macros.rs"]
mod macros;
#[path = "../edit/src/rows.rs"]
mod rows;
#[path = "../edit/src/outline.rs"]
mod outline;
#[path = "../edit/src/named.rs"]
mod named;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../edit/src/settings.rs"]
mod settings;
#[path = "../edit/src/cursors.rs"]
mod cursors;
#[path = "../edit/src/lines.rs"]
mod lines;
#[path = "../edit/src/hex.rs"]
mod hex;
#[path = "../edit/src/forms.rs"]
mod forms;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../edit/src/find.rs"]
mod find;
#[path = "../edit/src/kept.rs"]
mod kept;
#[path = "../edit/src/places.rs"]
mod places;
#[path = "../edit/src/versions.rs"]
mod versions;
#[path = "../edit/src/watch.rs"]
mod watch;
#[path = "../libmind/src/regex.rs"]
mod regex;
#[path = "../libmind/src/misspelt.rs"]
mod misspelt;
#[path = "../libmind/src/spell.rs"]
mod spell;
#[path = "../edit/src/spelling.rs"]
mod spelling;
#[path = "../fm/src/panel.rs"]
mod panel;
#[path = "../fm/src/fm.rs"]
mod fm;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/unsaved.rs"]
mod unsaved;
#[path = "../libmind/src/cid.rs"]
mod cid;
#[path = "../libmind/src/dag.rs"]
mod dag;
#[path = "../fm/src/store.rs"]
mod store;

use abi::*;
use fm::{Disk, Failure, Fm, Outcome, Place, Sink, Started, VolumeInfo, DOUBLE_CLICK_MS};
use keys::{event, Key};
use panel::{VFS_ENTRY_HIDDEN, VFS_ENTRY_SYSTEM, display, fat_time, inside, is_root, join, matches, parent, resolve, same_volume, Entry, Mode, Panel, Sort};
use std::cell::{Cell as Counter, RefCell};
use std::rc::Rc;
use tui::viewer::Source;
use tui::{Cell, Grid, CLASSIC};

// 2026-10-04 12:34:56
const STAMP: u32 = ((2026 - 1980) << 9 | 10 << 5 | 4) << 16 | (12 << 11 | 34 << 5 | 28);

type Data = Rc<RefCell<Vec<u8>>>;
fn data(bytes: &[u8]) -> Data { Rc::new(RefCell::new(bytes.to_vec())) }

// A file read in memory; a broken one cannot be read past its first `good` bytes.
struct MemFile { data: Vec<u8>, good: usize }
impl Source for MemFile {
    fn size(&self) -> u64 { self.data.len() as u64 }
    fn read(&mut self, offset: u64, out: &mut [u8]) -> usize {
        let start = (offset as usize).min(self.good);
        let n = out.len().min(self.good - start);
        out[..n].copy_from_slice(&self.data[start..start + n]);
        n
    }
}

// A file written in memory; on ram: it takes space.
struct MemSink { data: Data, space: Option<Rc<Counter<u64>>> }
impl Sink for MemSink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if let Some(space) = &self.space {
            if space.get() < bytes.len() as u64 { return Err(Failure::NoSpace); }
            space.set(space.get() - bytes.len() as u64);
        }
        self.data.borrow_mut().extend_from_slice(bytes);
        Ok(())
    }
}

struct Mem { told: Vec<String>, files: Vec<(String, Data, u32, u8)>, dirs: Vec<String>, runs: Vec<String>, args: Vec<String>, lists: usize, flushes: usize, space: Rc<Counter<u64>>, broken: Vec<String>,
             log: Vec<String>, fail_flushes: usize, pass_flushes: usize, scripts: Vec<String>, shell: bool, clip: Option<Vec<u8>>, stores: Vec<String> } // removals and flushes in order; flushes that fail after those that pass; scripts run, the shell's commands held; storefs's volumes

const RAM: u64 = 64 * 1024;

impl Mem {
    fn sample() -> Self {
        let mut disk = Mem { told: Vec::new(), files: Vec::new(), dirs: Vec::new(), runs: Vec::new(), args: Vec::new(), lists: 0, flushes: 0, space: Rc::new(Counter::new(RAM)), broken: Vec::new(), log: Vec::new(), fail_flushes: 0, pass_flushes: 0, scripts: Vec::new(), shell: true, clip: None, stores: Vec::new() };
        disk.dirs = vec!["EFI".into(), "EFI/BOOT".into(), "docs".into(), "docs/old".into()];
        for (path, bytes, time) in [("kernel.elf", vec![0x7F, b'E', b'L', b'F'], STAMP), ("top.elf", vec![1; 3000], STAMP - 1), ("readme.txt", "Hello\nПривет, мир\n".as_bytes().to_vec(), STAMP + 1),
                                    ("EFI/BOOT/BOOTX64.EFI", vec![b'M', b'Z'], 0), ("docs/notes.txt", b"notes".to_vec(), 0), ("docs/old/notes.md", b"old".to_vec(), 0),
                                    ("Zeta.TXT", vec![0; 10], STAMP)] {
            disk.files.push((path.into(), data(&bytes), time, 0));
        }
        disk.files.push(("hidden.sys".into(), data(&[]), 0, VFS_ENTRY_HIDDEN | VFS_ENTRY_SYSTEM));
        disk
    }
    fn file(&self, path: &str) -> Option<Vec<u8>> { self.files.iter().find(|f| f.0.eq_ignore_ascii_case(path)).map(|f| f.1.borrow().clone()) }
    fn is_dir(&self, path: &str) -> bool { is_root(path) || self.dirs.iter().any(|d| d.eq_ignore_ascii_case(path)) }
    // As vfs_server allows the shell: ram: and data/ of the boot disk; and storefs a store volume (311-APP-0135).
    fn allowed(path: &str) -> bool { inside(path, "ram:") || inside(path, "data") || inside(path, "notes:") }
    fn add_file(&mut self, path: &str, bytes: &[u8]) { self.files.push((path.into(), data(bytes), STAMP, 0)); }
}

impl Disk for Mem {
    fn list(&mut self, path: &str) -> Result<Vec<Entry>, String> {
        self.lists += 1;
        if !self.is_dir(path) { return Err("NotFound".into()); }
        let mut out: Vec<Entry> = self.dirs.iter().filter(|d| parent(d).0.eq_ignore_ascii_case(path)).map(|d| Entry::directory(&parent(d).1)).collect();
        out.extend(self.files.iter().filter(|f| parent(&f.0).0.eq_ignore_ascii_case(path)).map(|f| Entry { name: parent(&f.0).1, size: f.1.borrow().len() as u64, dir: false, flags: f.3, modified: f.2 }));
        Ok(out)
    }
    fn open(&mut self, path: &str) -> Option<Box<dyn Source>> {
        let broken = self.broken.iter().any(|b| b.eq_ignore_ascii_case(path));
        self.file(path).map(|bytes| { let good = if broken { bytes.len() / 2 } else { bytes.len() }; Box::new(MemFile { data: bytes, good }) as Box<dyn Source> })
    }
    fn script(&mut self, path: &str) -> Result<String, String> {
        // As the shell's window answers: what the script printed, or how to run it without the shell's commands.
        if !self.shell { return Err(format!("Type msh /{} in the shell", path)); }
        self.scripts.push(path.into());
        Ok("hi\n".into())
    }
    fn package(&mut self, path: &str) -> Result<(), String> {
        if !self.shell { return Err(format!("Type run /{} --tui in the shell", path)); }
        self.scripts.push(format!("run {}", path));
        Ok(())
    }
    fn run(&mut self, path: &str, args: &str) -> Result<Started, String> {
        if path.eq_ignore_ascii_case("nothing") { return Err("NotFound".into()); }
        self.runs.push(path.into()); self.args.push(args.into());
        // As in the system: grep is a console program, clock opens a window (fm in wm), the others a screen.
        let place = match path { "grep" => Place::Console, "clock" => Place::Window, _ => Place::Screen };
        Ok(Started { pid: 42, place })
    }
    fn create(&mut self, path: &str, replace: bool) -> Result<Box<dyn Sink>, Failure> {
        if !Self::allowed(path) { return Err(Failure::Denied); }
        if !self.is_dir(&parent(path).0) { return Err(Failure::NotFound); }
        if self.is_dir(path) { return Err(Failure::Other("a directory".into())); }
        let space = path.starts_with("ram:").then(|| self.space.clone());
        if let Some(file) = self.files.iter().find(|f| f.0.eq_ignore_ascii_case(path)) {
            if !replace { return Err(Failure::Exists); }
            if let Some(space) = &space { space.set(space.get() + file.1.borrow().len() as u64); }
            file.1.borrow_mut().clear();
            return Ok(Box::new(MemSink { data: file.1.clone(), space }));
        }
        let bytes = data(&[]);
        self.files.push((path.into(), bytes.clone(), STAMP, 0));
        Ok(Box::new(MemSink { data: bytes, space }))
    }
    fn mkdir(&mut self, path: &str) -> Result<(), Failure> {
        if !Self::allowed(path) { return Err(Failure::Denied); }
        if self.file(path).is_some() { return Err(Failure::Exists); }
        let (volume, rest) = panel::volume(path);
        let mut at = String::from(volume);
        for part in rest.split('/') { at = join(&at, part); if !self.is_dir(&at) { self.dirs.push(at.clone()); } }
        Ok(())
    }
    fn remove(&mut self, path: &str) -> Result<(), Failure> {
        self.log.push(format!("remove {}", path));
        if !Self::allowed(path) { return Err(Failure::Denied); }
        if let Some(i) = self.files.iter().position(|f| f.0.eq_ignore_ascii_case(path)) {
            let (name, bytes, _, _) = self.files.remove(i);
            if name.starts_with("ram:") { self.space.set(self.space.get() + bytes.borrow().len() as u64); }
            return Ok(());
        }
        let Some(i) = self.dirs.iter().position(|d| d.eq_ignore_ascii_case(path)) else { return Err(Failure::NotFound) };
        if !self.list(path).unwrap().is_empty() { return Err(Failure::NotEmpty); }
        self.dirs.remove(i);
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), Failure> {
        if !Self::allowed(from) || !Self::allowed(to) { return Err(Failure::Denied); }
        if !same_volume(from, to) { return Err(Failure::Other("another volume".into())); }
        if self.is_dir(to) || self.file(to).is_some() { return Err(Failure::Exists); }
        if !self.is_dir(&parent(to).0) { return Err(Failure::NotFound); }
        let moved = |p: &str| -> Option<String> { inside(p, from).then(|| format!("{}{}", to, &p[from.len()..])) };
        let mut found = false;
        for d in self.dirs.iter_mut() { if let Some(new) = moved(d) { *d = new; found = true; } }
        for f in self.files.iter_mut() { if let Some(new) = moved(&f.0) { f.0 = new; found = true; } }
        if found { Ok(()) } else { Err(Failure::NotFound) }
    }
    fn writable(&mut self, path: &str) -> bool { Self::allowed(path) && self.file(path).is_some() }
    fn tell(&mut self, text: &str) { self.told.push(text.into()); }
    fn volume(&mut self, path: &str) -> Option<VolumeInfo> {
        if path.starts_with("models:") { return None; } // no model disk
        Some(if path.starts_with("ram:") { VolumeInfo { label: "MIND RAM".into(), fat_bits: 16, bytes: RAM, free: self.space.get() } }
             else if path.starts_with("log:") { VolumeInfo { label: "MIND LOG".into(), fat_bits: 16, bytes: 16 << 20, free: 15 << 20 } }
             else { VolumeInfo { label: "MINDTEST".into(), fat_bits: 16, bytes: 60 << 20, free: 50 << 20 } })
    }
    fn store_volumes(&mut self) -> Vec<String> { self.stores.clone() }
    // A stand-in system clipboard where the test gives one (000-APP-0032).
    fn clipboard(&mut self) -> bool { self.clip.is_some() }
    fn stamp(&mut self, path: &str) -> Option<watch::Stamp> { Some(self.files.iter().find(|file| file.0 == path).map(|file| (file.1.borrow().len() as u32, file.2))) }
    fn copy(&mut self, text: &[u8]) -> Result<(), String> { match self.clip.as_mut() { Some(_) if std::str::from_utf8(text).is_err() => Err("not UTF-8".into()), Some(clip) => { *clip = text.to_vec(); Ok(()) } None => Err("no clipboard".into()) } }
    fn paste(&mut self) -> Result<Vec<u8>, String> { self.clip.clone().ok_or_else(|| String::from("no clipboard")) }
    fn flush(&mut self, path: &str) -> Result<(), Failure> {
        self.flushes += 1;
        self.log.push(format!("flush {}", panel::volume(path).0));
        if self.pass_flushes > 0 { self.pass_flushes -= 1; return Ok(()); }
        if self.fail_flushes > 0 { self.fail_flushes -= 1; return Err(Failure::Other("I/O error".into())); }
        Ok(())
    }
}

fn chr(ch: char) -> Key { Key(event(0, ch as u32, 0)) }
fn code(code: u16) -> Key { Key(event(code, 0, 0)) }
fn f(n: u16) -> Key { code(KEY_F1 + n - 1) }
fn ctrl(ch: char) -> Key { Key(event(0, ch as u32, MOD_CTRL)) }
fn alt_f(n: u16) -> Key { Key(event(KEY_F1 + n - 1, 0, MOD_ALT)) }

fn draw(fm: &mut Fm, cols: usize, rows: usize) -> Vec<String> {
    let mut cells = vec![Cell::BLANK; cols * rows];
    let mut grid = Grid::new(&mut cells, cols, rows);
    fm.draw(&mut grid, &CLASSIC);
    (0..rows).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect()).collect()
}

fn draw_cursor(fm: &mut Fm, cols: usize, rows: usize) -> (Vec<String>, Option<(usize, usize)>) {
    let mut cells = vec![Cell::BLANK; cols * rows];
    let mut grid = Grid::new(&mut cells, cols, rows);
    let cursor = fm.draw(&mut grid, &CLASSIC);
    ((0..rows).map(|y| (0..cols).map(|x| grid.get(x, y).ch).collect()).collect(), cursor)
}
fn screen_has(screen: &[String], text: &str) -> bool { screen.iter().any(|l| l.contains(text)) }

#[test]
fn masks_and_paths() {
    assert!(matches("*.elf", "TOP.ELF"));
    assert!(matches("a?c", "abc") && !matches("a?c", "abbc"));
    assert!(matches("*a*b", "xaxb") && !matches("*a*b", "xaxbx"));
    assert!(matches("*.*", "README"));
    assert!(matches("*.txt, *.md", "notes.md") && !matches("*.txt,*.md", "notes.rs"));
    assert!(matches("при*", "ПРИВЕТ.txt"), "Cyrillic ignores case too");
    assert_eq!(join("", "a"), "a");
    assert_eq!(join("EFI", "BOOT"), "EFI/BOOT");
    assert_eq!(parent("EFI/BOOT"), ("EFI".into(), "BOOT".into()));
    assert_eq!(parent("EFI"), ("".into(), "EFI".into()));
    // The RAM disk: `ram:` is its root.
    assert_eq!(join("ram:", "a"), "ram:a");
    assert_eq!(join("ram:a", "b"), "ram:a/b");
    assert_eq!(parent("ram:a/b"), ("ram:a".into(), "b".into()));
    assert_eq!(parent("ram:a"), ("ram:".into(), "a".into()));
    assert!(is_root("ram:") && is_root("") && !is_root("ram:a"));
    assert_eq!((display(""), display("docs"), display("ram:"), display("ram:a/b")), ("A:/".into(), "A:/docs".into(), "ram:/".into(), "ram:/a/b".into()));
    assert!(same_volume("ram:a", "RAM:b") && !same_volume("ram:a", "a"));
    assert!(inside("docs/old", "docs") && inside("docs", "DOCS") && !inside("docsx", "docs") && inside("ram:x", "ram:") && !inside("x", "ram:"));
    // What the user types in the copy and move dialogs.
    assert_eq!(resolve("docs", "old"), "docs/old");
    assert_eq!(resolve("docs", "A:/data/x"), "data/x");
    assert_eq!(resolve("docs", "a:"), "");
    assert_eq!(resolve("docs", "ram:/x/"), "ram:x");
    assert_eq!(resolve("RAM:", "RAM:x"), "ram:x");
    assert_eq!(resolve("ram:a", "/b"), "ram:b");
    assert_eq!(resolve("", "/b"), "b");
    assert_eq!(resolve("docs/old", ".."), "docs");
    assert_eq!(resolve("docs", "../EFI/./BOOT"), "EFI/BOOT");
    assert_eq!(resolve("ram:x", "../.."), "ram:");
    assert_eq!(fat_time(STAMP), (2026, 10, 4, 12, 34, 56));
    assert_eq!(panel::date_time(STAMP), ("2026-10-04".into(), "12:34".into()));
    assert_eq!(panel::short_size(123_456), "120K");
}

#[test]
fn sorting_filter_and_cursor() {
    let mut disk = Mem::sample();
    let mut p = Panel::new(Mode::Full);
    p.set("", disk.list("").unwrap(), None);
    let names = |p: &Panel| p.items.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&p), ["docs", "EFI", "hidden.sys", "kernel.elf", "readme.txt", "top.elf", "Zeta.TXT"], "directories first, names ignoring case");
    p.hidden = false; p.arrange(None);
    assert!(!names(&p).contains(&"hidden.sys".to_string()));
    p.sort = Sort::Extension; p.arrange(None);
    assert_eq!(names(&p)[2..], ["kernel.elf", "top.elf", "readme.txt", "Zeta.TXT"]);
    p.sort = Sort::Size; p.arrange(None);
    assert_eq!(names(&p)[2], "top.elf", "largest first");
    p.sort = Sort::Time; p.arrange(None);
    assert_eq!(names(&p)[2], "readme.txt", "newest first");
    p.reverse = true; p.arrange(None);
    assert_eq!(names(&p)[..2], ["EFI", "docs"], "directories stay first, reversed among themselves");
    // The cursor stays on its entry when the order changes.
    p.sort = Sort::Name; p.reverse = false; p.arrange(Some("top.elf"));
    assert_eq!(p.current().unwrap().name, "top.elf");
    p.sort = Sort::Size; p.arrange(None);
    assert_eq!(p.current().unwrap().name, "top.elf");
    // A subdirectory starts with "..".
    p.set("docs", disk.list("docs").unwrap(), None);
    assert_eq!(names(&p), ["..", "old", "notes.txt"]);
    assert_eq!(p.list.selected, 0);
}

#[test]
fn marking() {
    let mut disk = Mem::sample();
    let mut p = Panel::new(Mode::Full);
    p.set("", disk.list("").unwrap(), Some("kernel.elf"));
    p.toggle_mark();
    assert!(p.is_marked("kernel.elf"));
    assert_eq!(p.current().unwrap().name, "readme.txt", "Insert moves down");
    assert_eq!(p.mark_mask("*.txt", true), 2);
    assert_eq!(p.marked_size(), (3, 4 + 27 + 10)); // "Привет, мир" is 20 bytes of UTF-8
    p.invert();
    assert!(p.is_marked("top.elf") && p.is_marked("hidden.sys") && !p.is_marked("kernel.elf"));
    assert!(!p.is_marked("docs"), "directories are not marked by masks");
    assert_eq!(p.mark_mask("*", false), 2);
    assert!(p.marked.is_empty());
    // Marks go when the directory changes.
    p.toggle_mark();
    p.set("docs", disk.list("docs").unwrap(), None);
    assert!(p.marked.is_empty());
}

// A full listing in a narrow panel keeps the names (000-APP-0379): the time goes first, then the date. aarch64's 100
// columns give a window of 48.
#[test]
fn a_narrow_panel_keeps_the_names() {
    let mut disk = Mem::sample();
    disk.add_file("quick.msh", b"#!msh\nprint(\"hi\")\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    for (cols, there, gone) in [(160, &["Name", "Size", "Date", "Time"][..], &[][..]), (80, &["Name", "Size", "Date", "Time"], &[]), (70, &["Name", "Size", "Date"], &["Time"]), (48, &["Name", "Size"], &["Date", "Time"]), (24, &["Name"], &["Size", "Date", "Time"])] {
        let screen: Vec<String> = draw(&mut fm, cols, 25).iter().map(|row| row.chars().take(cols / 2).collect()).collect();
        for title in there { assert!(screen_has(&screen, title), "{cols}: {title}: {screen:#?}"); }
        for title in gone { assert!(!screen_has(&screen, title), "{cols}: {title}: {screen:#?}"); }
        assert!(screen_has(&screen, "quick.msh"), "{cols}: {screen:#?}");
    }
}

#[test]
fn navigation_open_run_and_view() {
    let mut disk = Mem::sample();
    disk.add_file("quick.msh", b"#!msh\nprint(\"hi\")\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    let _ = draw(&mut fm, 100, 30);
    // Enter EFI, then BOOT; ".." comes back with the cursor on the directory left.
    fm.key(code(KEY_DOWN), &mut disk);
    assert_eq!(fm.panels[0].current().unwrap().name, "EFI");
    assert_eq!(fm.key(code(KEY_ENTER), &mut disk), Outcome::Redraw);
    assert_eq!(fm.panels[0].path, "EFI");
    fm.key(code(KEY_END), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "EFI/BOOT");
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "A:/EFI/BOOT") && screen_has(&screen, "BOOTX64.EFI"), "{:#?}", screen);
    fm.key(code(KEY_HOME), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("EFI", "BOOT"));
    fm.key(code(KEY_BACKSPACE), &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("", "EFI"));
    // A program is started through the disk; a text is viewed in the built-in viewer.
    fm.panels[0].arrange(Some("top.elf"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(disk.runs, ["top.elf"]);
    assert!(fm.notice.as_deref().unwrap().contains("PID 42"));
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Started top.elf as PID 42"));
    // A script (000-APP-0067): the shell runs it in its window, not the viewer; without the shell's commands Enter says
    // how to run it.
    fm.panels[0].arrange(Some("quick.msh"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.viewing() && disk.scripts == ["quick.msh"], "{:?}", disk.scripts);
    assert_eq!(fm.notice.as_deref(), Some("quick.msh ran in the shell's window: hi"));
    disk.shell = false;
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.viewing() && fm.notice.as_deref() == Some("Type msh /quick.msh in the shell"), "{:?}", fm.notice);
    disk.shell = true;
    // A portable package (105000-APP-0370): the shell starts it in its window; without the shell's commands Enter says how.
    disk.scripts.clear();
    disk.add_file("game.MAPP", b"MIND-APP\0");
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("game.MAPP"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.viewing() && disk.scripts == ["run game.MAPP"], "{:?}", disk.scripts);
    assert_eq!(fm.notice.as_deref(), Some("game.MAPP runs in the shell's window"));
    disk.shell = false;
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.viewing() && fm.notice.as_deref() == Some("Type run /game.MAPP --tui in the shell"), "{:?}", fm.notice);
    disk.shell = true;
    // A sound and a playlist are play's (268-APP-0259), a name with spaces as it is.
    disk.runs.clear();
    disk.args.clear();
    for name in ["My Song.FLAC", "list.m3u8"] {
        disk.add_file(name, b"");
        fm.key(ctrl('r'), &mut disk);
        fm.panels[0].arrange(Some(name));
        fm.key(code(KEY_ENTER), &mut disk);
        assert!(!fm.viewing(), "{}", name);
    }
    assert_eq!((disk.runs.as_slice(), disk.args.as_slice()), (&["play".to_string(), "play".to_string()][..], &["My Song.FLAC".to_string(), "list.m3u8".to_string()][..]));
    assert!(fm.notice.as_deref().unwrap().contains("Started play as PID 42"), "{:?}", fm.notice);
    // A text is read's (266-APP-0274); a file of no such kind is viewed here.
    fm.panels[0].arrange(Some("readme.txt"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.viewing());
    assert_eq!((disk.runs.last().map(String::as_str), disk.args.last().map(String::as_str)), (Some("read"), Some("readme.txt")));
    for (name, is) in [("Книга.FB2", true), ("a.fb2.zip", true), ("a.fbz", true), ("Счёт.PDF", true), ("a.zip", false), ("fb2.zip", false), (".txt", false)] {
        assert_eq!(panel::Entry { name: String::from(name), ..Default::default() }.is_text(), is, "{}", name);
    }
    // A picture or a video is gallery's (267-APP-0281, 267-APP-0283).
    disk.add_file("IMG 1.JPG", b"");
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("IMG 1.JPG"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.viewing(), disk.runs.last().map(String::as_str), disk.args.last().map(String::as_str)), (false, Some("gallery"), Some("IMG 1.JPG")));
    for (name, is) in [("a.jpeg", true), ("a.png", true), ("a.BMP", true), ("a.avi", true), ("a.gif", true), ("a.webp", false), (".png", false)] { assert_eq!(panel::Entry { name: String::from(name), ..Default::default() }.is_picture(), is, "{}", name); }
    // A table is calc's (259-APP-0291).
    disk.add_file("Costs.ODS", b"");
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("Costs.ODS"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.viewing(), disk.runs.last().map(String::as_str), disk.args.last().map(String::as_str)), (false, Some("calc"), Some("Costs.ODS")));
    for (name, is) in [("a.csv", true), ("a.tsv", true), ("a.xlsx", true), ("a.XLSM", true), ("a.xls", false), (".ods", false)] { assert_eq!(panel::Entry { name: String::from(name), ..Default::default() }.is_table(), is, "{}", name); }
    // A document is write's (258-APP-0341).
    disk.add_file("Letter.ODT", b"");
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("Letter.ODT"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.viewing(), disk.runs.last().map(String::as_str), disk.args.last().map(String::as_str)), (false, Some("write"), Some("Letter.ODT")));
    for (name, is) in [("a.ott", true), ("a.md", false), ("a.odtx", false), (".odt", false)] { assert_eq!(panel::Entry { name: String::from(name), ..Default::default() }.is_document(), is, "{}", name); }
    // One of Word's is shown by read and edited by write (258-APP-0342).
    disk.add_file("Bill.Docx", b"PK");
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("Bill.Docx"));
    for (key, program) in [(code(KEY_ENTER), "read"), (f(4), "write")] {
        fm.key(key, &mut disk);
        assert_eq!((fm.viewing(), fm.editor.is_none(), disk.runs.last().map(String::as_str), disk.args.last().map(String::as_str)), (false, true, Some(program), Some("Bill.Docx")));
    }
    for (name, is) in [("a.dotm", true), ("a.odt", true), ("a.doc", false), ("a.txt", false)] { assert_eq!(panel::Entry { name: String::from(name), ..Default::default() }.is_edited(), is, "{}", name); }
    let text = disk.files.iter().find(|f| f.0 == "readme.txt").unwrap().1.borrow().clone();
    disk.add_file("readme.md", &text);
    fm.key(ctrl('r'), &mut disk);
    fm.panels[0].arrange(Some("readme.md"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.viewing());
    assert!(fm.status().contains("VIEW=1 "), "{}", fm.status());
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Привет, мир"), "{:#?}", screen);
    assert_eq!(fm.key(code(KEY_ESC), &mut disk), Outcome::Redraw, "Esc closes the viewer, not fm");
    assert!(!fm.viewing());
    // F3 views again with the same window (it came back from the viewer).
    fm.key(f(3), &mut disk);
    assert!(fm.viewing());
    fm.key(f(10), &mut disk);
    assert!(!fm.viewing());
    // Tab: the other panel.
    fm.key(code(KEY_TAB), &mut disk);
    assert_eq!(fm.active, 1);
    assert!(fm.status().contains("ACTIVE=R"));
    assert_eq!(fm.key(f(10), &mut disk), Outcome::Quit);
}

#[test]
fn quick_view_info_find_and_menu() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.panels[0].arrange(Some("readme.txt"));
    fm.key(ctrl('q'), &mut disk);
    assert_eq!(fm.panels[1].mode, Mode::Quick);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Quick view") && screen_has(&screen, "Привет, мир"), "{:#?}", screen);
    fm.key(code(KEY_UP), &mut disk); // kernel.elf
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "ELF"), "quick view follows the cursor");
    fm.key(ctrl('l'), &mut disk);
    assert_eq!(fm.panels[1].mode, Mode::Info);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Directory A:/") && screen_has(&screen, "A: boot disk MINDTEST FAT16") && screen_has(&screen, "kernel.elf") && screen_has(&screen, "modified 2026-10-04 12:34:56"), "{:#?}", screen);
    assert!(screen_has(&screen, "5 files"), "{:#?}", screen);
    // Find from the root: notes.* in docs and docs/old; Enter goes there.
    fm.key(alt_f(7), &mut disk);
    for _ in 0..3 { fm.key(code(KEY_BACKSPACE), &mut disk); }
    for ch in "notes.*".chars() { fm.key(chr(ch), &mut disk); }
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("DIALOG=RESULTS"));
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Found 2 for notes.*") && screen_has(&screen, "/docs/old/notes.md"), "{:#?}", screen);
    fm.key(code(KEY_DOWN), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("docs/old", "notes.md"));
    // F9 opens the menu on the active panel's side; Full -> Brief for the left panel.
    fm.key(f(9), &mut disk);
    assert!(fm.menu.open);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Quick view"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].mode, Mode::Brief);
    // + marks by mask; F5 asks where to copy the marked file (Esc: not); Alt+F1 lists the volumes.
    fm.key(chr('+'), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].marked, ["notes.md"]);
    fm.key(f(5), &mut disk);
    assert!(fm.status().contains("DIALOG=TARGET"), "{}", fm.status());
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Copy notes.md to"), "{:#?}", screen);
    fm.key(code(KEY_ESC), &mut disk);
    fm.key(alt_f(1), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "A: boot disk MINDTEST") && screen_has(&screen, "ram: RAM disk MIND RAM FAT16: 64 KiB, 64 KiB free"), "{:#?}", screen);
    // log: where it is mounted; models: not, without a model disk (211-APP-0013).
    assert!(screen_has(&screen, "log: boot logs MIND LOG") && !screen_has(&screen, "models:"), "{:#?}", screen);
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "");
    // A missing directory leaves the panel as it is, with the error shown.
    fm.load(0, "nothing", None, &mut disk);
    assert_eq!(fm.panels[0].path, "");
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "nothing: NotFound"), "{:#?}", screen);
}

#[test]
fn the_volume_menu_lists_the_store_volumes_and_opens_one() {
    // 311-APP-0135: storefs's volumes, the store's names `fs/<volume>`, after the disks; Enter opens one as a disk's, and
    // a file copies there and back.
    assert_eq!(panel::store_volume("fs/notes").as_deref(), Some("notes:"));
    assert_eq!(panel::store_volume("fs/Docs.2026_a-b").as_deref(), Some("Docs.2026_a-b:"));
    for name in ["fs/", "fs/a/b", "fs/a:b", "notes", "fs/abcdefghijklmnopq", "fs/a b", "store/fs/x"] { assert_eq!(panel::store_volume(name), None, "{}", name); }
    let mut disk = Mem::sample();
    disk.stores = vec!["notes:".into(), "RAM:".into()];
    disk.add_file("notes:todo.txt", b"buy milk\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    ram_panel(&mut fm, &mut disk);
    fm.key(alt_f(1), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "notes: store volume MINDTEST"), "{:#?}", screen);
    // A store volume named as a disk's is that disk's, listed once.
    assert_eq!(screen.iter().filter(|l| l.contains("RAM disk")).count(), 1, "{:#?}", screen);
    assert!(!screen_has(&screen, "RAM: store volume"), "{:#?}", screen);
    // The boot disk, ram:, log:, store:, then notes:.
    // The status line names the line under the cursor as a panel's path.
    assert!(fm.status().contains(" DIALOG=VOLUME:/ MENU="), "{}", fm.status());
    for _ in 0..4 { fm.key(code(KEY_DOWN), &mut disk); }
    assert!(fm.status().contains(" DIALOG=VOLUME:/notes: MENU="), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().map(|e| e.name.as_str())), ("notes:", Some("todo.txt")));
    // From the store volume to ram: and back under another name.
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:todo.txt").unwrap(), b"buy milk\n");
    fm.key(code(KEY_TAB), &mut disk);
    fm.panels[1].arrange(Some("todo.txt"));
    fm.key(f(5), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "notes:back.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("notes:back.txt").unwrap(), b"buy milk\n");
}

#[test]
fn brief_columns() {
    let mut disk = Mem::sample();
    for i in 0..40 { disk.add_file(&format!("f{:02}.txt", i), &[]); }
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.key(code(KEY_TAB), &mut disk); // the right panel is brief
    let _ = draw(&mut fm, 100, 17); // panels of 15 rows: 10 rows per column, 3 columns
    fm.key(code(KEY_RIGHT), &mut disk);
    assert_eq!(fm.panels[1].list.selected, 10);
    fm.key(code(KEY_END), &mut disk);
    let screen = draw(&mut fm, 100, 17);
    assert!(screen_has(&screen, "Zeta.TXT"), "{:#?}", screen);
    assert_eq!(fm.panels[1].list.top % 10, 0, "brief mode scrolls by columns");
}

#[test]
fn draws_on_any_screen() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    let keys = [code(KEY_DOWN), ctrl('q'), code(KEY_END), ctrl('l'), f(1), code(KEY_ESC), f(9), code(KEY_RIGHT), code(KEY_ESC), alt_f(7), code(KEY_ENTER), code(KEY_ESC),
                code(KEY_HOME), code(KEY_ENTER), chr('+'), code(KEY_ESC), f(3), code(KEY_PAGE_DOWN), code(KEY_ESC), code(KEY_TAB)];
    for (cols, rows) in [(20, 6), (40, 12), (80, 25), (100, 37), (160, 50), (240, 67)] {
        for &key in &keys {
            let _ = fm.key(key, &mut disk);
            let _ = draw(&mut fm, cols, rows);
        }
    }
}

#[test]
fn key_bars_follow_the_modifiers() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    let bar = |fm: &mut Fm, modifiers: u8| { fm.modifiers = modifiers; draw(fm, 100, 30)[29].clone() };
    assert!(bar(&mut fm, 0).starts_with("1Help") && bar(&mut fm, 0).contains("4Edit"), "{}", bar(&mut fm, 0));
    let shifted = bar(&mut fm, MOD_SHIFT);
    assert!(shifted.contains("4New") && !shifted.contains("Help") && !shifted.contains("Quit"), "{}", shifted);
    let ctrl = bar(&mut fm, MOD_CTRL);
    assert!(ctrl.contains("3Name") && ctrl.contains("4Ext") && ctrl.contains("5Time") && ctrl.contains("6Size"), "{}", ctrl);
    let alt = bar(&mut fm, MOD_ALT);
    assert!(alt.contains("1Left") && alt.contains("2Right") && alt.contains("7Find"), "{}", alt);
    // The viewer and the editor inside fm follow them too.
    fm.load(0, "", Some("readme.txt"), &mut disk);
    fm.key(f(3), &mut disk);
    assert!(bar(&mut fm, MOD_SHIFT).contains("7Next"));
    fm.key(f(10), &mut disk);
    fm.key(f(4), &mut disk);
    // A read-only file: the notice covers the bar until a key, but holding Shift shows what the keys do.
    assert!(bar(&mut fm, 0).starts_with("READ-ONLY: on the boot disk only data/ may be changed"), "{}", bar(&mut fm, 0));
    assert!(bar(&mut fm, MOD_SHIFT).contains("2Save as"));
}

#[test]
fn command_line_and_hidden_panels() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    // Typing goes to the command line under the panels; the cursor is there.
    typed(&mut fm, &mut disk, "cd docs");
    assert!(fm.status().ends_with(" CMD=cd docs"), "{}", fm.status());
    let (screen, cursor) = draw_cursor(&mut fm, 100, 30);
    assert!(screen[28].starts_with("A:/> cd docs"), "{}", screen[28]);
    assert_eq!(cursor, Some((12, 28)));
    // Left, Backspace, End edit the line, not the panel; Enter runs it.
    fm.key(code(KEY_LEFT), &mut disk);
    fm.key(code(KEY_BACKSPACE), &mut disk);
    typed(&mut fm, &mut disk, "c");
    fm.key(code(KEY_END), &mut disk);
    assert!(fm.status().ends_with(" CMD=cd docs"), "{}", fm.status());
    assert_eq!(fm.key(code(KEY_ENTER), &mut disk), Outcome::Redraw);
    assert_eq!(fm.panels[0].path, "docs");
    assert!(fm.command.is_empty());
    // cd .. comes back with the cursor on the directory left; cd alone goes to the volume root; a missing one is said.
    typed(&mut fm, &mut disk, "cd old");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "docs/old");
    typed(&mut fm, &mut disk, "cd ..");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("docs", "old"));
    typed(&mut fm, &mut disk, "cd");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "");
    typed(&mut fm, &mut disk, "cd nowhere");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "");
    assert!(fm.notice.as_deref().unwrap().starts_with("cd: A:/nowhere: NotFound"), "{:?}", fm.notice);
    // Esc clears a line; with an empty line it still quits.
    typed(&mut fm, &mut disk, "abc");
    assert_eq!(fm.key(code(KEY_ESC), &mut disk), Outcome::Redraw);
    assert!(fm.command.is_empty());
    // + - * mark on an empty line, and are typed after something.
    fm.key(chr('*'), &mut disk);
    assert!(fm.panels[0].marked.len() > 1);
    fm.key(chr('*'), &mut disk);
    assert!(fm.panels[0].marked.is_empty());
    fm.key(chr(' '), &mut disk);
    assert!(fm.command.is_empty());
    // A program with arguments: a name of this directory becomes its path; Alt+Enter adds the name under the cursor.
    typed(&mut fm, &mut disk, "cd docs");
    fm.key(code(KEY_ENTER), &mut disk);
    fm.panels[0].arrange(Some("notes.txt"));
    typed(&mut fm, &mut disk, "grep -i x");
    fm.key(Key(event(KEY_ENTER, 0, MOD_ALT)), &mut disk);
    assert_eq!(fm.command.as_str(), "grep -i x notes.txt ");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((disk.runs.last().unwrap().as_str(), disk.args.last().unwrap().as_str()), ("grep", "-i x docs/notes.txt"));
    assert_eq!(fm.notice.as_deref(), Some("Started grep as PID 42: a console program, LOGS 42 in the shell shows what it printed"));
    assert_eq!(Started { pid: 7, place: Place::InConsole }.text("uptime.elf"), "Started uptime.elf in a console window (PID 7)", "fm in a window (issue u004)");
    assert_eq!(Started { pid: 9, place: Place::Front }.text("top.elf"), "Started top.elf (PID 9): fm comes back when it ends", "on a screen, in front (issue 160)");
    typed(&mut fm, &mut disk, "cd /");
    fm.key(code(KEY_ENTER), &mut disk);
    typed(&mut fm, &mut disk, "top");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(disk.runs.last().unwrap(), "top.elf", "a program of this directory runs from it");
    assert!(fm.notice.as_deref().unwrap().ends_with("in the background: Ctrl+Z, then FG 42 in the shell shows it"), "{:?}", fm.notice);
    // Where the program shows itself: a window of its own when fm is in one (wm), its log for a console program.
    typed(&mut fm, &mut disk, "clock");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.notice.as_deref(), Some("Started clock (PID 42) in a window of its own"));
    typed(&mut fm, &mut disk, "nothing");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.notice.as_deref().unwrap().starts_with("Cannot start nothing: NotFound"), "{:?}", fm.notice);
    // edit and view open the built-in editor and viewer; a directory is refused.
    typed(&mut fm, &mut disk, "view readme.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.viewing());
    fm.key(f(10), &mut disk);
    typed(&mut fm, &mut disk, "edit ram:new.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().starts_with("EDITOR "), "{}", fm.status());
    assert!(!fm.editor.as_ref().unwrap().file().read_only);
    fm.key(f(10), &mut disk);
    typed(&mut fm, &mut disk, "edit readme.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.as_ref().unwrap().file().read_only, "an existing file keeps its protection");
    fm.key(f(10), &mut disk);
    typed(&mut fm, &mut disk, "edit docs");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_none() && fm.notice.as_deref() == Some("edit: A:/docs is a directory"), "{:?}", fm.notice);

    // Ctrl+O hides both panels: the place shows what the command line did, the cursor is on the line.
    assert_eq!(fm.key(ctrl('o'), &mut disk), Outcome::Redraw);
    assert!(fm.status().ends_with(" HIDDEN=LR"), "{}", fm.status());
    let (screen, cursor) = draw_cursor(&mut fm, 100, 30);
    assert!(screen_has(&screen, "A:/docs> grep -i x notes.txt") && screen_has(&screen, "Started grep as PID 42"), "{:#?}", screen);
    assert!(screen_has(&screen, "edit: A:/docs is a directory") && !screen_has(&screen, "║"), "no panel: {:#?}", screen);
    assert_eq!(cursor, Some((5, 28)));
    // Panel keys do nothing while both are hidden; commands still run.
    let before = fm.panels[0].list.selected;
    fm.key(code(KEY_DOWN), &mut disk);
    assert_eq!(fm.panels[0].list.selected, before);
    typed(&mut fm, &mut disk, "cd docs");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.panels[0].path, "docs");
    fm.key(ctrl('o'), &mut disk);
    assert!(!fm.status().contains("HIDDEN"), "{}", fm.status());
    // Ctrl+F1 / Ctrl+F2: one side; a hidden active panel gives the cursor to the other one.
    let ctrl_f = |n: u16| Key(event(KEY_F1 + n - 1, 0, MOD_CTRL));
    fm.key(ctrl_f(1), &mut disk);
    assert!(fm.status().ends_with(" HIDDEN=L") && fm.status().contains("ACTIVE=R"), "{}", fm.status());
    let screen = draw(&mut fm, 100, 30);
    let half = |line: &String, right: bool| -> String { line.chars().skip(if right { 50 } else { 0 }).take(50).collect() };
    assert!(half(&screen[0], false).starts_with("A:/> cd docs") && half(&screen[0], true).contains("═ A:/ ═") && !half(&screen[5], false).contains('║'), "{:#?}", screen);
    fm.key(code(KEY_TAB), &mut disk);
    assert!(fm.status().contains("ACTIVE=R"), "Tab does not go to a hidden panel: {}", fm.status());
    fm.key(ctrl_f(1), &mut disk);
    fm.key(ctrl_f(2), &mut disk);
    assert!(fm.status().ends_with(" HIDDEN=R") && fm.status().contains("ACTIVE=L"), "{}", fm.status());
    fm.key(ctrl_f(2), &mut disk);
    // Ctrl+P: the other panel.
    fm.key(ctrl('p'), &mut disk);
    assert!(fm.status().ends_with(" HIDDEN=R"), "{}", fm.status());
    fm.key(ctrl('p'), &mut disk);
    assert!(!fm.status().contains("HIDDEN"), "{}", fm.status());
    // Ctrl+O with one panel hidden hides both; again shows both.
    fm.key(ctrl('p'), &mut disk);
    fm.key(ctrl('o'), &mut disk);
    assert!(fm.status().ends_with(" HIDDEN=LR"), "{}", fm.status());
    fm.key(ctrl('o'), &mut disk);
    assert!(!fm.status().contains("HIDDEN"), "{}", fm.status());
    // Every state draws on small screens.
    for (cols, rows) in [(20, 8), (40, 12), (100, 30)] { fm.key(ctrl('o'), &mut disk); let _ = draw(&mut fm, cols, rows); fm.key(ctrl_f(2), &mut disk); let _ = draw(&mut fm, cols, rows); }
}

// The cell where `name` is drawn in the panel on `side` (of a 100-column screen).
fn cell_of(screen: &[String], side: usize, name: &str) -> (usize, usize) {
    for (y, line) in screen.iter().enumerate().skip(1) {
        let chars: Vec<char> = line.chars().collect();
        let half: String = if side == 0 { chars[..50].iter().collect() } else { chars[50..].iter().collect() };
        if let Some(at) = half.find(name) { return (half[..at].chars().count() + 1 + 50 * side, y); }
    }
    panic!("{} not on the screen: {:#?}", name, screen)
}

#[test]
fn the_mouse_in_panels_viewer_and_key_bar() {
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    let text: String = (0..100).map(|n| format!("line {}\n", n)).collect();
    disk.add_file("data/long.txt", text.as_bytes());
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    let screen = draw(&mut fm, 100, 30);
    // A click puts the cursor on an entry; releasing the button does nothing more.
    let (x, y) = cell_of(&screen, 0, "EFI");
    assert_eq!(fm.pointer(x, y, POINTER_LEFT, 0, 1000, &mut disk), Outcome::Redraw);
    assert_eq!(fm.panels[0].current().unwrap().name, "EFI");
    assert_eq!(fm.pointer(x, y, 0, 0, 1050, &mut disk), Outcome::Ignored);
    assert_eq!(fm.pointer(x + 1, y, 0, 0, 1100, &mut disk), Outcome::Ignored, "a move");
    assert_eq!(fm.panels[0].path, "");
    // A second click soon after opens it, as Enter does.
    fm.pointer(x, y, POINTER_LEFT, 0, 1300, &mut disk);
    assert_eq!(fm.panels[0].path, "EFI");
    fm.pointer(x, y, 0, 0, 1350, &mut disk);
    // Two clicks far apart, or on two entries, do not.
    let screen = draw(&mut fm, 100, 30);
    let (x, y) = cell_of(&screen, 0, "BOOT");
    fm.pointer(x, y, POINTER_LEFT, 0, 2000, &mut disk);
    fm.pointer(x, y, 0, 0, 2050, &mut disk);
    fm.pointer(x, y, POINTER_LEFT, 0, 2000 + DOUBLE_CLICK_MS + 1, &mut disk);
    fm.pointer(x, y, 0, 0, 2600, &mut disk);
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("EFI", "BOOT"));
    fm.pointer(x, y - 1, POINTER_LEFT, 0, 3000, &mut disk);
    fm.pointer(x, y - 1, 0, 0, 3010, &mut disk);
    fm.pointer(x, y, POINTER_LEFT, 0, 3100, &mut disk);
    fm.pointer(x, y, 0, 0, 3110, &mut disk);
    assert_eq!(fm.panels[0].path, "EFI");
    fm.key(code(KEY_BACKSPACE), &mut disk);
    // A click in the other panel (brief: names in columns) makes it active; a right click marks a file.
    let screen = draw(&mut fm, 100, 30);
    let (x, y) = cell_of(&screen, 1, "readme.txt");
    fm.pointer(x + 2, y, POINTER_LEFT, 0, 4000, &mut disk);
    fm.pointer(x + 2, y, 0, 0, 4010, &mut disk);
    assert_eq!((fm.active, fm.panels[1].current().unwrap().name.as_str()), (1, "readme.txt"));
    let (x, y) = cell_of(&screen, 1, "top.elf");
    fm.pointer(x, y, POINTER_RIGHT, 0, 5000, &mut disk);
    fm.pointer(x, y, 0, 0, 5010, &mut disk);
    assert_eq!(fm.panels[1].marked, ["top.elf"]);
    assert_eq!(fm.panels[1].current().unwrap().name, "top.elf", "the cursor stays on it");
    assert!(disk.runs.is_empty());
    // The wheel moves the cursor of the panel under the mouse, three entries a step.
    let (x, y) = cell_of(&screen, 0, "EFI");
    fm.panels[0].select(0);
    assert_eq!(fm.pointer(x, y, 0, 1, 6000, &mut disk), Outcome::Redraw);
    assert_eq!((fm.active, fm.panels[0].list.selected), (0, 3));
    fm.pointer(x, y, 0, -2, 6100, &mut disk);
    assert_eq!(fm.panels[0].list.selected, 0);
    // Clicks on the frame or below the entries make the panel active, and nothing else.
    fm.pointer(60, 0, POINTER_LEFT, 0, 7000, &mut disk);
    fm.pointer(60, 0, 0, 0, 7010, &mut disk);
    assert_eq!((fm.active, fm.panels[1].current().unwrap().name.as_str()), (1, "top.elf"));
    // The key bar: F1 shows the keys, F10 quits; with Alt held, F1 is the left volume.
    assert_eq!(fm.pointer(3, 29, POINTER_LEFT, 0, 8000, &mut disk), Outcome::Redraw);
    assert!(fm.status().contains("DIALOG=HELP"), "{}", fm.status());
    fm.pointer(3, 29, 0, 0, 8010, &mut disk);
    assert_eq!(fm.pointer(40, 10, POINTER_LEFT, 0, 8100, &mut disk), Outcome::Redraw, "a press closes the help (000-APP-0304)");
    fm.pointer(40, 10, 0, 0, 8110, &mut disk);
    assert_eq!((fm.dialog.is_none(), fm.active), (true, 1), "and does nothing to the panel under it");
    fm.modifiers = MOD_ALT;
    fm.pointer(3, 29, POINTER_LEFT, 0, 8200, &mut disk);
    fm.pointer(3, 29, 0, 0, 8210, &mut disk);
    assert!(fm.status().contains("DIALOG=VOLUME"), "{}", fm.status());
    fm.key(code(KEY_ESC), &mut disk);
    fm.modifiers = 0;
    // The wheel scrolls the viewer (VIEW is the byte offset of its top line + 1; a line is 7 bytes) and moves the
    // editor's cursor.
    fm.active = 0;
    fm.load(0, "data", Some("long.txt"), &mut disk);
    fm.key(f(3), &mut disk);
    let _ = draw(&mut fm, 100, 30);
    assert!(fm.status().contains("VIEW=1 "), "{}", fm.status());
    fm.pointer(50, 10, 0, 2, 9000, &mut disk);
    assert!(fm.status().contains("VIEW=43 "), "{}", fm.status());
    fm.pointer(50, 10, 0, -1, 9100, &mut disk);
    assert!(fm.status().contains("VIEW=22 "), "{}", fm.status());
    fm.key(code(KEY_ESC), &mut disk);
    fm.key(f(4), &mut disk);
    let _ = draw(&mut fm, 100, 30);
    let before = fm.status();
    fm.pointer(50, 10, 0, 1, 9200, &mut disk);
    let _ = draw(&mut fm, 100, 30);
    assert_ne!(fm.status(), before);
    fm.pointer(50, 10, 0, -1, 9300, &mut disk);
    assert_eq!(fm.status(), before);
    fm.key(code(KEY_ESC), &mut disk);
    // F10 on the key bar quits.
    let _ = draw(&mut fm, 100, 30);
    assert_eq!(fm.pointer(95, 29, POINTER_LEFT, 0, 10_000, &mut disk), Outcome::Quit);
}

fn shift_f(n: u16) -> Key { Key(event(KEY_F1 + n - 1, 0, MOD_SHIFT)) }
fn alt_f2() -> Key { alt_f(2) }
fn typed(fm: &mut Fm, disk: &mut dyn Disk, text: &str) { for ch in text.chars() { fm.key(chr(ch), disk); } }
fn clear_line(fm: &mut Fm, disk: &mut dyn Disk) { for _ in 0..40 { fm.key(code(KEY_BACKSPACE), disk); } }

// Runs the job until it ends or waits for an answer; returns the number of slices.
fn run(fm: &mut Fm, disk: &mut dyn Disk) -> usize {
    let mut slices = 0;
    while fm.busy() { fm.work(disk); slices += 1; assert!(slices < 10_000, "the job does not end"); }
    slices
}

fn ram_panel(fm: &mut Fm, disk: &mut Mem) {
    fm.key(alt_f2(), disk);
    fm.key(code(KEY_DOWN), disk);
    fm.key(code(KEY_ENTER), disk);
    assert_eq!(fm.panels[1].path, "ram:");
}

#[test]
fn copy_move_mkdir_delete() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    ram_panel(&mut fm, &mut disk);
    // F5 on docs: the dialog offers the other panel; the tree is copied to ram:.
    fm.panels[0].arrange(Some("docs"));
    fm.key(f(5), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Copy docs to") && screen_has(&screen, "ram:/"), "{:#?}", screen);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("JOB=COPY:0/4"), "{}", fm.status());
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:docs/notes.txt").unwrap(), b"notes");
    assert_eq!(disk.file("ram:docs/old/notes.md").unwrap(), b"old");
    assert_eq!(fm.notice.as_deref(), Some("Copied 4 of 4, 8 bytes"));
    assert_eq!(fm.panels[1].current().unwrap().name, "docs", "the cursor is on the copy");
    assert!(fm.status().ends_with("JOB=NONE"));
    assert!(disk.flushes >= 2);
    // Again: the target exists; Skip leaves the files as they are.
    disk.files.iter().find(|f| f.0 == "ram:docs/notes.txt").unwrap().1.borrow_mut().extend_from_slice(b"!");
    disk.space.set(disk.space.get() - 1);
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("DIALOG=OVERWRITE"));
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "1 of the targets exist already."), "{:#?}", screen);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:docs/notes.txt").unwrap(), b"notes!");
    assert!(fm.notice.as_deref().unwrap().ends_with("2 skipped"), "{:?}", fm.notice);
    // Overwrite replaces them.
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:docs/notes.txt").unwrap(), b"notes");
    // Not onto itself, not into itself.
    fm.key(code(KEY_TAB), &mut disk);
    fm.panels[1].arrange(Some("docs"));
    fm.key(f(5), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "ram:/");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.notice.as_deref(), Some("Cannot copy ram:/docs onto itself"));
    fm.key(f(5), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "ram:/docs/old");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.notice.as_deref(), Some("Cannot put ram:/docs inside itself"));
    // F6 in place: a new name on the same volume is one rename.
    fm.key(f(6), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "papers");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("JOB=MOVE:0/1"), "{}", fm.status());
    run(&mut fm, &mut disk);
    assert!(disk.file("ram:papers/old/notes.md").is_some() && disk.file("ram:docs/notes.txt").is_none());
    assert_eq!(fm.panels[1].current().unwrap().name, "papers");
    // F7: a directory on the boot disk only in data/. Outside it the dialog says so and a name goes into data/
    // (000-APP-0062); a path naming the root is refused.
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(f(7), &mut disk);
    assert!(draw(&mut fm, 100, 30).iter().any(|l| l.contains("Only data/ may be written here: a name is made in A:/data/")));
    typed(&mut fm, &mut disk, "system");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(disk.is_dir("data/system") && !disk.is_dir("system"));
    assert_eq!((fm.panels[0].path.as_str(), fm.panels[0].current().unwrap().name.as_str()), ("data", "system"));
    assert_eq!(fm.notice.as_deref(), Some("Made A:/data/system: on the boot disk only data/ may be written"));
    fm.load(0, "", None, &mut disk);
    fm.key(f(7), &mut disk);
    typed(&mut fm, &mut disk, "A:/system");
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(fm.notice.as_deref(), Some("Cannot make A:/system: denied (only ram:, log: and data/ are writable)"));
    fm.key(f(7), &mut disk);
    typed(&mut fm, &mut disk, "data/inbox");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(disk.is_dir("data/inbox"));
    assert_eq!(fm.panels[0].current().unwrap().name, "data");
    // F6 across volumes: copied, then the source removed.
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(f(6), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "A:/data");
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("data/papers/old/notes.md").unwrap(), b"old");
    assert!(!disk.is_dir("ram:papers") && disk.list("ram:").unwrap().is_empty(), "{:?}", disk.dirs);
    assert_eq!(disk.space.get(), RAM, "the RAM disk is empty again");
    assert!(fm.notice.as_deref().unwrap().starts_with("Moved 8 of 8"), "{:?}", fm.notice);
    // F8: the tree goes after a confirmation; Cancel keeps it.
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk); // into data
    fm.panels[0].arrange(Some("papers"));
    fm.key(f(8), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Delete 1 entry") && screen_has(&screen, "(4 files and directories in all)?"), "{:#?}", screen);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(disk.is_dir("data/papers"));
    fm.key(f(8), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(!disk.is_dir("data/papers") && disk.file("data/papers/notes.txt").is_none());
    assert_eq!(fm.notice.as_deref(), Some("Deleted 4 of 4"));
    // Marked files from the boot disk to ram:; a move from the boot disk cannot remove the sources.
    fm.key(code(KEY_BACKSPACE), &mut disk);
    fm.panels[0].mark_mask("*.txt", true);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.status().contains("JOB=MOVE:2/4:FAILED"), "{}", fm.status());
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Delete A:/readme.txt") && screen_has(&screen, "failed: denied") && screen_has(&screen, "Retry"), "{:#?}", screen);
    fm.key(code(KEY_RIGHT), &mut disk); // Skip
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.job.is_none());
    assert!(disk.file("ram:readme.txt").is_some() && disk.file("ram:Zeta.TXT").is_some() && disk.file("readme.txt").is_some());
    assert!(fm.notice.as_deref().unwrap().ends_with("2 skipped, 2 failed"), "{:?}", fm.notice);
    assert!(fm.panels[0].marked.is_empty());
}

#[test]
fn failures_space_and_stopping() {
    let mut disk = Mem::sample();
    disk.add_file("data/big.bin", &vec![7u8; 200 * 1024]);
    disk.dirs.push("data".into());
    disk.add_file("data/half.bin", &vec![9u8; 100 * 1024]);
    disk.broken.push("data/half.bin".into());
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    ram_panel(&mut fm, &mut disk);
    fm.load(0, "data", Some("half.bin"), &mut disk);
    // A file that cannot be read: Retry fails again, Skip goes on and removes the partial copy.
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk); // Retry
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"));
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk); // the copy's flush, then the end
    assert!(fm.job.is_none());
    assert!(disk.file("ram:half.bin").is_none(), "the partial copy is removed");
    assert_eq!(disk.space.get(), RAM);
    // A file larger than the RAM disk: the disk is full; Abort stops and removes the partial copy.
    fm.panels[0].arrange(Some("big.bin"));
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(run(&mut fm, &mut disk) >= 1);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "failed: the disk is full"), "{:#?}", screen);
    fm.key(code(KEY_LEFT), &mut disk); // Abort
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.notice.as_deref().unwrap().starts_with("Stopped: 0 of 1"), "{:?}", fm.notice);
    assert!(disk.file("ram:big.bin").is_none());
    // Esc during a copy asks; Continue goes on, Stop ends it.
    disk.space.set(1 << 30);
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    fm.work(&mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Copying") && screen_has(&screen, "32%") && screen_has(&screen, "Esc: stop"), "{:#?}", screen);
    fm.key(code(KEY_ESC), &mut disk);
    assert!(!fm.busy() && fm.status().contains(":ASKING"));
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Stop the operation?"), "{:#?}", screen);
    fm.key(code(KEY_ENTER), &mut disk); // Continue (selected)
    assert!(fm.busy());
    fm.work(&mut disk);
    fm.key(code(KEY_ESC), &mut disk);
    fm.key(code(KEY_LEFT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.job.is_none());
    assert!(fm.notice.as_deref().unwrap().starts_with("Stopped:"));
    // A copy that ends normally.
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk); // overwrite the partial copy left by Stop
    assert_eq!(run(&mut fm, &mut disk), 5, "64 KiB a slice, then the flush of the target");
    assert_eq!(disk.file("ram:big.bin").unwrap(), vec![7u8; 200 * 1024]);
}

#[test]
fn built_in_editor() {
    let mut disk = Mem::sample();
    disk.dirs.push("ram:notes".into());
    disk.add_file("ram:notes/todo.txt", "купить хлеб\n".as_bytes());
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.load(0, "ram:notes", Some("todo.txt"), &mut disk);
    fm.key(f(4), &mut disk);
    assert!(fm.status().starts_with("EDITOR LINE=1 COL=1 BYTES=22 LINES=2 MODIFIED=0"), "{}", fm.status());
    let screen = draw(&mut fm, 100, 30);
    assert!(screen[1].starts_with("купить хлеб") && screen[0].contains("ram:notes/todo.txt"), "{:#?}", &screen[..2]);
    fm.key(Key(event(KEY_END, 0, MOD_CTRL)), &mut disk);
    typed(&mut fm, &mut disk, "и молоко");
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("ram:notes/todo.txt").unwrap(), "купить хлеб\nи молоко".as_bytes());
    assert!(disk.file("ram:notes/todo.txt.tmp").is_none());
    fm.key(f(10), &mut disk);
    assert!(fm.editor.is_none());
    assert_eq!(fm.panels[0].current().unwrap().name, "todo.txt");
    assert_eq!(fm.panels[0].current().unwrap().size, 37);
    // Shift+F4: a new file; F10 asks, Save saves and closes.
    fm.key(shift_f(4), &mut disk);
    typed(&mut fm, &mut disk, "new.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("BYTES=0"));
    typed(&mut fm, &mut disk, "Hello");
    fm.key(f(10), &mut disk);
    assert!(fm.status().contains("DIALOG=UNSAVED"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_none());
    assert_eq!(disk.file("ram:notes/new.txt").unwrap(), b"Hello");
    assert_eq!(fm.panels[0].current().unwrap().name, "new.txt");
    // Another file beside the one shown, and one of another volume; saving them all on the way out (257-APP-0285).
    fm.key(f(4), &mut disk);
    typed(&mut fm, &mut disk, ">");
    fm.key(f(3), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen.iter().any(|l| l.contains("Open: ram:notes")) && screen.iter().any(|l| l.contains(" ../")) && screen.iter().any(|l| l.contains(" todo.txt")), "{screen:#?}");
    typed(&mut fm, &mut disk, "todo");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("BYTES=37") && fm.status().ends_with("FILE=2/2"), "{}", fm.status());
    typed(&mut fm, &mut disk, ">");
    fm.key(f(3), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!draw(&mut fm, 100, 30).iter().any(|l| l.contains(" ../")), "a volume's top");
    typed(&mut fm, &mut disk, "log:x.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().ends_with("FILE=3/3"), "{}", fm.status());
    fm.key(f(10), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_some(), "the other changed file is asked about");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_none());
    assert_eq!((disk.file("ram:notes/new.txt").unwrap(), disk.file("ram:notes/todo.txt").unwrap()), (b">Hello".to_vec(), ">купить хлеб\nи молоко".as_bytes().to_vec()));
    // A boot file opens read-only.
    fm.load(0, "", Some("readme.txt"), &mut disk);
    fm.key(f(4), &mut disk);
    typed(&mut fm, &mut disk, "x");
    assert!(fm.status().contains("MODIFIED=0"));
    let screen = draw(&mut fm, 100, 30);
    assert!(screen[0].contains("READ-ONLY  Ln 1"), "{}", screen[0]);
    assert!(fm.editor.as_ref().unwrap().notice.as_deref().unwrap().contains("READ-ONLY"));
    fm.key(f(10), &mut disk);
    assert!(fm.editor.is_none());
    // F4 on a directory says what it does.
    fm.panels[0].arrange(Some("docs"));
    fm.key(f(4), &mut disk);
    assert!(fm.notice.as_deref().unwrap().contains("Shift+F4"));
}

#[test]
fn draws_jobs_and_dialogs_on_any_screen() {
    for (cols, rows) in [(20, 6), (40, 12), (80, 25), (160, 50)] {
        let mut disk = Mem::sample();
        disk.dirs.push("data".into());
        disk.add_file("data/big.bin", &vec![1u8; 150 * 1024]);
        let mut window = vec![0u8; 4096];
        let mut fm = Fm::new(&mut window, &mut disk);
        ram_panel(&mut fm, &mut disk);
        fm.load(0, "data", Some("big.bin"), &mut disk);
        for keys in [vec![f(5)], vec![f(6)], vec![f(7)], vec![shift_f(4)], vec![f(8)], vec![alt_f(1)]] {
            for key in keys { fm.key(key, &mut disk); }
            let _ = draw(&mut fm, cols, rows);
            fm.key(code(KEY_ESC), &mut disk);
        }
        fm.key(f(5), &mut disk);
        fm.key(code(KEY_ENTER), &mut disk);
        fm.work(&mut disk);
        let _ = draw(&mut fm, cols, rows);
        fm.key(code(KEY_ESC), &mut disk);
        let _ = draw(&mut fm, cols, rows);
        fm.key(code(KEY_RIGHT), &mut disk);
        fm.key(code(KEY_ENTER), &mut disk);
        run(&mut fm, &mut disk);
        let _ = draw(&mut fm, cols, rows);
        fm.key(f(5), &mut disk);
        fm.key(code(KEY_ENTER), &mut disk);
        let _ = draw(&mut fm, cols, rows);
    }
}

// The first cell of `text` anywhere on the screen.
fn cell(screen: &[String], text: &str) -> (usize, usize) {
    screen.iter().enumerate().find_map(|(y, line)| line.find(text).map(|at| (line[..at].chars().count(), y))).unwrap_or_else(|| panic!("{} not on the screen: {:#?}", text, screen))
}

// A file over 8 MiB stays on the disk while it is edited, and after a save the new one is read (257-APP-0309).
#[test]
fn a_large_file_in_the_editor() {
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    let line = b"one line of a log\n";
    let whole = line.repeat(600_000);
    disk.add_file("data/a.log", &whole);
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.load(0, "data", Some("a.log"), &mut disk);
    fm.key(f(4), &mut disk);
    assert!(fm.status().starts_with("EDITOR LINE=1 COL=1 BYTES=10800000 LINES=600001 MODIFIED=0") && fm.status().ends_with("BY=WINDOW"), "{}", fm.status());
    assert_eq!((disk.told.first().unwrap().as_str(), disk.told.last().unwrap().as_str()), ("Reading A:/data/a.log: 0 %   Esc stops it", "Reading A:/data/a.log: 99 %   Esc stops it"));
    assert!(fm.editor.as_ref().unwrap().file().buffer.memory() < 1 << 20);
    fm.key(Key(event(KEY_END, 0, MOD_CTRL)), &mut disk);
    typed(&mut fm, &mut disk, "end");
    disk.told.clear();
    fm.key(f(2), &mut disk);
    assert!(disk.file("data/a.log").unwrap() == [whole.as_slice(), b"end"].concat() && disk.file("data/a.log.tmp").is_none(), "{}", fm.status());
    assert_eq!((disk.told.len(), disk.told.last().unwrap().as_str()), (12, "Saving A:/data/a.log: 100 %   Esc stops it"));
    fm.key(Key(event(0, 'u' as u32, MOD_CTRL)), &mut disk);
    assert!(fm.status().contains("BYTES=10800000 LINES=600001 MODIFIED=1"), "{}", fm.status());
    // Stopped, it stays as it was, on the disk too.
    fm.stop = || true;
    fm.editor.as_mut().unwrap().stop = || true;
    fm.key(f(2), &mut disk);
    assert!(fm.editor.as_ref().unwrap().notice.as_deref() == Some("Not saved: stopped") && disk.file("data/a.log.tmp").is_none() && disk.file("data/a.log").unwrap().ends_with(b"end"));
    fm.editor = None;
    fm.key(f(4), &mut disk);
    assert!(fm.editor.is_none() && fm.notice.as_deref().unwrap().contains("a.log: Stopped"), "{:?}", fm.notice);
}

#[test]
fn the_mouse_in_menus_and_the_editor() {
    // Issue u013: fm's own menu takes clicks; in fm's editor, File > Quit clicked and "10 Quit" on the key bar close
    // the editor (a changed text asks first), as F10 does.
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    disk.add_file("data/notes.txt", b"one\ntwo\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    draw(&mut fm, 100, 30);
    fm.key(f(9), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    let (x, y) = cell(&screen, "Files");
    assert_eq!(fm.pointer(x, y, POINTER_LEFT, 0, 1000, &mut disk), Outcome::Redraw, "the Files menu");
    assert_eq!(fm.pointer(x, y, 0, 0, 1010, &mut disk), Outcome::Ignored, "releasing changes nothing");
    let screen = draw(&mut fm, 100, 30);
    let (x, y) = cell(&screen, "Make directory");
    assert_eq!(fm.pointer(x, y, 0, 0, 1100, &mut disk), Outcome::Redraw, "highlighted");
    fm.pointer(x, y, POINTER_LEFT, 0, 1200, &mut disk);
    fm.pointer(x, y, 0, 0, 1210, &mut disk);
    assert!(!fm.menu.open && draw(&mut fm, 100, 30).iter().any(|l| l.contains("Make directory")), "chosen: its dialog");
    fm.key(code(KEY_ESC), &mut disk);
    // fm's editor: File > Quit clicked.
    fm.edit("data/notes.txt", false, &mut disk);
    fm.key(f(9), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    let (x, y) = cell(&screen, "Quit  F10");
    fm.pointer(x, y, POINTER_LEFT, 0, 2000, &mut disk);
    fm.pointer(x, y, 0, 0, 2010, &mut disk);
    assert!(fm.editor.is_none(), "File > Quit closed the editor");
    // "10 Quit" on the key bar, with a changed text: asked first, Don't save closes it.
    fm.edit("data/notes.txt", false, &mut disk);
    draw(&mut fm, 100, 30);
    fm.key(chr('x'), &mut disk);
    fm.pointer(95, 29, POINTER_LEFT, 0, 3000, &mut disk);
    fm.pointer(95, 29, 0, 0, 3010, &mut disk);
    assert!(fm.editor.as_ref().is_some_and(|e| e.dialog.is_some()), "asked about the changed text");
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_none());
    assert_eq!(disk.file("data/notes.txt").unwrap(), b"one\ntwo\n", "not saved");
}

fn names(panel: &Panel) -> Vec<String> { panel.items.iter().map(|e| e.name.clone()).collect() }

// The block store in memory (300-APP-0038): blocks by CID, names with their versions, the owner's pins; `listing`:
// whether it can list its names (blockstore.wit 1.4 can, 1.3 cannot).
#[derive(Default)]
struct StoreInner { blocks: std::collections::HashMap<cid::Cid, Vec<u8>>, names: std::collections::BTreeMap<String, (u64, cid::Cid)>, pins: Vec<cid::Cid>, listing: bool, commits: usize }
#[derive(Clone, Default)]
struct FakeStore(Rc<RefCell<StoreInner>>);

impl dag::Blocks for FakeStore {
    fn put(&mut self, codec: cid::Codec, data: &[u8]) -> Result<cid::Cid, dag::Error> {
        let cid = cid::Cid::of(codec, data);
        self.0.borrow_mut().blocks.insert(cid, data.to_vec());
        Ok(cid)
    }
    fn get(&mut self, cid: &cid::Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        let inner = self.0.borrow();
        let data = inner.blocks.get(cid).ok_or(dag::Error::NotFound)?;
        out[..data.len()].copy_from_slice(data);
        Ok(data.len())
    }
    fn has(&mut self, cid: &cid::Cid) -> Result<bool, dag::Error> { Ok(self.0.borrow().blocks.contains_key(cid)) }
}

impl store::Store for FakeStore {
    fn resolve(&mut self, name: &str) -> Result<Option<(u64, cid::Cid)>, String> { Ok(self.0.borrow().names.get(name).copied()) }
    fn publish(&mut self, name: &str, expected: u64, root: &cid::Cid) -> Result<(), Failure> {
        let mut inner = self.0.borrow_mut();
        let current = inner.names.get(name).map_or(0, |n| n.0);
        if current != expected { return Err(Failure::Other("Conflict".into())); }
        inner.names.insert(name.into(), (current + 1, *root));
        Ok(())
    }
    fn unpublish(&mut self, name: &str, expected: u64) -> Result<(), Failure> {
        let mut inner = self.0.borrow_mut();
        if inner.names.get(name).map(|n| n.0) != Some(expected) { return Err(Failure::Other("Conflict".into())); }
        inner.names.remove(name);
        Ok(())
    }
    fn commit(&mut self, updates: &[(&str, u64, Option<cid::Cid>)]) -> Result<(), Failure> {
        let mut inner = self.0.borrow_mut();
        if updates.iter().any(|(name, expected, _)| inner.names.get(*name).map_or(0, |n| n.0) != *expected) { return Err(Failure::Other("Conflict".into())); }
        for (name, expected, root) in updates {
            match root { Some(root) => { inner.names.insert((*name).into(), (expected + 1, *root)); } None => { inner.names.remove(*name); } }
        }
        inner.commits += 1;
        Ok(())
    }
    fn pins(&mut self) -> Result<Vec<(cid::Cid, u64)>, String> {
        let inner = self.0.borrow();
        Ok(inner.pins.iter().map(|cid| (*cid, inner.blocks.get(cid).map_or(0, |b| b.len() as u64))).collect())
    }
    fn stats(&mut self) -> Result<(u64, u64, u32), String> { let inner = self.0.borrow(); Ok((1 + inner.blocks.len() as u64 * 2, 16384, inner.names.len() as u32)) }
    fn names(&mut self) -> Option<Vec<String>> { let inner = self.0.borrow(); inner.listing.then(|| inner.names.keys().cloned().collect()) }
}

impl FakeStore {
    // An object's bytes, read back with every block checked.
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let root = self.0.borrow().names.get(name)?.1;
        let mut blocks = self.clone();
        let mut buffer = [0u8; dag::CHUNK];
        let size = dag::size(&mut blocks, &root, &mut buffer).ok()?;
        let mut out = vec![0u8; size as usize];
        dag::read_at(&mut blocks, &root, 0, &mut out, &mut buffer).ok()?;
        Some(out)
    }
    fn add(&self, name: &str, bytes: &[u8]) -> cid::Cid {
        let mut blocks = self.clone();
        let mut builder = Box::new(dag::Builder::new());
        builder.write(&mut blocks, bytes).unwrap();
        let (root, _) = builder.finish(&mut blocks).unwrap();
        if !name.is_empty() { self.0.borrow_mut().names.insert(name.into(), (1, root)); }
        root
    }
}

#[test]
fn the_store_wrapper_passes_on_what_it_does_not_hold() {
    // fm's disk is wrapped with store:, and the system clipboard and storefs's volumes are the disk's (000-APP-0032,
    // 311-APP-0135).
    let mut mem = Mem::sample();
    mem.clip = Some(b"copied".to_vec());
    mem.stores = vec!["notes:".into()];
    let mut disk = store::WithStore { disk: mem, store: Some(store::Volume::new(FakeStore::default())) };
    assert!(disk.clipboard());
    assert_eq!(disk.paste().unwrap(), b"copied");
    disk.copy(b"again").unwrap();
    assert_eq!(disk.disk.clip.as_deref(), Some(&b"again"[..]));
    assert_eq!(disk.store_volumes(), ["notes:"]);
}

#[test]
fn the_block_store_panel() {
    // 300-APP-0038: store: beside the disks; a copy there publishes a name, F3 reads an object back with every block
    // checked, F6 renames in one commit, F8 unpublishes; names fm has not seen show once the store can list them.
    let fake = FakeStore::default();
    fake.add("models/vosk.txt", b"vosk model");
    let pinned = fake.add("", b"pinned bytes");
    fake.0.borrow_mut().pins.push(pinned);
    let mut disk = store::WithStore { disk: Mem::sample(), store: Some(store::Volume::new(fake.clone())) };
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    // The volume menu offers it with its sectors and names.
    fm.key(alt_f(2), &mut disk);
    let screen = draw(&mut fm, 130, 30);
    assert!(screen_has(&screen, "store: block store 1 names: 8192 KiB, 8189 KiB free"), "{:#?}", screen);
    fm.key(code(KEY_ESC), &mut disk);
    // Without a list of names, the root has the pins only; a name opened once is listed then.
    fm.load(1, "store:", None, &mut disk);
    assert_eq!(names(&fm.panels[1]), [".pins"]);
    assert!(disk.open("store:models/vosk.txt").is_some());
    fm.load(1, "store:", None, &mut disk);
    assert_eq!(names(&fm.panels[1]), [".pins", "models"]);
    fm.load(1, "store:.pins", None, &mut disk);
    assert_eq!(names(&fm.panels[1]), ["..", &format!("{}", pinned)]);
    // F5: readme.txt and a file of three chunks from A: to store:, published under their names.
    let big: Vec<u8> = (0..40_000u32).map(|i| (i * 31 + 7) as u8).collect();
    disk.disk.add_file("big.bin", &big);
    fm.load(0, "", None, &mut disk);
    fm.load(1, "store:", None, &mut disk);
    for name in ["readme.txt", "big.bin"] {
        fm.panels[0].arrange(Some(name));
        fm.key(f(5), &mut disk);
        let screen = draw(&mut fm, 100, 30);
        assert!(screen_has(&screen, &format!("Copy {} to", name)) && screen_has(&screen, "store:/"), "{:#?}", screen);
        fm.key(code(KEY_ENTER), &mut disk);
        run(&mut fm, &mut disk);
        assert!(fm.notice.as_deref().unwrap_or("").starts_with("Copied 1 of 1"), "{:?}", fm.notice);
    }
    assert_eq!(fake.read("readme.txt").unwrap(), "Hello\nПривет, мир\n".as_bytes());
    assert_eq!(fake.read("big.bin").unwrap(), big);
    assert_eq!(names(&fm.panels[1]), [".pins", "models", "big.bin", "readme.txt"]);
    // F3 views an object; a copy back to ram: is the same bytes.
    fm.key(code(KEY_TAB), &mut disk);
    fm.panels[1].arrange(Some("readme.txt"));
    fm.key(f(3), &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Привет, мир"), "{:#?}", screen);
    fm.key(code(KEY_ESC), &mut disk);
    fm.load(0, "ram:", None, &mut disk);
    fm.panels[1].arrange(Some("big.bin"));
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.disk.file("ram:big.bin").unwrap(), big);
    // F6 renames in the store: the new name and the old one's removal in one commit.
    fm.panels[1].arrange(Some("readme.txt"));
    fm.key(f(6), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "docs/readme.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(fake.0.borrow().commits, 1);
    assert!(fake.read("readme.txt").is_none() && fake.read("docs/readme.txt").is_some());
    // A name the store does not take is refused, and the object is not stored.
    fm.load(0, "", None, &mut disk);
    disk.disk.add_file("файл.txt", b"x");
    fm.load(0, "", None, &mut disk);
    fm.key(code(KEY_TAB), &mut disk);
    fm.panels[0].arrange(Some("файл.txt"));
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "a name in the store is 1 to 64 of A-Z a-z 0-9 . _ / -"), "{:#?}", screen);
    // F8 unpublishes; with a list of names the store shows all of them.
    fm.key(code(KEY_ESC), &mut disk);
    fm.key(code(KEY_TAB), &mut disk);
    fm.panels[1].arrange(Some("big.bin"));
    fm.key(f(8), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fake.read("big.bin").is_none());
    fake.0.borrow_mut().names.insert("other/seen-by-none".into(), (1, pinned));
    fake.0.borrow_mut().listing = true;
    fm.load(1, "store:", None, &mut disk);
    assert_eq!(names(&fm.panels[1]), [".pins", "docs", "models", "other"]);
    assert!(!disk.writable("store:docs/readme.txt"), "objects are never changed in place");
}

// 175-APP-0036 (audit A08): a move removes no source before its target's volume is flushed; a flush that fails keeps
// the sources and says so. The audit's probe (issues-audit/repro/fm_repro.py) with its assertion turned around.
#[test]
fn a_move_keeps_its_source_until_the_target_is_on_its_medium() {
    let order = |disk: &Mem, a: &str, b: &str| -> bool {
        let at = |what: &str| disk.log.iter().position(|l| l == what).unwrap_or_else(|| panic!("{} not in {:?}", what, disk.log));
        at(a) < at(b)
    };
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    disk.add_file("data/audit-source.txt", b"original");
    disk.add_file("data/second.txt", b"second");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    ram_panel(&mut fm, &mut disk);
    fm.load(0, "data", Some("audit-source.txt"), &mut disk);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:audit-source.txt").unwrap(), b"original");
    assert!(disk.file("data/audit-source.txt").is_none());
    assert!(order(&disk, "flush ram:", "remove data/audit-source.txt"), "{:?}", disk.log);
    assert!(fm.notice.as_deref().unwrap().starts_with("Moved 2 of 2"), "{:?}", fm.notice);
    // Two files: both copied, the target flushed once, then both sources removed.
    disk.add_file("data/first.txt", b"first");
    disk.log.clear();
    fm.load(0, "data", Some("first.txt"), &mut disk);
    fm.key(code(KEY_INSERT), &mut disk);
    fm.load(0, "data", Some("second.txt"), &mut disk);
    fm.key(code(KEY_INSERT), &mut disk);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:first.txt").unwrap(), b"first");
    assert_eq!(disk.file("ram:second.txt").unwrap(), b"second");
    assert!(disk.file("data/first.txt").is_none() && disk.file("data/second.txt").is_none());
    assert!(order(&disk, "flush ram:", "remove data/first.txt") && order(&disk, "flush ram:", "remove data/second.txt"), "{:?}", disk.log);
    // The target's flush fails: the job stops at it; Retry flushes again and then the source goes.
    disk.add_file("data/retry.txt", b"retry");
    disk.fail_flushes = 1;
    disk.log.clear();
    fm.load(0, "data", Some("retry.txt"), &mut disk);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"), "{}", fm.status());
    assert!(disk.file("data/retry.txt").is_some(), "the source stays while the target's flush failed");
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "Write ram:") && screen_has(&screen, "I/O error"), "{:#?}", screen);
    fm.key(code(KEY_ENTER), &mut disk); // Retry
    run(&mut fm, &mut disk);
    assert!(fm.job.is_none());
    assert!(disk.file("data/retry.txt").is_none() && disk.file("ram:retry.txt").is_some());
    // It fails again and the user skips it: the copy stays, and so does the source.
    disk.add_file("data/skip.txt", b"skip");
    disk.fail_flushes = 1;
    fm.load(0, "data", Some("skip.txt"), &mut disk);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    fm.key(code(KEY_RIGHT), &mut disk); // Skip
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.job.is_none());
    assert_eq!(disk.file("data/skip.txt").unwrap(), b"skip");
    assert_eq!(disk.file("ram:skip.txt").unwrap(), b"skip");
    assert!(fm.notice.as_deref().unwrap().contains("1 failed"), "{:?}", fm.notice);
    // Abort keeps the source too.
    disk.add_file("data/abort.txt", b"abort");
    disk.fail_flushes = 1;
    fm.load(0, "data", Some("abort.txt"), &mut disk);
    fm.key(f(6), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_RIGHT), &mut disk); // Abort
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.job.is_none());
    assert_eq!(disk.file("data/abort.txt").unwrap(), b"abort");
    assert!(fm.notice.as_deref().unwrap().starts_with("Stopped:"), "{:?}", fm.notice);
}

// A copy's last flush that fails is said, not "Copied" alone (175-APP-0036).
#[test]
fn a_copy_says_when_it_is_not_on_its_medium() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    ram_panel(&mut fm, &mut disk);
    fm.load(0, "", Some("readme.txt"), &mut disk);
    disk.fail_flushes = 2; // the copy's own flush, then Retry's
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk); // Retry fails once more
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk); // Retry succeeds
    run(&mut fm, &mut disk);
    assert!(fm.notice.as_deref().unwrap().starts_with("Copied 1 of 1"), "{:?}", fm.notice);
    // The copy's own flush passes and the one at the end fails: the notice says so.
    fm.load(0, "", Some("Zeta.TXT"), &mut disk);
    disk.pass_flushes = 1;
    disk.fail_flushes = 1;
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    assert!(fm.job.is_none());
    assert!(fm.notice.as_deref().unwrap().contains("NOT WRITTEN TO DISK: I/O error"), "{:?}", fm.notice);
}

// 175-APP-0035 (audit A07): saving stages in a file of its own and leaves an existing `name.tmp` as it was; a failed
// flush keeps the old text. The audit's probe with its assertion turned around.
#[test]
fn saving_keeps_other_staging_files() {
    let mut disk = Mem::sample();
    disk.dirs.push("ram:notes".into());
    disk.add_file("ram:notes/todo.txt", b"original");
    disk.add_file("ram:notes/todo.txt.tmp", b"unrelated valuable file");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.load(0, "ram:notes", Some("todo.txt"), &mut disk);
    fm.key(f(4), &mut disk);
    typed(&mut fm, &mut disk, "new ");
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("ram:notes/todo.txt").unwrap(), b"new original");
    assert_eq!(disk.file("ram:notes/todo.txt.tmp").unwrap(), b"unrelated valuable file");
    assert!(disk.file("ram:notes/todo.txt.tmp1").is_none(), "the save's own staging file is gone");
    // The staging file does not reach its medium: the old text stays, and the staging file goes.
    typed(&mut fm, &mut disk, "x");
    disk.fail_flushes = 1;
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("ram:notes/todo.txt").unwrap(), b"new original");
    assert!(disk.file("ram:notes/todo.txt.tmp1").is_none());
    assert_eq!(disk.file("ram:notes/todo.txt.tmp").unwrap(), b"unrelated valuable file");
}

// 000-APP-0062: where F7 makes a directory: a name typed on the boot disk outside data/ goes into data/; a path that
// names a volume or the root stays as typed (and is refused there); ram:, log: and data/ are used as they are.
#[test]
fn a_new_directory_outside_data_goes_into_data() {
    use fm::{mkdir_target, outside_data};
    assert!(outside_data("") && outside_data("EFI") && outside_data("database") && !outside_data("data") && !outside_data("data/x"));
    assert!(!outside_data("ram:") && !outside_data("log:x") && !outside_data("models:"));
    assert_eq!(mkdir_target("", "new"), (String::from("data/new"), true));
    assert_eq!(mkdir_target("EFI/BOOT", "a/b"), (String::from("data/a/b"), true));
    assert_eq!(mkdir_target("", "data/new"), (String::from("data/new"), false));
    assert_eq!(mkdir_target("data", "new"), (String::from("data/new"), false));
    assert_eq!(mkdir_target("", "A:/new"), (String::from("new"), false));
    assert_eq!(mkdir_target("", "/new"), (String::from("new"), false));
    assert_eq!(mkdir_target("ram:", "new"), (String::from("ram:new"), false));
    assert_eq!(mkdir_target("", "ram:new"), (String::from("ram:new"), false));
}

#[test]
fn the_system_clipboard_in_fms_editor_and_command_line() {
    // 000-APP-0032: where fm holds the clipboard, its editor's copy goes there and its paste comes from it; Ctrl+V on the
    // command line takes the clipboard's first line. Without one, both keep to themselves.
    let mut disk = Mem::sample();
    disk.clip = Some(b"cd docs\nrm all".to_vec());
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    draw(&mut fm, 100, 30);
    fm.key(ctrl('v'), &mut disk);
    assert!(fm.status().ends_with(" CMD=cd docs"), "{}", fm.status());
    fm.key(code(KEY_ESC), &mut disk);
    fm.edit("ram:clip.txt", true, &mut disk);
    assert!(fm.editor.as_ref().unwrap().system);
    typed(&mut fm, &mut disk, "hello");
    fm.key(ctrl('a'), &mut disk);
    fm.key(ctrl('c'), &mut disk);
    let text = fm.editor.as_ref().unwrap().file().buffer.text();
    assert_eq!(disk.clip.as_deref(), Some(&text[..]), "copied to the clipboard");
    disk.clip = Some("Жук".as_bytes().to_vec());
    fm.key(ctrl('x'), &mut disk);
    assert_eq!(disk.clip.as_deref(), Some(&text[..]), "cut: the text to the clipboard");
    fm.key(ctrl('v'), &mut disk);
    assert_eq!(fm.editor.as_ref().unwrap().file().buffer.text(), text, "pasted back from it");
    // Without a clipboard: the editor's own copy, and nothing on the command line.
    let mut plain = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut plain);
    draw(&mut fm, 100, 30);
    fm.key(ctrl('v'), &mut plain);
    assert!(fm.command.is_empty());
    fm.edit("ram:clip.txt", true, &mut plain);
    assert!(!fm.editor.as_ref().unwrap().system);
}

#[test]
fn a_file_of_bytes_in_the_editor() {
    // 257-APP-0310: fm's editor shows a file with a zero as bytes, and pastes a copy the system clipboard has no text for.
    let mut disk = Mem::sample();
    disk.clip = Some(b"older".to_vec());
    disk.add_file("ram:a.bin", b"\x7FELF\0\xFF");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    draw(&mut fm, 100, 30);
    fm.edit("ram:a.bin", false, &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, "00000000: 7F 45 4C 46 00 FF ") && screen_has(&screen, "·ELF··") && screen_has(&screen, "Not a text"));
    fm.key(ctrl('a'), &mut disk);
    fm.key(ctrl('c'), &mut disk);
    assert_eq!(disk.clip.as_deref(), Some(&b"7F 45 4C 46 00 FF"[..]));
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(ctrl('c'), &mut disk);
    let editor = |fm: &Fm| fm.editor.as_ref().unwrap().file().buffer.text();
    assert!(fm.editor.as_ref().unwrap().notice.as_ref().unwrap().contains("not UTF-8"));
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(ctrl('v'), &mut disk);
    assert_eq!(editor(&fm), b"\x7FELF\0\xFF\x7FELF\0\xFF");
    disk.clip = Some(b"new".to_vec());
    fm.key(ctrl('v'), &mut disk);
    assert_eq!(editor(&fm), b"\x7FELF\0\xFF\x7FELF\0\xFFnew");
    fm.key(shift_f(4), &mut disk);
    assert!(fm.editor.as_ref().unwrap().status().starts_with("LINE=1 "));
}

#[test]
fn files_searched_from_the_editor() {
    // 257-APP-0287: Shift+F3 in fm's editor searches the files of a directory, on every volume fm reads.
    let mut disk = Mem::sample();
    disk.dirs.push("ram:notes".into());
    disk.add_file("ram:notes/a.txt", b"one\ntwo old\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.load(0, "docs", Some("notes.txt"), &mut disk);
    fm.key(f(4), &mut disk);
    fm.key(shift_f(3), &mut disk);
    typed(&mut fm, &mut disk, "OLD");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.busy(), "{}", fm.status());
    run(&mut fm, &mut disk);
    assert!(fm.status().contains("DIALOG=FOUND") && fm.status().contains("PLACE=1/1 SEARCHED=2 STATE=DONE"), "{}", fm.status());
    assert!(screen_has(&draw(&mut fm, 100, 30), " old/notes.md:1: old"));
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!((fm.editor.as_ref().unwrap().file().path.as_str(), fm.editor.as_ref().unwrap().file().selection()), ("docs/old/notes.md", Some((0, 3))));
    // Another volume, its directory typed; then the whole of it.
    for (dir, place) in [("ram:notes", " a.txt:2: two old"), ("ram:", " notes/a.txt:2: two old"), ("ram:/", " notes/a.txt:2: two old"), ("A:/docs/old", " notes.md:1: old")] {
        fm.key(shift_f(3), &mut disk);
        fm.key(code(KEY_TAB), &mut disk);
        fm.key(code(KEY_TAB), &mut disk);
        clear_line(&mut fm, &mut disk);
        typed(&mut fm, &mut disk, dir);
        fm.key(code(KEY_ENTER), &mut disk);
        run(&mut fm, &mut disk);
        assert!(screen_has(&draw(&mut fm, 100, 30), place), "{}: {:#?}", dir, draw(&mut fm, 100, 30));
        fm.key(code(KEY_ESC), &mut disk);
    }
    // The boot disk whole: everything fm lists there.
    fm.key(shift_f(3), &mut disk);
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(code(KEY_TAB), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "/");
    fm.key(code(KEY_ENTER), &mut disk);
    run(&mut fm, &mut disk);
    let screen = draw(&mut fm, 100, 30);
    assert!(screen_has(&screen, " docs/old/notes.md:1: old") && screen_has(&screen, "1 line in 1 of "), "{:#?}", screen);
}

// A press on words of the screen, the lowest of them, and the button let go.
fn on(fm: &mut Fm, disk: &mut dyn Disk, words: &str) -> Outcome {
    let screen = draw(fm, 100, 30);
    let (x, y) = screen.iter().enumerate().rev().find_map(|(y, line)| line.find(words).map(|at| (line[..at].chars().count() + 1, y))).unwrap_or_else(|| panic!("no {words}: {screen:#?}"));
    let outcome = fm.pointer(x, y, POINTER_LEFT, 0, 0, disk);
    fm.pointer(x, y, 0, 0, 0, disk);
    outcome
}

#[test]
fn dialogs_and_jobs_are_answered_by_the_mouse() {
    // 000-APP-0304: fm without a key pressed once a dialog is open.
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    disk.add_file("data/big.bin", &vec![7u8; 200 * 1024]);
    disk.add_file("data/half.bin", &vec![9u8; 100 * 1024]);
    disk.add_file("data/note.txt", b"note");
    disk.broken.push("data/half.bin".into());
    disk.space.set(1 << 30);
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    // The volumes: a press takes one, the words at the foot close the list.
    fm.key(alt_f2(), &mut disk);
    on(&mut fm, &mut disk, "Esc: close");
    assert!(fm.dialog.is_none() && fm.panels[1].path.is_empty());
    fm.key(alt_f2(), &mut disk);
    on(&mut fm, &mut disk, "RAM");
    assert_eq!((fm.dialog.is_none(), fm.panels[1].path.as_str()), (true, "ram:"));
    // Help and what fm says: a press anywhere.
    fm.key(f(1), &mut disk);
    draw(&mut fm, 100, 30);
    assert_eq!((fm.pointer(3, 3, POINTER_LEFT, 0, 0, &mut disk), fm.dialog.is_none()), (Outcome::Redraw, true));
    fm.pointer(3, 3, 0, 0, 0, &mut disk);
    // A copy: where to, its stop asked and taken back, then stopped; the panels under it take no press.
    fm.load(0, "data", Some("big.bin"), &mut disk);
    fm.key(f(5), &mut disk);
    on(&mut fm, &mut disk, "[ Cancel ]");
    assert!(fm.dialog.is_none() && fm.job.is_none());
    fm.key(f(5), &mut disk);
    on(&mut fm, &mut disk, "[ OK ]");
    fm.work(&mut disk);
    draw(&mut fm, 100, 30);
    assert_eq!((fm.pointer(2, 2, POINTER_LEFT, 0, 0, &mut disk), fm.busy()), (Outcome::Ignored, true));
    fm.pointer(2, 2, 0, 0, 0, &mut disk);
    on(&mut fm, &mut disk, "Esc: stop");
    assert!(!fm.busy() && fm.status().contains(":ASKING"), "{}", fm.status());
    on(&mut fm, &mut disk, "[ Continue ]");
    assert!(fm.busy());
    on(&mut fm, &mut disk, "Esc: stop");
    on(&mut fm, &mut disk, "[ Stop ]");
    assert!(fm.job.is_none() && fm.notice.as_deref().unwrap().starts_with("Stopped:"), "{:?}", fm.notice);
    // What is there already: not written over, then written over.
    let whole = || vec![7u8; 200 * 1024];
    fm.key(f(5), &mut disk);
    on(&mut fm, &mut disk, "[ OK ]");
    on(&mut fm, &mut disk, "[ Cancel ]");
    assert!(fm.dialog.is_none() && fm.job.is_none());
    fm.key(f(5), &mut disk);
    on(&mut fm, &mut disk, "[ OK ]");
    on(&mut fm, &mut disk, "[ Overwrite ]");
    run(&mut fm, &mut disk);
    assert_eq!(disk.file("ram:big.bin").unwrap(), whole());
    // A file that cannot be read: once more, then left out.
    fm.panels[0].arrange(Some("half.bin"));
    fm.key(f(5), &mut disk);
    on(&mut fm, &mut disk, "[ OK ]");
    run(&mut fm, &mut disk);
    on(&mut fm, &mut disk, "[ Retry ]");
    run(&mut fm, &mut disk);
    assert!(fm.status().contains(":FAILED"), "{}", fm.status());
    on(&mut fm, &mut disk, "[ Skip ]");
    run(&mut fm, &mut disk);
    assert!(fm.job.is_none() && disk.file("ram:half.bin").is_none());
    // Files found: the wheel, a press on a word, one that goes to a file and one that takes it; the results stay under the file viewed from them.
    fm.key(alt_f(7), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "*.txt *.bin");
    on(&mut fm, &mut disk, "[ OK ]");
    assert!(fm.status().contains("DIALOG=RESULTS"), "{}", fm.status());
    draw(&mut fm, 100, 30);
    while !matches!(&fm.dialog, Some(fm::Dialog::Results { found, list, .. }) if found[list.selected].ends_with("note.txt")) { assert_eq!(fm.pointer(50, 12, 0, 1, 0, &mut disk), Outcome::Redraw); }
    on(&mut fm, &mut disk, "F3: view");
    assert!(fm.viewing() && screen_has(&draw(&mut fm, 100, 30), "note"));
    assert_eq!(fm.pointer(5, 5, POINTER_LEFT, 0, 0, &mut disk), Outcome::Ignored);
    fm.pointer(5, 5, 0, 0, 0, &mut disk);
    fm.key(code(KEY_ESC), &mut disk);
    assert!(fm.status().contains("DIALOG=RESULTS"));
    on(&mut fm, &mut disk, "data/big.bin");
    assert!(matches!(&fm.dialog, Some(fm::Dialog::Results { found, list, .. }) if found[list.selected].ends_with("big.bin")), "{}", fm.status());
    on(&mut fm, &mut disk, "data/big.bin");
    assert_eq!((fm.dialog.is_none(), fm.panels[0].current().unwrap().name.as_str()), (true, "big.bin"));
    // A new directory, and what was made taken away.
    fm.key(f(7), &mut disk);
    typed(&mut fm, &mut disk, "made");
    on(&mut fm, &mut disk, "[ OK ]");
    assert!(disk.dirs.iter().any(|dir| dir == "data/made"), "{:?}", disk.dirs);
    fm.panels[0].arrange(Some("made"));
    fm.key(f(8), &mut disk);
    on(&mut fm, &mut disk, "[ Cancel ]");
    assert!(fm.dialog.is_none() && fm.job.is_none());
    fm.key(f(8), &mut disk);
    on(&mut fm, &mut disk, "[ Delete ]");
    run(&mut fm, &mut disk);
    assert!(!disk.dirs.iter().any(|dir| dir == "data/made"));
}

/// fm's own directory: its files by name.
#[derive(Default)]
struct Kept(std::collections::BTreeMap<String, Vec<u8>>, String, std::collections::BTreeMap<String, Vec<u8>>);
impl kept::Own for Kept {
    fn names(&mut self) -> Vec<(String, bool)> { self.0.keys().map(|name| (name.clone(), true)).collect() }
    fn read(&mut self, name: &str, at: usize, out: &mut [u8]) -> usize {
        let bytes = self.2.get(name).or(self.0.get(name)).map_or(&[][..], |bytes| &bytes[at.min(bytes.len())..]);
        let n = out.len().min(bytes.len());
        out[..n].copy_from_slice(&bytes[..n]);
        n
    }
    fn create(&mut self, name: &str) -> Result<(), String> { self.1 = String::from(name); self.0.insert(self.1.clone(), Vec::new()); Ok(()) }
    fn write(&mut self, at: usize, part: &[u8]) -> Result<(), String> { let file = self.0.get_mut(&self.1).unwrap(); assert_eq!(file.len(), at); file.extend_from_slice(part); Ok(()) }
    fn finish(&mut self) -> Result<(), String> { Ok(()) }
    fn remove(&mut self, name: &str) { self.0.remove(name); }
    fn put(&mut self, name: &str, text: &[u8]) -> Result<(), String> { self.2.insert(String::from(name), text.to_vec()); Ok(()) }
    fn stamp(&mut self, _path: &str) -> Option<watch::Stamp> { None }
    fn now(&mut self) -> u32 { 0 }
}

#[test]
fn what_is_typed_in_the_editor_is_kept() {
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    let edited = |disk: &mut Mem, own: &mut Kept, writer: u64| {
        let window: &'static mut [u8] = Box::leak(vec![0u8; 64 * 1024].into_boxed_slice());
        let mut fm = Fm::new(window, disk);
        fm.writer = writer;
        assert!(!fm.asks_kept());
        disk.add_file("data/kept.txt", b"kept\n");
        fm.edit("data/kept.txt", false, disk);
        assert!(fm.asks_kept());
        fm.keep(0, own);
        fm
    };
    let mut first = edited(&mut disk, &mut own, 1);
    typed(&mut first, &mut disk, "typed ");
    let passes = |fm: &mut Fm, own: &mut Kept, now: usize| while fm.keep(now, own).again == Some(0) {};
    passes(&mut first, &mut own, 0);
    passes(&mut first, &mut own, 2000);
    assert_eq!(own.0.len(), 1);
    drop(first);
    let mut fm = edited(&mut disk, &mut own, 2);
    assert!(fm.status().contains("DIALOG=KEPT"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    passes(&mut fm, &mut own, 0);
    assert!(screen_has(&draw(&mut fm, 100, 30), "typed "));
    // Left without a save: nothing stays of it.
    fm.key(f(10), &mut disk);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.editor.is_none() && fm.asks_kept());
    fm.keep(0, &mut own);
    assert!(own.0.is_empty() && !fm.asks_kept());
}

#[test]
fn a_file_changed_under_the_editor() {
    let mut disk = Mem::sample();
    disk.dirs.push("data".into());
    disk.add_file("data/note.txt", b"one\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.edit("data/note.txt", false, &mut disk);
    let change = |disk: &mut Mem, text: &[u8]| { let file = disk.files.iter_mut().find(|file| file.0 == "data/note.txt").unwrap(); (file.1, file.2) = (data(text), file.2 + 1); };
    let settle = |fm: &mut Fm, disk: &mut Mem, from: usize| (0..3).flat_map(|n| fm.watch(from + 1000 * n, disk).told).collect::<Vec<_>>();
    assert!(settle(&mut fm, &mut disk, 0).is_empty());
    change(&mut disk, b"one\ntwo\n");
    assert_eq!(settle(&mut fm, &mut disk, 5000), ["CHANGED BY ANOTHER PROGRAM: data/note.txt"]);
    assert!(fm.status().contains("BYTES=8 LINES=3 MODIFIED=0"), "{}", fm.status());
    // With changes here too: the save asks, and either text can stay.
    typed(&mut fm, &mut disk, "my ");
    change(&mut disk, b"theirs\n");
    settle(&mut fm, &mut disk, 9000);
    fm.key(f(2), &mut disk);
    assert!(fm.status().contains("DIALOG=CHANGED") && disk.file("data/note.txt").unwrap() == b"theirs\n", "{}", fm.status());
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("BYTES=7 LINES=2 MODIFIED=0 DIALOG=NONE"), "{}", fm.status());
    fm.key(ctrl('u'), &mut disk);
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("data/note.txt").unwrap(), b"my one\ntwo\n");
    // Under the name of a file that is there.
    disk.add_file("data/other.txt", b"other\n");
    fm.key(shift_f(2), &mut disk);
    clear_line(&mut fm, &mut disk);
    typed(&mut fm, &mut disk, "data/other.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("DIALOG=EXISTS") && disk.file("data/other.txt").unwrap() == b"other\n", "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    assert_eq!(disk.file("data/other.txt").unwrap(), b"my one\ntwo\n");
}

#[test]
fn the_editor_goes_where_a_file_was_left() {
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    for (path, text) in [("data/a.txt", &b"1\n2\n3\n4\n"[..]), ("data/b.txt", b"b\n")] { disk.add_file(path, text); }
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.writer = 1;
    fm.edit("data/a.txt", false, &mut disk);
    fm.keep(0, &mut own);
    for _ in 0..2 { fm.key(code(KEY_DOWN), &mut disk); }
    fm.key(f(10), &mut disk);
    fm.keep(100, &mut own);
    fm.edit("data/b.txt", false, &mut disk);
    fm.keep(200, &mut own);
    fm.key(f(10), &mut disk);
    fm.keep(300, &mut own);
    // One after the other: only the last one was open last.
    assert_eq!(String::from_utf8(own.2[places::NAME].clone()).unwrap(), "00000000\t1\t1\t0\tT\tdata/b.txt\n00000000\t0\t3\t0\tT\tdata/a.txt\n");
    fm.edit("data/a.txt", false, &mut disk);
    assert!(fm.keep(400, &mut own).shown);
    assert!(fm.status().contains("LINE=3 COL=1"), "{}", fm.status());
    // The other one from the list.
    fm.key(f(9), &mut disk);
    for _ in 0..5 { fm.key(code(KEY_DOWN), &mut disk); }
    fm.key(code(KEY_ENTER), &mut disk);
    fm.keep(500, &mut own);
    assert!(fm.status().contains("DIALOG=PLACES"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("BYTES=2 LINES=2 MODIFIED=0 DIALOG=NONE MENU=0 FILE=2/2"), "{}", fm.status());
}

#[test]
fn the_editor_keeps_what_a_save_writes_over() {
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    disk.dirs.push("data".into());
    disk.add_file("data/note.txt", b"one\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.writer = 1;
    fm.edit("data/note.txt", false, &mut disk);
    let mut settle = |fm: &mut Fm, disk: &mut Mem| { fm.watch(0, disk); while fm.keep(0, &mut own).again == Some(0) {} own.0.keys().filter(|name| name.ends_with(".was")).count() };
    assert_eq!(settle(&mut fm, &mut disk), 0);
    typed(&mut fm, &mut disk, "my ");
    fm.key(f(2), &mut disk);
    assert_eq!((disk.file("data/note.txt").unwrap(), settle(&mut fm, &mut disk)), (b"my one\n".to_vec(), 1));
    // From the menu, put back.
    fm.key(f(9), &mut disk);
    for _ in 0..7 { fm.key(code(KEY_DOWN), &mut disk); }
    fm.key(code(KEY_ENTER), &mut disk);
    settle(&mut fm, &mut disk);
    assert!(fm.status().contains("DIALOG=VERSIONS"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    settle(&mut fm, &mut disk);
    assert!(fm.status().contains("BYTES=4 LINES=2 MODIFIED=1 DIALOG=NONE"), "{}", fm.status());
}

#[test]
fn the_editors_settings_hold_for_the_next_file() {
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    disk.dirs.push("data".into());
    for (path, text) in [("data/a.txt", &b"one\n"[..]), ("data/b.txt", b"two\n")] { disk.add_file(path, text); }
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.writer = 1;
    fm.edit("data/a.txt", false, &mut disk);
    fm.keep(0, &mut own);
    // F9, Options, Settings: the width of a tab.
    fm.key(f(9), &mut disk);
    fm.key(code(KEY_LEFT), &mut disk);
    for _ in 0..3 { fm.key(code(KEY_DOWN), &mut disk); }
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(fm.status().contains("DIALOG=SETTINGS"), "{}", fm.status());
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ESC), &mut disk);
    fm.key(f(10), &mut disk);
    assert!(fm.editor.is_none());
    fm.keep(10, &mut own);
    assert!(String::from_utf8_lossy(&own.2[settings::NAME]).contains("tab = 8 "));
    // A key of the user's own goes before fm's editor's.
    let text = String::from_utf8(own.2[settings::NAME].clone()).unwrap() + "key Ctrl+S = save\n";
    own.2.insert(String::from(settings::NAME), text.into_bytes());
    fm.edit("data/b.txt", false, &mut disk);
    fm.keep(20, &mut own);
    assert!(screen_has(&draw(&mut fm, 100, 30), "TAB 8"));
    typed(&mut fm, &mut disk, "x");
    fm.key(ctrl('s'), &mut disk);
    assert_eq!(disk.file("data/b.txt").unwrap(), b"xtwo\n");
    // A macro (257-APP-0317): what its keys ask of the disk is done between them.
    for key in [ctrl('r'), chr('y'), f(2), code(KEY_DOWN), ctrl('r'), ctrl('u'), ctrl('e')] { fm.key(key, &mut disk); }
    assert!(fm.playing() && !fm.wants());
    while fm.playing() { assert_eq!(fm.play(&mut disk), Outcome::Redraw); }
    assert_eq!(disk.file("data/b.txt").unwrap(), b"xytwo\n");
}

// 257-APP-0320: Shift+F8 in fm's editor opens the file that a line names, on any volume.
#[test]
fn a_file_named_in_the_editor() {
    let mut disk = Mem::sample();
    disk.dirs.push("ram:out".into());
    disk.add_file("ram:out/list.txt", b"A:docs/old/notes.md\n../b.txt:2:3: here\nnone.txt:1\n");
    disk.add_file("ram:b.txt", b"one\ntwo\n");
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.load(0, "ram:out", Some("list.txt"), &mut disk);
    fm.key(f(4), &mut disk);
    fm.key(code(KEY_DOWN), &mut disk);
    fm.key(shift_f(8), &mut disk);
    let file = fm.editor.as_ref().unwrap().file();
    assert_eq!((file.path.as_str(), file.cursor), ("ram:b.txt", 6));
    // Back to the list, and a name of no file.
    fm.key(Key(event(KEY_PAGE_UP, 0, MOD_CTRL)), &mut disk);
    fm.key(code(KEY_DOWN), &mut disk);
    fm.key(shift_f(8), &mut disk);
    assert_eq!(fm.editor.as_ref().unwrap().file().path, "ram:out/list.txt");
    assert!(screen_has(&draw(&mut fm, 120, 30), "No file named in this line is there: not ram:out/none.txt either"));
}

// 257-APP-0321: the spelling in fm's editor, and the words kept for the next file.
#[test]
fn the_spelling_in_the_editor() {
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    disk.dirs.push("data".into());
    for (path, text) in [("data/a.txt", "teh qwrtz"), ("data/b.txt", "Qwrtz и ашибка")] { disk.add_file(path, text.as_bytes()); }
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.edit("data/a.txt", false, &mut disk);
    fm.keep(0, &mut own);
    fm.key(shift_f(1), &mut disk);
    assert!(fm.status().contains(" WORD=teh PLACE=1/"), "{}", fm.status());
    fm.key(code(KEY_ENTER), &mut disk);
    // F2 is the dialog's here: the word is kept.
    fm.key(f(2), &mut disk);
    fm.keep(10, &mut own);
    assert!(String::from_utf8_lossy(&own.2[settings::NAME]).contains("\nwords = qwrtz\n"));
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("data/a.txt").unwrap(), b"the qwrtz");
    fm.key(f(10), &mut disk);
    fm.edit("data/b.txt", false, &mut disk);
    fm.keep(20, &mut own);
    fm.key(shift_f(1), &mut disk);
    assert!(fm.status().contains("WORD=ашибка"), "{}", fm.status());
}

// 257-APP-0322: a file in another encoding is saved in it, and its earlier version is the bytes it had.
#[test]
fn a_file_in_another_encoding_in_the_editor() {
    let coder = charset::Charset::Koi8R.coder();
    let koi = |text: &str| -> Vec<u8> { text.chars().map(|ch| coder.bytes(ch).unwrap().0[0]).collect() };
    let (mut disk, mut own) = (Mem::sample(), Kept::default());
    disk.dirs.push("data".into());
    disk.add_file("data/a.txt", &koi("Туман над морем, маяк горит.\n"));
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    fm.writer = 1;
    fm.edit("data/a.txt", false, &mut disk);
    fm.watch(0, &mut disk);
    fm.keep(0, &mut own);
    assert!(fm.status().contains(" CHARSET=KOI8-R"), "{}", fm.status());
    fm.key(chr('Э'), &mut disk);
    fm.key(f(2), &mut disk);
    assert_eq!(disk.file("data/a.txt").unwrap(), koi("ЭТуман над морем, маяк горит.\n"));
    while fm.keep(100, &mut own).again == Some(0) {}
    let was = koi("Туман над морем, маяк горит.\n");
    assert!(own.0.iter().any(|(name, kept)| name.ends_with(".was") && kept.windows(was.len()).any(|part| part == was)), "the version has the file's bytes: {:?}", own.0.keys());
}

#[test]
fn a_closed_window_asks_before_fm_ends() {
    let mut disk = Mem::sample();
    let mut window = vec![0u8; 4096];
    let mut fm = Fm::new(&mut window, &mut disk);
    // Nothing goes on: it ends, a dialog open or not.
    assert_eq!((fm.closes(&mut disk), fm.waits()), (Outcome::Quit, false));
    fm.key(f(7), &mut disk);
    assert_eq!(fm.closes(&mut disk), Outcome::Quit);
    fm.key(code(KEY_ESC), &mut disk);
    // A copy goes on until the user says to stop it.
    ram_panel(&mut fm, &mut disk);
    fm.panels[0].arrange(Some("big.bin"));
    fm.key(f(5), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    fm.work(&mut disk);
    for _ in 0..2 { assert_eq!((fm.closes(&mut disk), fm.waits(), fm.busy_with()), (Outcome::Redraw, true, true)); }
    fm.key(code(KEY_ENTER), &mut disk); // Continue
    assert!(fm.busy() && !fm.waits());
    fm.closes(&mut disk);
    fm.key(code(KEY_LEFT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk); // Stop
    assert!(!fm.busy_with());
    // The editor asks about a changed text; an unchanged one is closed.
    fm.panels[0].arrange(Some("readme.txt"));
    fm.key(f(4), &mut disk);
    assert!(fm.busy_with());
    assert_eq!((fm.closes(&mut disk), fm.busy_with()), (Outcome::Quit, false));
    fm.key(code(KEY_TAB), &mut disk);
    fm.key(shift_f(4), &mut disk);
    typed(&mut fm, &mut disk, "new.txt");
    fm.key(code(KEY_ENTER), &mut disk);
    typed(&mut fm, &mut disk, "x");
    assert_eq!((fm.closes(&mut disk), fm.waits()), (Outcome::Redraw, true));
    assert!(fm.status().contains("DIALOG=UNSAVED"));
    fm.key(code(KEY_ESC), &mut disk);
    assert!(fm.busy_with() && !fm.waits());
    fm.closes(&mut disk);
    fm.key(code(KEY_RIGHT), &mut disk);
    fm.key(code(KEY_ENTER), &mut disk);
    assert!(!fm.busy_with());
}
