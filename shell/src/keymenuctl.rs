//! The local phone menu keeps the prompt, its editing state and the console's scrollback intact.
use crate::keymenu::{Item, Menu, Press, ReturnTo};
use crate::{flowctl, passctl, secretctl, Shell};
use core::fmt::Write;
use mind::gfx::Screen;
use mind::input::{Code, Key};

pub fn draw(screen: Screen, menu: Menu) {
    let (w, h) = (screen.width, screen.height);
    let controls = 2 + menu.items().len() * 2;
    let scale = (w / (8 * 26)).min(h / (16 * (controls + 5))).clamp(1, 4);
    let (cw, ch) = (scale * 8, scale * 16);
    let top = h.saturating_sub((controls + 3) * ch) / 2;
    let line = |row: usize, text: &str, fg, bg| {
        let x = w.saturating_sub(cw * text.len()) / 2;
        let y = top + ch * row;
        screen.fill(0, y, w, ch, bg);
        for (i, c) in text.chars().enumerate() { screen.glyph_cell(x + i * cw, y, cw, ch, c, fg, Some(bg)); }
    };
    let (dark, light, accent) = (0x111827, 0xE5EBF5, if menu.confirm { 0xFFBB70 } else { 0x76E5CD });
    screen.clear(dark);
    let title = match (menu.confirm, menu.items()[menu.mark]) {
        (false, _) => "MIND CORE",
        (true, Item::AllowReboot) => "ALLOW REMOTE REBOOTS?",
        (true, Item::DenyReboot) => "DENY REMOTE REBOOTS?",
        _ => "CONFIRM?",
    };
    line(0, title, accent, dark);
    for (i, item) in menu.items().iter().enumerate() {
        let (fg, bg) = if i == menu.mark { (dark, accent) } else { (light, dark) };
        line(2 + i * 2, item.name(), fg, bg);
    }
    line(controls, if menu.confirm { "Volume cancels" } else { "Volume +/- moves" }, light, dark);
    line(controls + 2, if menu.confirm { "Hold Power 2s, release" } else { "Tap Power to select" }, accent, dark);
}

// A local prompt for credentials or a user's consent always takes priority.
pub fn allowed(shell: &Shell) -> bool {
    shell.term.has_screen() && shell.focused.is_none() && shell.console.is_none() && shell.script.is_none()
        && !passctl::waits_on(shell, shell.shown) && !flowctl::waits_on(shell, shell.shown) && !secretctl::waits_on(shell, shell.shown)
}

pub fn dismiss(shell: &mut Shell, back: &mut ReturnTo) {
    let Some(pid) = back.dismiss(shell.shown) else { return };
    if !allowed(shell) || !mind::process::alive(pid) { return; }
    match shell.focus(pid, true) {
        Ok(()) => mind::println!("[SHELL] KEY MENU RESUMED WM PID {}", pid),
        Err(e) => { let _ = writeln!(shell.term, "ERROR: WM PID {}: {:?}", pid, e); }
    }
}

pub fn key(shell: &mut Shell, menu: &mut Option<Menu>, back: &mut ReturnTo, key: Key, now: u64) -> bool {
    let press = match key.code() {
        Code::Menu => match mind::abi::event_mods(key.0) {
            0 => Press::Hold,
            mind::abi::MOD_SHIFT if menu.is_some() => Press::Tap,
            _ => return true,
        },
        Code::VolumeUp if menu.is_some() => Press::Up,
        Code::VolumeDown if menu.is_some() => Press::Down,
        _ => { *menu = None; return false; }
    };
    if !allowed(shell) { *menu = None; *back = ReturnTo::default(); return key.code() == Code::Menu; }
    if menu.is_none() {
        back.opened(shell.shown, now);
        mind::println!("[SHELL] KEY MENU OPEN");
    }
    let phone = crate::power::phone() && !crate::is_window(shell.active);
    let Some(item) = Menu::press_on(menu, press, now, phone) else { return true };
    mind::println!("[SHELL] KEY MENU: {}", item.name());
    if item == Item::Exit { dismiss(shell, back); return true; }
    shell.term.unscroll();
    let _ = writeln!(shell.term, "\n{}", item.name());
    if item == Item::Shutdown && !crate::is_window(shell.active) && crate::power::phone() {
        let result = crate::power::phone_off(&mut shell.term, false);
        mind::println!("[SHELL] KEY MENU SHUTDOWN {:?}", result);
        if back.after_shutdown(result) { dismiss(shell, back); }
        if shell.focused.is_none() && shell.console.is_none() { shell.prompt(); }
        return true;
    }
    *back = ReturnTo::default();
    match item {
        Item::Wm => desktop(shell),
        Item::Tests => tests(shell),
        Item::AllowReboot | Item::DenyReboot => {
            if phone { crate::policyctl::phone_reboot(shell, item == Item::AllowReboot); }
        }
        Item::Shutdown | Item::Reboot => shell.command(item.name().as_bytes()),
        Item::Exit => {}
    }
    if shell.focused.is_none() && shell.console.is_none() { shell.prompt(); }
    true
}

fn desktop(shell: &mut Shell) {
    use crate::keymenu::Desktop;
    let live = || {
        let (list, count) = crate::tasks();
        let pids = list[..count].iter().filter(|t| t.service == 0 && crate::label(&t.name) == "wm").map(|t| t.pid);
        crate::keymenu::live_desktop(pids, mind::process::alive)
    };
    match crate::keymenu::desktop(live, |pid| shell.focus(pid, false), |e| matches!(e, mind::sys::Error::NotFound)) {
        Desktop::Launch => shell.command(b"wm"),
        Desktop::Focused => {}
        Desktop::Several => shell.report("SEVERAL WM PROGRAMS RUN; USE FG <PID>"),
        Desktop::Failed(pid, error) => { let _ = writeln!(shell.term, "ERROR: WM PID {}: {:?}", pid, error); }
    }
}

// One bounded log snapshot, independent of the current directory and of writable media.
fn tests(shell: &mut Shell) {
    let drivers = ["pmic_keys", "sunxi_mmc", "display", "nvt_ts"];
    let (list, count) = crate::tasks();
    let mut lines = [const { alloc::string::String::new() }; 4];
    let _ = writeln!(shell.term, "PHONE: SERVICE CHECKS AND LAST LOG LINES");
    if let Ok(state) = mind::log::state() {
        let mut from = state.first;
        while from < state.next {
            let before = from;
            let result = mind::log::read(from, |entry| {
                from = entry.seq + 1;
                if let Some(index) = drivers.iter().position(|&name| entry.name.as_str() == name) {
                    lines[index].clear();
                    lines[index].push_str(entry.text.as_str());
                }
            });
            if result.is_err() || from <= before { break; }
        }
    }
    for (name, line) in drivers.into_iter().zip(lines) {
        let live = list[..count].iter().any(|t| t.service != 0 && crate::label(&t.name) == name);
        let _ = writeln!(shell.term, "{}: {}  {}", name, if live { "RUNNING" } else { "NOT FOUND" }, line);
    }
    shell.command(b"screen");
}
