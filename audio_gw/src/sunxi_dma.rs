// The Allwinner H3/H5 DMA engine (allwinner,sun8i-h3-dma; H5 manual 4.11) as audio_gw uses it (100004-DRV-0123): one
// channel a stream, over a list of descriptors closed in a circle, so it runs until it is stopped; the stream's position
// is the channel's current address. The A733's engine (allwinner,dma-v106) takes the same descriptors and registers; only
// its configuration word differs. Free of libmind, for the host tests (tests/sunxi_codec_host.rs, a733_i2s_host.rs).

/// 32-bit registers by byte offset from the start of a block.
pub trait Bus {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
}

// Common registers (4.11.4).
pub const SECURITY: usize = 0x20;
pub const AUTO_GATE: usize = 0x28;
pub const STATUS: usize = 0x30;
/// DMA_AUTO_GATE_REG bit 2: the MCLK interface's auto gating off, as Linux's sun6i-dma writes for the H3 (a cross-check).
pub const MCLK_ALWAYS: u32 = 1 << 2;

// A channel's registers, from 0x100 + n * 0x40.
const EN: usize = 0x00;
const DESCRIPTOR: usize = 0x08;
const CUR_SRC: usize = 0x10;
const CUR_DEST: usize = 0x14;

/// A descriptor: configuration, source, destination, byte count, parameter, link (4.11.3.2, Figure 4-16); the last of a
/// list would link to 0xFFFFF800, these link back to the first.
pub const DESCRIPTOR_BYTES: usize = 24;
/// DMA_PARA_REG's wait cycles between two requests of the peripheral, as Linux's sun6i-dma sets them (NORMAL_WAIT).
pub const WAIT_CYCLES: u32 = 8;
/// Table 4-2's ports: SDRAM on either side, the audio codec's DAC as a destination and its ADC as a source.
pub const DRQ_SDRAM: u32 = 1;
pub const DRQ_CODEC: u32 = 15;

/// One side of a transfer: its DRQ port, IO mode (a fixed address) or linear, its burst in transfers and width in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side { pub drq: u32, pub io: bool, pub burst: u32, pub width: u32 }

// DMA_CFG_REG's codes for a burst of 1, 4, 8 or 16 and a width of 1, 2, 4 or 8 bytes.
fn burst_code(burst: u32) -> u32 { match burst { 1 => 0, 4 => 1, 8 => 2, _ => 3 } }
fn width_code(width: u32) -> u32 { match width { 1 => 0, 2 => 1, 4 => 2, _ => 3 } }

/// The configuration word (DMA_CFG_REG's layout): the source in bits 10:0, the destination in bits 26:16.
pub fn config(source: Side, destination: Side) -> u32 {
    let side = |s: Side| (s.drq & 0x1F) | (s.io as u32) << 5 | burst_code(s.burst) << 6 | width_code(s.width) << 9;
    side(source) | side(destination) << 16
}

/// The same word on the A733's engine (allwinner,dma-v106): six bits of DRQ and the IO mode in bit 8, else as above.
pub fn config_v106(source: Side, destination: Side) -> u32 {
    let side = |s: Side| (s.drq & 0x3F) | burst_code(s.burst) << 6 | (s.io as u32) << 8 | width_code(s.width) << 9;
    side(source) | side(destination) << 16
}

/// A channel of the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel(pub usize);

impl Channel {
    fn at(self, register: usize) -> usize { 0x100 + self.0 * 0x40 + register }

    /// Writes a list of `count` descriptors at `list` in `memory` (`list_physical` as the DMA sees it), closed in a
    /// circle: descriptor i moves `bytes` between the buffer at `buffers + i * bytes` and `fifo`, a register.
    pub fn ring(memory: &mut [u8], list: usize, list_physical: u32, config: u32, buffers: u32, bytes: u32, count: usize, fifo: u32, to_device: bool) {
        for i in 0..count {
            let buffer = buffers + i as u32 * bytes;
            let next = if i + 1 == count { list_physical } else { list_physical + ((i + 1) * DESCRIPTOR_BYTES) as u32 };
            let (source, destination) = if to_device { (buffer, fifo) } else { (fifo, buffer) };
            let words = [config, source, destination, bytes, WAIT_CYCLES, next];
            for (w, word) in words.iter().enumerate() {
                let at = list + i * DESCRIPTOR_BYTES + w * 4;
                memory[at..at + 4].copy_from_slice(&word.to_le_bytes());
            }
        }
    }

    /// Points the channel at its first descriptor and reads it back: 0 from a block whose bus clock is gated or whose
    /// reset is asserted. The address must be written while the channel is stopped.
    pub fn aim(self, bus: &mut impl Bus, descriptor: u32) -> bool {
        bus.write(self.at(DESCRIPTOR), descriptor);
        bus.read(self.at(DESCRIPTOR)) == descriptor
    }

    /// Starts the channel at `descriptor`; whatever it reads must be written before (the barrier is the caller's).
    pub fn start(self, bus: &mut impl Bus, descriptor: u32) {
        bus.write(self.at(DESCRIPTOR), descriptor);
        bus.write(self.at(EN), 1);
    }

    /// Stops the channel; true once the block says it is idle.
    pub fn stop(self, bus: &mut impl Bus) -> bool {
        bus.write(self.at(EN), 0);
        (0..1000).any(|_| !self.busy(bus))
    }

    pub fn busy(self, bus: &mut impl Bus) -> bool { bus.read(STATUS) & 1 << self.0 != 0 }
    pub fn source(self, bus: &mut impl Bus) -> u32 { bus.read(self.at(CUR_SRC)) }
    pub fn destination(self, bus: &mut impl Bus) -> u32 { bus.read(self.at(CUR_DEST)) }
    /// The channel's security bit (DMA_SEC_REG): set when its transfers are non-secure.
    pub fn non_secure(self, bus: &mut impl Bus) -> bool { bus.read(SECURITY) & 1 << self.0 != 0 }
}
