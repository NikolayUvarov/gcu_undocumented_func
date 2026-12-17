//! POCO C40 USB role observations and driver completion ordering (100005-KRN-0406).
#[path = "../init/src/usb_role.rs"]
mod usb_role;
use usb_role::{Action::*, Cut, Fault as Block, Policy, Role::*, Sample, Supply::*};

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
            assert_eq!(p.sample(0, sample), CutPower(if sample == BOOST { Cut::UnexpectedSource } else { Cut::SupplyFault }));
            assert_eq!(p.power_cut(1, false), Quarantine(Block::PowerOff));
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
    assert_eq!(p.started(851, Host, true, BOOST), Hold);
    assert_eq!(steady(&mut p, 875, BOOST), Hold);
    assert_eq!(p.sample(1076, PC), CutPower(Cut::IdReleased));
    assert_eq!(p.power_cut(1077, true), Stop(Host));
    assert_eq!(p.exited(Host, true), Reset);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 1080, PC), Start(Gadget));
    assert_eq!(p.started(1290, Gadget, true, PC), Hold);
    assert_eq!(steady(&mut p, 1300, PC), Hold);
}

#[test]
fn host_disconnect_fault_or_lost_read_drops_power_without_debounce() {
    for (sample, reason) in [
        (None, Cut::ReadFailed), (EMPTY, Cut::IdReleased), (PC, Cut::IdReleased),
        (OTG, Cut::BoostLost), (CONFLICT, Cut::ExternalPower), (OVERCURRENT, Cut::SupplyFault),
        (Some(Sample { grounded: false, supply: Sourcing }), Cut::IdReleased),
    ] {
        let mut p = Policy::boot(Host);
        assert_eq!(p.sample(10, sample), CutPower(reason));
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
        if stuck { assert_eq!(p.exited(Gadget, false), Quarantine(Block::ExitFailed)); }
        else {
            assert_eq!(p.exited(Gadget, true), Reset);
            assert_eq!(p.reset(false), Quarantine(Block::ResetFailed));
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
    for (ok, status, reason) in [
        (false, BOOST, Cut::StartFailed), (true, OTG, Cut::BoostLost),
        (true, CONFLICT, Cut::ExternalPower), (true, None, Cut::ReadFailed),
    ] {
        let mut p = Policy::boot(Idle);
        assert_eq!(steady(&mut p, 0, OTG), Start(Host));
        assert_eq!(p.started(200, Host, ok, status), CutPower(reason));
        if !ok {
            assert_eq!(p.power_cut(201, true), Quarantine(Block::StartFailed));
            assert_eq!(p.retry(), CutPower(Cut::Recovery));
        }
        assert_eq!(p.power_cut(202, true), Stop(Host));
        assert_eq!(p.exited(Host, true), Reset);
    }
}

#[test]
fn unexpected_exit_does_not_leave_a_live_source_or_grant_a_new_owner() {
    let mut p = Policy::boot(Host);
    assert_eq!(p.lost(Gadget), Hold);
    assert_eq!(p.lost(Host), CutPower(Cut::HostLost));
    assert_eq!(p.power_cut(0, true), Stop(Host));
    assert_eq!(p.exited(Host, true), Reset);
    assert_eq!(steady(&mut p, 500, PC), Hold);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 710, PC), Start(Gadget));
    assert_eq!(p.started(920, Gadget, true, PC), Hold);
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

#[test]
fn unplug_during_gadget_start_is_a_normal_stop() {
    let mut p = Policy::boot(Idle);
    assert_eq!(steady(&mut p, 0, PC), Start(Gadget));
    assert_eq!(p.started(201, Gadget, true, EMPTY), Stop(Gadget));
    assert_eq!(p.exited(Gadget, true), Reset);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 205, EMPTY), Hold);
    assert_eq!(steady(&mut p, 410, OTG), Start(Host));
}

#[test]
fn a_missing_exit_keeps_the_owner_until_an_operator_retries_and_verifies_exit() {
    let mut p = Policy::boot(Gadget);
    assert_eq!(steady(&mut p, 0, EMPTY), Stop(Gadget));
    assert_eq!(p.sample(400, OTG), End(Gadget));
    assert_eq!(p.sample(899, OTG), Hold);
    assert_eq!(p.sample(900, OTG), Quarantine(Block::ExitTimeout));
    assert_eq!(p.exited(Gadget, true), Hold);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 10000, OTG), Hold);
    assert_eq!(p.retry(), CutPower(Cut::Recovery));
    assert_eq!(p.retry(), Hold);
    assert_eq!(p.power_cut(10201, true), Stop(Gadget));
    assert_eq!(p.sample(10401, PC), End(Gadget));
    assert_eq!(p.sample(10901, PC), Quarantine(Block::ExitTimeout));
    assert_eq!(p.retry(), CutPower(Cut::Recovery));
    assert_eq!(p.power_cut(10902, true), Stop(Gadget));
    assert_eq!(p.exited(Host, true), Hold);
    assert_eq!(p.exited(Gadget, true), Reset);
    assert_eq!(p.reset(true), Hold);
    assert_eq!(steady(&mut p, 10905, OTG), Start(Host));
}

#[test]
fn a_failed_gadget_start_cannot_bypass_power_or_exit_verification() {
    for status in [EMPTY, PC, OVERCURRENT, BOOST] {
        let mut p = Policy::boot(Idle);
        assert_eq!(p.retry(), Hold);
        assert_eq!(steady(&mut p, 0, PC), Start(Gadget));
        let result = p.started(201, Gadget, false, status);
        if status == BOOST || status == OVERCURRENT {
            assert_eq!(result, CutPower(Cut::StartFailed));
            assert_eq!(p.power_cut(202, true), Quarantine(Block::StartFailed));
        } else {
            assert_eq!(result, Quarantine(Block::StartFailed));
        }
        assert_eq!(p.retry(), CutPower(Cut::Recovery));
        assert_eq!(p.power_cut(203, false), Quarantine(Block::PowerOff));
        assert_eq!(p.reset(true), Hold);
        assert_eq!(p.retry(), CutPower(Cut::Recovery));
        assert_eq!(p.power_cut(204, true), Stop(Gadget));
        assert_eq!(p.exited(Gadget, true), Reset);
        assert_eq!(p.reset(true), Hold);
        assert_eq!(steady(&mut p, 210, PC), Start(Gadget));
    }
}

const BATTERY: usb_role::Port = usb_role::Port {
    id_low_before: true, id_low_after: true, pmic_cable: false, part: [2, 0xa2],
    control: 0x1a, timer: 0x8f, status: 0, fault: 0, vbus: 0,
};

#[test]
fn the_adapter_and_the_unlit_mouse_are_distinct_from_a_pc() {
    let high = usb_role::Port { id_low_before: false, id_low_after: false, ..BATTERY };
    assert_eq!(BATTERY.sample(), OTG);
    assert_eq!(high.sample(), EMPTY);
    for status in [0x24, 0x54] {
        let pc = usb_role::Port { pmic_cable: true, status, vbus: 0x80, ..high };
        assert_eq!(pc.sample(), PC);
        assert_eq!(usb_role::Port { id_low_after: true, ..pc }.sample(), None);
        assert_eq!(usb_role::Port { id_low_before: true, id_low_after: true, ..pc }.sample(), CONFLICT);
    }
    for status in [0x64, 0x84, 0xa4, 0xc4] {
        let charge = usb_role::Port { pmic_cable: true, status, vbus: 0x80, ..high };
        assert_eq!(charge.sample(), None);
    }
}

#[test]
fn no_inconsistent_status_or_single_fault_permits_starting_a_source() {
    use usb_role::Port;
    for status in 0..=255 {
        for vbus in [0, 0x80] {
            for pmic_cable in [false, true] {
                let s = Port { status, vbus, pmic_cable, ..BATTERY }.sample();
                assert_eq!(s == OTG, status == 0 && vbus == 0 && !pmic_cable);
                assert_ne!(Port { control: 0x3a, status, vbus, pmic_cable, ..BATTERY }.sample(), OTG);
            }
        }
    }
    for bit in 0..8 {
        assert_eq!(Port { fault: 1 << bit, ..BATTERY }.sample(), OVERCURRENT);
    }
    assert_eq!(Port { part: [2, 0xa1], ..BATTERY }.sample(), None);
    assert_eq!(Port { timer: 0x9f, ..BATTERY }.sample(), None);
    assert_eq!(Port { id_low_before: false, ..BATTERY }.sample(), None);
}

#[test]
fn the_first_bad_sample_on_a_sourcing_port_requires_a_cut() {
    use usb_role::Port;
    let active = Port { control: 0x3a, status: 0xe0, ..BATTERY };
    for vbus in [0, 0x80] {
        assert_eq!(Port { vbus, ..active }.sample(), BOOST);
    }
    for damaged in [
        Port { pmic_cable: true, ..active }, Port { status: 0xe4, ..active },
        Port { status: 0, ..active }, Port { timer: 0xaf, ..active },
        Port { control: 0x1a, ..active }, Port { id_low_after: false, ..active },
        Port { fault: 0x40, ..active }, Port { part: [0xff; 2], ..active },
    ] {
        let mut p = Policy::boot(Host);
        assert!(matches!(p.sample(1, damaged.sample()), CutPower(_)));
    }
}
