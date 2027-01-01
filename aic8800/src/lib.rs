//! aic8800's bus, messages, firmware load, scan, data path and wlanfm radio as a library, for the host tests
//! (`cargo test --lib`, 205-DRV-0141); the driver is main.rs, which builds the same files itself.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/host.rs"]
pub mod host;
#[allow(dead_code)]
#[path = "../../sunxi_mmc/src/sdio.rs"]
pub mod sdio;
pub mod bus;
pub mod data;
pub mod fw;
pub mod line;
pub mod msg;
pub mod queue;
pub mod radio;
pub mod reorder;
pub mod scan;
