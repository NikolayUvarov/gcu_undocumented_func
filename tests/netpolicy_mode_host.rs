//! The policy broker's proxy-only mode (netpolicy/src/mode.rs, 104000-NET-0121): which of a program's lines stay, which
//! give way to one rule to the proxy, which are left out; the line itself; which grants turning it on ends.
#[path = "../netpolicy/src/mode.rs"]
#[allow(dead_code)]
mod mode;
use mode::{ended_by, may_ask, mode_of, proxy_only_line, reaches_past_loopback, verdict, Line, Mode, Verdict, EXCEPTION, LOOPBACK};

const fn ip(a: u8, b: u8, c: u8, d: u8) -> u32 { u32::from_be_bytes([a, b, c, d]) }
const MODE: Mode = Mode { proxy: "unred", port: 3128 };

#[test]
fn the_line() {
    assert_eq!(proxy_only_line("proxy-only unred tcp 3128"), Some(("unred", 3128)));
    assert_eq!(proxy_only_line("PROXY-ONLY unred TCP 1"), Some(("unred", 1)));
    assert_eq!(proxy_only_line("proxy-only  unred\ttcp   65535"), Some(("unred", 65535)));
    for refused in ["proxy-only unred tcp 0", "proxy-only unred tcp 65536", "proxy-only unred udp 3128", "proxy-only unred 3128",
                    "proxy-only unred tcp 3128 600", "proxy-only tcp 3128", "proxy-only", "proxy-only unred tcp x",
                    "proxy-only abcdefghijklmnopq tcp 3128", "proxy-only browse tcp 3128", "proxy-only proxy-only tcp 3128",
                    "unred proxy-only tcp 3128", "proxy unred tcp 3128"] {
        assert_eq!(proxy_only_line(refused), None, "{refused}");
    }
}

#[test]
fn the_first_line_is_the_mode() {
    assert_eq!(mode_of("netcheck 10.0.2.2 tcp 80\nbrowse www public tcp 443".lines()), (None, 0));
    let text = "netcheck dns\nproxy-only unred tcp 3128\nproxy-only other tcp 8080\nproxy-only broken";
    assert_eq!(mode_of(text.lines()), (Some(MODE), 2));
    // A malformed line before it does not make the mode: it is counted with the ones left out.
    assert_eq!(mode_of("proxy-only unred udp 1\nproxy-only unred tcp 3128".lines()), (Some(MODE), 1));
}

#[test]
fn every_line_stays_without_the_mode() {
    for line in [Line::Address(ip(10, 0, 2, 2)), Line::Named, Line::Browse, Line::Dns, Line::Listen(3128), Line::Address(ip(127, 0, 0, 1))] {
        assert_eq!(verdict(None, "netcheck", line), Verdict::Keep, "{line:?}");
    }
}

#[test]
fn another_programs_lines_past_loopback_give_way_to_the_proxy() {
    let mode = Some(&MODE);
    for line in [Line::Address(ip(10, 0, 2, 2)), Line::Address(ip(1, 1, 1, 1)), Line::Address(ip(128, 0, 0, 1)), Line::Address(ip(126, 255, 255, 255)),
                 Line::Named, Line::Browse, Line::Dns] {
        assert_eq!(verdict(mode, "netcheck", line), Verdict::Replace, "{line:?}");
    }
    // Its loopback lines and its listening lines stay; a listening line on the proxy's port is left out.
    for line in [Line::Address(ip(127, 0, 0, 1)), Line::Address(ip(127, 255, 0, 9)), Line::Listen(7100), Line::Listen(3129)] {
        assert_eq!(verdict(mode, "netcheck", line), Verdict::Keep, "{line:?}");
    }
    assert_eq!(verdict(mode, "netcheck", Line::Listen(3128)), Verdict::LeaveOut);
}

#[test]
fn the_proxys_and_the_exceptions_lines_stay() {
    let mode = Some(&MODE);
    for program in ["unred", "UNRED", EXCEPTION, "Effector"] {
        for line in [Line::Address(ip(10, 0, 2, 2)), Line::Named, Line::Browse, Line::Dns, Line::Address(ip(127, 0, 0, 1)), Line::Listen(80)] {
            assert_eq!(verdict(mode, program, line), Verdict::Keep, "{program} {line:?}");
        }
    }
    assert_eq!(verdict(mode, "unred", Line::Listen(3128)), Verdict::Keep);
    // The exception reaches out directly; it does not take the proxy's port.
    assert_eq!(verdict(mode, "effector", Line::Listen(3128)), Verdict::LeaveOut);
    // The exception goes by name, whole: a program whose name only starts with it is not it.
    assert_eq!(verdict(mode, "effector2", Line::Browse), Verdict::Replace);
    assert_eq!(verdict(mode, "unredx", Line::Dns), Verdict::Replace);
}

#[test]
fn turning_the_mode_on_ends_the_grants_past_loopback() {
    assert!(reaches_past_loopback([ip(127, 0, 0, 1), ip(10, 0, 2, 2)].into_iter()));
    assert!(reaches_past_loopback([0].into_iter()), "a browsing rule");
    assert!(!reaches_past_loopback([ip(127, 0, 0, 1), LOOPBACK].into_iter()));
    assert!(!reaches_past_loopback(core::iter::empty()), "a grant that only listens");
    assert!(ended_by(&MODE, "netcheck", true));
    assert!(!ended_by(&MODE, "netcheck", false));
    assert!(!ended_by(&MODE, "unred", true));
    assert!(!ended_by(&MODE, "EFFECTOR", true));
}

#[test]
fn only_the_proxy_and_the_exception_ask_in_the_mode() {
    assert!(may_ask(None, "netcheck"));
    assert!(!may_ask(Some(&MODE), "netcheck"));
    assert!(may_ask(Some(&MODE), "unred"));
    assert!(may_ask(Some(&MODE), "effector"));
}
