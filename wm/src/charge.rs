//! The battery as wm knows it, and the warning that it is nearly empty (100005-APP-0369): at 10, 5 and 3 %, each said once
//! as the charge falls, while the power is not known to come from outside. It promises nothing: whether the machine is
//! turned off, and when, is decided elsewhere (100005-KRN-0459), and works without wm.

use crate::background::Power;

/// What the battery's service said last. No reading is not "no battery": of the one nothing is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Battery { /** No service, no answer, or no reading now. */ #[default] Unread, /** The service says that none is fitted. */ Missing, Read(Power) }

impl Battery {
    pub fn power(&self) -> Option<&Power> { if let Self::Read(p) = self { Some(p) } else { None } }
}

/// The charges in percent at which the user is warned.
pub const STEPS: [u8; 3] = [10, 5, 3];

/// A charge that rose by more than this above the step last said has the steps under it before it again.
pub const RISE: u8 = 2;

/// The warning: the last step the charge fell to, whether the user put its warning away, and the charge it shows now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Warning { step: Option<u8>, away: bool, shown: Option<u8> }

impl Warning {
    /// What a reading makes of it; whether it now shows something else. A supply that is not known counts as the battery.
    pub fn read(&mut self, battery: &Battery) -> bool {
        let was = self.shown;
        match battery {
            Battery::Unread => self.shown = None,
            Battery::Missing => *self = Self::default(),
            Battery::Read(p) if p.on_ac => *self = Self::default(),
            Battery::Read(p) => {
                // The lowest step the charge has reached.
                let at = STEPS.iter().rev().copied().find(|&step| p.percent <= step);
                match (self.step, at) {
                    (None, Some(_)) => (self.step, self.away) = (at, false),
                    (Some(said), Some(step)) if step < said => (self.step, self.away) = (at, false),
                    // Risen: the step it is at now was said on the way down.
                    (Some(said), _) if p.percent > said + RISE => (self.step, self.away) = (at, true),
                    _ => {}
                }
                self.shown = self.step.filter(|&step| !self.away && p.percent <= step).map(|_| p.percent);
            }
        }
        self.shown != was
    }

    /// The charge the warning shows and its step, while it shows.
    pub fn shown(&self) -> Option<(u8, u8)> { self.shown.zip(self.step) }

    /// The user put it away: it says nothing until the next step.
    pub fn put_away(&mut self) { if self.shown.take().is_some() { self.away = true; } }
}
