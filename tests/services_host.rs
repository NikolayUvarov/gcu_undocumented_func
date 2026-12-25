// data/services.txt (173-KRN-0035): what init's parser turns off, orders and refuses, over the real boot order.
#![allow(dead_code)]
#[path = "../common/abi.rs"] mod abi;
#[path = "../init/src/services.rs"] mod services;
#[path = "../init/src/radio_input.rs"] mod radio_input;
#[path = "../libmind/src/memconf.rs"] mod memconf;

use abi::{BOOT_IMAGES, BOOT_SERVICES, SERVICE_INSTANCES};
use services::*;

const N: usize = BOOT_IMAGES + SERVICE_INSTANCES.len();

// The units in init's boot order: init, then each image in start order (services::MOVED put in place) followed by its further
// instances.
fn units() -> [&'static str; N] { ordered(false) }

fn ordered(station: bool) -> [&'static str; N] {
    let mut units = ["init"; N];
    let order = Order::<N>::for_station(&BOOT_SERVICES, &SERVICE_INSTANCES, station);
    assert_eq!(order.placed(), N - 1);
    for (p, u) in order.units().enumerate() { units[p + 1] = if u < BOOT_IMAGES { BOOT_SERVICES[u] } else { SERVICE_INSTANCES[u - BOOT_IMAGES] }; }
    units
}

// The order before 205-KRN-0400, images alone moved: each image in BOOT_SERVICES' order from 1, those MOVED names just
// after the one they follow, then each its further instances.
fn image_order() -> Vec<&'static str> {
    let image_moved = |n: &str| moves(false).any(|(m, _)| m == n) && !n.contains('#');
    let mut out = Vec::new();
    for image in BOOT_SERVICES.iter().skip(1).filter(|i| !image_moved(i)) {
        for name in std::iter::once(*image).chain(moves(false).filter(|(m, a)| a == image && !m.contains('#') && *m != "aic8800").map(|(m, _)| m)) {
            out.push(name);
            out.extend(SERVICE_INSTANCES.iter().filter(|i| base(i) == name));
        }
    }
    out
}

fn at(units: &[&str; N], name: &str) -> usize { units.iter().position(|u| *u == name).unwrap_or_else(|| panic!("{name}")) }

fn parsed(text: &str) -> (Plan<N>, Vec<(usize, &'static str, String)>) {
    let mut refused = Vec::new();
    let plan = parse(text.as_bytes(), &units(), |line, why, text| refused.push((line, why, text.to_string())));
    (plan, refused)
}

// The order a boot takes: each position when ready, the waiting ones as soon as what they wait for was tried.
fn order(plan: &Plan<N>) -> Vec<&'static str> {
    let units = units();
    let (mut tried, mut waiting, mut out) = ([false; N], [false; N], Vec::new());
    tried[0] = true;
    for p in 1..N {
        if !plan.ready(&units, p, &tried) { waiting[p] = true; continue; }
        tried[p] = true; out.push(units[p]);
        while let Some(q) = (1..N).find(|&q| waiting[q] && plan.ready(&units, q, &tried)) { waiting[q] = false; tried[q] = true; out.push(units[q]); }
    }
    assert!(!waiting.iter().any(|&w| w), "every waiting unit started");
    out
}

#[test]
fn the_rules_name_real_services_in_their_boot_order() {
    let units = units();
    for name in CONFIGURABLE { at(&units, name); }
    for station in [false, true] {
        let u = ordered(station);
        for &(who, need) in NEEDS.iter().chain(BEFORE.iter()) {
            let earlier = station || (who, need) != ("wlan", "wcn_wifi");
            assert_eq!(at(&u, need) < at(&u, who), earlier, "{who} after {need}, station={station}");
        }
        for (image, anchor) in moves(station) {
            assert!(at(&u, anchor) < at(&u, image), "{image} after {anchor}, station={station}");
        }
    }
    // Everything before vfs_server is essential: init cannot read the file before it.
    for name in &units[..=at(&units, "vfs_server")] { assert!(!configurable(name), "{name}"); }
    for name in ["init", "logd", "compositor", "loader", "shell", "link", "effector_gw", "effector", "tpm"] { assert!(!configurable(name), "{name}"); }
}

#[test]
fn the_block_store_starts_right_after_keystore() {
    // 308-KRN-0183: its secrets client is keystore's; every image once, the others in BOOT_SERVICES' order.
    let units = units();
    assert_eq!(at(&units, "blockstore"), at(&units, "keystore") + 1);
    let moved = |u: &&str| moves(false).any(|(name, _)| name == *u);
    let rest: Vec<_> = units.iter().copied().filter(|u| !u.contains('#') && !moved(u)).collect();
    assert_eq!(rest, BOOT_SERVICES.iter().copied().filter(|u| !moved(u)).collect::<Vec<_>>());
    // A file cannot put keystore after it, and turning keystore off leaves the store on, without the client.
    let (plan, refused) = parsed("after keystore blockstore
");
    assert_eq!(refused, [(1, "CONTRADICTS INIT: THE OTHER NEEDS IT FIRST", "after keystore blockstore".to_string())]);
    assert_eq!(plan.after[at(&units, "keystore")], None);
    let (plan, _) = parsed("disable keystore
");
    assert!(!plan.off[at(&units, "blockstore")] && plan.needs[at(&units, "blockstore")].is_none());
    let order = order(&plan);
    assert!(order.iter().position(|u| *u == "keystore") < order.iter().position(|u| *u == "blockstore"));
}

#[test]
fn timed_starts_right_after_tls() {
    // 111-NET-0075: its NTS-KE client is tls's, lent only when tls runs.
    let units = units();
    assert_eq!(at(&units, "timed"), at(&units, "tls") + 1);
    assert!(at(&units, "netpolicy") < at(&units, "timed"));
}

#[test]
fn sunxi_mmc_starts_before_vfs_server() {
    // 100004-KRN-0299: last among the images but the shell, started right after nvme and its instance, so vfs_server,
    // which mounts the SD card, finds its driver running; the file cannot turn it off.
    let units = units();
    assert_eq!(at(&units, "sunxi_mmc"), at(&units, "nvme#1") + 1);
    assert!(at(&units, "sunxi_mmc") < at(&units, "vfs_server"));
    assert!(!configurable("sunxi_mmc"));
}

#[test]
fn the_emmcs_instance_follows_the_card_slots_and_is_no_disk_of_the_system() {
    // sunxi_mmc#1, the H5's eMMC (100004-KRN-0379): right after sunxi_mmc, before vfs_server, and in no list of disks.
    let units = units();
    assert_eq!(at(&units, "sunxi_mmc#1"), at(&units, "sunxi_mmc") + 1);
    assert!(at(&units, "sunxi_mmc#1") < at(&units, "vfs_server"));
    assert!(SERVICE_INSTANCES.contains(&"sunxi_mmc#1"));
    // No list of the system's disks may hold the H5's eMMC, the vendor's system.
    for never in ["sunxi_mmc#1"] {
        assert!(!STORE_DRIVERS.contains(&never) && !STORE_DISKS.contains(&never) && !VFS_DRIVERS.contains(&never), "{never}");
    }
}

#[test]
fn usb_hid_starts_after_vfs_server() {
    // 700-KRN-0300: its settings' scope is vfs_server's, so it starts right after it; usb_storage, whose disk vfs_server
    // may mount, still starts before.
    let units = units();
    assert_eq!(at(&units, "usb_hid"), at(&units, "vfs_server") + 1);
    assert!(at(&units, "usb_storage") < at(&units, "vfs_server"));
}

#[test]
fn sun8i_emac_starts_after_rtl8168_and_before_netstack() {
    // 100004-KRN-0305: last among the images, started right after rtl8168 and its instance, so netstack, which takes it
    // as a wired card, finds it running; a card's driver, so data/services.txt may turn it off.
    let units = units();
    assert_eq!(at(&units, "sun8i_emac"), at(&units, "rtl8168#1") + 1);
    assert!(at(&units, "sun8i_emac") < at(&units, "netstack"));
    assert!(configurable("sun8i_emac"));
}

#[test]
fn bcm_fmac_starts_after_vfs_server_and_can_be_turned_off() {
    // 100004-KRN-0306: it reads its firmware and NVRAM through vfs_server, so it starts after it, before the shell;
    // a radio's driver, so data/services.txt may turn it off, as bcm_wifi.
    let units = units();
    assert!(at(&units, "bcm_fmac") > at(&units, "vfs_server"));
    assert!(at(&units, "shell") > at(&units, "bcm_fmac"));
    assert!(configurable("bcm_fmac"));
}

#[test]
fn poco_passive_radio_after_wlan_gives_it_no_client_or_wait() {
    let u = ordered(false);
    let (radio, wlan) = (at(&u, "wcn_wifi"), at(&u, "wlan"));
    assert!(wlan < radio);
    assert!(!moves(false).any(|(name, _)| name == "wcn_wifi"));
    let plan = parse(b"after wcn_wifi wlan\n", &u, |_, _, _| panic!());
    assert_eq!(plan.after[radio], Some(wlan));
    let mut tried = [true; N];
    tried[radio] = false;
    assert!(plan.ready(&u, wlan, &tried));
    tried[wlan] = false;
    assert_eq!(plan.waits_for(&u, radio, &tried), Some(wlan));
    let (cycle, refused) = parsed("after wcn_wifi wlan\nafter wlan wcn_wifi\n");
    assert_eq!(refused, [(2, "A CYCLE OF after", "after wlan wcn_wifi".to_string())]);
    assert_eq!(order(&cycle), u[1..].to_vec());
}

#[test]
fn poco_station_is_opt_in_and_wlan_waits_for_its_grant() {
    assert!(BEFORE.contains(&("wlan", "wcn_wifi")));
    assert!(moves(true).any(|rule| rule == ("wcn_wifi", "bcm_wifi")));
    assert_eq!(Order::<N>::of(&BOOT_SERVICES, &SERVICE_INSTANCES).units().collect::<Vec<_>>(), Order::<N>::for_station(&BOOT_SERVICES, &SERVICE_INSTANCES, WCN_STATION).units().collect::<Vec<_>>());
    let u = ordered(true);
    assert_eq!(at(&u, "wcn_wifi"), at(&u, "bcm_fmac") + 1);
    assert!(at(&u, "wcn_wifi") < at(&u, "wlan"));
    assert_eq!(u.iter().filter(|&&s| s == "wcn_wifi").count(), 1);
    let mut rejected = Vec::new();
    let plan = parse(b"after wcn_wifi wlan\n", &u, |line, why, _| rejected.push((line, why)));
    assert_eq!(rejected, [(1, "CONTRADICTS INIT: THE OTHER NEEDS IT FIRST")]);
    let mut tried = [true; N];
    tried[at(&u, "wcn_wifi")] = false;
    assert_eq!(plan.waits_for(&u, at(&u, "wlan"), &tried), Some(at(&u, "wcn_wifi")));
    tried[at(&u, "wcn_wifi")] = true;
    assert!(plan.ready(&u, at(&u, "wlan"), &tried));
    let p = parse(b"disable wcn_wifi\n", &u, |_, _, _| panic!());
    assert!(p.off[at(&u, "wcn_wifi")]);
    assert_eq!(p.needs[at(&u, "wlan")], None);
    for station in [false, true] {
        assert!(wcn_allowed(true, false, station, false));
        assert!(!wcn_allowed(false, false, station, false));
        assert_eq!(wcn_allowed(false, true, station, false), station);
        assert!(!wcn_allowed(true, false, station, true));
        assert!(!wcn_allowed(true, true, station, true));
        assert!(!wcn_allowed(false, false, station, true));
        assert_eq!(wcn_allowed(false, true, station, true), !station);
    }
}

#[test]
fn bcm_fmac_starts_after_bcm_wifi_and_before_wlan_which_drives_it() {
    // 100004-KRN-0318: a radio wlan takes over idl/wlanfm.wit, so it is moved to just after bcm_wifi, before wlan.
    let units = units();
    assert_eq!(at(&units, "bcm_fmac"), at(&units, "bcm_wifi") + 1);
    assert!(at(&units, "bcm_fmac") < at(&units, "wlan"));
}

#[test]
fn the_boards_display_and_ir_drivers_start_last_before_the_shell_and_can_be_turned_off() {
    // 100004-KRN-0315: sunxi_display and sunxi_ir follow sun8i_emac, and the shell follows them.
    let units = units();
    assert_eq!(at(&units, "sunxi_ir"), at(&units, "sunxi_display") + 1);
    assert!(at(&units, "shell") > at(&units, "sunxi_ir"));
    assert!(at(&units, "sunxi_display") > at(&units, "sun8i_emac"));
    assert!(configurable("sunxi_display") && configurable("sunxi_ir"));
}

#[test]
fn the_boards_i2c_bus_and_its_pmic_start_after_sunxi_ir_and_can_be_turned_off() {
    // 100004-KRN-0366: sunxi_i2c, then axp_pmic, its client, after sunxi_ir. Turning the bus off turns the PMIC off.
    let units = units();
    assert_eq!(at(&units, "sunxi_i2c"), at(&units, "sunxi_ir") + 1);
    // 205-KRN-0389: the second instance, the A733's S_TWI0; moved before wlan with aic8800, its client (205-KRN-0400).
    assert_eq!(at(&units, "axp_pmic"), at(&units, "sunxi_i2c") + 1);
    assert!(configurable("sunxi_i2c") && configurable("sunxi_i2c#1") && configurable("axp_pmic"));
    assert!(NEEDS.contains(&("axp_pmic", "sunxi_i2c")));
}

#[test]
fn the_boards_spi_bus_and_its_flash_start_after_the_pmic_and_can_be_turned_off() {
    // 100004-KRN-0368: sunxi_spi, then spi_nor, its client, after axp_pmic. Turning the bus off turns the reader off.
    let units = units();
    assert_eq!(at(&units, "sunxi_spi"), at(&units, "axp_pmic") + 1);
    assert_eq!(at(&units, "spi_nor"), at(&units, "sunxi_spi") + 1);
    assert!(configurable("sunxi_spi") && configurable("spi_nor"));
    assert!(NEEDS.contains(&("spi_nor", "sunxi_spi")));
}

#[test]
fn the_boards_thermal_sensor_starts_after_spi_nor_and_can_be_turned_off() {
    // 100004-KRN-0371: sunxi_ths after spi_nor, configurable.
    let units = units();
    assert_eq!(at(&units, "sunxi_ths"), at(&units, "spi_nor") + 1);
    assert!(configurable("sunxi_ths"));
}

#[test]
fn the_phones_pmic_service_and_keys_start_last_before_the_shell_and_can_be_turned_off() {
    // 100005-KRN-0361: spmi_pmic, then pmic_keys, its client, after sunxi_ir; the shell follows them. Turning the
    // service off turns the keys off.
    let units = units();
    assert_eq!(at(&units, "spmi_pmic"), at(&units, "sunxi_ths") + 1);
    assert_eq!(at(&units, "pmic_keys"), at(&units, "spmi_pmic") + 1);
    // nvt_ts, unred, msgd, a733_npu, then aic8800 follow them in BOOT_SERVICES; aic8800 starts before wlan (205-KRN-0400).
    assert!(at(&units, "shell") > at(&units, "pmic_keys"));
    assert_eq!(at(&units, "jr510_accel"), at(&units, "nvt_ts") + 1);
    assert_eq!(at(&units, "wcn_wifi"), at(&units, "a733_npu") + 1);
    assert_eq!(at(&units, "shell"), at(&units, "wcn_wifi") + 1);
    assert!(configurable("wcn_wifi"));
    assert!(configurable("spmi_pmic") && configurable("pmic_keys") && configurable("aic8800"));
    assert!(NEEDS.contains(&("pmic_keys", "spmi_pmic")));
}

#[test]
fn the_phones_touch_panel_precedes_the_radio_in_the_image_table() {
    // 100005-KRN-0361: nvt_ts after pmic_keys, long after vfs_server (its firmware) and the compositor; then the accelerometer, proxy, radio and shell.
    let units = units();
    assert_eq!(at(&units, "nvt_ts"), at(&units, "pmic_keys") + 1);
    assert_eq!(at(&units, "jr510_accel"), at(&units, "nvt_ts") + 1);
    assert_eq!(at(&units, "wcn_wifi"), at(&units, "a733_npu") + 1);
    assert!(at(&units, "nvt_ts") > at(&units, "vfs_server") && at(&units, "nvt_ts") > at(&units, "compositor"));
    assert!(configurable("nvt_ts") && configurable("jr510_accel"));
}

#[test]
fn the_proxy_precedes_the_radio_after_its_broker_and_can_be_turned_off() {
    // 104000-KRN-0359: unred between jr510_accel and msgd; after netpolicy, whose flow it needs, and tls,
    // whose client it holds when tls runs. Turning the broker off turns the proxy off.
    let units = units();
    assert!(at(&units, "shell") > at(&units, "unred"));
    assert_eq!(at(&units, "unred"), at(&units, "jr510_accel") + 1);
    assert_eq!(at(&units, "wcn_wifi"), at(&units, "a733_npu") + 1);
    assert!(at(&units, "unred") > at(&units, "netpolicy") && at(&units, "unred") > at(&units, "tls"));
    assert!(configurable("unred"));
    assert!(NEEDS.contains(&("unred", "netpolicy")));
}

#[test]
fn msgd_starts_before_the_radio_after_netpolicy_tls_and_parse_and_can_be_turned_off() {
    // 950-KRN-0425: msgd after unred, then the NPU, radio and shell; after netpolicy, tls and parse, all three of which it needs.
    let units = units();
    assert_eq!(at(&units, "msgd"), at(&units, "unred") + 1);
    assert_eq!(at(&units, "shell"), at(&units, "wcn_wifi") + 1);
    assert!(at(&units, "msgd") > at(&units, "netpolicy") && at(&units, "msgd") > at(&units, "tls") && at(&units, "msgd") > at(&units, "parse"));
    assert!(configurable("msgd"));
    for need in ["netpolicy", "tls", "parse"] {
        assert!(NEEDS.contains(&("msgd", need)), "{need}");
        let (plan, _) = parsed(&format!("disable {need}\n"));
        assert_eq!(plan.needs[at(&units, "msgd")], Some(at(&units, need)), "{need}");
    }
}

#[test]
fn the_a733s_npu_starts_between_msgd_and_the_passive_radio_and_can_be_turned_off() {
    // 178-KRN-0341 part B: a733_npu after msgd, the passive POCO radio next, as aic8800 starts before wlan; configurable, and it needs no other service.
    let units = units();
    assert_eq!(at(&units, "a733_npu"), at(&units, "msgd") + 1);
    assert_eq!(at(&units, "wcn_wifi"), at(&units, "a733_npu") + 1);
    assert!(configurable("a733_npu"));
    assert!(!NEEDS.iter().any(|(name, _)| *name == "a733_npu"));
}

#[test]
fn no_file_changes_nothing() {
    let (plan, refused) = parsed("");
    assert!(refused.is_empty());
    assert_eq!(plan.counts(), (0, 0, 0));
    assert_eq!(order(&plan), units()[1..].to_vec());
}

#[test]
fn the_maintainers_example_disables_and_orders() {
    let (plan, refused) = parsed("# the machine has no speakers\ndisable tts\ndisable video_gw   # nor a camera\n\nafter windows sysmon\n");
    assert!(refused.is_empty(), "{refused:?}");
    let units = units();
    assert!(plan.off[at(&units, "tts")] && plan.off[at(&units, "video_gw")]);
    assert_eq!(plan.counts(), (2, 0, 1));
    let order = order(&plan);
    let place = |name| order.iter().position(|u| *u == name).unwrap();
    assert!(place("sysmon") < place("windows") && place("windows") < place("updater"));
    assert_eq!(order.len(), N - 1);
}

#[test]
fn turning_one_off_turns_off_what_needs_it() {
    let units = units();
    let (plan, _) = parsed("disable netstack\n");
    for name in ["netpolicy", "tls", "ssh", "msgd"] { assert!(plan.needs[at(&units, name)].is_some(), "{name}"); }
    for name in ["netpolicy", "tls", "ssh"] { assert_eq!(plan.needs[at(&units, name)], Some(at(&units, "netstack")), "{name}"); }
    assert_eq!(plan.needs[at(&units, "updater")], None); // it only starts after tls when tls runs
    let (plan, _) = parsed("disable keystore\n");
    assert_eq!(plan.needs[at(&units, "tls")], Some(at(&units, "keystore")));
    let (plan, _) = parsed("disable audio_gw\nenable audio_gw\n");
    assert_eq!(plan.counts(), (0, 0, 0)); // the later line wins
}

#[test]
fn an_image_names_its_instances() {
    let units = units();
    let (plan, refused) = parsed("disable virtio_net\nafter virtio_net sysmon\n");
    assert!(refused.is_empty(), "{refused:?}");
    for name in ["virtio_net", "virtio_net#1"] {
        assert!(plan.off[at(&units, name)]);
        assert_eq!(plan.after[at(&units, name)], Some(at(&units, "sysmon")));
    }
    // netstack starts after its cards, so after sysmon too.
    let order = order(&plan);
    let place = |name| order.iter().position(|u| *u == name).unwrap();
    assert!(place("sysmon") < place("virtio_net") && place("virtio_net") < place("virtio_net#1") && place("virtio_net#1") < place("netstack"));
}

#[test]
fn essential_unknown_and_malformed_lines_are_refused_and_change_nothing() {
    let (plan, refused) = parsed("disable logd\ndisable nosuchservice\nthis is not a directive\ndisable\nafter windows\n");
    let lines: Vec<_> = refused.iter().map(|(line, why, _)| (*line, *why)).collect();
    assert_eq!(lines, [(1, "ESSENTIAL: INIT ALWAYS STARTS IT"), (2, "UNKNOWN SERVICE"), (3, "NOT disable, enable OR after WITH ITS NAMES"),
                       (4, "NOT disable, enable OR after WITH ITS NAMES"), (5, "NOT disable, enable OR after WITH ITS NAMES")]);
    assert_eq!(refused[0].2, "disable logd");
    assert_eq!(plan.counts(), (0, 0, 0));
    let (_, refused) = parsed("disable shell\ndisable tpm\nafter shell windows\nafter windows nosuch\n");
    assert_eq!(refused.iter().map(|r| r.1).collect::<Vec<_>>(), ["ESSENTIAL: INIT ALWAYS STARTS IT", "ESSENTIAL: INIT ALWAYS STARTS IT",
                                                              "ESSENTIAL: INIT ALWAYS STARTS IT", "UNKNOWN SERVICE"]);
}

#[test]
fn an_order_against_inits_rules_or_in_a_cycle_is_refused() {
    let units = units();
    let (plan, refused) = parsed("after netstack tls\nafter keystore updater\nafter gpio shell\nafter tts tts\nafter windows sysmon\nafter sysmon windows\n");
    let why: Vec<_> = refused.iter().map(|(line, why, _)| (*line, *why)).collect();
    assert_eq!(why, [(1, "CONTRADICTS INIT: THE OTHER NEEDS IT FIRST"), (2, "CONTRADICTS INIT: THE OTHER NEEDS IT FIRST"),
                     (3, "CONTRADICTS INIT: THE OTHER NEEDS IT FIRST"), (4, "A SERVICE AFTER ITSELF"), (6, "A CYCLE OF after")]);
    assert_eq!(plan.after[at(&units, "windows")], Some(at(&units, "sysmon")));
    assert_eq!(plan.after[at(&units, "sysmon")], None);
    // A later `after` for the same service replaces the earlier one, and is checked without it.
    let (plan, refused) = parsed("after windows sysmon\nafter windows updater\nafter sysmon windows\nafter updater windows\n");
    assert_eq!(refused.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(4, "A CYCLE OF after")]);
    assert_eq!(plan.after[at(&units, "windows")], Some(at(&units, "updater")));
    assert_eq!(plan.after[at(&units, "sysmon")], Some(at(&units, "windows")));
    let started = order(&plan);
    let place = |name| started.iter().position(|u| *u == name).unwrap();
    assert!(place("updater") < place("windows") && place("windows") < place("sysmon"));
}

#[test]
fn waiting_for_an_essential_service_keeps_inits_order() {
    // An essential service that starts later: what waits for it starts right after it, before the shell.
    let (plan, refused) = parsed("after tts effector\n");
    assert!(refused.is_empty(), "{refused:?}");
    let started = order(&plan);
    let place = |name| started.iter().position(|u| *u == name).unwrap();
    assert!(place("effector") < place("tts") && place("tts") < place("shell"));
    // One that already started: no change.
    let (plan, _) = parsed("after tts loader\n");
    assert_eq!(order(&plan), units()[1..].to_vec());
}

#[test]
fn a_service_its_dependencies_wait_for_holds_them_back() {
    // keystore waits for sysmon: tls and ssh, which need it, and the updater after tls, wait too; wlan as well.
    let (plan, refused) = parsed("after keystore sysmon\n");
    assert!(refused.is_empty(), "{refused:?}");
    let order = order(&plan);
    let place = |name| order.iter().position(|u| *u == name).unwrap();
    for name in ["tls", "ssh", "wlan", "updater"] { assert!(place("keystore") < place(name), "{name}"); }
    assert!(place("tls") < place("updater") && place("wlan") < place("netstack") && place("updater") < place("shell"));
}

#[test]
fn a_long_or_foreign_file_is_cut_or_skipped_by_line() {
    let mut text = "disable tts\n".to_string();
    text += &"# padding\n".repeat(500);
    text += "disable video_gw\n";
    let (plan, refused) = parsed(&text);
    assert_eq!(refused[0].1, "LONGER THAN 4 KiB: THE REST LEFT OUT");
    assert!(plan.off[at(&units(), "tts")] && !plan.off[at(&units(), "video_gw")]);
    let (plan, refused) = parsed("disable tts\ndisable vidéo\n\u{0}\u{1}\n");
    assert_eq!(refused.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(2, "NOT ASCII"), (3, "NOT disable, enable OR after WITH ITS NAMES")]);
    assert_eq!(plan.counts(), (1, 0, 0));
    let (_, refused) = parsed("disable tts\r\nafter windows sysmon\r\n");
    assert!(refused.is_empty(), "{refused:?}"); // a file written on Windows
}

// data/memory.conf (262-KRN-0178): the line init reads for nnd at each start, as the loader reads a program's.
#[test]
fn the_memory_line_of_a_name() {
    let text = "# the owner's lines\nmemtest 160\nNND 64 # the model service\nnnd 32\nkbench\n";
    assert_eq!(memconf::mib(text, "nnd"), Some(64), "the first line of the name, its case aside");
    assert_eq!(memconf::mib(text, "memtest"), Some(160));
    assert_eq!(memconf::mib(text, "kbench"), None, "a line without its MiB gives nothing");
    assert_eq!(memconf::mib(text, "shell"), None);
    assert_eq!(memconf::mib("nnd 99999999\n", "nnd"), Some(65534), "at most one below the spawner's whole quota");
    assert_eq!(memconf::mib("# nnd 64\nnnd x\nnnd 8\n", "nnd"), Some(8), "a comment and a bad line are passed over");
}

#[test]
fn a733_gmac_is_configurable_and_started_before_the_network_stack(){
    let u=units();assert!(at(&u,"a733_gmac")<at(&u,"netstack"));
    assert!(configurable("a733_gmac"));
    let (plan,refused)=parsed("disable a733_gmac\n");assert!(refused.is_empty());
    assert!(plan.off[at(&u,"a733_gmac")]);assert!(!plan.off[at(&u,"netstack")]);
}

#[test]
fn poco_private_input_is_single_use_and_erased_on_early_return() {
    use radio_input::{BYTES, Input, Words};
    use std::cell::Cell;
    struct Probe(usize, Cell<usize>, Cell<usize>);
    impl Words for &Probe {
        fn bytes(&self) -> usize { self.0 }
        fn read(&self, at: usize) -> u32 {
            assert_eq!(at, self.1.get());
            self.1.set(at + 4);
            (at as u32) ^ 0xfeedbeef
        }
        fn clear(&self, at: usize) {
            assert_eq!(at, self.2.get());
            self.2.set(at + 4);
        }
    }
    for bytes in [0, BYTES - 4, BYTES + 4] {
        let bad = Probe(bytes, Cell::new(0), Cell::new(0));
        assert!(Input::checked(&bad).is_none());
        assert_eq!((bad.1.get(), bad.2.get()), (0, 0));
    }
    for chunks in [0, 1, 2] {
        let source = Probe(BYTES, Cell::new(0), Cell::new(0));
        let mut input = Input::checked(&source).unwrap();
        assert!(!input.consume(&mut [0u8; 3]));
        let mut copied = 0;
        for len in [6 << 20, 4 << 20].into_iter().take(chunks) {
            let mut dst = vec![0; len];
            assert!(input.consume(&mut dst));
            assert_eq!(&dst[..4], &((copied as u32) ^ 0xfeedbeef).to_le_bytes());
            copied += len;
            assert_eq!(source.2.get(), copied);
        }
        if chunks == 2 { assert!(!input.consume(&mut [0; 4])); }
        drop(input);
        assert_eq!((source.1.get(), source.2.get()), (copied, BYTES));
    }
}

#[test]
fn comparison_requires_an_enrolled_nonlive_trial_on_b() {
    for mask in 0..16 {
        assert_eq!(comparison_trial(mask & 1 != 0, mask & 2 != 0, mask & 4 != 0, mask & 8 != 0), mask == 14);
    }
}

#[test]
fn country_argument_is_exclusive_to_the_opted_in_paired_station() {
    for bits in 0u8..32 {
        for code in [None, Some("uz"), Some("00"), Some("UZ")] {
            let radio = if bits & 1 == 1 { "wcn_wifi" } else { "bcm_fmac" };
            assert_eq!(paired_country(radio, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0, bits & 16 != 0, code),
                       bits == 31 && code == Some("UZ"));
        }
    }
}

#[test]
fn the_a733s_radio_and_its_pmic_bus_start_after_vfs_server_and_before_wlan() {
    // 205-KRN-0400: aic8800 reads its firmware through vfs_server and its rails through sunxi_i2c#1, and wlan takes it as
    // its FullMAC radio: S_TWI0's instance right after vfs_server's followers, aic8800 right after it, both before wlan.
    let units = units();
    assert!(at(&units, "sunxi_i2c#1") > at(&units, "vfs_server"));
    assert_eq!(at(&units, "sunxi_i2c#1"), at(&units, "usb_hid") + 1);
    assert_eq!(at(&units, "aic8800"), at(&units, "sunxi_i2c#1") + 1);
    assert!(at(&units, "aic8800") < at(&units, "wlan"));
    assert!(BEFORE.contains(&("wlan", "aic8800")));
    // Nothing else moves: the other units keep the order they had with images alone moved.
    let others: Vec<_> = units[1..].iter().copied().filter(|u| !matches!(*u, "sunxi_i2c#1" | "aic8800")).collect();
    let before: Vec<_> = image_order().into_iter().filter(|u| !matches!(*u, "sunxi_i2c#1" | "aic8800")).collect();
    assert_eq!(others, before);
    // A file may still order or turn it off; wlan after it is init's own rule.
    let (plan, refused) = parsed("disable aic8800\n");
    assert!(refused.is_empty() && plan.off[at(&units, "aic8800")]);
}

#[test]
fn a_moved_unit_may_follow_an_instance_or_a_moved_one() {
    // Each unit once, init first, every instance after its image's first one unless MOVED places it.
    let units = units();
    assert_eq!(units.iter().collect::<std::collections::HashSet<_>>().len(), N);
    for instance in SERVICE_INSTANCES.iter().filter(|i| !moves(false).any(|(m, _)| m == **i)) {
        assert!(at(&units, base(instance)) < at(&units, instance), "{instance}");
    }
    for (m, after) in moves(false) { assert!(at(&units, after) < at(&units, m), "{m} after {after}"); }
}
