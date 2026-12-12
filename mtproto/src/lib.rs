//! `mtproto` (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, 253-COM-0015;
//! `issues/253-telegram-and-whatsapp-text-client.md` §2):
//! MTProto 2.0 binary TCP transport (`0xeeeeeeee` intermediate & `0xdddddddd` padded-intermediate), AES-256-IGE and
//! SHA-256 KDF, DH authorization-key handshake with every mandatory MTProto client prime/generator/range check,
//! encrypted session engine (`msg_id`, `seq_no`, `msgs_ack`, `bad_server_salt` & `bad_msg_notification` automatic
//! retransmission, 2FA SRP-6a password proof, `FILE_MIGRATE_X` DC routing), and generated TL Layer 195 codecs.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod bignum;
pub mod crypto;
pub mod handshake;
pub mod session;
#[allow(clippy::all)]
pub mod tl_generated;
pub mod transport;

pub use tl_generated::LAYER;
