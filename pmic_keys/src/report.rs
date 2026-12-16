//! A failed DSI command never reaches this reporter. Refresh across compositor restarts.

#[derive(Default)]
pub struct Panel { state: Option<bool>, deadline: u64 }

impl Panel {
    pub fn changed(&mut self, lit: bool) { self.state = Some(lit); self.deadline = 0; }

    pub fn update(&mut self, now: u64, mut send: impl FnMut(bool) -> bool) {
        if let Some(lit) = self.state.filter(|_| now >= self.deadline) {
            self.deadline = now.saturating_add(if send(lit) { 2000 } else { 100 });
        }
    }
}
