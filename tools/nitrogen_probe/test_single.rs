// Run the kernel's actual board parser on both the ABL description and the private trial tree.
#[path = "../../common/fdt.rs"]
mod fdt;

fn parse(bytes: &[u8], ids: &[u64]) -> Vec<(u64, u64)> {
    let tree = fdt::Tree::open(bytes).unwrap();
    let board = fdt::board(&tree);
    let gic = board.gic.unwrap();
    assert_eq!((gic.version, gic.distributor, gic.redistributor), (3, 0x17a00000, 0x17b00000));
    assert_eq!(board.timer, Some(19));
    assert!(board.psci == Some(fdt::Conduit::Smc));
    assert!(board.console.is_none() && board.framebuffer.is_none() && board.watchdog.is_none());
    assert!(board.ecam.is_none() && board.rtc.is_none() && board.second_uart.is_none());
    let mut cpus = Vec::new();
    assert_eq!(fdt::cpus(&tree, |id| cpus.push(id)), (ids.len(), 0));
    assert_eq!(cpus, ids);
    let mut guards = Vec::new();
    fdt::reserved(&tree, |base, size| guards.push((base, size)));
    assert_eq!(guards.len(), 9);
    guards
}

fn main() {
    let full = parse(include_bytes!(env!("NITROGEN_FULL")), &[0,1,2,3,0x100,0x101,0x102,0x103]);
    let single = parse(include_bytes!(env!("NITROGEN_SINGLE")), &[0]);
    assert_eq!(full, single);
    println!("8 hardware CPUs, 1 trial CPU, 9 identical reservations, GICv3, INTID 19, SMC");
}
