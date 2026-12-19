//! Bounded POCO PLL and DSI supply observations for 100005-MOB-0069.
const BASES: [u16; 4] = [0x4b00, 0x4100, 0x4200, 0x5100];
const TIMES: [usize; 10] = [2000, 8000, 10000, 12000, 16000, 20000, 24000, 28000, 32000, 45000];

pub struct Probe(usize);

impl Probe {
    pub const fn new() -> Self { Self(0) }
    pub fn active(&self) -> bool { self.0 < TIMES.len() }

    // Skip missed samples when no client called. Stop at the first unexpected reply.
    pub fn sample(&mut self, ms: usize, mut read: impl FnMut(u16) -> Option<u8>) -> Option<Result<[u32; BASES.len()], u16>> {
        if ms < *TIMES.get(self.0)? { return None; }
        self.0 = TIMES.len();
        let mut words = [0u32; BASES.len()];
        for (word, base) in words.iter_mut().zip(BASES) {
            for offset in [4, 5, 0x46, 8] {
                let addr = base + offset;
                let Some(byte) = read(addr) else { return Some(Err(addr)); };
                if byte == 0xff || (offset == 4 && !matches!(byte, 4 | 0x21)) {
                    return Some(Err(addr));
                }
                *word = *word << 8 | byte as u32;
            }
        }
        self.0 = TIMES.partition_point(|&t| t <= ms);
        Some(Ok(words))
    }
}
