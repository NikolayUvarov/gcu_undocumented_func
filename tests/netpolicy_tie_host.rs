//! Who a grant is tied to when a restarted network stack is told it again (500-NET-0145): `netpolicy`'s rule, and the
//! stack's word on the task a package helper's grant was taken by.
#[path = "../netpolicy/src/tie.rs"]
mod tie;
use tie::{tie, Tie};

const HELPER: &str = "ladybird/requestserver";
fn living(pids: &'static [u64]) -> impl Fn(u64) -> bool { move |pid| pids.contains(&pid) }

#[test]
fn a_helpers_grant_goes_back_to_the_task_that_took_it() {
    assert_eq!(tie(HELPER, 0, 41, living(&[41, 42])), Tie::Task(41));
    // Its launcher's word does not make it another's.
    assert_eq!(tie(HELPER, 42, 41, living(&[41, 42])), Tie::Task(41));
}

#[test]
fn a_helpers_grant_ends_with_the_task_that_took_it() {
    assert_eq!(tie(HELPER, 0, 41, living(&[42])), Tie::Over);
}

#[test]
fn a_helpers_grant_that_no_task_took_waits_for_the_name() {
    assert_eq!(tie(HELPER, 0, 0, living(&[41, 42])), Tie::Helper);
}

#[test]
fn a_programs_grant_is_its_tasks_and_a_boot_services_nobodys() {
    assert_eq!(tie("www", 7, 7, living(&[7])), Tie::Task(7));
    assert_eq!(tie("www", 7, 0, living(&[7])), Tie::Task(7));
    assert_eq!(tie("www", 7, 7, living(&[8])), Tie::Over);
    assert_eq!(tie("effector", 0, 0, living(&[])), Tie::Open);
}
