// MIND-LOG 1 (100005-KRN-0374), shared by klog and the host tests of the JR510 U-Boot reader's rules.
pub const HEADER: usize = 64;
const MAGIC: u64 = u64::from_le_bytes(*b"MIND-LOG");
const CLOSED: u64 = 1;

// Offsets are relative to the reserved range. Words are naturally aligned, little-endian.
pub trait Storage {
    fn word(&mut self, offset: usize, value: u64);
    fn byte(&mut self, offset: usize, value: u8);
    fn barrier(&mut self);
}

pub struct Ring {
    size: usize,
    written: u64,
}

impl Ring {
    pub fn begin(mem: &mut impl Storage, bytes: usize) -> Option<Self> {
        if bytes <= HEADER { return None; }
        let size = bytes - HEADER;
        mem.word(0, 0);
        mem.barrier();
        mem.word(8, 1 | ((HEADER as u64) << 32));
        mem.word(16, size as u64);
        mem.word(24, 0);
        mem.word(32, MAGIC);
        mem.word(40, u64::from_le_bytes(*b"kernel\0\0"));
        mem.word(48, 0);
        mem.word(56, 0);
        mem.barrier();
        mem.word(0, MAGIC);
        mem.barrier();
        Some(Self { size, written: 0 })
    }

    pub fn append(&mut self, mem: &mut impl Storage, bytes: &[u8]) {
        if bytes.is_empty() { return; }
        let Some(next) = self.written.checked_add(bytes.len() as u64) else { return };
        // A reset while overwriting the oldest bytes must not validate a mixture against the old count.
        if next > self.size as u64 {
            mem.word(32, !(self.written ^ MAGIC));
            mem.barrier();
        }
        let mut pos = (self.written % self.size as u64) as usize;
        for &byte in bytes {
            mem.byte(HEADER + pos, byte);
            pos += 1;
            if pos == self.size { pos = 0; }
        }
        mem.barrier();
        mem.word(24, next);
        mem.word(32, next ^ MAGIC);
        mem.barrier();
        self.written = next;
    }

    pub fn gap(&mut self, mem: &mut impl Storage, mut lost: u64) {
        if lost == 0 { return; }
        let mut decimal = [0u8; 20];
        let mut p = decimal.len();
        while lost != 0 {
            p -= 1;
            decimal[p] = b'0' + (lost % 10) as u8;
            lost /= 10;
        }
        self.append(mem, b"\nMIND-LOG: DROPPED ");
        self.append(mem, &decimal[p..]);
        self.append(mem, b" BYTES\n");
    }

    pub fn close(self, mem: &mut impl Storage) {
        mem.word(56, CLOSED);
        mem.barrier();
    }
}

/// A snapshot in ordinary memory, using mind_log_block's validation and mind_log_text's order.
#[cfg(test)]
pub fn read(block: &[u8]) -> Option<(bool, &[u8], &[u8])> {
    let word = |at| Some(u64::from_le_bytes(block.get(at..at + 8)?.try_into().ok()?));
    if word(0)? != MAGIC || word(8)? != 1 | ((HEADER as u64) << 32) { return None; }
    let (size, written) = (word(16)?, word(24)?);
    if size == 0 || size > block.len().checked_sub(HEADER)? as u64 || word(32)? != written ^ MAGIC { return None; }
    let kept = size.min(written);
    let first = ((written - kept) % size) as usize;
    let ring = &block[HEADER..HEADER + kept as usize];
    Some((word(56)? & CLOSED != 0, &ring[first..], &ring[..first]))
}
