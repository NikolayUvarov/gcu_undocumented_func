// 000-LNK-0063: reads stdin, prints its COBS encoding in hex and its CRC-32C, with linkproto's cobs.rs and crc.rs.
mod cobs;
mod crc;

use std::io;

const DIGITS: &[u8; 16] = b"0123456789abcdef";

fn write_all(mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        match io::write(1, bytes) {
            Ok(0) | Err(_) => return false,
            Ok(n) => bytes = &bytes[n..],
        }
    }
    true
}

fn main() -> u8 {
    let mut input: Vec<u8> = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        match io::read(0, &mut buffer) {
            Ok(0) => break,
            Ok(n) => input.extend_from_slice(&buffer[..n]),
            Err(_) => return 2,
        }
    }
    let mut encoded = vec![0u8; input.len() + input.len() / 254 + 2];
    let n = match cobs::encode(&input, &mut encoded) { Some(n) => n, None => return 3 };
    let mut line: Vec<u8> = Vec::new();
    line.extend_from_slice(b"COBS ");
    for &b in &encoded[..n] {
        line.push(DIGITS[(b >> 4) as usize]);
        line.push(DIGITS[(b & 15) as usize]);
    }
    line.extend_from_slice(b"\nCRC32C ");
    let c = crc::crc32c(&input);
    let mut shift = 32;
    while shift > 0 {
        shift -= 4;
        line.push(DIGITS[((c >> shift) & 15) as usize]);
    }
    line.extend_from_slice(b"\nBYTES ");
    let mut digits = [0u8; 20];
    let (mut k, mut v) = (0, input.len());
    loop { digits[k] = b'0' + (v % 10) as u8; k += 1; v /= 10; if v == 0 { break; } }
    while k > 0 { k -= 1; line.push(digits[k]); }
    line.push(b'\n');
    if write_all(&line) { 0 } else { 1 }
}
