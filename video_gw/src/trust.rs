// Whether a stream's frames go to the video engine (205-DRV-0186). The gateway decodes itself each frame the engine did
// not, so one bad frame costs time only. An engine that fails FAILURES times in a row is let alone for AGAIN_NS, then asked
// with one frame: its service may have been started again meanwhile. It is never asked again for a kind of picture it does not
// decode, which all of a camera's frames are. No system calls: tests/video_gw_host.rs.
const FAILURES: u32 = 8;
pub const AGAIN_NS: u64 = 30_000_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trust { pub decoded: u32, pub failures: u32, row: u32, pub refused: &'static str, again_ns: u64 }

impl Trust {
    pub fn asks(&self, now: u64) -> bool { self.refused.is_empty() || self.for_now() && now >= self.again_ns }
    /// Whether a refusal ends by itself.
    pub fn for_now(&self) -> bool { self.again_ns != 0 }
    pub fn decoded(&mut self) { *self = Trust { decoded: self.decoded + 1, failures: self.failures, ..Trust::default() }; }
    pub fn failed(&mut self, now: u64) {
        (self.failures, self.row) = (self.failures + 1, self.row + 1);
        if self.row >= FAILURES { (self.refused, self.again_ns) = ("IT FAILED EIGHT TIMES IN A ROW", now + AGAIN_NS); }
    }
    pub fn never(&mut self, why: &'static str) { (self.refused, self.again_ns) = (why, 0); }
}
