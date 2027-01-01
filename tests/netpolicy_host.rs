//! Host tests of the network policy broker's client rights (libmind/src/network.rs, 800-NET-0038): a launcher's client
//! (link's in its developer mode) may launch but not change the policy; the shell's, with no badge, may.
#[path = "../libmind/src/network.rs"]
#[allow(dead_code)]
mod network;
use network::{may_change_policy, BADGE_LAUNCH};

#[test]
fn a_launchers_client_may_not_change_the_policy() {
    assert!(may_change_policy(0));
    assert!(!may_change_policy(BADGE_LAUNCH));
    // A badge this version does not know changes nothing either.
    assert!(!may_change_policy(BADGE_LAUNCH | 0x8000));
    assert!(!may_change_policy(0x8000));
}

#[test]
fn which_addresses_are_public() {
    use network::public;
    let ip = |a: u8, b: u8, c: u8, d: u8| u32::from_be_bytes([a, b, c, d]);
    for public_one in [ip(1, 1, 1, 1), ip(8, 8, 8, 8), ip(11, 0, 2, 80), ip(93, 184, 216, 34), ip(100, 63, 255, 255), ip(100, 128, 0, 0),
                       ip(172, 15, 255, 255), ip(172, 32, 0, 0), ip(192, 0, 1, 1), ip(192, 167, 1, 1), ip(198, 17, 0, 1), ip(198, 20, 0, 1), ip(223, 255, 255, 255)] {
        assert!(public(public_one), "{:#x}", public_one);
    }
    for other in [0, ip(0, 1, 2, 3), ip(10, 0, 2, 2), ip(100, 64, 0, 1), ip(100, 127, 255, 255), ip(127, 0, 0, 1), ip(169, 254, 1, 1),
                  ip(172, 16, 0, 1), ip(172, 31, 255, 255), ip(192, 0, 0, 9), ip(192, 0, 2, 1), ip(192, 168, 1, 1), ip(198, 18, 0, 1),
                  ip(198, 19, 255, 255), ip(198, 51, 100, 7), ip(203, 0, 113, 9), ip(224, 0, 0, 1), ip(239, 255, 255, 250), ip(240, 0, 0, 1), u32::MAX] {
        assert!(!public(other), "{:#x}", other);
    }
}

#[test]
fn browsing_lines() {
    use network::browse_line;
    let (program, ports, count, seconds, bytes) = browse_line("browse www public tcp 80,443 3600 1000000").unwrap();
    assert_eq!((program, &ports[..count], seconds, bytes), ("www", &[80u16, 443][..], Some(3600), Some(1000000)));
    let (_, ports, count, seconds, bytes) = browse_line("BROWSE www PUBLIC TCP 443").unwrap();
    assert_eq!((&ports[..count], seconds, bytes), (&[443u16][..], None, None));
    // 264-NET-0117: a package's named helper (<package>/<helper>), up to 63 bytes, without .elf.
    let (helper, ports, count, seconds, bytes) = browse_line("browse ladybird/RequestServer public tcp 80,443 7200 5000000").unwrap();
    assert_eq!((helper, &ports[..count], seconds, bytes), ("ladybird/RequestServer", &[80u16, 443][..], Some(7200), Some(5000000)));
    let (sub, ports, count, _, _) = browse_line("browse bpkg/bin/net-helper_1 public tcp 80").unwrap();
    assert_eq!((sub, &ports[..count]), ("bpkg/bin/net-helper_1", &[80u16][..]));
    for refused in ["browse www public udp 53", "browse www private tcp 80", "browse www public tcp 0", "browse www public tcp 80,80",
                    "browse www public tcp 1,2,3,4,5", "browse www public tcp 80 soon", "browse www public tcp 80 1 2 3", "browse",
                    "browse thisnameistoolongforone public tcp 80", "www public tcp 80", "browse www public tcp",
                    "browse pkg/ public tcp 80", "browse /helper public tcp 80", "browse -pkg/helper public tcp 80",
                    "browse pkg/.. public tcp 80", "browse pkg/a/../b public tcp 80", "browse pkg//helper public tcp 80",
                    "browse pkg/helper.elf public tcp 80", "browse pkg/HELPER.ELF public tcp 80",
                    "browse a23456789012345678901234567890123/helper public tcp 80",
                    "browse a2345678901234567890123456789012/h234567890123456789012345678901 public tcp 80"] {
        assert!(browse_line(refused).is_none(), "{}", refused);
    }
}

#[test]
fn package_helper_program_identity() {
    // 264-NET-0117: only paths under data/apps/<package>/ get <package>/<helper>; boot-disk or other paths never carry `/`.
    use network::program_identity;
    let id = |p: &str| { let mut buf = [0u8; 64]; program_identity(p, &mut buf).map(String::from) };
    assert_eq!(id("netcheck").as_deref(), Some("netcheck"));
    assert_eq!(id("NETCHECK.ELF").as_deref(), Some("netcheck"));
    assert_eq!(id("data/link/netcheck.elf").as_deref(), Some("netcheck"));
    assert_eq!(id("data/bpkg/helper.elf").as_deref(), Some("helper"));
    assert_eq!(id("data/apps/ladybird/RequestServer.elf").as_deref(), Some("ladybird/requestserver"));
    assert_eq!(id("data/apps/ladybird/12/RequestServer.elf").as_deref(), Some("ladybird/requestserver"));
    assert_eq!(id("apps:ladybird/ladybird.elf").as_deref(), Some("ladybird/ladybird"));
    assert_eq!(id("apps:ladybird/RequestServer.elf").as_deref(), Some("ladybird/requestserver"));
    assert_eq!(id("apps:ladybird/1/RequestServer.elf").as_deref(), Some("ladybird/requestserver"));
    assert_eq!(id("data/apps/bpkg/helper").as_deref(), Some("bpkg/helper"));
    assert_eq!(id("data/apps/bpkg/1/other").as_deref(), Some("bpkg/other"));
    for invalid in ["", "abcdefghijklmnopq", "data/apps/", "data/apps/bpkg", "data/apps/bpkg/", "data/apps/-bad/helper",
                    "apps:", "apps:bpkg", "apps:bpkg/", "apps:-bad/helper", "apps:UPPER/helper", "apps:bpkg/..",
                    "data/apps/UPPER/helper", "data/apps/bpkg/..", "data/apps/bpkg/1/..", "data/apps/bpkg//helper",
                    "data/apps/bpkg/.elf", &format!("data/apps/{}/m", "x".repeat(52))] {
        assert_eq!(id(invalid), None, "{invalid}");
    }
}

#[test]
fn a_listening_line_is_read_or_refused() {
    // 110-NET-0052: `listen <program> tcp <port> from <networks> [<seconds> [<bytes>]]`.
    use network::{listen_line, LISTEN_NETWORKS};
    let ip = |a: u8, b: u8, c: u8, d: u8| u32::from_be_bytes([a, b, c, d]);
    let (program, port, networks, count, seconds, bytes) = listen_line("listen httpd tcp 8080 from 10.0.2.0/24,192.168.0.0/16 3600 1000000").unwrap();
    assert_eq!((program, port, count, seconds, bytes), ("httpd", 8080, 2, Some(3600), Some(1_000_000)));
    assert_eq!(networks[..count], [(ip(10, 0, 2, 0), 24), (ip(192, 168, 0, 0), 16)]);
    let (_, _, networks, count, seconds, bytes) = listen_line("LISTEN sshd TCP 22 FROM 0.0.0.0/0").unwrap();
    assert_eq!((networks[..count].to_vec(), seconds, bytes), (vec![(0, 0)], None, None));
    assert_eq!(listen_line("listen h tcp 80 from 10.0.2.15/32").unwrap().2[0], (ip(10, 0, 2, 15), 32));
    let five = "listen h tcp 80 from 10.0.0.0/8,11.0.0.0/8,12.0.0.0/8,13.0.0.0/8,14.0.0.0/8";
    assert_eq!(LISTEN_NETWORKS, 4);
    for bad in ["listen h udp 80 from 10.0.0.0/8", "listen h tcp 0 from 10.0.0.0/8", "listen h tcp 80 10.0.0.0/8", "listen h tcp 80 from 10.0.0.0",
                "listen h tcp 80 from 10.0.2.15/24", "listen h tcp 80 from 10.0.0.0/33", "listen h tcp 80 from 10.0.0/8", "listen h tcp 80 from 10.0.0.0/8,10.0.0.0/8",
                five, "listen h tcp 80 from 10.0.0.0/8 x", "listen h tcp 80 from 10.0.0.0/8 1 2 3", "listen averyveryverylongname tcp 80 from 10.0.0.0/8",
                "listen", "listen h tcp 70000 from 10.0.0.0/8", "browse h public tcp 80"] {
        assert!(listen_line(bad).is_none(), "{bad}");
    }
}

#[test]
fn which_addresses_a_network_holds() {
    use network::in_network;
    let ip = |a: u8, b: u8, c: u8, d: u8| u32::from_be_bytes([a, b, c, d]);
    assert!(in_network(ip(10, 0, 2, 2), ip(10, 0, 2, 0), 24));
    assert!(in_network(ip(10, 0, 2, 255), ip(10, 0, 2, 0), 24));
    assert!(!in_network(ip(10, 0, 3, 1), ip(10, 0, 2, 0), 24));
    assert!(in_network(ip(10, 0, 2, 15), ip(10, 0, 2, 15), 32) && !in_network(ip(10, 0, 2, 16), ip(10, 0, 2, 15), 32));
    assert!(in_network(ip(203, 0, 113, 9), 0, 0));
    assert!(in_network(ip(128, 0, 0, 1), ip(128, 0, 0, 0), 1) && !in_network(ip(127, 0, 0, 1), ip(128, 0, 0, 0), 1));
    assert!(!in_network(ip(10, 0, 2, 2), ip(10, 0, 2, 0), 33));
}

#[test]
fn a_lines_term_and_volume_are_read_before_its_name_resolves() {
    // 100004-NET-0105: the boards' time lines name a term of 2^32-1 s; a grant made before DHCP took the default hour.
    use network::line_limits;
    let words = |line: &'static str| line.split_whitespace().collect::<Vec<_>>();
    assert_eq!(line_limits(&words("timed ptbtime1.ptb.de udp 123 4294967295")), (Some(u32::MAX), None));
    assert_eq!(line_limits(&words("agent hesere.uz tcp 443 7200 1000000")), (Some(7200), Some(1_000_000)));
    assert_eq!(line_limits(&words("timed time.cloudflare.com udp 123")), (None, None));
    assert_eq!(line_limits(&words("timed dns")), (None, None));
    assert_eq!(line_limits(&words("timed 1.2.3.4 udp 123 soon")), (None, None));
    assert_eq!(line_limits(&words("timed 1.2.3.4 udp 123 4294967296")), (None, None));
}

#[test]
fn socket_and_tls_bounds_keep_an_unstealable_reserve_for_boot_services() {
    // 264-NET-0118 (MC-5.2): raised bounds for sockets (64 total, 16 reserved, 24/app, 32/boot) and TLS sessions
    // (48 total, 12 reserved, 20/app, 24/boot), with explicit BoundRefusal variants.
    use network::{
        boot_badge, BoundRefusal, BADGE_APP_LAST, BADGE_BOOT_FIRST, BADGE_GRANT_LAST, BADGE_LOOP, BADGE_OPERATOR, BADGE_POLICY,
        SOCKET_BOUNDS, TLS_BOUNDS,
    };
    assert!(!boot_badge(0) && !boot_badge(1) && !boot_badge(BADGE_APP_LAST) && !boot_badge(BADGE_POLICY));
    assert!(boot_badge(BADGE_BOOT_FIRST) && boot_badge(BADGE_GRANT_LAST) && boot_badge(BADGE_OPERATOR));
    assert!(!boot_badge(BADGE_LOOP) && BADGE_LOOP > BADGE_GRANT_LAST, "the stack's calls to itself are no grant");

    // Socket bounds: an application stops at 24 per client and 48 across all applications; boot services take the reserve.
    assert_eq!(SOCKET_BOUNDS.app_pool_max(), 48);
    assert_eq!(SOCKET_BOUNDS.admit(false, 23, 23, 23), Ok(()));
    assert_eq!(SOCKET_BOUNDS.admit(false, 24, 24, 24), Err(BoundRefusal::ClientMax(24)));
    assert_eq!(SOCKET_BOUNDS.admit(false, 47, 47, 23), Ok(()));
    assert_eq!(SOCKET_BOUNDS.admit(false, 48, 48, 0), Err(BoundRefusal::BootReserve { app_max: 48, reserve: 16 }));
    assert_eq!(SOCKET_BOUNDS.admit(true, 48, 48, 0), Ok(()));
    assert_eq!(SOCKET_BOUNDS.admit(true, 63, 48, 15), Ok(()));
    assert_eq!(SOCKET_BOUNDS.admit(true, 63, 31, 32), Err(BoundRefusal::ClientMax(32)));
    assert_eq!(SOCKET_BOUNDS.admit(true, 64, 48, 16), Err(BoundRefusal::PoolMax(64)));

    // TLS bounds: an application stops at 20 per client and 36 across all applications; boot services take the 12-session reserve.
    assert_eq!(TLS_BOUNDS.app_pool_max(), 36);
    assert_eq!(TLS_BOUNDS.admit(false, 19, 19, 19), Ok(()));
    assert_eq!(TLS_BOUNDS.admit(false, 20, 20, 20), Err(BoundRefusal::ClientMax(20)));
    assert_eq!(TLS_BOUNDS.admit(false, 35, 35, 15), Ok(()));
    assert_eq!(TLS_BOUNDS.admit(false, 36, 36, 0), Err(BoundRefusal::BootReserve { app_max: 36, reserve: 12 }));
    assert_eq!(TLS_BOUNDS.admit(true, 36, 36, 0), Ok(()));
    assert_eq!(TLS_BOUNDS.admit(true, 47, 36, 11), Ok(()));
    assert_eq!(TLS_BOUNDS.admit(true, 47, 23, 24), Err(BoundRefusal::ClientMax(24)));
    assert_eq!(TLS_BOUNDS.admit(true, 48, 36, 12), Err(BoundRefusal::PoolMax(48)));
}
