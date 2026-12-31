//! Host tests of flow grants in `netstack/src/policy.rs` (264-NET-0117): name resolution under a `browse` grant through
//! the configured resolver without opening raw UDP, private-address refusal (MC-11.6), and binding a package helper's
//! grant to its task PID (MC-3.1, MC-3.8).
#![allow(dead_code)]
extern crate alloc;

#[path = "../libmind/src/network.rs"]
pub mod network_impl;
#[path = "../libmind/src/idl/codec.rs"]
pub mod codec_impl;

pub mod mind {
    #[macro_export]
    macro_rules! host_println { ($($t:tt)*) => {{ let _ = format_args!($($t)*); }} }
    pub use crate::host_println as println;
    pub use crate::network_impl as network;
    pub mod idl {
        pub use crate::codec_impl as codec;
        pub mod socket {
            use super::codec::Text;
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum Error { NoNetwork, NoSocket, Closed, Again, Refused, Timeout, Invalid, Limit, Unreachable, NotFound, Denied }
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum Protocol { Tcp, Udp, Icmp }
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub struct Rule { pub address: u32, pub port: u16, pub protocol: Protocol }
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub struct Usage { pub sent: u64, pub received: u64, pub sockets: u32, pub left_ms: u32, pub task: u64 }
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub struct ListenRule { pub port: u16, pub network: u32, pub prefix: u8 }
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub struct Named { pub address: u32, pub name: Text<253> }
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
            pub struct Proxy { pub address: u32, pub port: u16 }
        }
    }
}

#[path = "../netstack/src/policy.rs"]
mod policy;

use mind::idl::socket::{Error, Protocol, Proxy, Rule};
use policy::Policy;

fn ip(a: u8, b: u8, c: u8, d: u8) -> u32 { u32::from_be_bytes([a, b, c, d]) }

#[test]
fn browse_grant_resolves_only_at_configured_resolver_and_refuses_raw_udp_and_private_tcp() {
    let mut p = Policy::default();
    let rules = [Rule { address: 0, port: 80, protocol: Protocol::Tcp }, Rule { address: 0, port: 443, protocol: Protocol::Tcp }];
    p.set(7, &rules, 600, 1_000_000, 1000).unwrap();

    let resolver = (ip(10, 0, 2, 3), 5353);
    // Default resolver (0, 0) and exact configured resolver succeed.
    assert_eq!(p.allows_resolve(7, 0, 0, resolver, 1500), Ok(()));
    assert_eq!(p.allows_resolve(7, 0, 5353, resolver, 1500), Ok(()));
    assert_eq!(p.allows_resolve(7, ip(10, 0, 2, 3), 0, resolver, 1500), Ok(()));
    assert_eq!(p.allows_resolve(7, ip(10, 0, 2, 3), 5353, resolver, 1500), Ok(()));
    // Another DNS server or another port is refused (Denied).
    assert_eq!(p.allows_resolve(7, ip(8, 8, 8, 8), 53, resolver, 1500), Err(Error::Denied));
    assert_eq!(p.allows_resolve(7, ip(10, 0, 2, 3), 53, resolver, 1500), Err(Error::Denied));
    assert_eq!(p.allows_resolve(7, 0, 53, resolver, 1500), Err(Error::Denied));

    // Raw UdpOpen and UdpSend (even to the configured resolver) stay Denied.
    assert_eq!(p.allows(7, Protocol::Udp, 0, 0, 1500), Err(Error::Denied));
    assert_eq!(p.allows(7, Protocol::Udp, ip(10, 0, 2, 3), 5353, 1500), Err(Error::Denied));

    // Public TCP on granted ports succeeds; ungranted port and private/loopback addresses are Denied (MC-11.6).
    assert_eq!(p.allows(7, Protocol::Tcp, ip(93, 184, 216, 34), 443, 1500), Ok(()));
    assert_eq!(p.allows(7, Protocol::Tcp, ip(93, 184, 216, 34), 8080, 1500), Err(Error::Denied));
    for private in [ip(10, 0, 2, 2), ip(127, 0, 0, 1), ip(192, 168, 1, 1), ip(172, 16, 0, 1), ip(169, 254, 1, 1)] {
        assert_eq!(p.allows(7, Protocol::Tcp, private, 80, 1500), Err(Error::Denied));
    }

    // A grant without `browse` or `dns` cannot resolve.
    p.set(8, &[Rule { address: ip(93, 184, 216, 34), port: 443, protocol: Protocol::Tcp }], 600, 1_000_000, 1000).unwrap();
    assert_eq!(p.allows_resolve(8, 0, 0, resolver, 1500), Err(Error::Denied));
}

// 104000-NET-0123: `tls` asks on a flow lent to it, so a grant bound to its task still says where its proxy is; another
// task's own use of it stays refused. A grant without a proxy, or one that ended, has none.
#[test]
fn a_grant_says_where_its_proxy_is_on_a_lent_flow_too() {
    let mut p = Policy::default();
    let way = Proxy { address: ip(127, 0, 0, 1), port: 3128 };
    p.set(5, &[Rule { address: way.address, port: way.port, protocol: Protocol::Tcp }], 600, 1_000_000, 0).unwrap();
    assert!(!p.has_proxy(5, 0) && p.proxy(5, 0) == Ok(Proxy::default()));
    p.set_proxy(5, way).unwrap();
    p.bind(5, 77).unwrap();
    assert_eq!(p.check_caller(5, 12, false, 0).and_then(|()| p.proxy(5, 0)), Ok(way));
    assert_eq!(p.check_caller(5, 12, true, 0), Err(Error::Denied));
    assert!(p.has_proxy(5, 0) && !p.has_proxy(5, 601_000) && !p.has_proxy(6, 0));
}

// 500-NET-0145: the broker ties a grant to its task before it gives a stack that was started anew the grant's rules.
#[test]
fn a_grant_set_again_keeps_its_task_and_a_dropped_one_does_not() {
    let mut p = Policy::default();
    let rule = Rule { address: ip(10, 0, 2, 2), port: 80, protocol: Protocol::Tcp };
    p.set(5, &[], 600, 1_000_000, 0).unwrap();
    assert_eq!(p.allows(5, Protocol::Tcp, rule.address, rule.port, 0), Err(Error::Denied));
    assert_eq!(p.bind(5, 77), Ok(None));
    p.set(5, &[rule], 600, 1_000_000, 0).unwrap();
    assert_eq!(p.allows(5, Protocol::Tcp, rule.address, rule.port, 0), Ok(()));
    assert_eq!((p.check_caller(5, 77, true, 0), p.check_caller(5, 78, true, 0)), (Ok(()), Err(Error::Denied)));
    assert!(p.drop(5));
    p.set(5, &[rule], 600, 1_000_000, 0).unwrap();
    assert_eq!(p.check_caller(5, 78, true, 0), Ok(()));
}

#[test]
fn package_helper_grant_binds_to_its_task_and_refuses_sibling_tasks() {
    let mut p = Policy::default();
    p.set(3, &[Rule { address: 0, port: 80, protocol: Protocol::Tcp }], 600, 1_000_000, 0).unwrap();
    // Prepared for <package>/<helper>: `bind(3, 0)` arms first-caller latching until `bind(3, pid)` arrives.
    assert_eq!(p.bind(3, 0), Ok(None));
    assert_eq!(p.owner(3, 10), Ok(0));

    // Helper PID 42 arrives first (as on SMP before the launcher's `bind` completes): latched to 42; sibling PID 43 is Denied.
    assert_eq!(p.check_caller(3, 42, true, 10), Ok(()));
    assert_eq!(p.owner(3, 10), Ok(42));
    assert_eq!(p.check_caller(3, 43, true, 10), Err(Error::Denied));
    assert_eq!(p. bind(3, 42), Ok(None));
    assert_eq!(p.check_caller(3, 42, true, 20), Ok(()));
    assert_eq!(p.check_caller(3, 43, true, 20), Err(Error::Denied));
    // Non-direct service calls (`tls` after checking `owner == 42`) remain permitted on the live grant.
    assert_eq!(p.check_caller(3, 19, false, 20), Ok(()));

    // If an unwanted PID latched before `bind(4, 50)`, `bind` displaces it and returns the displaced PID for cleanup.
    p.set(4, &[Rule { address: 0, port: 443, protocol: Protocol::Tcp }], 600, 1_000_000, 0).unwrap();
    assert_eq!(p.bind(4, 0), Ok(None));
    assert_eq!(p.check_caller(4, 99, true, 10), Ok(()));
    assert_eq!(p.bind(4, 50), Ok(Some(99)));
    assert_eq!(p.owner(4, 15), Ok(50));
    assert_eq!(p.check_caller(4, 99, true, 15), Err(Error::Denied));
    assert_eq!(p.check_caller(4, 50, true, 15), Ok(()));
}

#[test]
fn package_helper_program_binding_refuses_hub_and_siblings_without_poisoning_latch() {
    use mind::idl::codec::Text;
    let mut p = Policy::default();
    p.set(9, &[Rule { address: 0, port: 443, protocol: Protocol::Tcp }], 600, 1_000_000, 0).unwrap();
    assert_eq!(p.bind_program(9, "www"), Err(Error::Invalid));
    assert_eq!(p.bind_program(9, "ladybird/requestserver.elf"), Err(Error::Invalid));
    assert_eq!(p.bind_program(9, "ladybird/requestserver"), Ok(()));
    assert_eq!(p.owner(9, 10), Ok(u64::MAX));

    let lookup = |pid: u64| match pid {
        70 => Text::new("ladybird/ladybird"),
        71 => Text::new("ladybird/requestserver"),
        72 => Text::new("ladybird/webcontent"),
        _ => None,
    };

    // Hub (PID 70) and WebContent (PID 72) are refused even BEFORE RequestServer (PID 71) runs, and do not poison the latch!
    assert_eq!(p.check_caller_with(9, 70, true, 10, lookup), Err(Error::Denied));
    assert_eq!(p.admit(9, 70, 10, lookup), Err(Error::Denied));
    assert_eq!(p.check_caller_with(9, 72, true, 10, lookup), Err(Error::Denied));
    assert_eq!(p.admit(9, 72, 10, lookup), Err(Error::Denied));
    // Non-direct service calls (`tls`) before `admit` are also refused.
    assert_eq!(p.check_caller_with(9, 19, false, 10, lookup), Err(Error::Denied));
    assert_eq!(p.owner(9, 10), Ok(u64::MAX));

    // RequestServer (PID 71) calls `admit` (via `tls::attach`) or direct `netstack` -> latches permanently to PID 71!
    assert_eq!(p.admit(9, 71, 15, lookup), Ok(()));
    assert_eq!(p.owner(9, 15), Ok(71));
    assert_eq!(p.check_caller_with(9, 71, true, 20, |_| None), Ok(()));
    assert_eq!(p.check_caller_with(9, 19, false, 20, |_| None), Ok(()));
    assert_eq!(p.check_caller_with(9, 70, true, 20, lookup), Err(Error::Denied));
    assert_eq!(p.check_caller_with(9, 72, true, 20, lookup), Err(Error::Denied));
    assert_eq!(p.admit(9, 70, 20, lookup), Err(Error::Denied));
    assert_eq!(p.admit(9, 72, 20, lookup), Err(Error::Denied));
}

// 500-NET-0145: the broker reads the task a helper's grant was taken by, and ties the grant to it when a stack that was
// started anew is told it again; another task of the same helper stays out.
#[test]
fn a_helpers_grant_told_again_is_its_tasks() {
    use mind::idl::codec::Text;
    let rule = Rule { address: 0, port: 443, protocol: Protocol::Tcp };
    let lookup = |pid: u64| (pid == 71 || pid == 73).then(|| Text::new("ladybird/requestserver").unwrap());
    let mut before = Policy::default();
    before.set(9, &[rule], 600, 1_000_000, 0).unwrap();
    before.bind_program(9, "ladybird/requestserver").unwrap();
    assert_eq!(before.usage(9, 10, 0).unwrap().task, 0);
    assert_eq!(before.check_caller_with(9, 71, true, 10, lookup), Ok(()));
    let task = before.usage(9, 10, 0).unwrap().task;
    assert_eq!(task, 71);

    let mut anew = Policy::default();
    anew.set(9, &[], 500, 1_000_000, 0).unwrap();
    assert_eq!(anew.bind(9, task), Ok(None));
    anew.set(9, &[rule], 500, 1_000_000, 0).unwrap();
    assert_eq!(anew.check_caller_with(9, 73, true, 10, lookup), Err(Error::Denied));
    assert_eq!(anew.check_caller_with(9, 71, true, 10, lookup), Ok(()));
    assert_eq!(anew.usage(9, 10, 0).unwrap().task, 71);
}

#[test]
fn a_connection_moved_off_the_default_card_is_said_to_its_owner() {
    // 550-NET-0127: card 0 wired on 10.0.2.0/24, card 2 the Wi-Fi station on 192.168.1.0/24, a server elsewhere.
    let ip = |a: u8, b: u8, c: u8, d: u8| u32::from_be_bytes([a, b, c, d]);
    let networks = [(0u8, ip(10, 0, 2, 15), 24u8), (2, ip(192, 168, 1, 7), 24)];
    let moved = |card: u8, remote: u32, default: Option<u8>| network_impl::moved(card, remote, default, networks.iter().copied());
    let server = ip(203, 0, 113, 5);
    assert!(!moved(0, server, Some(0)), "on the default card");
    assert!(moved(0, server, Some(2)), "the default went to Wi-Fi");
    assert!(!moved(2, server, Some(2)), "made again, it is on the default card");
    // A peer on the card's own network stays there whichever card is the default: connecting anew would change nothing.
    assert!(!moved(0, ip(10, 0, 2, 2), Some(2)));
    assert!(moved(0, ip(192, 168, 1, 9), Some(2)), "a peer on the other card's network");
    // No default card: nowhere to go. Loopback is no card's.
    assert!(!moved(0, server, None));
    assert!(!moved(3, ip(127, 0, 0, 1), Some(0)));
    // A card with no address, or a prefix out of range, holds nobody.
    assert!(network_impl::moved(0, server, Some(2), [(0u8, server, 0u8), (0, server, 33)].into_iter()));
    assert!(!network_impl::moved(0, server, Some(2), [(0u8, server, 32u8)].into_iter()));
}
