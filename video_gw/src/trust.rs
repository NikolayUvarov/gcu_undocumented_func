// Whether a stream's frames go to the video engine (205-DRV-0186). The gateway decodes itself each frame the engine did
// not, so one bad frame costs time only; an engine that fails FAILURES times in a row is not asked for the stream again,
// nor for a kind of picture it does not decode, which all of a camera's frames are. No system calls:
// tests/video_gw_host.rs.
const FAILURES: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trust { pub decoded: u32, pub failures: u32, row: u32, pub refused: &'static str }

impl Trust {
    pub fn asks(&self) -> bool { self.refused.is_empty() }
    pub fn decoded(&mut self) { self.decoded += 1; self.row = 0; }
    pub fn failed(&mut self) {
        (self.failures, self.row) = (self.failures + 1, self.row + 1);
        if self.row == FAILURES { self.refused = "IT FAILED EIGHT TIMES IN A ROW"; }
    }
    pub fn never(&mut self, why: &'static str) { self.refused = why; }
}
