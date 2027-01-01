// The counters the 802.11 microcode keeps in shared memory (550-DRV-0182): what the receiver began to take for a frame, what
// it gave up, and the beacons it saw. They tell air full of something else from a receiver that hears nothing. Their places
// are those of Linux's brcmsmac (ISC, `struct macstat`), checked against the driver's own counts on the MacBook Pro's
// BCM4331 with microcode 784.2 (MC-12.1). Plain logic, no hardware, so a host test drives it.

// Where the counters used here lie in shared memory, in the order of Counters' fields. Each is 16 bits and wraps.
pub const PLACES: [u32; 10] = [0x110, 0x10E, 0x158, 0x10C, 0x15E, 0x12E, 0x132, 0x134, 0x11C, 0x13A];
// How often they are taken: false starts pass 7,000 in 10 s on a quiet channel, so a counter could wrap within a period.
pub const TAKE_MS: u64 = 1000;

// Frames begun; false starts (a carrier sensed and no frame there) and bad PLCP headers, OFDM's and CCK's; the network's
// beacons and other networks'; waits for an answer that ran out; acknowledgements to us; the receive FIFO's overflows.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counters {
    pub begun: u32, pub false_ofdm: u32, pub false_cck: u32, pub bad_plcp_ofdm: u32, pub bad_plcp_cck: u32,
    pub beacons: u32, pub others_beacons: u32, pub no_answer: u32, pub acks: u32, pub overflows: u32,
}

// The counters as last read, and what they grew by since the period began.
#[derive(Clone, Copy, Default)]
pub struct Growth { last: [u16; PLACES.len()], sums: [u32; PLACES.len()] }

impl Growth {
    // From counters read now: nothing has grown yet.
    pub fn from(now: [u16; PLACES.len()]) -> Self { Self { last: now, sums: [0; PLACES.len()] } }
    pub fn take(&mut self, now: [u16; PLACES.len()]) {
        for ((sum, last), now) in self.sums.iter_mut().zip(&mut self.last).zip(now) { *sum = sum.saturating_add(now.wrapping_sub(*last) as u32); *last = now; }
    }
    pub fn counters(&self) -> Counters {
        let [begun, false_ofdm, false_cck, bad_plcp_ofdm, bad_plcp_cck, beacons, others_beacons, no_answer, acks, overflows] = self.sums;
        Counters { begun, false_ofdm, false_cck, bad_plcp_ofdm, bad_plcp_cck, beacons, others_beacons, no_answer, acks, overflows }
    }
}
