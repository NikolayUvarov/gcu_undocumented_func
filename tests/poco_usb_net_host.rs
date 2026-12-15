//! Run with rustc --edition=2021 --test tests/poco_usb_net_host.rs.
#[path = "../usb_serial/src/usb_ether.rs"] mod usb_ether;
use usb_ether::*;

fn packet(bytes: &[u8]) -> Vec<u8> {
    let mut out = [0; ENCODED];
    let n = encode(bytes, &mut out).unwrap();
    out[..n].to_vec()
}

#[test]
fn boundaries_and_usb_packet_sizes() {
    for len in [14, 64, 512, MAX] {
        let frame: Vec<_> = [0x7e, 0x7d, 0, 0xff].into_iter().cycle().take(len).collect();
        let bytes = packet(&frame);
        for size in [1, 64, 512, 4096] {
            let mut d = Decoder::new();
            let mut got = 0;
            for chunk in bytes.repeat(2).chunks(size) {
                for &b in chunk {
                    if let Some(one) = d.feed(b).unwrap() { assert_eq!(one, frame); got += 1; }
                }
            }
            assert_eq!(got, 2);
        }
    }
    for n in [0, 13, MAX + 1] { assert!(encode(&vec![0; n], &mut [0; ENCODED]).is_none()); }
}

#[test]
fn errors_resynchronize_and_reset_discards_the_prefix() {
    let frame = [4; 19];
    let good = packet(&frame);
    let mut crc = good.clone();
    crc[3] ^= 1;
    let mut version = good.clone();
    version[1] = 2;
    for bad in [crc, version, vec![126, 125, 126], vec![126, 125, 0], vec![126, 1], {
        let mut v = vec![126]; v.extend([3; MAX + 6]); v
    }] {
        let mut d = Decoder::new();
        let (mut errors, mut got) = (0, 0);
        for b in bad.into_iter().chain(good.iter().copied()) {
            match d.feed(b) {
                Ok(Some(actual)) => { assert_eq!(frame, actual); got += 1; }
                Err(()) => errors += 1,
                Ok(None) => (),
            }
        }
        assert_eq!((errors, got), (1, 1));
    }
    let mut d = Decoder::new();
    for b in &good[6..] { assert!(d.feed(*b).unwrap().is_none()); }
}
