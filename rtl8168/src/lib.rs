#![no_std]

// Coherent x86-64 rings and the bounded RTL8168G hardware lifecycle.
pub mod controller;
pub mod identity;
pub mod rings;
// The stack's frame ring served (net.wit 1.2, 213-DRV-0130).
pub mod pump;
mod shared;
pub use mind::netring;
