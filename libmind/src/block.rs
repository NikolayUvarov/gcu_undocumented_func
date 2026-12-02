//! Block devices: client for vfs_server and a common service loop for storage drivers (idl/block.wit).
use crate::abi::*;
use crate::idl::{block, wire};
use crate::ipc::{self, Endpoint};
use crate::mem::{self, Mapping, Pages};
use crate::sys::{Error, Result};

const RECEIVED_CAP: usize = 9;
pub const BUFFER: usize = BLOCK_MAX_SECTORS * BLOCK_SECTOR;

pub use crate::block_protocol::{badge_for, shown_model, window_of, Buffers, Driver, DriverError, Outcome, Refused, Windows, BADGE_WINDOW, BADGE_WINDOWS, BADGE_WRITE, KIND_RAM, MODEL_MAX, WINDOWS};
use crate::block_protocol as protocol;

/// Driver loop for idl/block.wit: sectors, kind, attach of the client's buffer, read, the drive's model (2.1), and for a
/// client with the write badge write (from sealed memory) and flush. Without a device every call reports not-found. A client of a window sees
/// the window as the device; `init`'s client badged BADGE_WINDOWS sets the windows (1.2, 307-DRV-0054), which a
/// restarted instance holds none of. Each client badge attaches a buffer of its own (BUFFERS, 307-KRN-0177). A write or
/// flush refused for want of the write right is told to the driver with the client's badge and PID (213-DRV-0060).
pub fn serve(kind: usize, mut driver: Option<&mut dyn Driver>) -> ! {
    let mut buffers: Buffers<Mapping> = Buffers::new();
    let mut windows = Windows::new();
    loop {
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED_CAP) else { continue };
        let badge = request.badge;
        // A medium that came back may be another one (000-KRN-0085): the request is answered as without a device, and the
        // instance ends after it. init starts a fresh one, which holds no client's buffer or window, so every client
        // attaches again and checks what it reaches (000-KRN-0079), and init sets a window again only after its own check.
        let returned = driver.as_deref_mut().is_some_and(|device| device.returned());
        if returned {
            crate::println!("[BLOCK] THE MEDIUM WENT AWAY AND CAME BACK: THIS REQUEST ANSWERED NOT-FOUND, AND THE DRIVER ENDS FOR A FRESH START");
            driver = None;
        }
        let _ = match block::decode(&request, RECEIVED_CAP) {
            Err(reason) => if request.is_call { wire::reject(reason) } else { Ok(()) },
            Ok((block::Request::Kind, call)) => block::reply_kind(call, kind as u8),
            Ok((block::Request::Sectors, call)) => block::reply_sectors(call, driver.as_deref().ok_or(Error::NotFound).and_then(|d| protocol::sectors(d, &windows, badge))),
            Ok((block::Request::Attach { buffer: cap }, call)) => {
                // The mapping outlives the received capability, which the reply drops; the badge's old one goes first.
                let attached = if driver.is_none() { Err(Error::NotFound) } else { buffers.attach(badge, || Mapping::new(cap)) };
                block::reply_attach(call, attached)
            }
            Ok((block::Request::Read { count, lba }, call)) => {
                let result = match (driver.as_deref_mut(), buffers.get(badge)) {
                    (None, _) | (_, None) => Err(Error::NotFound),
                    (Some(device), Some(target)) => protocol::read(device, &windows, badge, target.as_mut_slice(), count, lba),
                };
                block::reply_read(call, result)
            }
            Ok((block::Request::Writable, call)) => block::reply_writable(call, driver.as_deref().is_some_and(|d| protocol::writable(badge, d, &windows))),
            Ok((block::Request::Write { data, count, lba }, call)) => {
                // The data must be sealed: nobody can change it between the check and the write (SHARE_RO).
                let result = match driver.as_deref_mut() {
                    None => Err(Error::NotFound),
                    Some(device) if windows.view(badge, device.sectors()).is_err() => Err(Error::NotFound),
                    Some(device) if !protocol::writable(badge, device, &windows) => { device.refused(Refused::Write { lba, count }, badge, request.sender); Err(Error::Rights) }
                    Some(_) if !mem::sealed(data) => Err(Error::Invalid),
                    Some(device) => Mapping::new(data).and_then(|source| protocol::write(device, &windows, badge, source.as_slice(), count, lba)),
                };
                block::reply_write(call, result)
            }
            Ok((block::Request::Flush, call)) => {
                let result = match driver.as_deref_mut() {
                    None => Err(Error::NotFound),
                    Some(device) => {
                        let flushed = protocol::flush(device, &windows, badge);
                        if flushed == Err(Error::Rights) { device.refused(Refused::Flush, badge, request.sender); }
                        flushed
                    }
                };
                block::reply_flush(call, result)
            }
            Ok((block::Request::Window { index, first, count }, call)) => {
                let set = match driver.as_deref() { None => Err(Error::NotFound), Some(device) => windows.set(badge, device.sectors(), index, first, count as u64) };
                match set {
                    Ok(()) => crate::println!("[BLOCK] WINDOW {} SET: {} SECTORS FROM {}", index, count, first),
                    Err(Error::Rights) => crate::println!("[BLOCK] WINDOW {} REFUSED TO BADGE {:#x} (PID {}): ONLY INIT'S BADGE_WINDOWS SETS ONE", index, badge, request.sender),
                    Err(_) => {}
                }
                block::reply_window(call, set)
            }
            // What a flush is on the drive (2.2, for 307-STO-0055); a command sent without a drive.
            Ok((block::Request::Flushing, call)) => block::reply_flushing(call, driver.as_deref().map_or(block::Flushing::Cache, |d| d.flushing())),
            Ok((block::Request::Model, call)) => {
                // Printable ASCII by now, so a str; nothing without a drive (2.1, 352-KRN-0294).
                let (bytes, len) = protocol::shown_model(driver.as_deref().map_or(&[][..], |d| d.model()));
                block::reply_model(call, core::str::from_utf8(&bytes[..len]).unwrap_or(""))
            }
        };
        if returned { crate::process::exit(); }
    }
}

/// Block device behind a driver's IPC endpoint (client side, idl/block.wit).
/// A restarted driver instance has no buffer attached and answers a read with not-found (MC-6.4): the buffer is attached
/// to the new instance and the read is repeated, which is safe because reads are idempotent (MC-6.6); so is a write of
/// the same data. A drive's failure (io, 000-KRN-0228) is not repeated: the client sees it after one call.
/// The buffer is a LEASE the client ends with `CAP_REVOKE` on re-attach and on drop; the driver writes into it while
/// it is attached (a SHARE_RW adapter listed in docs/profile), and the client copies the data out after each reply.
/// Written data travels as a sealed read-only copy (SHARE_RO), so the driver writes exactly what it was given.
/// A client that must check the medium first (`check_returns`, 000-KRN-0085) gets no repeat: a fresh instance's
/// answer marks the device returned, and it refuses every request until `reattach`.
pub struct Device { endpoint: Endpoint, buffer: Pages, lease: usize, sectors: u64, kind: usize, writable: bool, checks: bool, returned: bool }

impl Device {
    /// Waits for the driver to be ready; Err(NotFound) if there is no drive.
    pub fn open(endpoint: Endpoint) -> Result<Self> {
        let sectors = block::sectors(endpoint)?;
        let kind = block::kind(endpoint)? as usize;
        let writable = block::writable(endpoint).unwrap_or(false);
        let buffer = Pages::new(BUFFER).ok_or(Error::NoMemory)?;
        let lease = buffer.share()?;
        let device = Self { endpoint, buffer, lease, sectors, kind, writable, checks: false, returned: false };
        device.attach()?;
        Ok(device)
    }
    // Lends the transfer buffer to the current driver instance; an earlier instance's access ends first.
    fn attach(&self) -> Result<()> {
        let _ = ipc::revoke(self.lease);
        block::attach(self.endpoint, self.lease)
    }
    /// "Not found" or "peer" (a driver restarted, or one whose medium went away and came back) is not repeated: the
    /// device is marked returned instead, for the client to check the medium before anything else reaches it.
    pub fn check_returns(&mut self) { self.checks = true; }
    /// The driver answered as a fresh instance does, and nothing was asked of it since.
    pub fn returned(&self) -> bool { self.returned }
    /// Lends the buffer to the driver's current instance; requests are taken again.
    pub fn reattach(&mut self) -> Result<()> {
        self.attach()?;
        self.returned = false;
        Ok(())
    }
    // Whether a failed request is repeated after re-attaching; a client that checks returns is told instead.
    fn repeat(&mut self, error: Error) -> Result<()> {
        if !matches!(error, Error::NotFound | Error::Peer) { return Err(error); }
        if self.checks { self.returned = true; return Err(Error::NotFound); }
        self.attach()
    }
    pub fn sectors(&self) -> u64 { self.sectors }
    /// The drive's model as its driver gives it (block.wit 2.1, 352-KRN-0294); empty when it keeps none or did not answer.
    pub fn model(&self) -> crate::idl::codec::Text<MODEL_MAX> { block::model(self.endpoint).unwrap_or_default() }
    /// Device kind (BLOCK_KIND_*, KIND_RAM), to tell drives apart.
    pub fn kind(&self) -> usize { self.kind }
    /// Writes are refused: the medium is protected or this capability has no write badge.
    pub fn read_only(&self) -> bool { !self.writable }
    /// Reads up to BLOCK_MAX_SECTORS sectors; the slice is valid until the next read.
    pub fn read(&mut self, lba: u64, count: usize) -> Result<&[u8]> {
        if self.returned { return Err(Error::NotFound); }
        let count = count.min(BLOCK_MAX_SECTORS) as u16;
        let got = match block::read(self.endpoint, count, lba) {
            Err(error) => { self.repeat(error)?; block::read(self.endpoint, count, lba)? }
            Ok(got) => got,
        };
        Ok(&self.buffer.as_slice()[..got as usize * BLOCK_SECTOR])
    }
    /// Writes whole sectors (`data` up to BUFFER bytes, a multiple of BLOCK_SECTOR); returns the sectors written.
    pub fn write(&mut self, lba: u64, data: &[u8]) -> Result<usize> {
        if data.is_empty() || data.len() % BLOCK_SECTOR != 0 || data.len() > BUFFER { return Err(Error::Invalid); }
        if self.returned { return Err(Error::NotFound); }
        let count = (data.len() / BLOCK_SECTOR) as u16;
        let written = match self.write_sealed(data, count, lba) {
            Err(error) => { self.repeat(error)?; self.write_sealed(data, count, lba)? }
            Ok(written) => written,
        };
        Ok(written as usize)
    }
    fn write_sealed(&self, data: &[u8], count: u16, lba: u64) -> Result<u16> {
        let sealed = mem::sealed_copy(data)?;
        let result = block::write(self.endpoint, sealed, count, lba);
        if result.is_err() { let _ = ipc::drop_cap(sealed); } // still ours if the message was not delivered
        result
    }
    /// What a flush is on the drive (block.wit 2.2): a command sent, none needed, or refused by the drive.
    pub fn flushing(&self) -> Result<block::Flushing> { block::flushing(self.endpoint) }
    /// Asks the drive to write its cache to the medium.
    pub fn flush(&mut self) -> Result<()> {
        if self.returned { return Err(Error::NotFound); }
        let result = block::flush(self.endpoint);
        if let Err(error @ (Error::NotFound | Error::Peer)) = result { if self.checks { self.returned = true; } return Err(error); }
        result
    }
}

impl Drop for Device { fn drop(&mut self) { let _ = ipc::revoke(self.lease); let _ = ipc::drop_cap(self.lease); } }
