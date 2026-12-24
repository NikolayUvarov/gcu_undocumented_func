// aarch64 on QEMU's `virt` machine (issue 201): EL1, GICv3, the generic timer, the PL011 UART; the platform layout
// of `virt` is fixed here until the device tree or ACPI is read (issue 202).
#[path = "../../../../common/a733_pcie.rs"]
mod a733_pcie;
mod retained;
pub mod acpi;
pub mod aml;
pub mod board;
pub mod clock;
pub mod context;
pub mod cpu;
#[path = "../../../../common/counter.rs"]
pub mod counter;
pub mod devicetree;
#[path = "../../../../common/fdt.rs"]
pub mod fdt;
pub mod interrupts;
pub mod mmu;
pub mod pcicfg;
pub mod platform;
pub mod report;
pub mod port;
pub mod serial;
mod sunxi_wdt;
#[path = "../../../../common/usb_halt.rs"]
mod usb_halt;
pub mod watchdog;
