//! Host tests of what a TLS client's badge allows (libmind/src/network.rs; 351-NET-0022, 750-NET-0124): an unbadged client
//! may offer the device certificate and listen; BADGE_TLS_NO_DEVICE may do neither; BADGE_TLS_LISTEN may listen, the
//! server role presenting the device, and may never offer the device certificate as a client.
#[path = "../libmind/src/network.rs"]
#[allow(dead_code)]
mod network;
use network::{tls_client_certificate, tls_listen, BADGE_TLS_LISTEN, BADGE_TLS_NO_DEVICE};

#[test]
fn an_unbadged_client_keeps_both() {
    assert!(tls_client_certificate(0) && tls_listen(0));
}

#[test]
fn a_programs_client_may_do_neither() {
    assert!(!tls_client_certificate(BADGE_TLS_NO_DEVICE) && !tls_listen(BADGE_TLS_NO_DEVICE));
}

#[test]
fn the_agents_client_may_listen_but_not_sign_in_as_the_device() {
    assert!(tls_listen(BADGE_TLS_LISTEN) && !tls_client_certificate(BADGE_TLS_LISTEN));
    // Both bits: the narrower wins on each call.
    assert!(!tls_listen(BADGE_TLS_LISTEN | BADGE_TLS_NO_DEVICE) && !tls_client_certificate(BADGE_TLS_LISTEN | BADGE_TLS_NO_DEVICE));
    assert_ne!(BADGE_TLS_LISTEN, BADGE_TLS_NO_DEVICE);
}
