// 000-KRN-0217: which services a start after an unfinished run leaves out, and when they start again (init/src/safe.rs).
#[path = "../init/src/safe.rs"]
mod safe;

use safe::*;

const A: u8 = 1;
const B: u8 = 2;
const RADIO: u16 = 1 << 0;
const SOUND: u16 = 1 << 2;
// Past the eight bits of version 2 (205-KRN-0400).
const HIGH: u16 = 1 << 9;
const HIGH_RADIO: u16 = 1 << 12;

fn kept(slot: u8, starting: u16, suspected: u16) -> Option<Read> { Some(Read::Kept(Mark { slot, starting, suspected })) }

#[test]
fn a_run_that_ended_as_asked_leaves_nothing_out() {
    assert_eq!(decide(None, A, false), Decision { left_out: 0, named: 0, suspected: 0, why: Why::Ended });
    assert_eq!(decide(None, A, true).left_out, 0);
}

#[test]
fn a_cut_power_after_every_start_settled_is_a_normal_start() {
    // The DEXP, 2026-11-08: every service started, the network worked, the power cut before a minute past READY.
    assert_eq!(decide(kept(A, 0, 0), A, false), Decision { left_out: 0, named: 0, suspected: 0, why: Why::Nothing });
    assert_eq!(decide(kept(A, 0, RADIO), A, true).left_out, 0);
}

#[test]
fn a_run_cut_while_a_radio_started_suspects_it_and_a_second_leaves_it_out() {
    let once = decide(kept(A, RADIO | SOUND, 0), A, false);
    assert_eq!(once, Decision { left_out: 0, named: RADIO | SOUND, suspected: RADIO | SOUND, why: Why::Once });
    // The next run keeps the suspicion in its mark; cut again while only the radio was starting.
    let twice = decide(kept(A, RADIO, once.suspected), A, false);
    assert_eq!(twice, Decision { left_out: RADIO, named: RADIO, suspected: RADIO, why: Why::Twice });
    // A service starting for the first time is only suspected beside one left out.
    let mixed = decide(kept(A, RADIO | SOUND, RADIO), A, false);
    assert_eq!(mixed, Decision { left_out: RADIO, named: RADIO, suspected: RADIO | SOUND, why: Why::Twice });
}

#[test]
fn the_watchdogs_evidence_leaves_out_what_was_starting_at_once() {
    assert_eq!(decide(kept(B, RADIO | SOUND, 0), B, true), Decision { left_out: RADIO | SOUND, named: RADIO | SOUND, suspected: RADIO | SOUND, why: Why::Evidence });
}

#[test]
fn another_slots_run_leaves_nothing_out() {
    // A trial of slot B cut while its radio started, then slot A: A's radio is not B's to suspect (801 S3, S5).
    assert_eq!(decide(kept(B, RADIO, RADIO), A, true), Decision { left_out: 0, named: 0, suspected: 0, why: Why::OtherSlot(B) });
    assert_eq!(decide(kept(A, RADIO, RADIO), B, false).why, Why::OtherSlot(A));
}

#[test]
fn a_mark_of_another_version_or_damaged_is_read_as_unknown() {
    assert_eq!(Mark::read(&[1]), Read::Version(1));
    assert_eq!(Mark::read(&[VERSION, A]), Read::Damaged);
    assert_eq!(Mark::read(&[]), Read::Damaged);
    assert_eq!(decide(Some(Mark::read(&[1])), A, true), Decision { left_out: 0, named: 0, suspected: 0, why: Why::Unknown });
    let mark = Mark { slot: B, starting: RADIO, suspected: SOUND };
    assert_eq!(Mark::read(&mark.bytes()), Read::Kept(mark));
    assert_eq!(mark.bytes(), [3, B, 1, 0, 4, 0]);
}

#[test]
fn a_version_2_mark_names_no_service_and_leaves_nothing_out() {
    // Version 2 held two masks of eight bits: read as unknown for that one boot, never as version 3's (MC-12.4).
    let old = Mark::read(&[2, A, 0xFF, 0xFF]);
    assert_eq!(old, Read::Version(2));
    for evidence in [false, true] { assert_eq!(decide(Some(old), A, evidence), Decision { left_out: 0, named: 0, suspected: 0, why: Why::Unknown }); }
    // A version 3 mark cut short to version 2's length is damaged, not read in part.
    assert_eq!(Mark::read(&[VERSION, A, 0xFF, 0xFF]), Read::Damaged);
}

#[test]
fn the_bits_past_the_eighth_are_kept_left_out_and_returned_the_radios_first() {
    let mark = Mark { slot: A, starting: HIGH | HIGH_RADIO, suspected: 1 << 15 };
    assert_eq!(Mark::read(&mark.bytes()), Read::Kept(mark));
    let frozen = decide(Some(Mark::read(&mark.bytes())), A, true);
    assert_eq!(frozen, Decision { left_out: HIGH | HIGH_RADIO, named: HIGH | HIGH_RADIO, suspected: HIGH | HIGH_RADIO, why: Why::Evidence });
    let once = decide(kept(A, HIGH | RADIO, 0), A, false);
    assert_eq!((once.left_out, once.suspected, once.why), (0, HIGH | RADIO, Why::Once));
    assert_eq!(decide(kept(A, HIGH, once.suspected), A, false).left_out, HIGH);
    // The radio returns first although its bit is the higher, then the other.
    let (radios, ready, now) = (RADIO | HIGH_RADIO, Some(10_000), 10_000 + RETURN_MS);
    assert_eq!(next_return(frozen.left_out, radios, false, ready, now), Some(12));
    assert_eq!(next_return(frozen.left_out & !bit(12), radios, false, ready, now), Some(9));
    assert_eq!(next_return(0, radios, false, ready, now), None);
}

#[test]
fn a_start_settles_once_it_and_the_boot_ran_long_enough() {
    assert!(!settled(1_000, None, 1_000_000));
    assert!(!settled(1_000, Some(10_000), 10_000 + SETTLE_MS - 1));
    assert!(settled(1_000, Some(10_000), 10_000 + SETTLE_MS));
    assert!(!settled(200_000, Some(10_000), 200_000 + SETTLE_MS - 1));
    assert!(settled(200_000, Some(10_000), 200_000 + SETTLE_MS));
}

#[test]
fn the_left_out_come_back_one_at_a_time_radios_first() {
    assert_eq!((bit(0), bit(2), bit(9), bit(15), bit(16)), (RADIO, SOUND, HIGH, 1 << 15, 0));
    let radios = RADIO | 1 << 4 | 1 << 5;
    let ready = Some(10_000);
    assert_eq!(next_return(SOUND | 1 << 4, radios, false, ready, 10_000 + RETURN_MS - 1), None);
    assert_eq!(next_return(SOUND | 1 << 4, radios, false, ready, 10_000 + RETURN_MS), Some(4));
    assert_eq!(next_return(SOUND | 1 << 4, radios, true, ready, 10_000 + RETURN_MS), None);
    assert_eq!(next_return(SOUND, radios, false, ready, 10_000 + RETURN_MS), Some(2));
    assert_eq!(next_return(0, radios, false, ready, 10_000 + RETURN_MS), None);
    assert_eq!(next_return(SOUND, radios, false, None, 10_000 + RETURN_MS), None);
}
