#[path = "../netbench/src/cpu.rs"]
mod cpu;
use cpu::Sample;

#[test]
fn hardware_and_numbered_instances_are_counted_by_pid() {
    for driver in ["a733_gmac", "rtl8168", "sun8i_emac", "virtio_net", "wlan"] {
        let mut a = Sample::default();
        let mut b = Sample::default();
        for (name, pid, ns) in [("netstack", 7, 100), (driver, 8, 200), ("virtio_net#1", 9, 300)] {
            a.add(name, pid, ns).unwrap();
        }
        b.add("virtio_net#1", 9, 340).unwrap();
        b.add("virtio_network", 25, 1000).unwrap();
        b.add("virtio_net#x", 26, 1000).unwrap();
        b.add(driver, 8, 205).unwrap();
        b.add("netstack", 7, 121).unwrap();
        assert_eq!(b.since(&a), (Some(21), Some(45)));
    }
}

#[test]
fn missing_restarted_and_backwards_counters_are_unavailable() {
    let mut a = Sample::default();
    assert_eq!(a.since(&a), (None, None));
    a.add("a733_gmac", 1, 500).unwrap();
    for (pid, ns) in [(2, 900), (1, 499)] {
        let mut b = Sample::default();
        b.add("a733_gmac", pid, ns).unwrap();
        assert_eq!(b.since(&a).1, None);
    }
    assert_eq!(a.since(&a).1, Some(0));
    assert!(a.add("a733_gmac", 1, 500).is_none());
}
