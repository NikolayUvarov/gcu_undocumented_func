//! The TLS service's client (idl/tls.wit 2.0): its calls, and connects in the waiting shape most programs want
//! (801-NET-0110). The service waits for no peer: a connect is started, then asked until it is done, and the waiting
//! happens here, in the program, so one program's slow server holds up no other session.
pub use crate::idl::tls::*;

use crate::ipc::Endpoint;
use crate::sys::Result;

/// Milliseconds between two questions to `connected` while TCP or the handshake goes on.
const ASK_MS: usize = 2;

// The started connection asked until it is done or failed; the service ends it at the start's timeout.
fn finish(endpoint: Endpoint, session: u32, started: core::result::Result<(), Error>) -> Result<core::result::Result<Peer, Error>> {
    if let Err(error) = started { return Ok(Err(error)); }
    loop {
        match connected(endpoint, session)? {
            Err(Error::Again) => { crate::time::sleep(ASK_MS); }
            done => return Ok(done),
        }
    }
}

/// TCP to `address`:`port`, then the handshake verifying the server for `name`; returns when it is done or failed.
pub fn connect(endpoint: Endpoint, session: u32, name: &str, address: u32, port: u16, client_certificate: bool, timeout_ms: u32) -> Result<core::result::Result<Peer, Error>> {
    finish(endpoint, session, start(endpoint, session, name, address, port, client_certificate, timeout_ms)?)
}

/// As `connect`, the server verified by its key alone (`start-pinned`).
pub fn connect_pinned(endpoint: Endpoint, session: u32, name: &str, address: u32, port: u16, pin: &[u8], timeout_ms: u32) -> Result<core::result::Result<Peer, Error>> {
    finish(endpoint, session, start_pinned(endpoint, session, name, address, port, pin, timeout_ms)?)
}

/// As `connect`, the server trusted by one of `pins` (`start-pins`).
pub fn connect_pins(endpoint: Endpoint, session: u32, name: &str, address: u32, port: u16, pins: &[Pin], timeout_ms: u32) -> Result<core::result::Result<Peer, Error>> {
    finish(endpoint, session, start_pins(endpoint, session, name, address, port, pins, timeout_ms)?)
}

/// As `connect` without the device certificate, offering the application protocol `protocol` (`start-alpn`).
pub fn connect_alpn(endpoint: Endpoint, session: u32, name: &str, address: u32, port: u16, protocol: &str, timeout_ms: u32) -> Result<core::result::Result<Peer, Error>> {
    finish(endpoint, session, start_alpn(endpoint, session, name, address, port, protocol, timeout_ms)?)
}
