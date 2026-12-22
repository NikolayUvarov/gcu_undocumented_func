//! Parse the independently booted SD card's DT with the actual JR510 discovery code.
#![allow(dead_code)]
#[path = "../../common/abi.rs"] mod abi;
#[path = "../../common/nodes.rs"] mod nodes;
#[path = "../../common/fdt.rs"] mod fdt;
#[path = "../../common/jr510_nodes.rs"] mod jr510;

fn main() {
    let bytes = std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
    let mode = std::env::args().nth(2).unwrap();
    let usb = mode == "usb";
    let host = mode == "host";
    let tree = fdt::Tree::open(&bytes).unwrap();
    let mut table = nodes::Nodes::new();
    fdt::devices(&tree, |d| {
        assert!(!d.more && table.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]));
    });
    let found = jr510::find(&tree, table.as_bytes());
    assert!(found.sd_host.is_some() && found.spmi.is_some());
    let chosen = tree.at_path(b"/chosen").unwrap();
    assert!(chosen.prop("mind,sd-autoboot").unwrap().is_empty());
    let stamp = chosen.prop("mind,pmic-utc").map(|v| u32::from_be_bytes(v.try_into().unwrap()));
    assert_eq!(stamp, usb.then_some(1_797_344_000));
    assert_eq!(found.bench_utc, None);
    assert_eq!(found.dwc2_gadget_ready, usb);
    assert_eq!(found.serial(), if usb { "id0" } else { "" });
    assert_eq!(found.dwc2_host_ready, host);
    assert_eq!(found.dwc2.is_some(), usb || host);
    println!("frost SD and PMIC accepted by MIND, gadget={usb}, host={host}, PMIC UTC={stamp:?}");
}
