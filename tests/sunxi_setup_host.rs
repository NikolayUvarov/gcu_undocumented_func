//! init's copies of the writes DRV's drivers ask for (100004-KRN-0316, 0317): equal to the drivers' own tables, which
//! their host tests check against models (tests/sunxi_codec_host.rs, tests/sunxi_ir_host.rs). Values, not hardware.
#![allow(dead_code)]
#[path = "../common/sunxi_codec_setup.rs"]
mod setup;
#[path = "../audio_gw/src/kept.rs"]
mod kept;
#[path = "../audio_gw/src/levels.rs"]
mod levels;
#[path = "../audio_gw/src/sunxi_dma.rs"]
mod sunxi_dma;
#[path = "../audio_gw/src/tail.rs"]
mod tail;
#[path = "../audio_gw/src/sunxi_codec.rs"]
mod sunxi_codec;

#[test]
fn inits_codec_writes_are_the_drivers() {
    let rate = sunxi_codec::rate(48_000).unwrap();
    assert_eq!(setup::PLL, sunxi_codec::init::pll_writes(&rate));
    assert_eq!(setup::PLL_48K, sunxi_codec::PLL_48K);
    assert_eq!(setup::OPEN, sunxi_codec::init::OPEN);
    assert_eq!(setup::CLOSE, sunxi_codec::init::CLOSE);
    assert_eq!(setup::ANALOG, sunxi_codec::init::ANALOG);
    for &(address, value) in &setup::ANALOG { assert_eq!(setup::analog_steps(address, value), sunxi_codec::init::analog_steps(address, value)); }
    assert_eq!((setup::PLL_LOCK, setup::IN_PAGE), (sunxi_codec::init::PLL_LOCK, sunxi_codec::IN_PAGE));
    assert_eq!(setup::CODEC, sunxi_codec::COMPATIBLE.as_bytes());
    // DRV's request in words: PLL_AUDIO off with its factors (mask 0x810F7F1F, value 0x00035514), then on.
    assert_eq!(setup::PLL[0], (0x008, 0x810F_7F1F, 0x0003_5514));
    // The region init grants is at least what the gateway uses.
    assert!((33 + 17) * 4096 >= sunxi_codec::DMA_BYTES);
}
