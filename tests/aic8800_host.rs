// Model of the two A733 SDIO functions. No firmware, power transitions or radio transmissions.
#![allow(dead_code)]
#[path = "../sunxi_mmc/src/host.rs"] mod host;
#[path = "../sunxi_mmc/src/sdio.rs"] mod sdio;
#[path = "sdio_model.rs"] mod model;
#[path = "../aic8800/src/identify.rs"] mod identify;

use identify::{probe, Error, D80};
struct Unopened;
impl model::Function for Unopened {
    fn read(&mut self, _: u32) -> u8 { panic!("function accessed before identification") }
    fn write(&mut self, _: u32, _: u8) { panic!("function modified before identification") }
}
fn selected() -> (model::TestHost, sdio::Card) {
    let mut card = model::Card::new(0, 0, vec![Box::new(Unopened), Box::new(Unopened)]);
    for n in 1..=2 {
        let at = model::CIS_AT + card.cis.len() as u32;
        card.fbr[n][0] = 7;
        card.fbr[n][9..12].copy_from_slice(&at.to_le_bytes()[..3]);
        card.cis.extend_from_slice(&[0x00, 0x81, 1, 0x05, 0x20, 4, 0xa1, 0xc8, 0x82, (n - 1) as u8, 0xff]);
    }
    let mut host = model::host(card, model::Faults::default());
    let card = sdio::init(&mut host, sdio::Clocks { ident: 65, data: 1 }, true).unwrap();
    host.bus.seen.clear();
    (host, card)
}
#[test]
fn two_independent_manufacturer_tuples_by_cmd52_read_only() {
    let (mut host, card) = selected();
    assert_eq!(probe(&mut host, &card), Ok(D80 { wlan: 1, bsp: 2 }));
    assert_eq!(host.bus.card.cccr[2], 0);
    assert!(host.bus.seen.iter().all(|cmd| cmd.index == 52 && cmd.arg >> 28 == 0));
}
#[test]
fn no_combination_card_wrong_function_or_shared_identity() {
    let (mut host, card) = selected();
    for bad in [sdio::Card { memory: true, ..card }, sdio::Card { functions: 1, ..card }, sdio::Card { rca: 0, ..card }] {
        assert_eq!(probe(&mut host, &bad), Err(Error::Topology));
    }
    assert!(host.bus.seen.is_empty());
    let first = host.bus.card.fbr[1];
    host.bus.card.fbr[2] = first;
    assert_eq!(probe(&mut host, &card), Err(Error::Identity));
    host.bus.card.fbr[1][0] = 0x0f;
    assert_eq!(probe(&mut host, &card), Err(Error::Class));
}
#[test]
fn malformed_cis_stops_before_out_of_range_or_bulk_io() {
    for addr in [0, sdio::CIS_START - 1, sdio::CIS_END + 1, 0xffffff] {
        let (mut host, card) = selected();
        host.bus.card.fbr[1][9..12].copy_from_slice(&addr.to_le_bytes()[..3]);
        assert_eq!(probe(&mut host, &card), Err(Error::Pointer));
        assert_eq!(host.bus.seen.len(), 4);
    }
    for malformed in [&[0x20, 3, 1, 2, 3, 0xff][..], &[0x20,4,1,2,3,4,0x20,4,1,2,3,4,0xff], &[0; 65]] {
        let (mut host, card) = selected();
        let start = host.bus.card.cis.len() - 22;
        host.bus.card.cis.truncate(start);
        host.bus.card.cis.extend_from_slice(malformed);
        assert_eq!(probe(&mut host, &card), Err(Error::Tuple));
        assert!(host.bus.seen.len() <= 68);
    }
    let (mut host, card) = selected();
    host.bus.faults.stuck = Some(52);
    assert!(matches!(probe(&mut host, &card), Err(Error::Bus(_))));
}
