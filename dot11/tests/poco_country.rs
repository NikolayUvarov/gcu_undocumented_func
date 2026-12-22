//! 100005-MOB-0065: the paired radio can only restrict the real station plan.
extern crate alloc;
use dot11::{catalogue::plan, station::Allowed};
#[allow(dead_code)]
#[path = "../../wlan/src/fullmac.rs"]
mod fullmac;

#[test]
fn every_country_retains_its_restrictions_on_the_paired_handset() {
    let channels: Vec<_> = (1..=14).collect();
    for radio in [&[1, 6, 8, 11][..], &channels[..]] {
        let mut transmitting = Vec::new();
        for country in regdb::countries() {
            let code = country.alpha2();
            let before = plan(country, radio);
            let mut after = before;
            fullmac::narrow_uz8(code, &mut after.allowed[..after.count], &mut after.limits[..after.limit_count]);
            for (&(c, old), &(channel, new)) in before.allowed().iter().zip(after.allowed()) {
                assert_eq!(c, channel);
                if new == Allowed::Send {
                    assert_eq!(old, Allowed::Send, "{code:?} ch{c}");
                    transmitting.push((code, c));
                } else if old != Allowed::Send {
                    assert_eq!(new, old, "{code:?} ch{c}");
                }
            }
            for (&(c, cap, passive), &(channel, limit, listen)) in before.limits().iter().zip(after.limits()) {
                assert_eq!(c, channel);
                assert_eq!(limit, cap.min(5), "{code:?} ch{c}");
                assert_eq!(listen, passive || cap == 0 || code != *b"UZ" || c != 8, "{code:?} ch{c}");
                assert_eq!(!listen, after.allowed().contains(&(c, Allowed::Send)));
            }
        }
        assert_eq!(transmitting, [(*b"UZ", 8)]);
    }
}
