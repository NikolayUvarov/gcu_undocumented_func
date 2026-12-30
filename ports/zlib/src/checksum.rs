#![forbid(unsafe_code)]
//! Pure safe Rust Adler-32 (RFC 1950) and IEEE CRC-32 (RFC 1952) with `combine` operations (`650-DEV-0007`).

const ADLER_BASE: u32 = 65_521;
const ADLER_NMAX: usize = 5_552;

pub fn adler32_update(adler: u32, mut data: &[u8]) -> u32 {
    let mut s1 = adler & 0xFFFF;
    let mut s2 = (adler >> 16) & 0xFFFF;

    while !data.is_empty() {
        let take = data.len().min(ADLER_NMAX);
        for &b in &data[..take] {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= ADLER_BASE;
        s2 %= ADLER_BASE;
        data = &data[take..];
    }
    (s2 << 16) | s1
}

pub fn adler32_combine_u32(adler1: u32, adler2: u32, len2: i64) -> u32 {
    if len2 < 0 {
        return 0xFFFF_FFFF;
    }
    let rem = (len2.rem_euclid(i64::from(ADLER_BASE))) as u64;
    let mut sum1 = u64::from(adler1 & 0xFFFF);
    let mut sum2 = (rem * sum1) % u64::from(ADLER_BASE);
    sum1 += u64::from(adler2 & 0xFFFF) + u64::from(ADLER_BASE) - 1;
    sum2 += u64::from((adler1 >> 16) & 0xFFFF) + u64::from((adler2 >> 16) & 0xFFFF) + u64::from(ADLER_BASE) - rem;

    let base = u64::from(ADLER_BASE);
    sum1 %= base;
    sum2 %= base;
    ((sum2 as u32) << 16) | (sum1 as u32)
}

const fn build_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            if (c & 1) != 0 {
                c = (c >> 1) ^ 0xEDB8_8320;
            } else {
                c >>= 1;
            }
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = build_crc32_table();

pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in data {
        let idx = ((c ^ u32::from(b)) & 0xFF) as usize;
        c = (c >> 8) ^ CRC32_TABLE[idx];
    }
    !c
}

fn gf2_matrix_times(mat: &[u32; 32], mut vec: u32) -> u32 {
    let mut sum = 0u32;
    let mut i = 0usize;
    while vec != 0 {
        if (vec & 1) != 0 {
            sum ^= mat[i];
        }
        vec >>= 1;
        i += 1;
    }
    sum
}

fn gf2_matrix_square(square: &mut [u32; 32], mat: &[u32; 32]) {
    for n in 0..32 {
        square[n] = gf2_matrix_times(mat, mat[n]);
    }
}

pub fn crc32_combine_u32(mut crc1: u32, crc2: u32, len2: i64) -> u32 {
    if len2 <= 0 {
        return crc1;
    }
    let mut even = [0u32; 32];
    let mut odd = [0u32; 32];

    odd[0] = 0xEDB8_8320;
    let mut row = 1u32;
    for slot in odd.iter_mut().skip(1) {
        *slot = row;
        row <<= 1;
    }
    gf2_matrix_square(&mut even, &odd);
    gf2_matrix_square(&mut odd, &even);

    let mut n = len2 as u64;
    while n != 0 {
        gf2_matrix_square(&mut even, &odd);
        if (n & 1) != 0 {
            crc1 = gf2_matrix_times(&even, crc1);
        }
        n >>= 1;
        if n == 0 {
            break;
        }
        gf2_matrix_square(&mut odd, &even);
        if (n & 1) != 0 {
            crc1 = gf2_matrix_times(&odd, crc1);
        }
        n >>= 1;
    }
    crc1 ^ crc2
}
