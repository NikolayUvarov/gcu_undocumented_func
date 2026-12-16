//! POCO C40 USB role observations and driver completion ordering (100005-KRN-0406).
#[path = "../init/src/usb_role.rs"]
mod usb_role;
use usb_role::{Action::*, Policy, Role::*, Sample, Supply::*};

const PC: Option<Sample> = Some(Sample { grounded: false, supply: External });
const OTG: Option<Sample> = Some(Sample { grounded: true, supply: Absent });
const BOOST: Option<Sample> = Some(Sample { grounded: true, supply: Sourcing });
const EMPTY: Option<Sample> = Some(Sample { grounded: false, supply: Absent });
const CONFLICT: Option<Sample> = Some(Sample { grounded: true, supply: External });
const OVERCURRENT: Option<Sample> = Some(Sample { grounded: true, supply: Fault });

fn steady(p: &mut Policy, t: u64, input: Option<Sample>) -> usb_role::Action {
    for dt in [0, 50, 100, 150, 199] { assert_eq!(p.sample(t + dt, input), Hold); }
    p.sample(t + 200, input)
}

#[test]
fn adapter_requires_fresh_contiguous_id_and_supply() {
    for interruption in [EMPTY, None, PC, CONFLICT] {
        let mut p = Policy::boot(Idle);
        for t in (0..200).step_by(25) { assert_eq!(p.sample(t, OTG), Hold); }
        assert_eq!(p.sample(200, interruption), Hold);
        assert_eq!(steady(&mut p, 201, OTG), Start(Host));
    }
    for gap in [0, 201, u64::MAX - 200] {
        let mut p = Policy::boot(Idle);
        for t in (0..=150).step_by(50) { assert_eq!(p.sample(t, OTG), Hold); }
        assert_eq!(steady(&mut p, gap, OTG), Start(Host));
    }
}

#[test]
fn ambiguous_input_does_not_select_a_role_or_repurpose_a_gadget() {
    for owner in [Idle, Gadget] {
        for sample in [None, CONFLICT] {
            assert_eq!(steady(&mut Policy::boot(owner), 0, sample), Hold);
        }
    }
    for owner in [Idle, Gadget] {
        for sample in [BOOST, OVERCURRENT] {
            let mut p = Policy::boot(owner);
            assert_eq!(p.sample(0, sample), CutPower);
            assert_eq!(p.power_cut(1, false), Quarantine);
            assert_eq!(steady(&mut p, 5, OTG), Hold);
        }
    }
}

#[test]
fn cable_to_adapter_and_back_requires_exit_reset_and_fresh_readings() {
    let mut p = Policy::boot(Gadget);
    assert_eq!(steady(&mut p, 0, PC), Hold);
    assert_eq!(steady(&mut p, 210, OTG), Stop(Gadget));
    assert_eq!(p.exited(Host, true), Hold);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(p.sample(420, OTG), Hold);
    assert_eq!(p.exited(Gadget, true), Reset);
    assert_eq!(steady(&mut p, 430, OTG), Hold);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 650, OTG), Start(Host));
    assert_eq!(p.started(Host, true, BOOST), Hold);
    assert_eq!(steady(&mut p, 875, BOOST), Hold);
    assert_eq!(p.sample(1076, PC), CutPower);
    assert_eq!(p.power_cut(1077, true), Stop(Host));
    assert_eq!(p.exited(Host, true), Reset);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 1080, PC), Start(Gadget));
    assert_eq!(p.started(Gadget, true, PC), Hold);
    assert_eq!(steady(&mut p, 1300, PC), Hold);
}

#[test]
fn host_disconnect_fault_or_lost_read_drops_power_without_debounce() {
    for sample in [None, EMPTY, PC, OTG, CONFLICT, OVERCURRENT, Some(Sample { grounded: false, supply: Sourcing })] {
        let mut p = Policy::boot(Host);
        assert_eq!(p.sample(10, sample), CutPower);
        assert_eq!(p.sample(11, BOOST), Hold);
        assert_eq!(p.power_cut(12, true), Stop(Host));
        assert_eq!(p.sample(211, PC), Hold);
        assert_eq!(p.sample(212, PC), End(Host));
        assert_eq!(steady(&mut p, 213, PC), Hold);
        assert_eq!(p.exited(Host, true), Reset);
        assert_eq!(p.reset(true), Hold);
        assert_eq!(steady(&mut p, 420, PC), Start(Gadget));
    }
}

#[test]
fn no_handoff_after_failed_stop_or_core_reset() {
    for stuck in [false, true] {
        let mut p = Policy::boot(Gadget);
        assert_eq!(steady(&mut p, 0, EMPTY), Stop(Gadget));
        assert_eq!(p.sample(400, OTG), End(Gadget));
        if stuck { assert_eq!(p.exited(Gadget, false), Quarantine); }
        else {
            assert_eq!(p.exited(Gadget, true), Reset);
            assert_eq!(p.reset(false), Quarantine);
        }
        assert_eq!(p.reset(true), Hold);
        assert_eq!(steady(&mut p, 600, OTG), Hold);
        assert_eq!(steady(&mut p, 810, PC), Hold);
    }
}

#[test]
fn never_replay_queued_start_after_adapter_removed() {
    let mut p = Policy::boot(Gadget);
    assert_eq!(steady(&mut p, 0, OTG), Stop(Gadget));
    assert_eq!(p.exited(Gadget, true), Reset);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 212, EMPTY), Hold);
    assert_eq!(steady(&mut p, 414, PC), Start(Gadget));
}

#[test]
fn failed_host_power_acknowledgement_needs_cleanup() {
    for (ok, status) in [(false, BOOST), (true, OTG), (true, CONFLICT), (true, None)] {
        let mut p = Policy::boot(Idle);
        assert_eq!(steady(&mut p, 0, OTG), Start(Host));
        assert_eq!(p.started(Host, ok, status), CutPower);
        assert_eq!(p.power_cut(201, true), Stop(Host));
        assert_eq!(p.exited(Host, true), Reset);
    }
}

#[test]
fn unexpected_exit_does_not_leave_a_live_source_or_grant_a_new_owner() {
    let mut p = Policy::boot(Host);
    assert_eq!(p.lost(Gadget), Hold);
    assert_eq!(p.lost(Host), CutPower);
    assert_eq!(p.power_cut(0, true), Stop(Host));
    assert_eq!(p.exited(Host, true), Reset);
    assert_eq!(steady(&mut p, 500, PC), Hold);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 710, PC), Start(Gadget));
    assert_eq!(p.started(Gadget, true, PC), Hold);
    assert_eq!(p.lost(Gadget), Reset);
    assert_eq!(steady(&mut p, 940, OTG), Hold);
}

#[test]
fn boost_can_only_start_on_a_stable_unpowered_adapter() {
    for supply in [Absent, External, Sourcing, Fault] {
        for grounded in [false, true] {
            let input = Some(Sample { grounded, supply });
            let mut p = Policy::boot(Idle);
            for t in (0..=400).step_by(10) {
                let action = p.sample(t, input);
                assert_eq!(action == Start(Host), input == OTG && t == 200);
                assert_eq!(action == Start(Gadget), input == PC && t == 200);
            }
        }
    }
}
