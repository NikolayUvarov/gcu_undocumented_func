use dot11::station::Secret;

pub fn room<'a>(ssid: &[u8], mut names: impl ExactSizeIterator<Item = &'a [u8]>) -> bool {
    names.len() < 16 || names.any(|name| name == ssid)
}

pub fn wipe(bytes: &mut [u8]) { for byte in bytes { unsafe { core::ptr::write_volatile(byte, 0) }; } }

// A network a client joined that `keystore` does not keep (801-NET-0084): its name and its PMK (none: an open one),
// wiped when dropped.
pub struct Held { target: Option<[u8; 6]>, ssid: [u8; 32], len: usize, pub pmk: Option<[u8; 32]> }

impl Held {
    // None for a kept network: keystore holds its key.
    pub fn new(ssid: &[u8], secret: Option<Secret>, target: Option<[u8; 6]>) -> Option<Self> {
        let pmk = match secret { Some(Secret::Kept) => return None, Some(Secret::Pmk(pmk)) => Some(pmk), None => None };
        let len = ssid.len().min(32);
        let mut held = Held { target, ssid: [0; 32], len, pmk };
        held.ssid[..len].copy_from_slice(&ssid[..len]);
        Some(held)
    }
    pub fn ssid(&self) -> &[u8] { &self.ssid[..self.len] }
    pub fn secret(&self) -> Option<Secret> { self.pmk.map(Secret::Pmk) }
    pub fn pending(&self) -> bool { self.target.is_some() }

    // A firmware roam or an event without a BSSID is not confirmation of this join.
    pub fn confirm(&self, ssid: &[u8], bssid: [u8; 6], store: impl FnOnce(&[u8], &[u8; 32]) -> bool) -> bool {
        self.ssid() == ssid && self.target == Some(bssid) && bssid != [0; 6] &&
            self.pmk.as_ref().is_some_and(|pmk| store(ssid, pmk))
    }
}

impl Drop for Held {
    fn drop(&mut self) { if let Some(pmk) = self.pmk.as_mut() { wipe(pmk); } }
}

// Save can fail after removal in RAM. Neither a subsequent list nor a replay confirms that write.
#[derive(Debug, PartialEq, Eq)]
pub enum Forget { Unavailable, Later, Unconfirmed, Done(bool) }

pub fn forget<E, F>(client: bool, remaining_ms: u32, send: impl FnOnce() -> Result<Result<bool, E>, F>) -> Forget {
    if !client { return Forget::Unavailable; }
    if remaining_ms < 500 { return Forget::Later; }
    match send() {
        Ok(Ok(found)) => Forget::Done(found),
        Ok(Err(_)) | Err(_) => Forget::Unconfirmed,
    }
}
