//! POCO C40 radio protocol and station logic shared by the device service and host tests.
#![no_std]
#![forbid(unsafe_code)]
pub use qcom_ipc;
pub mod station;
pub mod wmi_htt;
