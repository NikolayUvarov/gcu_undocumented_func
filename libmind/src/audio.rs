//! Client for the audio_gw audio gateway (idl/audio.wit): 16-bit stereo 48 kHz PCM via a buffer lent per call, tones,
//! microphone capture, and the levels (1.2).
use crate::abi::*;
use crate::idl::audio as idl;
use crate::ipc::Endpoint;
use crate::mem::Pages;
use crate::sys::{Error, Result};
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

const CHUNK: usize = 16 * 1024;

/// The badge of the audio_gw client that may change the levels: init gives it to the shell alone (audio.wit 1.2,
/// 000-KRN-0118); programs get the loader's plain client. The audio badges are bits: a client may carry several (1.4).
pub const BADGE_LEVELS: u16 = 1;
/// The badge of the client that may take the gateway's output for a Bluetooth sink (audio.wit 1.3, 700-DRV-0110): init
/// gives it to bt_hci alone.
pub const BADGE_SINK: u16 = 2;
/// The badge of a client that may capture the microphone (audio.wit 1.4, 205-DRV-0165): init gives it to the shell alone,
/// which lends it to a program started for the microphone (205-KRN-0429).
pub const BADGE_CAPTURE: u16 = 4;

struct Channel { pages: Pages, cap: usize }
struct Shared(UnsafeCell<Option<Channel>>);
unsafe impl Sync for Shared {} // processes are single-threaded
static CHANNEL: Shared = Shared(UnsafeCell::new(None));

fn channel() -> Result<&'static mut Channel> {
    let slot = unsafe { &mut *CHANNEL.0.get() };
    if slot.is_none() { let pages = Pages::new(CHUNK).ok_or(Error::NoMemory)?; let cap = pages.share()?; *slot = Some(Channel { pages, cap }); }
    Ok(slot.as_mut().unwrap())
}

// Lends the channel for one call (MC-2.6 LEASE): read-only for playback, writable for capture; revoked after the reply.
fn lend<T>(channel: &Channel, writable: bool, call: impl FnOnce(usize) -> Result<T>) -> Result<T> {
    let lent = crate::ipc::mint(channel.cap, if writable { CAP_READ | CAP_WRITE | CAP_GRANT } else { CAP_READ }, 0, 0)?;
    let result = call(lent);
    let _ = crate::ipc::revoke(channel.cap);
    result
}

#[derive(Clone, Copy, Debug)]
pub struct Info { pub present: bool, pub rate: usize }

pub fn info() -> Result<Info> { let rate = idl::device(Endpoint::AUDIO)?; Ok(Info { present: rate.is_some(), rate: rate.unwrap_or(AUDIO_RATE as u32) as usize }) }

/// Queues a sine wave of `hz` lasting `ms`.
pub fn tone(hz: usize, ms: usize) -> Result<()> { idl::tone(Endpoint::AUDIO, hz as u32, ms as u32).map(drop) }

/// Flushes the playback queue.
pub fn stop() -> Result<()> { idl::stop(Endpoint::AUDIO) }

/// Submits part of the interleaved L/R samples; returns the number of samples accepted (0 means the queue is full).
pub fn play(samples: &[i16]) -> Result<usize> {
    let channel = channel()?;
    let count = samples.len().min(CHUNK / 2) & !1;
    let bytes = channel.pages.as_mut_slice();
    for (i, sample) in samples[..count].iter().enumerate() { bytes[i * 2..i * 2 + 2].copy_from_slice(&sample.to_le_bytes()); }
    let accepted = lend(channel, false, |pcm| idl::play(Endpoint::AUDIO, (count * 2) as u32, pcm))? as usize;
    Ok(accepted / 2)
}

/// Waits until `buffers` 4 KiB buffers are free in the gateway's DMA ring (the reply comes on the AC97 interrupt).
pub fn wait_space(buffers: usize) -> Result<usize> { idl::wait(Endpoint::AUDIO, buffers.min(255) as u8).map(|free| free as usize) }

/// Plays the whole buffer, waiting for queue space via gateway notifications.
pub fn play_all(mut samples: &[i16]) -> Result<()> {
    while samples.len() >= 2 {
        let accepted = play(samples)?;
        if accepted == 0 && wait_space(CHUNK / 4096).is_err() { crate::time::sleep(20); }
        samples = &samples[accepted..];
    }
    Ok(())
}

/// Streaming output: samples are copied directly into the shared buffer and sent to the gateway in 16 KiB blocks
/// while the producer (e.g. a speech synthesizer) prepares the next ones.
pub struct Stream { filled: usize }

impl Stream {
    pub fn new() -> Result<Self> { channel()?; Ok(Self { filled: 0 }) }
    /// Appends interleaved L/R samples.
    pub fn write(&mut self, samples: &[i16]) -> Result<()> {
        for sample in samples {
            if self.filled == CHUNK / 2 { self.flush()?; }
            let bytes = channel()?.pages.as_mut_slice();
            bytes[self.filled * 2..self.filled * 2 + 2].copy_from_slice(&sample.to_le_bytes());
            self.filled += 1;
        }
        Ok(())
    }
    /// Hands everything accumulated to the gateway, waiting for space in the ring.
    pub fn flush(&mut self) -> Result<()> {
        while self.filled >= 2 {
            let channel = channel()?;
            let bytes = ((self.filled & !1) * 2) as u32;
            let accepted = lend(channel, false, |pcm| idl::play(Endpoint::AUDIO, bytes, pcm))? as usize;
            let taken = (accepted / 2).min(self.filled);
            if taken == 0 { if wait_space(CHUNK / 4096).is_err() { crate::time::sleep(20); } continue; }
            channel.pages.as_mut_slice().copy_within(taken * 2..self.filled * 2, 0);
            self.filled -= taken;
        }
        self.filled = 0;
        Ok(())
    }
}

// The client that captures (205-KRN-0429): lent apart from SLOT_AUDIO's to a program that asks for more::MICROPHONE.
fn microphone() -> Result<Endpoint> {
    if crate::dev::cap_info(SLOT_MICROPHONE).0 == CAP_KIND_ENDPOINT { Ok(Endpoint(SLOT_MICROPHONE)) } else { Err(Error::Rights) }
}

// Whether this program's capture runs, as far as it knows: a gateway started anew has none (audio.wit 1.5).
static CAPTURING: AtomicBool = AtomicBool::new(false);

/// Starts microphone capture (48 kHz stereo); Err(Rights) for a program that was lent no microphone
/// (`mind::request!(…, more: more::MICROPHONE)`), Err(NotFound) without a capture-capable device.
pub fn record_start() -> Result<()> { idl::record_start(microphone()?).inspect(|()| CAPTURING.store(true, Ordering::Relaxed)) }

/// Stops microphone capture.
pub fn record_stop() -> Result<()> { CAPTURING.store(false, Ordering::Relaxed); idl::record_stop(microphone()?) }

/// Copies captured interleaved L/R samples into `out`; returns (samples, overflow). 0 samples means nothing new yet.
/// When the gateway was started anew, the capture is started again and the gap is told as an overflow (000-DRV-0191).
pub fn record_read(out: &mut [i16]) -> Result<(usize, bool)> {
    let microphone = microphone()?;
    let channel = channel()?;
    let capacity = (out.len() * 2).min(CHUNK) & !4095;
    if capacity == 0 { return Ok((0, false)); }
    let before = idl::overflows(Endpoint::AUDIO)?;
    let bytes = match lend(channel, true, |buffer| idl::record_read(microphone, capacity as u32, buffer)) {
        Err(Error::Invalid) if CAPTURING.load(Ordering::Relaxed) => { idl::record_start(microphone)?; return Ok((0, true)); }
        read => read? as usize,
    };
    let overflow = idl::overflows(Endpoint::AUDIO)? != before;
    let samples = (bytes / 2).min(out.len());
    let data = channel.pages.as_slice();
    for (i, sample) in out[..samples].iter_mut().enumerate() { *sample = i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]); }
    Ok((samples, overflow))
}

/// Takes the gateway's output for the Bluetooth sink, or gives it back (1.3); its rate. Err(Rights) without the badge.
pub fn sink(on: bool) -> Result<usize> { idl::sink(Endpoint::AUDIO, on).map(|rate| rate as usize) }

/// The output's interleaved L/R samples queued since the last call, into `out`; how many (1.3).
pub fn sink_read(out: &mut [i16]) -> Result<usize> {
    let channel = channel()?;
    let capacity = (out.len() * 2).min(CHUNK) & !3;
    if capacity == 0 { return Ok(0); }
    let bytes = lend(channel, true, |buffer| idl::sink_read(Endpoint::AUDIO, capacity as u32, buffer))? as usize;
    let samples = (bytes / 2).min(out.len());
    let data = channel.pages.as_slice();
    for (i, sample) in out[..samples].iter_mut().enumerate() { *sample = i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]); }
    Ok(samples)
}

pub use idl::{Levels, Range};

/// The output's volume and the capture's gain as set (1.2); Err(NotFound) without an audio device.
pub fn levels() -> Result<Levels> { idl::levels(Endpoint::AUDIO) }

/// Sets the output's volume (0 to 100 % of its range, the nearest setting) and mute, and answers the levels as set.
/// Only the client badged `BADGE_LEVELS` may (the shell's); any other gets Err(Rights).
pub fn set_volume(percent: u8, muted: bool) -> Result<Levels> { idl::set_volume(Endpoint::AUDIO, percent, muted) }

/// Sets the capture's gain (0 to 100 %) and its boost (left off where the device has none); as `set_volume`.
pub fn set_gain(percent: u8, boost: bool) -> Result<Levels> { idl::set_gain(Endpoint::AUDIO, percent, boost) }
