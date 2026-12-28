//! Host tests of vfs_server's zones (vfs_server/src/zone.rs) and the in-place write of a boot record (351-UPD-0008):
//! what each badge may change below the boot root, the updater's slots and records, and that a record write changes
//! its one sector and nothing else on the volume.
#![allow(dead_code)]
extern crate alloc;
#[path = "../vfs_server/src/fat.rs"]
mod fat;
#[path = "../vfs_server/src/zone.rs"]
mod zone;

// The badges zone.rs reads from libmind (checked against libmind/src/fs.rs below).
mod mind {
    pub mod fs {
        pub const BADGE_USER: u16 = 1;
        pub const BADGE_KEYSTORE: u16 = 2;
        pub const BADGE_NETPOLICY: u16 = 3;
        pub const BADGE_UPDATE: u16 = 4;
        pub const BADGE_READER: u16 = 5;
        pub const BADGE_EFFECTOR: u16 = 6;
        pub const BADGE_EFFECTOR_GW: u16 = 7;
        pub const BADGE_OWNERS: u16 = 8;
        pub const BADGE_TIMED: u16 = 9;
    }
}

use fat::{Error, Sectors, Volume, SECTOR};
use mind::fs::{BADGE_EFFECTOR, BADGE_EFFECTOR_GW, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_OWNERS, BADGE_READER, BADGE_TIMED, BADGE_UPDATE, BADGE_USER};
use zone::{Zone, RECORD};

const STAMP: u32 = ((2026 - 1980) << 9 | 10 << 5 | 9) << 16 | (12 << 11 | 34 << 5 | 28);
const APP: u16 = 0;

struct Image { data: Vec<u8> }
impl Sectors for Image {
    fn read(&mut self, lba: u32, out: &mut [u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        match self.data.get(at..at + SECTOR) { Some(s) => { out.copy_from_slice(s); true } None => false }
    }
    fn write(&mut self, lba: u32, data: &[u8; SECTOR]) -> bool {
        let at = lba as usize * SECTOR;
        match self.data.get_mut(at..at + SECTOR) { Some(s) => { s.copy_from_slice(data); true } None => false }
    }
    fn flush(&mut self) -> bool { true }
    fn sectors(&self) -> u64 { (self.data.len() / SECTOR) as u64 }
    fn writable(&self) -> bool { true }
}

// The zone of `path` from the boot root a client with `badge` gets (the user's badge: the writable boot root).
fn zone(path: &str, badge: u16, inactive: Option<&str>) -> Zone {
    let root = Zone::root("", badge == BADGE_USER);
    path.split('/').fold(root, |zone, name| zone.below(name, badge, inactive))
}

#[test]
fn the_badges_are_libminds() {
    let source = include_str!("../libmind/src/fs.rs");
    for (name, value) in [("BADGE_USER", BADGE_USER), ("BADGE_KEYSTORE", BADGE_KEYSTORE), ("BADGE_NETPOLICY", BADGE_NETPOLICY), ("BADGE_UPDATE", BADGE_UPDATE), ("BADGE_READER", BADGE_READER),
                          ("BADGE_EFFECTOR", BADGE_EFFECTOR), ("BADGE_EFFECTOR_GW", BADGE_EFFECTOR_GW), ("BADGE_OWNERS", BADGE_OWNERS), ("BADGE_TIMED", BADGE_TIMED)] {
        assert!(source.contains(&format!("pub const {}: u16 = {};", name, value)), "{} is not {} in libmind", name, value);
    }
}

// 750-KRN-0119: the Effector agent's two private directories, each its own badge's alone.
#[test]
fn each_effector_service_writes_its_own_private_directory_alone() {
    assert_eq!(zone("system/effector", BADGE_EFFECTOR, None), Zone::Writable);
    assert_eq!(zone("system/effector_gw", BADGE_EFFECTOR_GW, None), Zone::Writable);
    for (path, badge) in [("system/effector", BADGE_EFFECTOR_GW), ("system/effector_gw", BADGE_EFFECTOR), ("system/keystore", BADGE_EFFECTOR),
                          ("system/effector", BADGE_USER), ("system/effector", BADGE_READER)] {
        assert_eq!(zone(path, badge, None), Zone::Hidden, "{path} for badge {badge}");
    }
    // The rest of the boot volume is only read, data/ included.
    assert_eq!(zone("data/effector", BADGE_EFFECTOR, None), Zone::ReadOnly);
}

#[test]
fn ram_system_restricts_user_and_service_paths() {
    let root = |badge| Zone::root("ram", badge == BADGE_USER);
    for badge in [BADGE_USER, BADGE_READER, APP, BADGE_EFFECTOR, BADGE_EFFECTOR_GW] {
        let system = root(badge).below("SyStEm", badge, None);
        for (dir, owner) in [("Effector", BADGE_EFFECTOR), ("EFFECTOR_GW", BADGE_EFFECTOR_GW)] {
            let want = if badge == owner { Zone::Writable } else { Zone::Hidden };
            assert_eq!(system.visible(dir, badge), badge == owner);
            assert_eq!(system.below(dir, badge, None), want);
            assert_eq!(system.below(dir, badge, None).below("machine", badge, None), want);
        }
        assert_eq!(system.below("unknown", badge, None), Zone::Hidden);
        assert!(!system.visible("unknown", badge));
        let ordinary = if badge == BADGE_USER { Zone::Writable } else { Zone::ReadOnly };
        assert_eq!(root(badge).below("link", badge, None).below("system", badge, None), ordinary);
    }
}

#[test]
fn ram_scopes_preserve_the_boundary_and_never_amplify_access() {
    let scoped = 0x9000;
    for writable in [false, true] {
        let root = Zone::root("ram", true).scope(writable);
        let system = root.below("system", scoped, None);
        assert_eq!(system, Zone::RamSystem);
        assert_eq!(system.scope(true).below("effector", scoped, None), Zone::Hidden);
        assert!(!system.scope(false).visible("effector_gw", scoped));
        assert_eq!(root.below("file", scoped, None), if writable { Zone::Writable } else { Zone::ReadOnly });
        assert_eq!(Zone::root("ram", false).scope(writable).below("file", scoped, None), Zone::ReadOnly);
    }
    assert_eq!(Zone::root("", true).scope(true), Zone::BootReadOnly);
    assert_eq!(Zone::root("models", true), Zone::ReadOnly);
    assert_eq!(Zone::root("log", true), Zone::Writable);
    assert_eq!(Zone::root("apps", true).scope(true), Zone::Writable);
    assert_eq!(Zone::root("apps", false), Zone::ReadOnly);
    assert!(Zone::System.visible("keystore", BADGE_USER));
}

// 111-KRN-0206: the network time's floor, in system/timed, which its badge alone opens; no other badge, the user's
// included, can move the floor and so refuse every correct time.
#[test]
fn only_the_time_services_badge_opens_its_floor() {
    for path in ["system/timed", "system/timed/floor"] { assert_eq!(zone(path, BADGE_TIMED, None), Zone::Writable, "{path}"); }
    for badge in [APP, BADGE_USER, BADGE_READER, BADGE_UPDATE, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_OWNERS, BADGE_EFFECTOR] {
        assert_eq!(zone("system/timed/floor", badge, None), Zone::Hidden, "badge {badge}");
    }
    for path in ["system/keystore", "system/netpolicy", "system/own"] { assert_eq!(zone(path, BADGE_TIMED, None), Zone::Hidden, "{path}"); }
    for path in ["data", "data/x", "kernel.elf"] { assert_eq!(zone(path, BADGE_TIMED, None), Zone::ReadOnly, "{path}"); }
}

// 351-UPD-0027: the key file the updater trusts, in system/updater, which its badge alone opens, whether or not it
// booted from a slot; no other badge, the user's included, can put an older key file back and so bring revoked keys back.
#[test]
fn only_the_updaters_badge_opens_its_key_file() {
    for inactive in [None, Some("B")] {
        for path in ["system/updater", "system/updater/keys", "system/updater/keys.new"] { assert_eq!(zone(path, BADGE_UPDATE, inactive), Zone::Writable, "{path}"); }
    }
    for badge in [APP, BADGE_USER, BADGE_READER, BADGE_TIMED, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_OWNERS, BADGE_EFFECTOR, BADGE_EFFECTOR_GW] {
        assert_eq!(zone("system/updater/keys", badge, Some("B")), Zone::Hidden, "badge {badge}");
    }
    for path in ["system/timed", "system/keystore", "system/own"] { assert_eq!(zone(path, BADGE_UPDATE, Some("B")), Zone::Hidden, "{path}"); }
}

// 000-KRN-0170: the programs' own directories under system/own/: the loader's badge alone opens them, to scope each into
// its program; every other badge, the user's and the programs' included, finds them hidden.
#[test]
fn only_the_loaders_badge_opens_the_programs_own_directories() {
    for path in ["system/own", "system/own/check", "system/own/check/runs.txt"] {
        assert_eq!(zone(path, BADGE_OWNERS, None), Zone::Writable, "{path}");
    }
    for badge in [APP, BADGE_USER, BADGE_READER, BADGE_UPDATE, BADGE_KEYSTORE, BADGE_EFFECTOR, BADGE_EFFECTOR_GW, 0x100] {
        for path in ["system/own", "system/own/check", "system/own/check/runs.txt"] {
            assert_eq!(zone(path, badge, Some("B")), Zone::Hidden, "{path} for badge {badge}");
        }
    }
    // The loader's badge reaches nothing else of system/ and writes nowhere else.
    for path in ["system/keystore", "system/effector"] { assert_eq!(zone(path, BADGE_OWNERS, None), Zone::Hidden, "{path}"); }
    for path in ["data", "data/x", "kernel.elf"] { assert_eq!(zone(path, BADGE_OWNERS, None), Zone::ReadOnly, "{path}"); }
}

#[test]
fn the_updater_fills_the_slot_that_did_not_boot_and_writes_records() {
    let b = Some("B");
    assert_eq!(zone("MIND", BADGE_UPDATE, b), Zone::Slots);
    assert_eq!(zone("MIND/B", BADGE_UPDATE, b), Zone::Writable);
    assert_eq!(zone("mind/b/kernel.elf", BADGE_UPDATE, b), Zone::Writable);
    assert_eq!(zone("MIND/B/deeper/x", BADGE_UPDATE, b), Zone::Writable);
    assert_eq!(zone("MIND/BOOT0", BADGE_UPDATE, b), Zone::Record);
    assert_eq!(zone("MIND/boot1", BADGE_UPDATE, b), Zone::Record);
    // The running slot, anything else in MIND, the bootloader, the root's files and data/ stay read-only.
    for path in ["MIND/A", "MIND/A/kernel.elf", "MIND/BOOT2", "MIND/C", "MIND/BOOT0/x", "MIND/FLOOR", "EFI/BOOT/BOOTX64.EFI", "kernel.elf", "data", "data/x"] {
        assert_eq!(zone(path, BADGE_UPDATE, b), Zone::ReadOnly, "{}", path);
    }
    // Private directories stay hidden from it.
    assert_eq!(zone("system/keystore", BADGE_UPDATE, b), Zone::Hidden);
    // Booted from slot B, the zone is slot A.
    assert_eq!(zone("MIND/A/kernel.elf", BADGE_UPDATE, Some("A")), Zone::Writable);
    assert_eq!(zone("MIND/B/kernel.elf", BADGE_UPDATE, Some("A")), Zone::ReadOnly);
    // Booted from the root, there is no zone.
    for path in ["MIND", "MIND/A", "MIND/B", "MIND/BOOT0"] {
        assert_eq!(zone(path, BADGE_UPDATE, None), Zone::ReadOnly, "{}", path);
    }
}

#[test]
fn other_badges_see_the_slots_read_only() {
    for badge in [APP, BADGE_USER, BADGE_KEYSTORE, BADGE_NETPOLICY, BADGE_READER, 0x100] {
        for path in ["MIND", "MIND/B", "MIND/B/kernel.elf", "MIND/BOOT0"] {
            assert_eq!(zone(path, badge, Some("B")), Zone::ReadOnly, "{} {}", badge, path);
        }
    }
    // What was there before: the user writes data/, a service its own private directory only.
    assert_eq!(zone("data/notes", BADGE_USER, Some("B")), Zone::Writable);
    assert_eq!(zone("data", APP, Some("B")), Zone::ReadOnly);
    // A reader (init's badge for services' and programs' clients) sees what an unbadged client sees.
    for path in ["data", "EFI/BOOT", "kernel.elf"] { assert_eq!(zone(path, BADGE_READER, Some("B")), Zone::ReadOnly, "{}", path); }
    for path in ["system/keystore", "system/netpolicy"] { assert_eq!(zone(path, BADGE_READER, None), Zone::Hidden, "{}", path); }
    assert_eq!(zone("system/keystore/x", BADGE_KEYSTORE, None), Zone::Writable);
    assert_eq!(zone("system/netpolicy", BADGE_KEYSTORE, None), Zone::Hidden);
    assert_eq!(zone("system/netpolicy", BADGE_NETPOLICY, None), Zone::Writable);
}

#[test]
fn a_record_is_written_in_its_one_sector() {
    let mut image = Image { data: vec![0u8; 8 << 20] };
    fat::format(&mut image, "MIND", STAMP).unwrap();
    let mut v = Volume::mount(image).ok().unwrap();
    let root = v.root();
    let mind = v.create(&root, "MIND", true, STAMP).unwrap();
    let mut record = v.create(&mind, "BOOT0", false, STAMP).unwrap();
    v.write(&mut record, 0, &[0u8; RECORD as usize], STAMP).unwrap();
    v.flush().unwrap();
    let before = v.disk.data.clone();
    let node = v.find(&mind, "BOOT0").unwrap().node;
    let new = [0x5Au8; RECORD as usize];
    v.overwrite(&node, 0, &new).unwrap();
    v.flush().unwrap();
    // One sector differs: the record's; the directory entry, the FAT and its clean flag are as they were.
    let changed: Vec<usize> = (0..before.len() / SECTOR).filter(|&s| before[s * SECTOR..][..SECTOR] != v.disk.data[s * SECTOR..][..SECTOR]).collect();
    assert_eq!(changed.len(), 1, "{:?}", changed);
    assert_eq!(v.disk.data[changed[0] * SECTOR..][..SECTOR], new);
    let after = v.find(&mind, "BOOT0").unwrap().node;
    assert_eq!((after.size, after.modified, after.cluster), (node.size, node.modified, node.cluster));
    let mut back = [0u8; RECORD as usize];
    assert_eq!(v.read(&after, 0, &mut back), Ok(RECORD as usize));
    assert_eq!(back, new);
    // Never past its end, never a directory.
    assert_eq!(v.overwrite(&node, 1, &new), Err(Error::Invalid));
    assert_eq!(v.overwrite(&node, 0, &[0u8; RECORD as usize + 1]), Err(Error::Invalid));
    assert_eq!(v.overwrite(&mind, 0, &new), Err(Error::IsDirectory));
}
