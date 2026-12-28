// 800-LNK-0062: linkproto's cobs.rs and crc.rs, copied unchanged (tools/rattle/check.sh compares them), with known-answer tests.
pub mod cobs;
pub mod crc;

#[cfg(test)]
mod tests {
    use crate::{cobs, crc};

    #[test]
    fn crc32c_check_value() {
        assert_eq!(crc::crc32c(b"123456789"), 0xE306_9283);
        assert_eq!(crc::crc32c(b""), 0);
        assert_eq!(crc::update(crc::crc32c(b"1234"), b"56789"), 0xE306_9283);
    }

    #[test]
    fn cobs_known_answers() {
        let cases: [(&[u8], &[u8]); 5] = [
            (b"", &[0x01]),
            (&[0x00], &[0x01, 0x01]),
            (&[0x00, 0x00], &[0x01, 0x01, 0x01]),
            (&[0x11, 0x22, 0x00, 0x33], &[0x03, 0x11, 0x22, 0x02, 0x33]),
            (&[0x11, 0x00, 0x00, 0x00], &[0x02, 0x11, 0x01, 0x01, 0x01]),
        ];
        for (raw, enc) in cases {
            let mut out = [0u8; 16];
            let n = cobs::encode(raw, &mut out).unwrap();
            assert_eq!(&out[..n], enc);
            let mut back = [0u8; 16];
            let m = cobs::decode(enc, &mut back).unwrap();
            assert_eq!(&back[..m], raw);
        }
    }

    #[test]
    fn cobs_round_trip_long_runs() {
        let mut raw = [0u8; 600];
        let mut i = 0;
        while i < raw.len() {
            raw[i] = if i % 300 == 299 { 0 } else { (i % 251) as u8 + 1 };
            i += 1;
        }
        let mut enc = [0u8; 620];
        let n = cobs::encode(&raw, &mut enc).unwrap();
        assert!(n <= cobs::max_encoded(raw.len()));
        assert!(enc[..n].iter().all(|&b| b != 0));
        let mut back = [0u8; 600];
        assert_eq!(cobs::decode(&enc[..n], &mut back), Some(600));
        assert!(back == raw);
    }

    #[test]
    fn cobs_refuses_bad_input() {
        let mut out = [0u8; 8];
        assert_eq!(cobs::decode(&[0x00], &mut out), None);
        assert_eq!(cobs::decode(&[0x05, 0x11], &mut out), None);
        assert_eq!(cobs::encode(&[1, 2, 3], &mut []), None);
        assert_eq!(cobs::encode(&[1, 2, 3], &mut out[..2]), None);
    }
}
