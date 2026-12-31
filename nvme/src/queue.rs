// A queue pair and one command on it (000-DRV-0174), apart from the driver so that a host test runs them against a model.
// A command not answered by its deadline may still be answered, and its data moved, at any time after: nothing more may be
// asked of the controller until it has been stopped, or the late completion is taken for the next command's.

pub const ENTRIES: u16 = 16; // per queue: 16 commands of 64 bytes, 16 completions of 16
// How long a completion is polled for without sleeping, a command's deadline, and a flush's, which may write the
// controller's whole cache: as ahci's and ata's (000-DRV-0064).
pub const SPIN_NS: u64 = 2_000_000;
pub const COMMAND_NS: u64 = 10_000_000_000;
pub const FLUSH_NS: u64 = 30_000_000_000;
// CSTS's bit for a controller that has failed; registers that no longer answer read all ones, this bit among them.
pub const FAILED: u32 = 1 << 1;

// What a command needs of the machine: the controller's status, its doorbells, the queues' memory, a clock and the shortest sleep.
pub trait Controller {
    fn status(&self) -> u32;
    fn ring(&mut self, doorbell: usize, value: u32);
    fn put(&mut self, at: usize, entry: &[u32; 16]);
    fn completion(&mut self, at: usize) -> [u32; 4];
    fn now_ns(&self) -> u64;
    fn sleep(&self);
}

// Why a command has no answer: none by its deadline, a controller that says it failed, or another command's completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unanswered { Late, Failed, Another }

impl Unanswered {
    pub fn text(self) -> &'static str {
        match self { Self::Late => "NO COMPLETION BY ITS DEADLINE", Self::Failed => "THE CONTROLLER HAS FAILED OR IS GONE", Self::Another => "THE COMPLETION THAT CAME IS ANOTHER COMMAND'S" }
    }
}

// A queue pair as a controller just started has it: the queues' offsets in the DMA region, zeroed, and its doorbells.
// `next`: the next command's identifier, which its completion carries.
pub struct Queue { sq: usize, cq: usize, tail: u16, head: u16, phase: bool, sq_bell: usize, cq_bell: usize, next: u16 }

impl Queue {
    pub fn new(id: usize, sq: usize, cq: usize, stride: usize) -> Self {
        Self { sq, cq, tail: 0, head: 0, phase: true, sq_bell: 0x1000 + 2 * id * stride, cq_bell: 0x1000 + (2 * id + 1) * stride, next: 0 }
    }

    // The command `entry`, its identifier put into dword 0, sent and waited for: its completion's dwords 3 (status, phase
    // and identifier) and 0. After an Err the controller is to be stopped and the queue made anew before another command.
    pub fn ask<C: Controller>(&mut self, on: &mut C, mut entry: [u32; 16], deadline_ns: u64) -> Result<(u32, u32), Unanswered> {
        let id = self.next;
        self.next = if id == u16::MAX - 1 { 0 } else { id + 1 }; // FFFFh is the controller's own, for an error of no one command
        entry[0] = entry[0] & 0xFFFF | (id as u32) << 16;
        on.put(self.sq + 64 * self.tail as usize, &entry);
        self.tail = (self.tail + 1) % ENTRIES;
        on.ring(self.sq_bell, self.tail as u32);
        let (at, start) = (self.cq + 16 * self.head as usize, on.now_ns());
        let answer = loop {
            let answer = on.completion(at);
            if (answer[3] >> 16 & 1 != 0) == self.phase { break answer; }
            let waited = on.now_ns().saturating_sub(start);
            if waited >= deadline_ns { return Err(Unanswered::Late); }
            if waited >= SPIN_NS {
                if on.status() & FAILED != 0 { return Err(Unanswered::Failed); }
                on.sleep();
            } else { core::hint::spin_loop(); }
        };
        if answer[3] as u16 != id { return Err(Unanswered::Another); }
        self.head = (self.head + 1) % ENTRIES;
        if self.head == 0 { self.phase = !self.phase; }
        on.ring(self.cq_bell, self.head as u32);
        Ok((answer[3], answer[0]))
    }
}
