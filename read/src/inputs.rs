//! Keys and the pointer's events for a reader that looks for them while it draws (266-APP-0331): what came meanwhile waits
//! here in its order.
use crate::desk;
use alloc::collections::VecDeque;
use mind::input::{Input, KeyOrPointer};
use mind::keys::{Code, Key};

#[derive(Default)]
pub struct Inputs { queue: VecDeque<KeyOrPointer>, /** The last event had a button held. */ held: bool, /** And the last that was taken from here. */ pressed: bool }

impl Inputs {
    /// Takes what came; whether something is to be acted on, or the screen has another size.
    pub fn come(&mut self) -> bool {
        while let Some(input) = desk::read_input() {
            match input {
                Input::Key(event) => if let Some(key) = Key::from_event(event.to_word()) { self.queue.push_back(KeyOrPointer::Key(key)); },
                Input::Pointer(p) => { self.held = p.buttons != 0; self.queue.push_back(KeyOrPointer::Pointer(p)); }
            }
        }
        !self.queue.is_empty() || desk::resize_pending()
    }
    /// Whether what is done is to be stopped: by Esc, or a press on the screen, which are taken for that.
    pub fn stopped(&mut self) -> bool {
        self.come();
        // A press that asked for what is done may be held still.
        let mut held = self.pressed;
        let stops = |one: &KeyOrPointer| match one { KeyOrPointer::Key(key) => key.code() == Code::Esc, KeyOrPointer::Pointer(p) => !core::mem::replace(&mut held, p.buttons != 0) && held };
        let Some(at) = self.queue.iter().position(stops) else { return false };
        self.queue.drain(..=at);
        self.pressed = self.held;
        true
    }
    pub fn pop(&mut self) -> Option<KeyOrPointer> {
        let one = self.queue.pop_front();
        if let Some(KeyOrPointer::Pointer(p)) = &one { self.pressed = p.buttons != 0; }
        one
    }

    /// The next event; None after `ms` without one, or when the screen has another size.
    pub fn next(&mut self, ms: usize) -> Option<KeyOrPointer> {
        let until = mind::time::uptime_ms().saturating_add(ms);
        loop {
            if self.come() || mind::time::uptime_ms() >= until { return self.pop(); }
            desk::wait(until - mind::time::uptime_ms().min(until));
        }
    }
}
