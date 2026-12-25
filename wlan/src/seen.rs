//! What the network stack has been told of the link (000-NET-0134). It looks once a second, so a station that left one
//! network and joined another between two looks was up at both, and the stack kept the old network's address. A link
//! that fell since the stack was last told "up" is therefore told down once, and then as it is.
#[derive(Default)]
pub struct Seen { up: bool, fell: bool }

impl Seen {
    /// The link as each turn finds it.
    pub fn turn(&mut self, joined: bool) { self.fell |= self.up && !joined; }

    /// The stack looks: whether to tell it that the link is up. `answer` gives it the word and says whether it arrived; a
    /// fall told in an answer that did not arrive is told again.
    pub fn look<T, E>(&mut self, joined: bool, answer: impl FnOnce(bool) -> Result<T, E>) -> Result<T, E> {
        self.turn(joined);
        let up = joined && !self.fell;
        let result = answer(up);
        if result.is_ok() { (self.up, self.fell) = (up, false); }
        result
    }
}
