// One owner, one pass through the authenticated JR510 input (100005-KRN-0383).
pub const BYTES: usize = 10 << 20;

pub trait Words {
    fn bytes(&self) -> usize;
    fn read(&self, at: usize) -> u32;
    fn clear(&self, at: usize);
}

pub struct Input<M: Words> {
    region: M,
    next: usize,
}

impl<M: Words> Input<M> {
    pub fn checked(region: M) -> Option<Self> {
        (region.bytes() == BYTES).then(|| Self { region, next: 0 })
    }

    pub fn consume(&mut self, dst: &mut [u8]) -> bool {
        if dst.len() % 4 != 0 || dst.len() > BYTES - self.next { return false; }
        for word in dst.chunks_exact_mut(4) {
            word.copy_from_slice(&self.region.read(self.next).to_le_bytes());
            self.region.clear(self.next);
            self.next += 4;
        }
        true
    }
}

// A disabled service, failed allocation or refused grant can leave a suffix unread.
impl<M: Words> Drop for Input<M> {
    fn drop(&mut self) {
        for at in (self.next..BYTES).step_by(4) { self.region.clear(at); }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}
