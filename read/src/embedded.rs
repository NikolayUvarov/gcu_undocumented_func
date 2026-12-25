//! The fonts an EPUB book brings (266-APP-0326): a font turned about so that it is of no use outside its book is turned
//! back by the book's own name (EPUB 3.3, "Font Obfuscation", and the older way of Adobe's), and one packed for the web is
//! unpacked. No system calls: tested on the host by tests/read_page_host.rs.
use alloc::string::String;
use alloc::vec::Vec;
use mind::opentype;

/// The largest font that is read.
pub const LARGEST: usize = 8 << 20;

/// The two ways a font is turned about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turned { Epub, Adobe }

impl Turned {
    pub fn named(algorithm: &[u8]) -> Option<Self> {
        match algorithm { b"http://www.idpf.org/2008/embedding" => Some(Self::Epub), b"http://ns.adobe.com/pdf/enc#RC" => Some(Self::Adobe), _ => None }
    }
}

/// Which files of a book are turned about, and the names the book has, the one it is known by first.
#[derive(Default)]
pub struct Hidden { pub files: Vec<(String, Turned)>, pub names: Vec<String> }

impl Hidden {
    /// The font of a file as programs know it, or why there is none.
    pub fn font(&self, path: &str, mut bytes: Vec<u8>) -> Result<Vec<u8>, &'static str> {
        if let Some(&(_, way)) = self.files.iter().find(|file| file.0 == path).filter(|_| !known(&bytes)) {
            let turned = |bytes: &mut [u8], key: &[u8], most: usize| for (byte, key) in bytes.iter_mut().take(most).zip(key.iter().cycle()) { *byte ^= key; };
            let mut back = |key: &[u8], most: usize| { turned(&mut bytes, key, most); let right = known(&bytes); if !right { turned(&mut bytes, key, most); } right };
            let found = match way {
                // The name the book is known by first; the font's first bytes tell which one is right.
                Turned::Epub => self.names.iter().any(|name| { let bare: Vec<u8> = name.bytes().filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n')).collect(); back(&sha1(&bare), 1040) }),
                Turned::Adobe => self.names.iter().filter_map(|name| uuid(name)).any(|key| back(&key, 1024)),
            };
            if !found { return Err("is hidden, and not by a name of the book"); }
        }
        match bytes.get(..4) {
            Some(b"wOFF") => opentype::unpacked(&bytes, LARGEST).map_err(|_| "is packed for the web, and is damaged"),
            Some(b"wOF2") => Err("is packed for the web another way (WOFF2)"),
            _ if known(&bytes) => Ok(bytes),
            _ => Err("is no TrueType or OpenType font"),
        }
    }
}

// Whether a file begins as a font does.
fn known(bytes: &[u8]) -> bool { matches!(bytes.get(..4), Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf" | b"wOFF" | b"wOF2")) }

// The bytes of a name that is a UUID.
fn uuid(name: &str) -> Option<[u8; 16]> {
    let digits: Vec<u8> = name.trim().rsplit(':').next()?.bytes().filter(|&b| b != b'-').collect();
    if digits.len() != 32 { return None; }
    let mut key = [0; 16];
    for (to, two) in key.iter_mut().zip(digits.chunks(2)) { *to = u8::from_str_radix(core::str::from_utf8(two).ok()?, 16).ok()?; }
    Some(key)
}

// SHA-1 (FIPS 180-4), which that way of hiding a font is told by; it guards nothing here.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut all = data.to_vec();
    all.push(0x80);
    all.resize((all.len() + 8).div_ceil(64) * 64 - 8, 0);
    all.extend((data.len() as u64 * 8).to_be_bytes());
    for block in all.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (word, four) in words.iter_mut().zip(block.chunks_exact(4)) { *word = u32::from_be_bytes([four[0], four[1], four[2], four[3]]); }
        for i in 16..80 { words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1); }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in words.into_iter().enumerate() {
            let (f, k) = match i / 20 { 0 => (b & c | !b & d, 0x5A82_7999), 1 => (b ^ c ^ d, 0x6ED9_EBA1), 2 => (b & c | b & d | c & d, 0x8F1B_BCDC), _ => (b ^ c ^ d, 0xCA62_C1D6u32) };
            let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (to, one) in state.iter_mut().zip([a, b, c, d, e]) { *to = to.wrapping_add(one); }
    }
    let mut out = [0; 20];
    for (to, word) in out.chunks_exact_mut(4).zip(state) { to.copy_from_slice(&word.to_be_bytes()); }
    out
}
