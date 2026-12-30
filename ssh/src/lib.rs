//! An SSH 2 client (351-NET-0026, for 351-NET-0004; terminals 265-NET-0111): curve25519-sha256 with OpenSSH's strict
//! key exchange, again whenever either side asks and past 1 GiB or an hour (265-NET-0112), an ssh-ed25519 host key that must match a pin, chacha20-poly1305@openssh.com, public-key login with an
//! ssh-ed25519 key whose signatures come from the caller (the key service, MC-11.9), and one session channel: the SFTP
//! subsystem (version 3) to open, size, read and close files, or a terminal (a pty, a shell or a command). Or the
//! server's host key alone, nothing signed. It does no I/O and never waits: the caller gives it the server's bytes and
//! takes what it sends (`client::Client`). No libmind, so `cargo test` runs it on the host against OpenSSH's server. Without its `client` feature it is
//! `login` and `wire` alone: what a login signs, for the key service's check (351-NET-0027). Its `server` feature adds the
//! server's role (112-NET-0071), in steps as well: `server::Session`, and the owner's list of login keys
//! (112-NET-0072): `keys`.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(feature = "client")]
pub mod cipher;
pub mod login;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "client")]
pub mod pipe;
#[cfg(feature = "server")]
pub mod keys;
#[cfg(feature = "server")]
pub mod line;
#[cfg(feature = "server")]
pub mod scp;
#[cfg(feature = "server")]
pub mod server;
#[cfg(feature = "client")]
pub mod transport;
pub mod wire;

#[cfg(feature = "client")]
pub use client::{Answer, Client, Handle, Phase, Purpose, Terminal};

/// Why a session failed or a request was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The `Io` failed (its own reason is the caller's).
    Io,
    /// The server closed the connection.
    Closed,
    /// A message out of place, malformed or past a bound.
    Protocol,
    /// No algorithm both sides offer, or not SSH 2.
    Algorithms,
    /// The server's host key is not the pinned one, or not ssh-ed25519.
    HostKey,
    /// The host key's signature of the exchange does not verify.
    Signature,
    /// A packet's tag does not match.
    Mac,
    /// The server refused the login, the channel or the subsystem.
    Refused,
    /// The server disconnected.
    Disconnected,
    /// An SFTP status other than OK, with its code (2: no such file, 3: permission denied).
    Status(u32),
    /// The signer gave no signature.
    NoKey,
    /// No random bytes.
    Random,
    /// Not yet: the stepped client waits for more of the server's bytes (265-NET-0111).
    Again,
}

/// The connection's bytes, moved by the caller: `send` takes them all or fails; `receive` gives at least one byte, or
/// 0 once the connection is closed, or `Again` while none came (the stepped client's own pipe). A read a signal
/// interrupts is the caller's to retry.
pub trait Io {
    fn send(&mut self, data: &[u8]) -> Result<(), Error>;
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Error>;
}

/// The login key: its ssh-ed25519 public key, and signatures of the data a public-key login signs (RFC 4252 section 7).
pub trait Keys {
    fn public(&self) -> [u8; 32];
    fn sign(&mut self, data: &[u8]) -> Option<[u8; 64]>;
}
