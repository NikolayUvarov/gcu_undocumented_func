// The SSH service's bounds on sessions (265-NET-0111, MC-5.1): a fifth of one client's and a ninth in all are refused.
#[path = "../ssh_service/src/admit.rs"]
mod admit;
use admit::{admit, Refused, IN_ALL, PER_CLIENT};

#[test]
fn a_fifth_session_of_one_client_is_refused() {
    let held = [7u64; PER_CLIENT];
    assert_eq!(admit(held.iter().copied(), 7), Err(Refused::Client));
    // Another client still takes one.
    assert_eq!(admit(held.iter().copied(), 8), Ok(()));
    assert_eq!(admit(held[..PER_CLIENT - 1].iter().copied(), 7), Ok(()));
}

#[test]
fn a_ninth_session_in_all_is_refused() {
    let held: Vec<u64> = (0..IN_ALL as u64).map(|i| 100 + i / 2).collect();
    assert_eq!(admit(held.iter().copied(), 1), Err(Refused::All));
    assert_eq!(admit(held[..IN_ALL - 1].iter().copied(), 1), Ok(()));
    // A client at its own bound is told so before the service's.
    let full: Vec<u64> = (0..IN_ALL as u64).map(|i| if i < PER_CLIENT as u64 { 5 } else { 9 + i }).collect();
    assert_eq!(admit(full.iter().copied(), 5), Err(Refused::Client));
}
