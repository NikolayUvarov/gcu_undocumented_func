//! POCO C40 (JLQ JR510) cellular telephony library built on `qcom_ipc` (100005-MOB-0047).
//! Provides `rmtfs` over RAM EFS, QMI DMS/UIM/NAS/WMS clients, 3GPP SMS PDU codec, and badge-enforced
//! telephony service core. Nothing here promises emergency calls (MC-12.3).
#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub use qcom_ipc;

pub mod dms;
pub mod nas;
pub mod pdu;
pub mod rmtfs;
pub mod service;
pub mod uim;
pub mod wms;
