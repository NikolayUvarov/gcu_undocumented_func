//! What link answers when data/link/ fails a request (100004-LNK-0053), against a stand-in volume: a missing name and a
//! missing data/link/ are NOT_FOUND, a change to a volume that cannot be written is READ_ONLY (the protocol's additions
//! of 2026-11-29) with the reason in the log, a name the volume does not allow stays DENIED, and a failing disk IO.
#[path = "../link/src/refusal.rs"] mod refusal;
use refusal::*;
use std::collections::BTreeMap;

const GET_OPEN: u8 = 13;
const LIST: u8 = 16;
const STAT: u8 = 17;
const LIST_DIR: u8 = 23;

/// A volume as link meets it: data/link/ there or not (init grants no client without it), writable or not, failing or
/// not, and its files.
struct Volume { place: bool, writable: bool, failing: bool, files: BTreeMap<String, usize> }

/// A name the stand-in volume does not allow, as FAT refuses one.
const BAD: &str = "a*b";

impl Volume {
    fn new(place: bool, writable: bool) -> Self { Volume { place, writable, failing: false, files: BTreeMap::new() } }

    /// Request `kind` on `name`, as link's Store answers it: the client first, then the volume's own answer.
    fn ask(&mut self, kind: u8, name: &str) -> (Result<(), u8>, Option<&'static str>) {
        let fault = if !self.place { Some(Fault::NoPlace) }
            else if self.failing { Some(Fault::Failed) }
            else if name == BAD { Some(Fault::Denied) }
            else if changes(kind) && !self.writable { Some(Fault::ReadOnly) }
            else if matches!(kind, GET_OPEN | STAT | DELETE) && !self.files.contains_key(name) { Some(Fault::NotFound) }
            else if kind == MKDIR && self.files.contains_key(name) { Some(Fault::Exists) }
            else { None };
        match fault {
            Some(f) => (Err(code(f, kind)), why(f, kind)),
            None => { if kind == PUT_OPEN { self.files.insert(name.into(), 0); } (Ok(()), None) }
        }
    }
}

#[test]
fn a_missing_name_and_a_missing_directory_are_not_found() {
    let mut v = Volume::new(true, true);
    assert_eq!(v.ask(GET_OPEN, "absent.bin"), (Err(NOT_FOUND), None));
    assert_eq!(v.ask(STAT, "absent.bin"), (Err(NOT_FOUND), None));
    assert_eq!(v.ask(DELETE, "absent.bin"), (Err(NOT_FOUND), None));
    // No data/link/ (a read-only card, 100004-MOB-0004): nothing is there to read, so reads find nothing.
    let mut none = Volume::new(false, false);
    for kind in [GET_OPEN, STAT, LIST, LIST_DIR] { assert_eq!(none.ask(kind, "x.bin"), (Err(NOT_FOUND), None), "kind {kind}"); }
}

#[test]
fn a_volume_that_cannot_be_written_refuses_changes_and_says_why() {
    // data/link/ on a read-only volume.
    let mut ro = Volume::new(true, false);
    for kind in [PUT_OPEN, MKDIR, DELETE, MOVE, RMDIR] {
        assert_eq!(ro.ask(kind, "x.bin"), (Err(READ_ONLY), Some("THE VOLUME IS READ-ONLY")), "kind {kind}");
    }
    assert_eq!(ro.ask(GET_OPEN, "x.bin"), (Err(NOT_FOUND), None), "a read is answered as ever");
    // No data/link/, which the volume could not make.
    let mut none = Volume::new(false, false);
    for kind in [PUT_OPEN, PUT_DATA, PUT_CLOSE, MKDIR, DELETE, MOVE, RMDIR] {
        let (r, said) = none.ask(kind, "x.bin");
        assert_eq!(r, Err(READ_ONLY), "kind {kind}");
        assert!(said.is_some_and(|s| s.contains("READ-ONLY VOLUME")), "kind {kind}: {said:?}");
    }
}

#[test]
fn a_writable_volume_and_a_failing_disk_as_before() {
    let mut v = Volume::new(true, true);
    assert_eq!(v.ask(PUT_OPEN, "a.bin"), (Ok(()), None));
    assert_eq!(v.ask(STAT, "a.bin"), (Ok(()), None));
    assert_eq!(v.ask(MKDIR, "a.bin"), (Err(EXISTS), None));
    // A name the volume does not allow is no read-only volume: DENIED, as before.
    assert_eq!(v.ask(PUT_OPEN, BAD), (Err(DENIED), None));
    v.failing = true;
    assert_eq!(v.ask(GET_OPEN, "a.bin"), (Err(IO), None), "a disk that fails is IO, not a missing name");
    assert_eq!(v.ask(PUT_OPEN, "b.bin"), (Err(IO), None));
    // The codes stay the protocol's (docs/link/protocol.md, section 6).
    assert_eq!((code(Fault::NotEmpty, RMDIR), code(Fault::Denied, GET_OPEN)), (NOT_EMPTY, DENIED));
    assert!(changes(PUT_OPEN) && changes(MOVE) && !changes(GET_OPEN) && !changes(LIST_DIR) && !changes(STAT));
}
