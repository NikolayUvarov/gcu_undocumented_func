//! Verify U-Boot's augmented DTB with MIND's parser and the JR510 service guards.
#![allow(dead_code)]
#[path = "../../common/abi.rs"] mod abi;
#[path = "../../common/nodes.rs"] mod nodes;
#[path = "../../common/fdt.rs"] mod fdt;
#[path = "../../qcom_ipc/src/rpm.rs"] pub mod rpm;
mod qcom_ipc { pub use crate::rpm; }
#[path = "../../wcn_wifi/src/jr510.rs"] mod jr510;

fn main() {
    let bytes = std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
    let tree = fdt::Tree::open(&bytes).unwrap();
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| {
        assert!(!d.more && table.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]));
    });
    let slot = |s| {
        let entry = jr510::MANDATORY_REGIONS.iter().chain([&jr510::OPTIONAL_CE_REGION])
            .find(|r| r.slot == s).unwrap();
        (if entry.allow_dma { abi::CAP_KIND_DMA } else { abi::CAP_KIND_MMIO }, 0, entry.size)
    };
    let dma = |s| (s == jr510::SLOT_MSA).then_some(jr510::WLAN_MSA_BASE);
    assert_eq!(jr510::verify_handoff(jr510::COMPATIBLE, table.as_bytes(), slot, dma), Ok(true));
    println!("frost: six WCN windows accepted by MIND's FDT reader and JR510 guards");
}
