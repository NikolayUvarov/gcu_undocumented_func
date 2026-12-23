//! pmic_keys (100005-DRV-0144): the PON block's real-time status and a PMIC GPIO as the POCO C40's PM6125 has them
//! (Xiaomi's frost tree), then the keys: their decoding, a glitch, a press, a held volume key's repeats, power's short
//! and long press, a key not read, init's arguments and the event words. The arbiter's model moved to
//! tests/spmi_pmic_host.rs with the arbiter (100005-MOB-0030); the keys' badge is checked there. Not the phone (MC-12.1).
#![allow(dead_code)]
#[path = "../common/abi.rs"]
mod abi;
#[path = "../pmic_keys/src/args.rs"]
mod args;
#[path = "../pmic_keys/src/keys.rs"]
mod keys;
#[path = "../pmic_keys/src/shortcut.rs"]
mod shortcut;
#[path = "../pmic_keys/src/backlight.rs"]
mod backlight;
#[path = "../libmind/src/keys.rs"]
mod mind_keys;

use keys::{Key, Keys, Out, Sample};

#[test]
fn the_pmics_blocks_are_where_the_frost_tree_puts_them() {
    assert_eq!(keys::gpio(1), 0xC000);
    assert_eq!(keys::gpio(5), 0xC400);
    assert_eq!((keys::PON_RT_STS, keys::PON_POWER, keys::PON_RESIN), (0x10, 1, 2));
    assert_eq!((keys::GPIO_RT_STS, keys::GPIO_MODE_CTL, keys::GPIO_DIG_PULL_CTL, keys::GPIO_EN_CTL), (0x10, 0x40, 0x42, 0x46));
    // LV/MV GPIOs keep the direction in bits 1:0, the older ones in 6:4; the block must be enabled.
    assert!(keys::gpio_reads(0x10, 0x00, 0x80));
    assert!(keys::gpio_reads(0x11, 0x02, 0x80));
    assert!(!keys::gpio_reads(0x10, 0x01, 0x80)); // an output
    assert!(!keys::gpio_reads(0x10, 0x00, 0x00)); // disabled
    assert!(keys::gpio_reads(0x09, 0x00, 0x80));
    assert!(!keys::gpio_reads(0x09, 0x10, 0x80));
    assert!(keys::gpio_reads(0x09, 0x20, 0x80));
}

#[test]
fn a_sample_reads_the_pon_status_and_the_line() {
    assert_eq!(Sample::from(Some(0), Some(1)), Sample { power: Some(false), down: Some(false), up: Some(false) });
    assert_eq!(Sample::from(Some(1), Some(0)), Sample { power: Some(true), down: Some(false), up: Some(true) });
    assert_eq!(Sample::from(Some(2), None), Sample { power: Some(false), down: Some(true), up: None });
    assert_eq!(Sample::from(None, Some(1)), Sample { power: None, down: None, up: Some(false) });
    // Other bits of RT_STS are not the keys'.
    assert_eq!(Sample::from(Some(0xFC), Some(0xFE)), Sample { power: Some(false), down: Some(false), up: Some(true) });
}

fn run(keys: &mut Keys, polls: &[(Sample, u64)]) -> Vec<(u64, Out)> {
    let mut outs = vec![];
    for &(sample, now) in polls { keys.poll(sample, now, false, &mut |o| outs.push((now, o))); }
    outs
}

fn idle() -> Sample { Sample::from(Some(0), Some(1)) }
fn up_pressed() -> Sample { Sample::from(Some(0), Some(0)) }

#[test]
fn a_glitch_of_one_poll_is_no_press() {
    let mut keys = Keys::new();
    let outs = run(&mut keys, &[(idle(), 0), (up_pressed(), 20), (idle(), 40), (idle(), 60), (Sample::from(Some(2), Some(1)), 80), (idle(), 100)]);
    assert!(outs.is_empty(), "{:?}", outs);
    assert!(!keys.held(Key::VolumeUp));
}

#[test]
fn a_held_volume_key_repeats_and_is_released() {
    let mut keys = Keys::new();
    let mut polls = vec![(idle(), 0)];
    for t in (20..=1000).step_by(20) { polls.push((up_pressed(), t)); }
    polls.push((idle(), 1020));
    polls.push((idle(), 1040));
    let outs = run(&mut keys, &polls);
    // Pressed at the second poll (40 ms), again 500 ms later, then every 150 ms, released at the second idle poll.
    let at: Vec<u64> = outs.iter().map(|(t, _)| *t).collect();
    assert_eq!(at, vec![40, 540, 700, 860, 1040]);
    assert!(outs[..4].iter().all(|(_, o)| *o == Out::Volume(Key::VolumeUp, true)));
    assert_eq!(outs[4].1, Out::Volume(Key::VolumeUp, false));
}

#[test]
fn volume_down_is_pons_resin() {
    let mut keys = Keys::new();
    let down = Sample::from(Some(keys::PON_RESIN), Some(1));
    let outs = run(&mut keys, &[(down, 0), (down, 20), (idle(), 40), (idle(), 60)]);
    assert_eq!(outs, vec![(20, Out::Volume(Key::VolumeDown, true)), (60, Out::Volume(Key::VolumeDown, false))]);
}

#[test]
fn power_briefly_is_a_tap_and_long_fires_once() {
    let power = Sample::from(Some(keys::PON_POWER), Some(1));
    let mut keys = Keys::new();
    let outs = run(&mut keys, &[(power, 0), (power, 20), (power, 300), (idle(), 320), (idle(), 340)]);
    assert_eq!(outs, vec![(20, Out::PowerDown), (340, Out::PowerTap)]);
    let mut keys = Keys::new();
    let mut polls = vec![(power, 0)];
    for t in (20..=3000).step_by(20) { polls.push((power, t)); }
    polls.extend([(idle(), 3020), (idle(), 3040)]);
    let outs = run(&mut keys, &polls);
    assert_eq!(outs, vec![(20, Out::PowerDown), (2020, Out::PowerHeld)]);
}

#[test]
fn releasing_at_the_two_second_boundary_never_loses_the_press() {
    let power = Sample::from(Some(keys::PON_POWER), Some(1));
    for (elapsed, expected) in [(1999, Out::PowerTap), (2000, Out::PowerHeld), (2001, Out::PowerHeld)] {
        let polls = [(power, 0), (power, 20), (power, 1980), (idle(), elapsed), (idle(), elapsed + 50)];
        assert_eq!(run(&mut Keys::new(), &polls), vec![(20, Out::PowerDown), (elapsed + 50, expected)]);
    }
}

#[test]
fn a_key_not_read_keeps_its_state() {
    let mut keys = Keys::new();
    let none = Sample { power: Some(false), down: Some(false), up: None };
    let outs = run(&mut keys, &[(up_pressed(), 0), (up_pressed(), 20), (none, 40), (none, 60), (up_pressed(), 80)]);
    // Held through the polls that could not read it, no release, no second press; a repeat once it is read again past the delay.
    assert_eq!(outs, vec![(20, Out::Volume(Key::VolumeUp, true))]);
    let outs = run(&mut keys, &[(up_pressed(), 600)]);
    assert_eq!(outs, vec![(600, Out::Volume(Key::VolumeUp, true))]);
}

#[test]
fn inits_arguments() {
    let a = args::args("qcom,spmi-pmic-arb");
    assert_eq!(a, args::Args { compatible: args::COMPATIBLE, slave: 0, pon: 0x800, vol_up: Some(5), backlight: None });
    let a = args::args("qcom,spmi-pmic-arb slave=1 pon=0x1300 vol-up=3");
    assert_eq!((a.slave, a.pon, a.vol_up), (1, 0x1300, Some(3)));
    let a = args::args("qcom,spmi-pmic-arb vol-up=none slave=16 pon=0x801");
    assert_eq!((a.slave, a.pon, a.vol_up), (0, 0x800, None));
    assert_eq!(args::args("").compatible, "");
}

#[test]
fn the_event_words_are_the_volume_keys() {
    use abi::*;
    for (code, named) in [(KEY_VOLUME_UP, mind_keys::Code::VolumeUp), (KEY_VOLUME_DOWN, mind_keys::Code::VolumeDown)] {
        let press = input_event(0, code, 0, true, 0);
        assert_eq!(mind_keys::Key::from_event(press).map(mind_keys::Key::code), Some(named));
        let release = input_event(0, code, 0, false, 0);
        assert_eq!(mind_keys::Key::from_event(release), None);
        assert_eq!((event_key(release), event_byte(press)), (code, 0));
    }
}

// A DesignWare DSI host's generic FIFO: payload words and headers as written; the FIFOs drain at once unless `stuck`.
#[derive(Default)]
struct Dsi { payload: Vec<u32>, packets: Vec<(u32, Vec<u32>)>, stuck: bool }
impl backlight::Bus for Dsi {
    fn read(&mut self, offset: usize) -> u32 {
        assert_eq!(offset, backlight::CMD_PKT_STATUS, "only the status is read");
        if self.stuck { backlight::GEN_CMD_FULL } else { backlight::GEN_CMD_EMPTY | backlight::GEN_PLD_W_EMPTY }
    }
    fn write(&mut self, offset: usize, value: u32) {
        match offset {
            backlight::GEN_PLD_DATA => self.payload.push(value),
            backlight::GEN_HDR => { let words = std::mem::take(&mut self.payload); self.packets.push((value, words)); }
            other => panic!("wrote {other:#x}: only the generic FIFO may be written"),
        }
    }
}

#[test]
fn the_backlight_goes_off_and_on_as_the_stock_driver_sends_it() {
    // Off: the page select (FF 10, FB 01), "bl off pre" (53 24), then DCS 51 00 00, as run from U-Boot on the phone.
    let mut dsi = Dsi::default();
    backlight::set(&mut dsi, 0).unwrap();
    assert_eq!(dsi.packets, vec![(0x229, vec![0x10ff]), (0x229, vec![0x01fb]), (0x229, vec![0x2453]), (0x339, vec![0x0000_0051])]);
    // On at the maximum: 51 07 FF (the high four bits, then the low byte); no "bl off pre".
    let mut dsi = Dsi::default();
    backlight::set(&mut dsi, 0x7FF).unwrap();
    assert_eq!(dsi.packets, vec![(0x229, vec![0x10ff]), (0x229, vec![0x01fb]), (0x339, vec![0x00ff_0751])]);
    assert_eq!(backlight::brightness_bytes(0x400), [0x51, 0x04, 0x00]);
    assert_eq!(backlight::brightness_bytes(0xFFFF), [0x51, 0x07, 0xFF]);
}

#[test]
fn a_stuck_dsi_fifo_is_a_fault_not_a_hang() {
    let mut dsi = Dsi { stuck: true, ..Dsi::default() };
    assert!(matches!(backlight::set(&mut dsi, 0), Err(backlight::Fault::Fifo(_))));
    assert!(dsi.packets.is_empty(), "no header written while the command FIFO is full");
    assert_eq!(backlight::long(&mut Dsi::default(), backlight::DCS_LONG, &[0; 17]), Err(backlight::Fault::TooLong));
}

#[test]
fn the_panel_probe_reads_only_status_and_configuration_at_bounded_times() {
    struct Host(Vec<usize>);
    impl backlight::Bus for Host {
        fn read(&mut self, offset: usize) -> u32 { self.0.push(offset); offset as u32 }
        fn write(&mut self, _: usize, _: u32) { panic!("read-only observation"); }
    }
    let mut dsi = Host(Vec::new());
    let mut next = 0;
    for t in [1525, 24_000, 32_000, 65_000, 90_000, 98_000, 115_000, 140_000] {
        let expected = [4, 0x34, 0x38, 0x74, 0xb0];
        assert_eq!(backlight::observe(&mut dsi, t, &mut next), Some(expected));
        assert_eq!(backlight::observe(&mut dsi, t + 20, &mut next), None);
        assert_eq!(std::mem::take(&mut dsi.0), expected.map(|v| v as usize));
    }
    assert_eq!(backlight::observe(&mut dsi, u64::MAX, &mut next), None);
    assert_eq!(backlight::SPAN, 0xb4);
    next = 0;
    assert!(backlight::observe(&mut dsi, 100_000, &mut next).is_some());
    assert_eq!(backlight::observe(&mut dsi, 100_020, &mut next), None);
    assert_eq!(next, 6);
}

#[test]
fn each_hold_restores_the_requested_level_even_when_the_last_command_was_on() {
    let mut screen = Some((Dsi::default(), 0x400, false));
    let restore = [(0x229, vec![0x10ff]), (0x229, vec![0x01fb]), (0x339, vec![0x0451])];
    for _ in 0..2 {
        backlight::for_menu(&mut screen).unwrap();
        let (bus, _, lit) = screen.as_mut().unwrap();
        assert!(*lit);
        assert_eq!(std::mem::take(&mut bus.packets), restore);
    }
}

#[test]
fn the_menu_needs_no_dsi_but_must_observe_a_lent_hosts_failure() {
    assert!(backlight::for_menu::<Dsi>(&mut None).is_ok());
    for was_lit in [false, true] {
        let mut screen = Some((Dsi { stuck: true, ..Dsi::default() }, 0x400, was_lit));
        assert!(matches!(backlight::for_menu(&mut screen), Err(backlight::Fault::Fifo(_))));
        assert_eq!(screen.unwrap().2, was_lit);
    }
}

#[test]
fn the_backlight_level_is_an_argument_in_the_panels_range() {
    assert_eq!(args::args("qcom,spmi-pmic-arb backlight=1024").backlight, Some(1024));
    assert_eq!(args::args("qcom,spmi-pmic-arb backlight=0x7ff").backlight, Some(0x7FF));
    for bad in ["backlight=0", "backlight=2048", "backlight=x", ""] {
        assert_eq!(args::args(&format!("qcom,spmi-pmic-arb {bad}")).backlight, None, "{bad}");
    }
}

#[path = "../shell/src/keymenu.rs"]
mod keymenu;
use keymenu::{Item, Menu, Press::*};

#[test]
fn a_single_five_second_hold_opens_the_menu_without_starting_wm() {
    let power = Sample::from(Some(keys::PON_POWER), Some(1));
    let mut keys = Keys::new();
    let mut menu = None;
    for t in (0..=5100).step_by(20) {
        keys.poll(if t < 5000 { power } else { idle() }, t, false, &mut |event| match event {
            Out::PowerDown => {}
            Out::PowerHeld => assert_eq!(Menu::press(&mut menu, Hold, t), None),
            _ => panic!("unexpected event: {event:?}"),
        });
    }
    assert_eq!(menu.unwrap().mark, 0);
    // The release above must not immediately select the default item.
    for t in (5120..=5300).step_by(20) {
        keys.poll(if t < 5240 { power } else { idle() }, t, false, &mut |event| match event {
            Out::PowerDown => {}
            Out::PowerTap => assert_eq!(Menu::press(&mut menu, Tap, t), Some(Item::Wm)),
            _ => panic!("unexpected event: {event:?}"),
        });
    }
    assert!(menu.is_none());
}

#[test]
fn both_power_commands_need_a_second_hold_and_volume_cancels_confirmation() {
    for (moves, action) in [(1, Item::Reboot), (2, Item::Shutdown)] {
        let mut menu = None;
        assert_eq!(Menu::press(&mut menu, Up, 0), None);
        assert!(menu.is_none());
        Menu::press(&mut menu, Hold, 20);
        for _ in 0..moves { Menu::press(&mut menu, Up, 50); }
        assert_eq!(Menu::press(&mut menu, Tap, 2300), None);
        assert!(menu.unwrap().confirm);
        assert_eq!(Menu::press(&mut menu, Down, 2400), None);
        assert!(!menu.unwrap().confirm);
        assert_eq!(Menu::press(&mut menu, Tap, 4500), None);
        assert_eq!(Menu::press(&mut menu, Tap, 4600), None);
        assert!(menu.unwrap().confirm);
        assert_eq!(Menu::press(&mut menu, Hold, 6700), Some(action));
        assert!(menu.is_none());
    }
}

#[test]
fn an_expired_confirmation_cannot_run_and_both_directions_wrap() {
    let mut menu = None;
    for (key, now) in [(Hold, 0), (Up, 1000), (Tap, 3300)] { assert_eq!(Menu::press(&mut menu, key, now), None); }
    assert!(menu.unwrap().confirm);
    assert!(!menu.unwrap().expired(33299));
    assert!(menu.unwrap().expired(33300));
    assert_eq!(Menu::press(&mut menu, Hold, 33300), None);
    assert!(!menu.unwrap().confirm);
    assert_eq!(menu.unwrap().mark, 0);
    for (key, now) in [(Up, 34000), (Down, 35000), (Down, 36000)] { Menu::press(&mut menu, key, now); }
    assert_eq!(Menu::press(&mut menu, Tap, 39000), Some(Item::Tests));
    for (key, now) in [(Hold, 42000), (Down, 43000), (Down, 44000)] { Menu::press(&mut menu, key, now); }
    assert_eq!(Menu::press(&mut menu, Tap, 47000), Some(Item::Exit));
    assert!(menu.is_none());
}


#[test]
fn a_tap_cannot_open_a_menu_or_select_after_timeout_and_a_second_hold_cannot_start_wm() {
    let mut menu = None;
    assert_eq!(Menu::press(&mut menu, Tap, 1000), None);
    assert!(menu.is_none());
    Menu::press(&mut menu, Hold, 3100);
    assert_eq!(Menu::press(&mut menu, Hold, 5200), None);
    assert!(menu.is_some());
    assert_eq!(Menu::press(&mut menu, Tap, 35200), None);
    assert!(menu.is_none());
}

#[test]
fn owner_shortcut_has_no_character_or_enter_and_only_one_press() {
    let mut sent = Vec::new();
    assert!(shortcut::send(Out::PowerTap, |app, owner, attention| {
        assert_eq!(app, 0);
        assert!(!attention);
        sent.push(owner);
        Ok::<_, ()>(())
    }));
    assert_eq!(sent.len(), 2);
    assert!(abi::event_pressed(sent[0]));
    assert!(!abi::event_pressed(sent[1]));
    let decoded = sent.into_iter().filter_map(mind_keys::Key::from_event).collect::<Vec<_>>();
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].code(), mind_keys::Code::Menu);
    assert!(decoded[0].shift());
    assert_eq!(decoded[0].char(), None);
    assert_eq!(abi::event_byte(decoded[0].0), 0);
}

#[test]
fn only_a_hold_takes_focus_and_a_refused_attention_withholds_the_menu() {
    let mut events = Vec::new();
    let mut send = |app, owner, attention| { events.push((app, owner, attention)); Ok::<_, ()>(()) };
    assert!(!shortcut::send(Out::PowerDown, &mut send));
    assert!(!shortcut::send(Out::Volume(Key::VolumeDown, true), &mut send));
    assert!(shortcut::send(Out::PowerHeld, &mut send));
    assert_eq!(events, vec![(0, 0, true),
        (0, abi::input_event(0, abi::KEY_MENU, 0, true, 0), false),
        (0, abi::input_event(0, abi::KEY_MENU, 0, false, 0), false)]);
    let mut calls = 0;
    assert!(!shortcut::send(Out::PowerHeld, |app, owner, attention| {
        calls += 1;
        assert_eq!((app, owner, attention), (0, 0, true));
        Err(())
    }));
    assert_eq!(calls, 1);
}

#[test]
fn menu_returns_only_the_immediately_interrupted_desktop_on_its_own_console_once() {
    let mut back = keymenu::ReturnTo::default();
    back.opened(0, 10);
    assert_eq!(back.dismiss(0), None);
    for (opened, closed, delay, want) in [(1, 1, 7, Some(37)), (1, 2, 7, None), (2, 1, 7, None), (1, 1, 501, None)] {
        back.background(37, 1, 200);
        back.opened(opened, 200 + delay);
        assert_eq!(back.dismiss(closed), want);
        assert_eq!(back.dismiss(1), None);
    }
}

#[test]
fn desktop_ignores_listed_tasks_that_already_exited() {
    let live = |pids: &[u64]| keymenu::live_desktop(pids.iter().copied(), |pid| pid > 4);
    assert_eq!(live(&[2, 4]), Ok(None));
    assert_eq!(live(&[2, 7, 4]), Ok(Some(7)));
    assert_eq!(live(&[6, 2, 7]), Err(()));
}

#[test]
fn desktop_rechecks_a_vanished_target_without_hiding_other_errors() {
    use keymenu::{desktop, Desktop::*};
    let vanished = |e: &u8| *e == 1;
    assert_eq!(desktop(|| Ok(None), |_| panic!(), vanished), Launch);
    assert_eq!(desktop(|| Err(()), |_| panic!(), vanished), Several);
    assert_eq!(desktop(|| Ok(Some(5)), |pid| { assert_eq!(pid, 5); Ok(()) }, vanished), Focused);
    let mut count = 0;
    assert_eq!(desktop(|| { count += 1; Ok(Some(5)) }, |_| Err(2), vanished), Failed(5, 2));
    assert_eq!(count, 1);
    for (next, expected) in [(Ok(None), Launch), (Ok(Some(8)), Failed(5, 1)), (Err(()), Failed(5, 1))] {
        let mut scans = [Ok(Some(5)), next].into_iter();
        assert_eq!(desktop(|| scans.next().unwrap(), |_| Err(1), vanished), expected);
        assert!(scans.next().is_none());
    }
}

#[path = "../pmic_keys/src/report.rs"] mod report;

#[test]
fn a_panel_report_survives_lost_calls_and_new_commands_replace_pending_ones() {
    let mut p = report::Panel::default();
    p.update(0, |_| panic!("no successful brightness command"));
    p.changed(false);
    let mut log = Vec::new();
    for t in [20, 40, 100, 120, 2120] {
        p.update(t, |lit| { log.push((t, lit)); t != 20 });
    }
    assert_eq!(log, [(20,false), (120,false), (2120,false)]);
    p.changed(false);
    p.update(2200, |_| false);
    p.changed(true);
    p.update(2220, |lit| { log.push((2220, lit)); true });
    assert_eq!(log.last(), Some(&(2220,true)));
    p.update(2300, |_| panic!("no pending off after wake"));
}

#[test]
fn held_confirmation_waits_past_the_old_pmic_timeout_for_two_released_samples() {
    let power = Sample::from(Some(keys::PON_POWER | 4), Some(1));
    let mut menu = None;
    for (press, t) in [(Hold, 0), (Up, 20), (Up, 40), (Tap, 60)] {
        assert_eq!(Menu::press(&mut menu, press, t), None);
    }
    assert!(menu.unwrap().confirm);
    let mut keys = Keys::new();
    let mut actions = vec![];
    for t in (80..=5400).step_by(20) {
        let reading = match t {
            4800 | 5100 => idle(),
            5120 => Sample::default(),
            5140.. => idle(),
            _ => power,
        };
        keys.poll(reading, t, menu.is_some_and(|m| m.confirm), &mut |event| match event {
            Out::PowerDown => {}
            Out::PowerHeld => actions.push((t, Menu::press(&mut menu, Hold, t))),
            _ => panic!("unwanted confirmation event: {event:?}"),
        });
        if t < 5160 { assert!(actions.is_empty()); }
    }
    assert_eq!(actions, [(5160, Some(Item::Shutdown))]);
    assert!(menu.is_none());
}

#[test]
fn short_release_in_confirmation_cannot_turn_the_phone_off() {
    let power = Sample::from(Some(keys::PON_POWER), Some(1));
    for (elapsed, expected) in [(1999, Out::PowerTap), (2000, Out::PowerHeld), (4500, Out::PowerHeld)] {
        let mut keys = Keys::new();
        let mut events = vec![];
        for (sample, t) in [(power, 0), (power, 20), (power, elapsed - 1), (idle(), elapsed), (idle(), elapsed + 20)] {
            keys.poll(sample, t, true, &mut |event| events.push((t, event)));
        }
        assert_eq!(events, [(20, Out::PowerDown), (elapsed + 20, expected)]);
    }
}

#[test]
fn only_an_explicit_refusal_can_resume_the_interrupted_desktop() {
    use keymenu::PowerOff;
    for (answer, resume) in [(Ok(Err(1)), true), (Ok(Ok(())), false), (Err(2), false)] {
        for shown in [0, 1] {
            let mut back = keymenu::ReturnTo::default();
            back.background(36, 0, 100);
            back.opened(0, 104);
            assert_eq!(back.after_shutdown(PowerOff::from_reply(&answer)), resume);
            assert_eq!(back.dismiss(shown), (resume && shown == 0).then_some(36));
            assert_eq!(back.dismiss(0), None);
        }
    }
    let mut back = keymenu::ReturnTo::default();
    assert!(back.after_shutdown(PowerOff::Refused));
    assert_eq!(back.dismiss(0), None);
}

#[test]
fn remote_restart_permission_is_separate_from_restarting_and_needs_local_confirmation() {
    for (moves, item) in [(3, Item::AllowReboot), (4, Item::DenyReboot)] {
        let mut menu = None;
        Menu::press(&mut menu, Hold, 10);
        for _ in 0..moves { assert_eq!(Menu::press(&mut menu, Down, 20), None); }
        assert_eq!(Menu::press(&mut menu, Hold, 2200), None);
        assert_eq!(Menu::press(&mut menu, Tap, 2400), None);
        assert!(menu.unwrap().confirm);
        assert_eq!(Menu::press(&mut menu, Up, 2650), None);
        assert!(!menu.unwrap().confirm);
        assert_eq!(Menu::press(&mut menu, Tap, 2700), None);
        assert_eq!(Menu::press(&mut menu, Hold, 32700), None);
        assert_eq!(menu.unwrap().mark, 0);
        for _ in 0..moves { Menu::press(&mut menu, Down, 32800); }
        assert_eq!(Menu::press(&mut menu, Tap, 33000), None);
        assert_eq!(Menu::press(&mut menu, Tap, 33500), None);
        assert_eq!(Menu::press(&mut menu, Hold, 36000), Some(item));
        assert!(menu.is_none());
    }
    let mut menu = None;
    Menu::press_on(&mut menu, Hold, 0, false);
    assert_eq!(menu.unwrap().items(), &[Item::Wm, Item::Tests, Item::Exit, Item::Shutdown, Item::Reboot]);
}
