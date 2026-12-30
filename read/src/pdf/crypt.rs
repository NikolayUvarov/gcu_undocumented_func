//! The lock of a PDF file (ISO 32000-1, 7.6; ISO 32000-2, 7.6 for its last kind): the key from a password, an empty one for
//! most files, and texts and streams deciphered by it. What the file asks its reader to forbid is not a lock and is not
//! told here.
use super::file::Refused;
use super::value::{Dict, Value};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::md5::Md5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way { Plain, Rc4, /** With a key made for each object. */ Aes, /** With the file's key itself. */ Aes256 }

pub struct Crypt { key: Vec<u8>, texts: Way, streams: Way, /** Whether the file's description is enciphered too. */ said: bool }

const FILL: [u8; 32] = *b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\x64\x00\x4E\x56\xFF\xFA\x01\x08\x2E\x2E\x00\xB6\xD0\x68\x3E\x80\x2F\x0C\xA9\xFE\x64\x53\x69\x7A";

impl Crypt {
    pub fn new(dict: &Dict, name: &[u8], password: &[u8]) -> Result<Self, Refused> {
        if !dict.get("Filter").is("Standard") { return Err(Refused::Unknown(dict.get("Filter").name().map(|name| String::from_utf8_lossy(name).into_owned()).unwrap_or_default())); }
        let (kind, age) = (dict.get("V").whole().unwrap_or(0), dict.get("R").whole().unwrap_or(0));
        let bits = dict.get("Length").count().unwrap_or(40);
        let said = dict.get("EncryptMetadata").truth() != Some(false);
        let way = |which: &str| -> Result<(Way, usize), Refused> {
            match kind {
                1 => Ok((Way::Rc4, 5)),
                2 | 3 => Ok((Way::Rc4, (bits / 8).clamp(5, 16))),
                4 | 5 => {
                    let Some(name) = dict.get(which).name().filter(|name| *name != b"Identity") else { return Ok((Way::Plain, 16)) };
                    let own = dict.get("CF").dict().and_then(|all| all.get(core::str::from_utf8(name).ok()?).dict().cloned()).unwrap_or_default();
                    match own.get("CFM").name() {
                        Some(b"V2") => Ok((Way::Rc4, own.get("Length").count().map_or(bits / 8, |n| if n >= 40 { n / 8 } else { n }).clamp(5, 16))),
                        Some(b"AESV2") => Ok((Way::Aes, 16)),
                        Some(b"AESV3") => Ok((Way::Aes256, 32)),
                        Some(b"None") | None => Ok((Way::Plain, 16)),
                        Some(name) => Err(Refused::Unknown(String::from_utf8_lossy(name).into_owned())),
                    }
                }
                _ => Err(Refused::Unknown(alloc::format!("kind {}", kind))),
            }
        };
        let ((streams, long), (texts, _)) = (way("StmF")?, way("StrF")?);
        let (owner, user) = (dict.get("O").text().unwrap_or(b""), dict.get("U").text().unwrap_or(b""));
        let key = if kind == 5 {
            let (owners, users) = (dict.get("OE").text().unwrap_or(b""), dict.get("UE").text().unwrap_or(b""));
            whole_key(age, password, owner, user, owners, users).ok_or(Refused::Locked)?
        } else {
            let (Some(owner), Some(_)) = (owner.get(..32), user.get(..16)) else { return Err(Refused::Damaged) };
            let rights = (dict.get("P").whole().unwrap_or(0) as u32).to_le_bytes();
            let long = if kind == 4 { 16 } else { long };
            let of = |password: &[u8]| {
                let mut sum = Md5::default();
                for part in [&filled(password)[..], owner, &rights, name] { sum.update(part); }
                if age >= 4 && !said { sum.update(&[0xFF; 4]); }
                let mut key = sum.finish();
                if age >= 3 { for _ in 0..50 { key = md5(&key[..long]); } }
                key[..long].to_vec()
            };
            let opens = |key: &[u8]| {
                if age < 3 { return rc4(key, &FILL) == user[..user.len().min(32)]; }
                let mut sum = Md5::default();
                sum.update(&FILL);
                sum.update(name);
                turns(key, sum.finish().to_vec(), 0..20)[..] == user[..16]
            };
            // The password given is the user's, or else the owner's, by which the user's is found.
            let own = of(password);
            if opens(&own) { own } else {
                let mut key = md5(&filled(password));
                if age >= 3 { for _ in 0..50 { key = md5(&key[..long]); } }
                let found = if age < 3 { rc4(&key[..long], owner) } else { (0..20).rev().fold(owner.to_vec(), |text, n| rc4(&key[..long].iter().map(|b| b ^ n).collect::<Vec<_>>(), &text)) };
                let own = of(&found);
                if !opens(&own) { return Err(Refused::Locked); }
                own
            }
        };
        Ok(Self { key, texts, streams, said })
    }

    fn open(&self, way: Way, data: &[u8], (number, age): (u32, u16)) -> Vec<u8> {
        if matches!(way, Way::Plain) { return data.into(); }
        if matches!(way, Way::Aes256) { return aes_opened(&self.key, data); }
        let mut sum = Md5::default();
        sum.update(&self.key);
        sum.update(&number.to_le_bytes()[..3]);
        sum.update(&age.to_le_bytes());
        if matches!(way, Way::Aes) { sum.update(b"sAlT"); }
        let key = &sum.finish()[..(self.key.len() + 5).min(16)];
        if matches!(way, Way::Aes) { aes_opened(key, data) } else { rc4(key, data) }
    }

    /// A value with the texts in it deciphered.
    pub fn texts(&self, value: Value, object: (u32, u16)) -> Value {
        match value {
            Value::Text(text) => Value::Text(self.open(self.texts, &text, object).into()),
            Value::List(list) => Value::List(Rc::new(list.iter().map(|one| self.texts(one.clone(), object)).collect())),
            Value::Dict(dict) => Value::Dict(Rc::new(Dict(dict.0.iter().map(|(name, one)| (name.clone(), self.texts(one.clone(), object))).collect()))),
            value => value,
        }
    }

    pub fn stream(&self, data: &[u8], object: (u32, u16), dict: &Dict) -> Vec<u8> {
        if !self.said && dict.get("Type").is("Metadata") { return data.into(); }
        // A stream with a way of its own is one that is left open.
        if [dict.get("Filter"), dict.get("Filter").list().and_then(|list| list.first()).unwrap_or(&Value::Null)].iter().any(|way| way.is("Crypt")) { return data.into(); }
        self.open(self.streams, data, object)
    }
}

fn filled(password: &[u8]) -> [u8; 32] { let mut all = [0; 32]; for (to, from) in all.iter_mut().zip(password.iter().chain(&FILL)) { *to = *from; } all }
fn md5(data: &[u8]) -> [u8; 16] { let mut sum = Md5::default(); sum.update(data); sum.finish() }
fn turns(key: &[u8], text: Vec<u8>, ways: core::ops::Range<u8>) -> Vec<u8> { ways.fold(text, |text, n| rc4(&key.iter().map(|b| b ^ n).collect::<Vec<_>>(), &text)) }

fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut all: [u8; 256] = core::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 { j = j.wrapping_add(all[i]).wrapping_add(key[i % key.len()]); all.swap(i, j as usize); }
    let (mut i, mut j) = (0u8, 0u8);
    data.iter().map(|byte| { i = i.wrapping_add(1); j = j.wrapping_add(all[i as usize]); all.swap(i as usize, j as usize); byte ^ all[all[i as usize].wrapping_add(all[j as usize]) as usize] }).collect()
}

// The key of the last kind of lock: it is in the file, enciphered with a sum of the password.
fn whole_key(age: i64, password: &[u8], owner: &[u8], user: &[u8], owners: &[u8], users: &[u8]) -> Option<Vec<u8>> {
    let password = &password[..password.len().min(127)];
    let (owner, user) = (owner.get(..48)?, user.get(..48)?);
    let sum = |salt: &[u8], more: &[u8]| -> [u8; 32] { let first = mind::sha256::digest(&[password, salt, more].concat()); if age >= 6 { hard(password, first, more) } else { first } };
    let (salted, key) = if sum(&user[32..40], b"") == user[..32] { (sum(&user[40..48], b""), users) } else if sum(&owner[32..40], user) == owner[..32] { (sum(&owner[40..48], user), owners) } else { return None };
    let aes = Aes::new(&salted);
    let mut before = [0u8; 16];
    Some(key.get(..32)?.chunks_exact(16).flat_map(|block| { let block: [u8; 16] = block.try_into().unwrap_or_default(); let open = aes.open(block); let out: [u8; 16] = core::array::from_fn(|i| open[i] ^ before[i]); before = block; out }).collect())
}

// The sum of ISO 32000-2's algorithm 2.B: 64 rounds and more, so that passwords are slow to try.
fn hard(password: &[u8], first: [u8; 32], more: &[u8]) -> [u8; 32] {
    let mut key = first.to_vec();
    let mut round = 0;
    loop {
        let one = [password, &key, more].concat();
        let aes = Aes::new(&key[..16]);
        let mut before: [u8; 16] = key[16..32].try_into().unwrap_or_default();
        let mut text = Vec::with_capacity(64 * one.len());
        for _ in 0..64 { text.extend_from_slice(&one); }
        for block in text.chunks_exact_mut(16) { for (b, a) in block.iter_mut().zip(before) { *b ^= a; } before = aes.close((&*block).try_into().unwrap_or_default()); block.copy_from_slice(&before); }
        key = match text[..16].iter().map(|&b| b as u32).sum::<u32>() % 3 { 0 => mind::sha256::digest(&text).to_vec(), 1 => sha512(&text, true), _ => sha512(&text, false) };
        round += 1;
        if round >= 64 && *text.last().unwrap_or(&0) as u32 <= round - 32 { break; }
    }
    key[..32].try_into().unwrap_or_default()
}

// What was enciphered in a chain of blocks, its first block being the chain's beginning and its last filled up.
fn aes_opened(key: &[u8], data: &[u8]) -> Vec<u8> {
    let Some((first, rest)) = data.split_first_chunk::<16>() else { return Vec::new() };
    let (aes, mut before, mut out) = (Aes::new(key), *first, Vec::with_capacity(rest.len()));
    for block in rest.chunks_exact(16) {
        let block: [u8; 16] = block.try_into().unwrap_or_default();
        let open = aes.open(block);
        out.extend(open.iter().zip(before).map(|(a, b)| a ^ b));
        before = block;
    }
    if let Some(&fill @ 1..=16) = out.last() { out.truncate(out.len() - fill as usize); }
    out
}

/// AES (FIPS 197) with a key of 128 or 256 bits, by tables made once for a key. It opens files that anyone may open, so
/// that its time tells of the data is no matter.
struct Aes { keys: Vec<[u8; 16]>, box_: [u8; 256], back: [u8; 256], /** What a byte of a column gives to all four, on the way back. */ mixed: Vec<[u32; 256]> }

fn twice(a: u8) -> u8 { a << 1 ^ if a & 0x80 != 0 { 0x1B } else { 0 } }
fn times(a: u8, b: u8) -> u8 { let (mut a, mut out) = (a, 0); for i in 0..8 { if b >> i & 1 != 0 { out ^= a; } a = twice(a); } out }

impl Aes {
    fn new(key: &[u8]) -> Self {
        let (mut box_, mut back) = ([0u8; 256], [0u8; 256]);
        // The inverses go through all of the field's numbers by 3 and by its inverse.
        let (mut p, mut q) = (1u8, 1u8);
        loop {
            p ^= twice(p);
            q ^= q << 1; q ^= q << 2; q ^= q << 4;
            if q & 0x80 != 0 { q ^= 0x09; }
            box_[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
            if p == 1 { break; }
        }
        box_[0] = 0x63;
        for (i, &b) in box_.iter().enumerate() { back[b as usize] = i as u8; }
        let words = key.len() / 4;
        let mut all: Vec<[u8; 4]> = key.chunks_exact(4).map(|four| [four[0], four[1], four[2], four[3]]).collect();
        let mut round = 1u8;
        for i in words..4 * (words + 7) {
            let mut word = all[i - 1];
            if i % words == 0 { word.rotate_left(1); word = word.map(|b| box_[b as usize]); word[0] ^= round; round = twice(round); }
            else if words > 6 && i % words == 4 { word = word.map(|b| box_[b as usize]); }
            for (a, b) in word.iter_mut().zip(all[i - words]) { *a ^= b; }
            all.push(word);
        }
        let mixed = (0..4).map(|place| core::array::from_fn(|b| u32::from_le_bytes([0, 1, 2, 3].map(|row| times(b as u8, [14, 9, 13, 11][(row + 4 - place) % 4]))))).collect();
        Self { keys: all.chunks_exact(4).map(|four| core::array::from_fn(|i| four[i / 4][i % 4])).collect(), box_, back, mixed }
    }

    fn close(&self, block: [u8; 16]) -> [u8; 16] {
        let mut all: [u8; 16] = core::array::from_fn(|i| block[i] ^ self.keys[0][i]);
        let last = self.keys.len() - 1;
        for (round, key) in self.keys.iter().enumerate().skip(1) {
            let moved: [u8; 16] = core::array::from_fn(|i| self.box_[all[(i + 4 * (i % 4)) % 16] as usize]);
            all = if round == last { moved } else { core::array::from_fn(|i| { let of = |n: usize| moved[i / 4 * 4 + (i + n) % 4]; twice(of(0)) ^ twice(of(1)) ^ of(1) ^ of(2) ^ of(3) }) };
            for (a, b) in all.iter_mut().zip(key) { *a ^= b; }
        }
        all
    }

    fn open(&self, block: [u8; 16]) -> [u8; 16] {
        let last = self.keys.len() - 1;
        let mut all: [u8; 16] = core::array::from_fn(|i| block[i] ^ self.keys[last][i]);
        for round in (0..last).rev() {
            let key = &self.keys[round];
            let open: [u8; 16] = core::array::from_fn(|i| self.back[all[(i + 16 - 4 * (i % 4)) % 16] as usize] ^ key[i]);
            if round == 0 { return open; }
            for column in 0..4 {
                let word = (0..4).fold(0, |word, row| word ^ self.mixed[row][open[4 * column + row] as usize]);
                all[4 * column..4 * column + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
        all
    }
}

// SHA-512, or SHA-384, which begins otherwise and is cut short (FIPS 180-4). The constants are the first 64 bits of the
// parts of the roots of the first primes.
fn sha512(data: &[u8], short: bool) -> Vec<u8> {
    let primes: Vec<u64> = (2..410).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0)).collect();
    let mut state: [u64; 8] = core::array::from_fn(|i| if short { root(primes[i + 8], 2) } else { root(primes[i], 2) });
    let steps: [u64; 80] = core::array::from_fn(|i| root(primes[i], 3));
    let mut all = data.to_vec();
    all.push(0x80);
    all.resize((all.len() + 16).div_ceil(128) * 128 - 8, 0);
    all.extend((data.len() as u64 * 8).to_be_bytes());
    for block in all.chunks_exact(128) {
        let mut words = [0u64; 80];
        for (word, eight) in words.iter_mut().zip(block.chunks_exact(8)) { *word = u64::from_be_bytes(eight.try_into().unwrap_or_default()); }
        for i in 16..80 {
            let (a, b) = (words[i - 15], words[i - 2]);
            words[i] = words[i - 16].wrapping_add(a.rotate_right(1) ^ a.rotate_right(8) ^ a >> 7).wrapping_add(words[i - 7]).wrapping_add(b.rotate_right(19) ^ b.rotate_right(61) ^ b >> 6);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..80 {
            let one = h.wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41)).wrapping_add(e & f ^ !e & g).wrapping_add(steps[i]).wrapping_add(words[i]);
            let two = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39)).wrapping_add(a & b ^ a & c ^ b & c);
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(one), c, b, a, one.wrapping_add(two));
        }
        for (to, one) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) { *to = to.wrapping_add(one); }
    }
    let mut out: Vec<u8> = state.iter().flat_map(|word| word.to_be_bytes()).collect();
    if short { out.truncate(48); }
    out
}

// The first 64 bits after the point of a square or a cube root, bit by bit.
fn root(n: u64, degree: u32) -> u64 {
    // The root of n * 2^(64 * degree), whose last 64 bits are asked for: products of 256 bits in halves.
    let fits = |x: u128| -> bool {
        let square = wide(x, x);
        let whole = if degree == 2 { square } else { let (high, low) = square; let (a, b) = wide(low, x); let (c, d) = wide(high, x); if c != 0 { return false; } let Some(sum) = d.checked_add(a) else { return false }; (sum, b) };
        whole.0 < (n as u128) << (64 * degree - 128)
    };
    let mut x = 0u128;
    for bit in (0..70).rev() { if fits(x | 1 << bit) { x |= 1 << bit; } }
    x as u64
}
// A product as its upper and lower 128 bits.
fn wide(a: u128, b: u128) -> (u128, u128) {
    const HALF: u128 = u64::MAX as u128;
    let (a1, a0, b1, b0) = (a >> 64, a & HALF, b >> 64, b & HALF);
    let low = a0 * b0;
    let middle = a1 * b0 + (low >> 64);
    let other = a0 * b1 + (middle & HALF);
    (a1 * b1 + (middle >> 64) + (other >> 64), other << 64 | low & HALF)
}
