//! The heartbeat worker's connection settings (801-EFF-0039), as the session writes them once on the page it shares
//! with the worker and the worker reads them: length-prefixed, bounded by the page's room for them.
use alloc::string::String;
use alloc::vec::Vec;

/// The room for the settings on the shared page.
pub const CONF_MAX: usize = 1920;

/// The connection's settings, as the session writes them once and the worker reads them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings { pub url: String, pub tls_name: String, pub address: u32, pub port: u16, pub pins: Vec<(u8, [u8; 32])>, pub token: String, pub agent_id: String }

impl Settings {
    /// Length-prefixed fields; None if they do not fit.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        for text in [&self.url, &self.tls_name, &self.token, &self.agent_id] {
            let n = u16::try_from(text.len()).ok()?;
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(text.as_bytes());
        }
        out.extend_from_slice(&self.address.to_le_bytes());
        out.extend_from_slice(&self.port.to_le_bytes());
        out.push(u8::try_from(self.pins.len()).ok()?);
        for (kind, digest) in &self.pins { out.push(*kind); out.extend_from_slice(digest); }
        (out.len() <= CONF_MAX).then_some(out)
    }

    pub fn decode(bytes: &[u8]) -> Option<Settings> {
        let mut at = 0;
        let mut take = |n: usize| -> Option<&[u8]> { let s = bytes.get(at..at + n)?; at += n; Some(s) };
        let mut texts: Vec<String> = Vec::new();
        for _ in 0..4 {
            let n = u16::from_le_bytes(take(2)?.try_into().ok()?) as usize;
            texts.push(String::from(core::str::from_utf8(take(n)?).ok()?));
        }
        let address = u32::from_le_bytes(take(4)?.try_into().ok()?);
        let port = u16::from_le_bytes(take(2)?.try_into().ok()?);
        let count = take(1)?[0] as usize;
        if count > 2 { return None; }
        let mut pins = Vec::new();
        for _ in 0..count { let kind = take(1)?[0]; let digest: [u8; 32] = take(32)?.try_into().ok()?; pins.push((kind, digest)); }
        let agent_id = texts.pop()?; let token = texts.pop()?; let tls_name = texts.pop()?; let url = texts.pop()?;
        Some(Settings { url, tls_name, address, port, pins, token, agent_id })
    }
}

