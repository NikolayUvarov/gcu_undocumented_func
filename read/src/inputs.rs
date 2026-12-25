//! Keys and the pointer's events for a reader that looks for them while it draws (266-APP-0331): what came meanwhile waits
//! here in its order.
use alloc::collections::VecDeque;
use mind::input::{read_input, Input, KeyOrPointer};
use mind::keys::Key;

#[derive(Default)]
pub struct Inputs { queue: VecDeque<KeyOrPointer>, /** The last event had a button held. */ held: bool }

impl Inputs {
    /// Takes what came; whether something is to be acted on, or the window has another size. A pointer that only moves is
    /// told to `moved` and passed over.
    pub fn come(&mut self, moved: &mut dyn FnMut()) -> bool {
        while let Some(input) = read_input() {
            match input {
                Input::Key(event) => if let Some(key) = Key::from_event(event.to_word()) { self.queue.push_back(KeyOrPointer::Key(key)); },
                Input::Pointer(p) => if core::mem::replace(&mut self.held, p.buttons != 0) || p.buttons != 0 || p.wheel != 0 { self.queue.push_back(KeyOrPointer::Pointer(p)); } else { moved(); },
            }
        }
        !self.queue.is_empty() || mind::windowed::resize_pending()
    }
    pub fn pop(&mut self) -> Option<KeyOrPointer> { self.queue.pop_front() }

    /// The next event; None after `ms` without one, or when the window has another size.
    pub fn next(&mut self, ms: usize, moved: &mut dyn FnMut()) -> Option<KeyOrPointer> {
        let until = (mind::time::monotonic_ns() / 1_000_000).saturating_add(ms as u64);
        loop {
            if self.come(moved) || mind::time::monotonic_ns() / 1_000_000 >= until { return self.pop(); }
            mind::time::sleep(1000);
        }
    }
}
