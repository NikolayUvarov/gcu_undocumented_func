//! The numbers the loader gives the images it starts (000-KRN-0434): SPAWN shares read-only segments between children of
//! one spawner that it started with one number, so one number stands for one content, known here by its SHA-256.

pub const DIGEST: usize = 32;

/// The last `N` contents started, the newest first. A content that fell out gets a new number, so its next instance
/// shares nothing with one still running: memory, never a wrong page.
pub struct Images<const N: usize> { kept: [([u8; DIGEST], u32); N], used: usize, last: u32 }

impl<const N: usize> Images<N> {
    pub const fn new() -> Self { Images { kept: [([0; DIGEST], 0); N], used: 0, last: 0 } }

    /// The number of the image with `digest`, from 1; 0, which shares nothing, once every number was given. No number
    /// is given twice.
    pub fn number(&mut self, digest: &[u8; DIGEST]) -> u32 {
        let at = match self.kept[..self.used].iter().position(|(kept, _)| kept == digest) {
            Some(at) => at,
            None => {
                let Some(next) = self.last.checked_add(1) else { return 0 };
                self.last = next;
                self.used = (self.used + 1).min(N);
                self.kept[self.used - 1] = (*digest, next);
                self.used - 1
            }
        };
        self.kept[..=at].rotate_right(1);
        self.kept[0].1
    }
}
