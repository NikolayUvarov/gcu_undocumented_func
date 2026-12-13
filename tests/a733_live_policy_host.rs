//! The A733 trial image's actual policy, checked with the gateway's parser (205-MOB-0023).
#![allow(dead_code)]
#[path = "../libmind/src/effector/policy.rs"] mod policy;
use policy::{Action, Ask, Policy, Update};

#[test]
fn live_diagnostics_and_return_to_ubuntu_do_not_allow_disk_changes() {
    let p = Policy::parse(include_bytes!("../tools/a733_firmware/live.policy")).unwrap();
    assert!(p.agent() && p.may_change());
    for action in [Ask::Log("ring"), Ask::Log("boot"), Ask::Screen, Ask::Reboot] {
        assert_eq!(p.decide(action), Ok(()), "{action:?}");
    }
    for action in [Ask::Service("sysmon", Action::Restart), Ask::Update(Update::Apply),
                   Ask::Collect("data/test", 1), Ask::Deliver("data/test", 1), Ask::Packages(1), Ask::Test(&[])] {
        assert!(p.decide(action).is_err(), "{action:?}");
    }
}
