//! The nodes init keeps for a restart after READY (init/src/node_restart.rs, 100004-KRN-0464) are the nodes its restarts
//! write: each block named in the lists of `emac_open`, `codec_open` and `display_open`, and no other.
#![allow(dead_code)]
#[path = "../init/src/node_restart.rs"] mod node_restart;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../common/emac_setup.rs"] mod emac_setup;
#[path = "../common/sunxi_codec_setup.rs"] mod codec;
#[path = "../sunxi_display/src/ccu.rs"] mod display_ccu;
use node_restart::{units, Unit};
use std::collections::BTreeSet;

fn kept(service: &str) -> BTreeSet<u8> { units(service).iter().map(|&u| u as u8).collect() }

#[test]
fn each_restart_writes_only_what_is_kept() {
    let emac = emac_setup::H616_EMAC0.iter().map(|w| w.0).chain([emac_setup::H616_EMAC0_STOP.0, emac_setup::SYSCON_EMAC.0])
        .map(|block| match block { emac_setup::Block::Ccu => Unit::Ccu, emac_setup::Block::Pins => Unit::Pins, emac_setup::Block::Syscon => Unit::Syscon } as u8).collect::<BTreeSet<_>>();
    assert_eq!(emac, kept("sun8i_emac"));
    let display = display_ccu::STOP.iter().chain(&display_ccu::OPEN)
        .map(|w| match w.node { display_ccu::Node::Ccu => Unit::Ccu, display_ccu::Node::Syscon => Unit::Syscon } as u8).collect::<BTreeSet<_>>();
    assert_eq!(display, kept("sunxi_display"));
    // The codec's lists name no block: CLOSE, PLL and OPEN go to the CCU, ANALOG to the PRCM's page (codec_open).
    assert!(!codec::CLOSE.is_empty() && !codec::PLL.is_empty() && !codec::OPEN.is_empty() && !codec::ANALOG.is_empty());
    assert_eq!(kept("audio_gw"), BTreeSet::from([Unit::Ccu as u8, Unit::CodecAnalog as u8]));
}

#[test]
fn no_other_service_keeps_a_node() {
    for service in ["", "usb_host", "a733_npu", "sunxi_ve", "a733_gmac", "sunxi_ir", "sunxi_i2c", "aic8800", "rtc", "gpio", "wlan", "sun8i_emac#1"] { assert!(units(service).is_empty(), "{service}"); }
}
