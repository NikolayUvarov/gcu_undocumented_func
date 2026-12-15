//! 100005-MOB-0062: the phone's three-key menu. Only fresh presses count, never key releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item { Wm, Tests, Exit, Shutdown, Reboot }
pub const ITEMS: [Item; 5] = [Item::Wm, Item::Tests, Item::Exit, Item::Shutdown, Item::Reboot];

impl Item {
    pub fn name(self) -> &'static str {
        match self { Self::Wm => "wm", Self::Tests => "run tests", Self::Exit => "exit", Self::Shutdown => "shutdown", Self::Reboot => "reboot" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu { pub mark: usize, pub confirm: bool, until: u64 }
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

impl Menu {
    pub fn expired(self, now: u64) -> bool { now >= self.until }

    // A volume key cancels a confirmation without moving to the other power command.
    pub fn press(menu: &mut Option<Self>, key: Press, now: u64) -> Option<Item> {
        let until = now.saturating_add(30_000);
        let Some(state) = menu.as_mut().filter(|s| !s.expired(now)) else {
            *menu = matches!(key, Press::Hold).then_some(Self { mark: 0, confirm: false, until });
            return None;
        };
        state.until = until;
        match key {
            Press::Hold if state.confirm => {
                let item = ITEMS[state.mark];
                *menu = None;
                return Some(item);
            }
            Press::Hold => {}
            Press::Tap => {
                let item = ITEMS[state.mark];
                if matches!(item, Item::Shutdown | Item::Reboot) { state.confirm = true; }
                else { *menu = None; return Some(item); }
            }
            _ if state.confirm => state.confirm = false,
            Press::Up => state.mark = (state.mark + ITEMS.len() - 1) % ITEMS.len(),
            Press::Down => state.mark = (state.mark + 1) % ITEMS.len(),
        }
        None
    }
}
