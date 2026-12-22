//! POCO C40 radio protocol and station logic shared by the device service and host tests.
#![no_std]
#![forbid(unsafe_code)]
pub use qcom_ipc;
pub mod ce;
pub mod device;
pub mod htc;
pub mod htt_transmit;
pub mod wlfw;
pub mod station;
pub mod wmi_htt;
