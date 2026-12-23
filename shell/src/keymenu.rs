//! 100005-MOB-0062: the phone's three-key menu. Only fresh presses count, never key releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item { Wm, Tests, Exit, AllowReboot, DenyReboot, Shutdown, Reboot }
const ITEMS: [Item; 5] = [Item::Wm, Item::Tests, Item::Exit, Item::Shutdown, Item::Reboot];

const PHONE: [Item; 7] = [Item::Wm, Item::Tests, Item::Exit, Item::AllowReboot, Item::DenyReboot, Item::Shutdown, Item::Reboot];

impl Item {
    pub fn name(self) -> &'static str {
        match self { Self::Wm => "wm", Self::Tests => "run tests", Self::Exit => "exit",
            Self::AllowReboot => "Allow Effector reboot", Self::DenyReboot => "Deny Effector reboot",
            Self::Shutdown => "shutdown", Self::Reboot => "reboot" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu { pub mark: usize, pub confirm: bool, phone: bool, until: u64 }
pub enum Press { Hold, Tap, Up, Down }

#[derive(Debug, PartialEq, Eq)]
pub enum Desktop<E> { Launch, Focused, Several, Failed(u64, E) }

// TASK_LIST can still name an exited process.
pub fn live_desktop(pids: impl Iterator<Item = u64>, alive: impl Fn(u64) -> bool) -> Result<Option<u64>, ()> {
    let mut running = pids.filter(|&pid| alive(pid));
    let first = running.next();
    if running.next().is_some() { Err(()) } else { Ok(first) }
}

// Only a vanished focus target permits a fresh lookup.
pub fn desktop<E>(mut live: impl FnMut() -> Result<Option<u64>, ()>, focus: impl FnOnce(u64) -> Result<(), E>,
                  vanished: impl FnOnce(&E) -> bool) -> Desktop<E> {
    let pid = match live() {
        Ok(None) => return Desktop::Launch,
        Ok(Some(pid)) => pid,
        Err(()) => return Desktop::Several,
    };
    match focus(pid) {
        Ok(()) => Desktop::Focused,
        Err(error) if vanished(&error) && live() == Ok(None) => Desktop::Launch,
        Err(error) => Desktop::Failed(pid, error),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PowerOff { Accepted, Refused, Unknown }

impl PowerOff {
    pub fn from_reply<E, T>(reply: &Result<Result<(), E>, T>) -> Self {
        match reply { Ok(Ok(())) => Self::Accepted, Ok(Err(_)) => Self::Refused, Err(_) => Self::Unknown }
    }
}

// Attention and the Menu key travel in separate queues. Only an immediately interrupted desktop can return.
#[derive(Default)]
pub struct ReturnTo {
    pending: Option<(u64, usize, u64)>,
    desktop: Option<(u64, usize)>,
}

impl ReturnTo {
    pub fn background(&mut self, pid: u64, console: usize, now: u64) {
        self.pending = Some((pid, console, now));
    }

    pub fn opened(&mut self, console: usize, now: u64) {
        self.desktop = self.pending.take().and_then(|(pid, owner, at)| {
            (owner == console && now.saturating_sub(at) <= 500).then_some((pid, owner))
        });
    }

    // A lost reply may follow a successful shutdown. Only an explicit refusal can return to the desktop.
    pub fn after_shutdown(&mut self, result: PowerOff) -> bool {
        if result == PowerOff::Refused { return true; }
        *self = Self::default();
        false
    }

    pub fn dismiss(&mut self, console: usize) -> Option<u64> {
        self.pending = None;
        self.desktop.take().and_then(|(pid, owner)| (owner == console).then_some(pid))
    }
}

impl Menu {
    pub fn items(&self) -> &'static [Item] { if self.phone { &PHONE } else { &ITEMS } }
    pub fn expired(self, now: u64) -> bool { now >= self.until }

    // A volume key cancels a confirmation without moving to the other power command.
    #[cfg(test)]
    pub fn press(menu: &mut Option<Self>, key: Press, now: u64) -> Option<Item> {
        Self::press_on(menu, key, now, true)
    }

    pub fn press_on(menu: &mut Option<Self>, key: Press, now: u64, phone: bool) -> Option<Item> {
        let until = now.saturating_add(30_000);
        let Some(state) = menu.as_mut().filter(|s| !s.expired(now)) else {
            *menu = matches!(key, Press::Hold).then_some(Self { mark: 0, confirm: false, phone, until });
            return None;
        };
        state.until = until;
        match key {
            Press::Hold if state.confirm => {
                let item = state.items()[state.mark];
                *menu = None;
                return Some(item);
            }
            Press::Hold => {}
            Press::Tap => {
                let item = state.items()[state.mark];
                if matches!(item, Item::Shutdown | Item::Reboot | Item::AllowReboot | Item::DenyReboot) { state.confirm = true; }
                else { *menu = None; return Some(item); }
            }
            _ if state.confirm => state.confirm = false,
            Press::Up => state.mark = (state.mark + state.items().len() - 1) % state.items().len(),
            Press::Down => state.mark = (state.mark + 1) % state.items().len(),
        }
        None
    }
}
