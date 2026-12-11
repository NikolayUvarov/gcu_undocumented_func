//! `msgd`: MIND Core's micro-messenger host server for Linux (950-COM-0002, issues/950-our-own-micro-messenger.md).
//! Stage 1 provides TLS 1.3 transport without end-to-end encryption; the server operator can read stored messages (MC-12.3).

pub mod config;
pub mod http;
pub mod log;
pub mod server;
pub mod store;
