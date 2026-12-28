//! The A733 trial image's actual policy, checked with the gateway's parser (205-MOB-0023).
#![allow(dead_code)]
#[path = "../libmind/src/effector/policy.rs"] mod policy;
#[path = "../tools/a733_firmware/live_policy.rs"] mod live_policy;
use policy::{Action, Ask, Policy, Update};

#[test]
fn live_diagnostics_and_return_to_ubuntu_do_not_allow_disk_changes() {
    live_policy::check(live_policy::PROFILE).unwrap();
    let p = Policy::parse(live_policy::PROFILE).unwrap();
    assert!(p.agent() && p.may_change());
    for action in [Ask::Log("ring"), Ask::Log("boot"), Ask::Screen, Ask::Reboot] {
        assert_eq!(p.decide(action), Ok(()), "{action:?}");
    }
    for action in [Ask::Service("sysmon", Action::Restart), Ask::Update(Update::Apply),
                   Ask::Collect("data/test", 1), Ask::Deliver("data/test", 1), Ask::Packages(1), Ask::Test(&[])] {
        assert!(p.decide(action).is_err(), "{action:?}");
    }
}

#[test]
fn packaging_refuses_disabled_incomplete_or_expanded_live_policies() {
    let source = std::str::from_utf8(live_policy::PROFILE).unwrap();
    for rule in ["agent on", "log ring", "log boot", "screen on", "reboot on"] {
        assert!(live_policy::check(source.replace(rule, "").as_bytes()).is_err(), "{rule}");
    }
    for off in ["agent", "screen", "reboot"] {
        assert!(live_policy::check(source.replace(&format!("{off} on"), &format!("{off} off")).as_bytes()).is_err());
    }
    for extra in ["update apply", "log ring", "unknown"] {
        assert!(live_policy::check(format!("{source}{extra}\n").as_bytes()).is_err());
    }
}
