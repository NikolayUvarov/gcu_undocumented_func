//! The heartbeat worker's settings (801-EFF-0039): what the session writes on the shared page, read back whole, and
//! refused when it does not fit or is cut.
#![allow(dead_code)]
extern crate alloc;
#[path = "../effector/src/beat_settings.rs"] mod beat_settings;
use beat_settings::{Settings, CONF_MAX};

fn sample() -> Settings {
    Settings { url: "https://10.0.2.2:8443/effector/api/heartbeat".into(), tls_name: "10.0.2.2".into(), address: 0x0a00_0202, port: 8443,
               pins: vec![(0, [0xaa; 32]), (1, [0xbb; 32])], token: "".into(), agent_id: "mind_00000000a733f00d".into() }
}

#[test]
fn the_settings_go_through_the_page_whole() {
    let s = sample();
    let bytes = s.encode().unwrap();
    assert!(bytes.len() <= CONF_MAX);
    assert_eq!(Settings::decode(&bytes), Some(s.clone()));
    // The page holds more than the settings: what follows is not read.
    let mut page = bytes.clone();
    page.resize(CONF_MAX, 0x55);
    assert_eq!(Settings::decode(&page), Some(s.clone()));
    let with_token = Settings { token: "secret-token".into(), ..s };
    assert_eq!(Settings::decode(&with_token.encode().unwrap()), Some(with_token));
}

#[test]
fn what_does_not_fit_or_is_cut_is_refused() {
    let s = sample();
    let bytes = s.encode().unwrap();
    for cut in [0, 1, 10, bytes.len() - 1] { assert_eq!(Settings::decode(&bytes[..cut]), None, "cut at {cut}"); }
    assert_eq!(Settings { url: "x".repeat(CONF_MAX), ..s.clone() }.encode(), None, "over the page's room");
    assert_eq!(Settings { pins: vec![(0, [0; 32]); 3], ..s.clone() }.encode().and_then(|b| Settings::decode(&b)), None, "three pins");
}
