# 000-APP-0393 — Keys sent over the serial line are kept while a program is busy

**Type:** defect · **Owner:** tools track (`APP`) · **Priority:** P3 · **Status:** open · **Blocked by:** `000-KRN-0489` · **Roadmap:** track G (user services) · **Constitution:** MC-12.1, MC-12.3

## Problem

- The shell passes what comes over the serial line to the program in front, key by key. The program's queue in the kernel holds 64 events and drops the oldest for the newest. The shell is not told.
- So a text pasted into a terminal arrives with holes when the program is slower than the paste. Measured in [000-APP-0392](../issues-done/000-APP-0392-letters-that-wait-together-in-write.done): beside 4 busy loops 84 to 118 of 300 letters came to `write`.

## Plan

- Once the kernel says how much room a queue has, the shell keeps the keys that do not fit and sends them as room comes, in their order.
- While it keeps as many as it can, it reads no more bytes from the UART. QEMU and a terminal with flow control wait then.
- What is kept for a program that ends or loses the front goes with it. Ctrl+Z passes all of it.

## Acceptance criteria

- [ ] A host test: every key arrives, in order, whatever the room; what was kept for a program that ended goes to no other.
- [ ] In QEMU: 300 letters sent at once arrive in `write` whole beside 4 busy loops.
- [ ] Ctrl+Z works at once while keys are kept.

## Progress

2027-01-01: written and tested on a copy of the kernel track's branch (ABI 61), and not on this branch yet: it needs `input_room()` of 000-KRN-0489. In QEMU 300 of 300 letters came to `write` beside 4 busy loops, in 2 of 2 runs, with a key pressed on the keyboard among them. Without the change 66 came. Ctrl+Z behind 2000 letters was back in 0.5 s. It is committed here, and the issue closed, once 000-KRN-0489 is in `main`.

The change as it was tested, kept here because it cannot be on a branch before that (`git apply` takes it; the guides and this issue's closing are to be written anew):

````diff
diff --git a/shell/src/keep.rs b/shell/src/keep.rs
new file mode 100644
index 0000000000..a8cbc77b25
--- /dev/null
+++ b/shell/src/keep.rs
@@ -0,0 +1,42 @@
+//! Keys of the serial line for the program in front, kept in the shell while the program's queue in the kernel has no room
+//! for them (000-APP-0393): a text pasted into a terminal comes faster than a busy program takes it. Host-tested in
+//! tests/shell_host.rs.
+use alloc::collections::VecDeque;
+
+/// So many are kept; with as many the serial line is not read, and who sends waits.
+pub const MOST: usize = 4096;
+/// Places of the program's queue that are left to the keyboard, whose keys do not wait.
+pub const SPARE: usize = 8;
+/// When the program took none for so long the line is read on, else a Ctrl+Z behind them would never come.
+pub const STUCK_MS: u64 = 2000;
+
+/// `since`: when the program took the last one, or when the first was kept; `lost`: how many came that are not kept.
+#[derive(Default)]
+pub struct Kept { keys: VecDeque<usize>, of: Option<u64>, since: u64, lost: usize }
+
+impl Kept {
+    pub fn is_empty(&self) -> bool { self.keys.is_empty() }
+    /// Whoever has the front now gets none of them.
+    pub fn clear(&mut self) { self.keys.clear(); }
+    /// A key for the program `of`; what was kept for another one goes.
+    pub fn put(&mut self, key: usize, of: u64, now: u64) {
+        if self.of != Some(of) { self.clear(); self.of = Some(of); }
+        if self.keys.is_empty() { self.since = now; }
+        if self.keys.len() < MOST { self.keys.push_back(key); } else { self.lost += 1; }
+    }
+    /// How many more the serial line may bring now.
+    pub fn room(&self, now: u64) -> usize { if now.saturating_sub(self.since) >= STUCK_MS { usize::MAX } else { MOST - self.keys.len() } }
+    /// Sends as many as the program takes. `front`: the one that has the front, if it lives; `room`: what its queue takes.
+    pub fn pass(&mut self, front: Option<u64>, now: u64, room: usize, send: impl FnMut(usize)) {
+        if self.keys.is_empty() { return; }
+        if front.is_none() || front != self.of { self.clear(); return; }
+        let count = room.saturating_sub(SPARE).min(self.keys.len());
+        if count > 0 { self.since = now; }
+        self.keys.drain(..count).for_each(send);
+    }
+    /// How many were lost and for which program, once it takes keys again or is gone; told once.
+    pub fn lost(&mut self) -> Option<(usize, u64)> {
+        if self.lost == 0 || self.keys.len() >= MOST { return None; }
+        Some((core::mem::take(&mut self.lost), self.of?))
+    }
+}
diff --git a/shell/src/main.rs b/shell/src/main.rs
index b6eb8759d8..1bfc21bc0f 100644
--- a/shell/src/main.rs
+++ b/shell/src/main.rs
@@ -27,6 +27,7 @@ mod hostname;
 mod improvenote;
 mod installctl;
 mod installer;
+mod keep;
 mod keymap;
 mod mapp;
 mod modectl;
@@ -225,6 +226,7 @@ struct Shell {
     asking: Option<flowctl::Asking>, flow_due: u64, // a program's question about a flow shown, and when the broker is next asked (000-APP-0120)
     secret: Option<secretctl::Typing>, // a console program's secret line being typed (000-APP-0126)
     pass: passctl::State, // keystore's passphrase typed, and the boot's wait for it looked for (308-APP-0130)
+    kept: keep::Kept, // keys of the serial line that the program in front has no room for yet (000-APP-0393)
     gone_front: Option<(u64, u64)>, // a program started in front that ended before its focus, and when (000-APP-0133)
     screened: Option<u64>, // the last program started that has a screen, not a console program (000-APP-0133)
     clip: clipctl::Clip, // the system clipboard's manager copy, and who it was told is in front (000-APP-0032)
@@ -1976,6 +1978,17 @@ impl Shell {
             _ => {}
         }
     }
+    // The program of the active console that has the keyboard while this one is shown: the latest one started in front there.
+    fn in_front(&self) -> Option<u64> { self.fronts.iter().flatten().filter(|f| f.1 as usize == self.active).map(|f| f.0).max().or(self.focused).filter(|_| self.focused.is_some()) }
+    // Sends on what the serial line brought for it, as its queue has room (000-APP-0393).
+    fn pass_keys(&mut self) {
+        if !self.kept.is_empty() {
+            let front = self.in_front().filter(|&pid| self.shown == self.active && mind::process::alive(pid));
+            self.kept.pass(front, mind::time::uptime_ms() as u64, mind::dev::input_room().unwrap_or(mind::abi::INPUT_ROOM_ALL), |word| { let _ = input_key(word, word, false); });
+        }
+        if let Some((lost, pid)) = self.kept.lost() { mind::println!("[SHELL] {} KEYS OF THE SERIAL LINE LOST: PID={} TOOK NONE FOR {} S", lost, pid, keep::STUCK_MS / 1000); }
+    }
+
     // A decoded UART event: the shell's own input, or forwarded to the focused program (Ctrl+Z is the attention key).
     // The serial line is the first console's: keys for its foreground program go to the program with the keyboard
     // only while that console is shown.
@@ -1988,9 +2001,10 @@ impl Shell {
         // keystore's passphrase typed there too (308-APP-0130).
         if let Event::Key(word) = event { if passctl::waits_on(self, self.active) && passctl::key(self, Key(word)) { return; } }
         match event {
-            Event::Key(word) if self.focused.is_some() => { if shown { let _ = input_key(word, word, false); } }
+            Event::Key(word) if self.focused.is_some() => { if let Some(pid) = self.in_front().filter(|_| shown) { self.kept.put(word, pid, mind::time::uptime_ms() as u64); } }
             Event::Key(word) => self.key(Key(word)),
-            Event::Attention if self.focused.is_some() && shown => { let _ = input_key(0, 0, true); }
+            // What was typed before it goes first as far as there is room, and the rest with the program.
+            Event::Attention if self.focused.is_some() && shown => { self.pass_keys(); self.kept.clear(); let _ = input_key(0, 0, true); }
             _ => {}
         }
     }
@@ -2034,7 +2048,7 @@ fn new_shell(term: Console, own: u64, room: (usize, usize)) -> alloc::boxed::Box
                             console: None,
                             names: alloc::vec::Vec::new(), voice: voicectl::Voice::default(),
                             parked: [const { None }; SESSIONS], active: 0, shown: 0, windows: [const { None }; WINDOWS], room, windowed: None, commands: given_commands(), gave_up: 0, managers: alloc::vec::Vec::new(), unasked: false, console_link: false, domain: None, package: None, linux: 0, owners: [(0, 0); OWNERS], next_owner: 0, fronts: [None; 4], serial: Uart::open(SLOT_SERIAL),
-                            msh: Interpreter::default(), cwd: String::new(), script: None, log_next: None, beat: (0, u64::MAX), redirecting: false, captured: false, piped: None, feed: None, safe: safe::Safe::default(), shot: None, nn: nnclients::Badges::new(), nn_due: 0, improve: improvenote::Seen::new(), update: updatectl::Seen::new(), asking: None, flow_due: 0, secret: None, pass: passctl::State::new(mind::time::uptime_ms() as u64), gone_front: None, screened: None, clip: clipctl::Clip::new() })
+                            msh: Interpreter::default(), cwd: String::new(), script: None, log_next: None, beat: (0, u64::MAX), redirecting: false, captured: false, piped: None, feed: None, safe: safe::Safe::default(), shot: None, nn: nnclients::Badges::new(), nn_due: 0, improve: improvenote::Seen::new(), update: updatectl::Seen::new(), asking: None, flow_due: 0, secret: None, pass: passctl::State::new(mind::time::uptime_ms() as u64), kept: keep::Kept::default(), gone_front: None, screened: None, clip: clipctl::Clip::new() })
 }
 
 mind::entry!(main);
@@ -2117,8 +2131,8 @@ fn main(info: &'static BootInfo) {
         let now = mind::time::uptime_ms() as u64;
         // Only as many bytes as this pass's events hold (000-APP-0115, for 000-KRN-0188): QEMU refills the FIFO at each
         // read, and the rest waits in the UART for the next pass rather than being dropped. A byte gives at most two
-        // events and the poll below one more.
-        while events.room() >= 3 {
+        // events and the poll below one more. Nor does it read more than can be kept for a busy program (000-APP-0393).
+        while events.room() >= 3 && shell.kept.room(now) >= events.len + 3 {
             let Some(byte) = shell.term.serial.as_ref().and_then(Uart::read) else { break };
             vt.feed(byte, now, &mut |event| events.push(event));
         }
@@ -2126,6 +2140,7 @@ fn main(info: &'static BootInfo) {
         vt.poll(now, &mut |event| events.push(event));
         for &event in events.as_slice() { shell.log_next = None; shell.uart(event); }
         events.clear();
+        shell.pass_keys();
         // PS/2 keys arrive in the shell's queue while it has the focus, for the console shown.
         // While a program has the focus only the keys the shell listens for come here (F12: push-to-talk, issue 154;
         // Ctrl+Alt+F1…F4: the consoles, issue 155).
diff --git a/tests/qemu_smoke.py b/tests/qemu_smoke.py
index 9205cb9efe..65cb4ecd90 100644
--- a/tests/qemu_smoke.py
+++ b/tests/qemu_smoke.py
@@ -1747,6 +1747,47 @@ def normal_suite(vm):
     print("PASS: stop: the kernel stops the other CPUs, then says on COM1 and on the screen that the system stopped", flush=True)
 
 
+def kept_keys_check(vm):
+    """000-APP-0393: what the serial line brings faster than the program in front takes it is kept by the shell: 600
+    letters written at once come to `keys`, which draws a screen for each, whole and in order, and a key of the keyboard
+    pressed while they wait is not lost and goes before those kept. Ctrl+Z behind 2000 letters is done as soon as they are
+    read, and none of them is typed at the prompt."""
+    def at_once(data):
+        vm.process.stdin.write(data)
+        vm.process.stdin.flush()
+    vm.send("run keys\n")
+    vm.expect("[KEYS] READY")
+    text = "".join("abcdefghijklmnopqrstuvwxyz0123456789"[i * i % 36] for i in range(600)) + "!"
+    start = len(vm.log)
+    at_once(text[:-1].encode())
+    vm.hmp("sendkey f5")
+    vm.serial(enter=False)
+    at_once(b"!")
+    vm.logged("char=! U+0021", start, timeout=120, line=True)
+    got = "".join(re.findall(r"\[KEYS\] code=Char mods=- char=(.) U\+", vm.log[start:]))
+    assert got == text, (len(got), got)
+    pressed = re.findall(r"\[KEYS\] code=F\(5\)", vm.log[start:])
+    assert len(pressed) == 1, pressed
+    before = vm.log[start:].split("code=F(5)")[0].count("[KEYS] code=Char")
+    vm.send_bytes(b"\x1b")
+    vm.expect("EXITED. SHELL RESUMED.")
+    # A program that reads its keys once a picture, and so has some waiting when Ctrl+Z comes.
+    start = len(vm.log)
+    vm.send("run app\n")
+    vm.expect("CTRL+Z: SHELL, ESC: EXIT.")
+    at_once(b"z" * 2000 + b"\x1a")
+    begun = time.monotonic()
+    seen = vm.expect("BACKGROUND. SHELL RESUMED.", timeout=60)
+    took = time.monotonic() - begun
+    pid = int(re.findall(r"PID=(\d+) BACKGROUND", seen)[-1])
+    time.sleep(.3); vm.collect()
+    assert "zz" not in ANSI.sub("", vm.log[start:]), vm.log[start:][-600:]
+    assert "KEYS OF THE SERIAL LINE LOST" not in vm.command("dmesg -s shell", raw=True)
+    require(vm.command(f"kill {pid}"), f"KILLED PID={pid}")
+    print(f"PASS: 600 letters written at once to a slower program come whole, a key of the keyboard after them as the {before + 1}th; "
+          f"Ctrl+Z behind 2000 letters is back in {took:.1f} s and none of them is typed at the prompt", flush=True)
+
+
 def keys_suite(vm):
     """Key events: the same events from the UART (VT100 sequences, UTF-8) and from PS/2, layouts, Esc."""
     baseline = heap_used(vm)
@@ -1819,6 +1860,7 @@ def keys_suite(vm):
     require(vm.command("keymap ru"), "LAYOUT: RU  SWITCH: CTRL+SHIFT OR ALT+SHIFT")
     require(vm.command("keymap --switch caps"), "LAYOUT: RU  SWITCH: CAPS LOCK")
     require(vm.command("keymap --switch sideways"), "USAGE: KEYMAP")
+    kept_keys_check(vm)
     # Pointer events while the shell has the focus (it did not ask for them) are dropped, not kept for the next program.
     vm.hmp("mouse_move 7 7"); vm.serial(); time.sleep(.2)
     vm.send("run keys\n")
diff --git a/tests/shell_host.rs b/tests/shell_host.rs
index 1245ba3940..00ab83c335 100644
--- a/tests/shell_host.rs
+++ b/tests/shell_host.rs
@@ -8,7 +8,8 @@
 //! 000-APP-0120); a console program's secret line (shell/src/secret.rs, 000-APP-0126); `nn run`'s rows (shell/src/nnrows.rs, 262-APP-0112); `volume`, `mic` and data/sound.conf (shell/src/sound.rs,
 //! 000-APP-0076, 000-APP-0077); keystore's passphrase typed at the console (shell/src/passphrase.rs, 308-APP-0130);
 //! `install`'s words (shell/src/installer.rs, 352-APP-0157); `screen second` and data/displays.txt (shell/src/screens.rs,
-//! 213-APP-0158); wm at each boot from data/wm.conf (shell/src/desktop.rs, 000-APP-0178).
+//! 213-APP-0158); wm at each boot from data/wm.conf (shell/src/desktop.rs, 000-APP-0178); keys kept for a busy program
+//! (shell/src/keep.rs, 000-APP-0393).
 #![allow(dead_code)]
 extern crate alloc;
 #[path = "../shell/src/ring.rs"]
@@ -17,6 +18,8 @@ mod ring;
 mod redirect;
 #[path = "../shell/src/clients.rs"]
 mod clients;
+#[path = "../shell/src/keep.rs"]
+mod keep;
 #[path = "../shell/src/mapp.rs"]
 mod mapp;
 #[path = "../shell/src/domainrun.rs"]
@@ -1624,3 +1627,76 @@ fn the_phone_is_turned_off_by_init_and_nothing_follows_a_refusal() {
     }
     assert!(off::said(Answer::Going, false).contains("THE SERVICES STOP") && off::said(Answer::Going, true).contains("NOT STOPPED"));
 }
+
+/// A program's queue as the kernel has it: 64 events, the oldest dropped for the newest.
+#[derive(Default)]
+struct Queue { keys: std::collections::VecDeque<usize>, dropped: usize }
+impl Queue { fn push(&mut self, key: usize) { if self.keys.len() == 64 { self.keys.pop_front(); self.dropped += 1; } self.keys.push_back(key); } }
+
+/// Every key of the serial line comes to the program, in order, however few it takes and whatever the keyboard sends between.
+#[test]
+fn keys_are_kept_for_a_busy_program() {
+    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
+    let mut roll = |most: u64| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed % most };
+    const KEYBOARD: usize = 1 << 20;
+    for round in 0..200 {
+        let (mut kept, mut queue, mut got) = (keep::Kept::default(), Queue::default(), Vec::new());
+        let (count, pace) = (1 + roll(20_000) as usize, 1 + roll(90));
+        let (mut sent, mut typed, mut now) = (0, 0, 0u64);
+        while got.len() < count + typed || sent < count {
+            // What the line brings in one pass, no more than there is room for.
+            for _ in 0..(roll(65) as usize).min(count - sent).min(kept.room(now)) { kept.put(sent + 1, 7, now); sent += 1; }
+            kept.pass(Some(7), now, 64 - queue.keys.len(), |key| queue.push(key));
+            // Somebody types too, no more than there is place left for.
+            let waiting = queue.keys.iter().filter(|key| **key > KEYBOARD).count();
+            if roll(5) == 0 { for _ in waiting..roll(keep::SPARE as u64 + 1) as usize { typed += 1; queue.push(KEYBOARD + typed); } }
+            for _ in 0..1 + roll(pace) { got.extend(queue.keys.pop_front()); }
+            now += 10;
+        }
+        let (line, keyboard): (Vec<usize>, Vec<usize>) = got.iter().partition(|key| **key < KEYBOARD);
+        assert!(line.into_iter().eq(1..=count) && keyboard.into_iter().eq(KEYBOARD + 1..=KEYBOARD + typed), "round {round}");
+        assert_eq!((queue.dropped, kept.lost()), (0, None), "round {round}");
+    }
+}
+
+/// What was kept for a program that ended, or is not in front any more, goes to no other.
+#[test]
+fn kept_keys_go_with_their_program() {
+    let send = |kept: &mut keep::Kept, front: Option<u64>, room: usize| { let mut got = Vec::new(); kept.pass(front, 0, room, |key| got.push(key)); got };
+    let of = |keys: std::ops::Range<usize>| { let mut kept = keep::Kept::default(); for key in keys { kept.put(key, 7, 0); } kept };
+    let mut kept = of(1..101);
+    assert_eq!(send(&mut kept, Some(7), 64), (1..57).collect::<Vec<_>>());
+    assert_eq!(send(&mut kept, Some(7), keep::SPARE), []);
+    for front in [None, Some(8)] {
+        let mut kept = of(1..101);
+        assert_eq!((send(&mut kept, front, 64), send(&mut kept, Some(7), 64), kept.is_empty()), (vec![], vec![], true));
+    }
+    // A key for another program is the first of its own.
+    kept.put(500, 8, 0);
+    assert_eq!(send(&mut kept, Some(8), 64), [500]);
+    // Where nobody has the front, or nothing can be asked, no queue is there to overflow.
+    let mut kept = of(1..101);
+    assert_eq!(send(&mut kept, Some(7), 1 << 16).len(), 100);
+}
+
+/// The line is not read while as many keys are kept as can be, unless the program takes none at all; then they are counted.
+#[test]
+fn a_program_that_takes_no_keys_holds_the_line_for_a_while() {
+    let mut kept = keep::Kept::default();
+    let mut now = 1000;
+    assert!(kept.room(now) >= 64);
+    for key in 1..=keep::MOST { kept.put(key, 7, now); assert_eq!(kept.room(now), keep::MOST - key); }
+    assert_eq!(kept.room(now), 0);
+    now += keep::STUCK_MS - 1;
+    kept.pass(Some(7), now, 0, |_| panic!("there is no room"));
+    assert_eq!(kept.room(now), 0);
+    now += 1;
+    assert!(kept.room(now) >= 64);
+    for key in 0..64 { kept.put(key, 7, now); }
+    assert_eq!(kept.lost(), None);
+    // It goes on: what was kept comes whole, and what was lost is told once.
+    let mut got = Vec::new();
+    while !kept.is_empty() { kept.pass(Some(7), now, 64, |key| got.push(key)); }
+    assert!(got.into_iter().eq(1..=keep::MOST));
+    assert_eq!((kept.lost(), kept.lost()), (Some((64, 7)), None));
+}
````

## Related

- [000-KRN-0188](../issues-done/000-KRN-0188-typed-characters-lost-under-load.done), the same one step earlier.
