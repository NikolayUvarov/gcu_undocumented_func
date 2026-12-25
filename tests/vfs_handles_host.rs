//! Host tests of vfs_server's table of open handles (vfs_server/src/handles.rs, 000-KRN-0451): a closed handle's number
//! names nothing, whoever closed it, also when its slot holds another file.
extern crate alloc;
#[path = "../vfs_server/src/handles.rs"]
mod handles;
use handles::Handles;

#[test]
fn a_closed_number_names_nothing_when_its_slot_is_given_again() {
    let mut table = Handles::new(96);
    let old = table.add("old").unwrap();
    table.close_all(|name| *name == "old"); // the file was removed: the client was not told
    let next = table.add("next").unwrap();
    assert_eq!(old & 0xFF, next & 0xFF, "the lowest free slot is given");
    assert_ne!(old, next);
    assert_eq!((table.get(old), table.get(next)), (None, Some(&"next")));
    table.close(old); // the old client's drop
    assert_eq!(table.get(next), Some(&"next"));
    table.close(next);
    assert_eq!(table.get(next), None);
}

#[test]
fn numbers_no_handle_has_are_refused() {
    let mut table = Handles::new(2);
    let id = table.add(1).unwrap();
    for other in [0, 1, id + 1, id | 0xFF, id + 0x100, u32::MAX] { assert_eq!(table.get(other), None, "{other:#x}"); table.close(other); }
    assert_eq!(table.get(id), Some(&1));
}

#[test]
fn a_full_table_gives_nothing_until_one_is_closed() {
    let mut table = Handles::new(3);
    let ids: Vec<u32> = (0..3).map(|i| table.add(i).unwrap()).collect();
    assert!(table.full() && table.add(9).is_none());
    table.close(ids[1]);
    assert!(!table.full());
    let id = table.add(9).unwrap();
    assert_eq!((table.get(ids[0]), table.get(ids[1]), table.get(id), table.get(ids[2])), (Some(&0), None, Some(&9), Some(&2)));
    for held in table.iter_mut() { *held += 10; }
    assert_eq!(table.get(id), Some(&19));
}

#[test]
fn a_slots_count_goes_round_after_its_last_use() {
    let mut table = Handles::new(1);
    let first = table.add(()).unwrap();
    table.close(first);
    for _ in 1..1 << 24 { let id = table.add(()).unwrap(); assert_ne!(id, first); table.close(id); }
    assert_eq!(table.add(()), Some(first));
}
