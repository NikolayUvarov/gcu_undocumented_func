//! Qualcomm IPC protocol stack for MIND Core (100005-MOB-0045, shared with telephony 100005-MOB-0047).
//! Pure `#![no_std]`, zero-allocation, zero-dependency protocol layers:
//! shared-memory FIFOs, SMEM v12, GLINK native/RPM/SMEM, RPM-SMD v0, SMP2P, QRTR + Name Service,
//! QMI TLV codec, Service Locator, volatile modem storage and TFTP over QRTR.
#![cfg_attr(not(test), no_std)]

pub mod glink;
pub mod glink_rpm;
pub mod glink_smem;
pub mod qmi;
pub mod qrtr;
pub mod rmtfs;
pub mod rpm;
pub mod servloc;
pub mod shm;
pub mod smem;
pub mod smp2p;
pub mod tftp;
