//! Host tests of usb_host/src/iso_ring.rs (158): the order in which an isochronous ring's iTDs are collected and armed,
//! against a model of the controller. QEMU has no high-speed isochronous device, so this is the ring's only test before
//! a real camera.
#[path = "../usb_host/src/iso_ring.rs"]
mod iso_ring;
use iso_ring::{Descriptors, Ring};

// The controller: in frame `now` it runs iTD now % frames if that one is armed, and stamps it with the frame.
struct Model { frames: usize, now: u64, active: Vec<bool>, stamp: Vec<Option<u64>>, collected: Vec<u64>, gaps: Vec<usize>, too_near: usize }

impl Model {
    fn new(frames: usize, now: u64) -> Self { Self { frames, now, active: vec![false; frames], stamp: vec![None; frames], collected: Vec::new(), gaps: Vec::new(), too_near: 0 } }
    fn run_frame(&mut self) {
        let k = self.now as usize % self.frames;
        if self.active[k] { self.active[k] = false; self.stamp[k] = Some(self.now); }
        self.now += 1;
    }
    // The frame list's index, as FRINDEX gives it (1024 entries).
    fn frame(&self) -> usize { (self.now % 1024) as usize }
}

impl Descriptors for Model {
    fn active(&self, k: usize) -> bool { self.active[k] }
    fn lost(&mut self) { self.gaps.push(self.collected.len()); }
    fn collect(&mut self, k: usize) { if let Some(s) = self.stamp[k].take() { self.collected.push(s); } }
    fn arm(&mut self, k: usize) {
        // The controller may hold the iTD of this frame and the next: arming one of those races it.
        if (k + self.frames - self.now as usize % self.frames) % self.frames < 2 { self.too_near += 1; }
        self.active[k] = true;
    }
}

// A fixed sequence of gaps between the driver's looks, from `low` to `high` frames.
fn gaps(seed: u64, low: u64, high: u64) -> impl FnMut() -> u64 {
    let mut state = seed;
    move || { state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); low + (state >> 33) % (high - low + 1) }
}

// The driver looks, the controller runs frames for a gap, and so on; also the least the ring must deliver: after a look
// at frame t every frame from t + 2 to t + frames - 1 has its iTD armed.
fn run(frames: usize, start: u64, total: u64, mut gap: impl FnMut() -> u64) -> (Model, Ring, u64) {
    let mut model = Model::new(frames, start);
    let mut ring = Ring::new(frames, model.frame());
    let mut least = 0;
    while model.now < start + total {
        ring.pump(model.frame(), &mut model);
        let g = gap();
        least += g.min(frames as u64).saturating_sub(2);
        for _ in 0..g { model.run_frame(); }
    }
    ring.pump(model.frame(), &mut model);
    (model, ring, least)
}

#[test]
fn looked_at_often_enough_every_frame_comes_once_and_in_order() {
    for (frames, high) in [(32usize, 10u64), (64, 30), (8, 6), (4, 2)] {
        for start in [0u64, 5, 1021, 3000] {
            let (model, ring, _) = run(frames, start, 5000, gaps(start + frames as u64, 1, high));
            let got = &model.collected;
            assert!(got.len() > 4000, "{frames} frames from {start}: {} collected", got.len());
            assert_eq!(got[0], start + 2, "the first armed frame is two past the start");
            assert!(got.windows(2).all(|w| w[1] == w[0] + 1), "{frames} frames from {start}: a frame lost or out of order");
            assert_eq!((model.too_near, ring.late), (0, 0), "{frames} frames from {start}");
        }
    }
}

#[test]
fn looked_at_too_late_frames_are_lost_but_the_order_holds() {
    for frames in [4usize, 32, 64] {
        let (model, ring, least) = run(frames, 7, 20_000, gaps(frames as u64, 1, 3 * frames as u64));
        let got = &model.collected;
        assert!(got.windows(2).all(|w| w[1] > w[0]), "{frames} frames: out of order or twice");
        assert_eq!(model.too_near, 0, "{frames} frames: an iTD armed where the controller may hold it");
        assert_eq!(model.gaps, (1..got.len()).filter(|&i| got[i] != got[i - 1] + 1).collect::<Vec<_>>(), "{frames} frames: the losses said where they are");
        assert!(got.len() as u64 >= least, "{frames} frames: {} delivered, at least {least} could be", got.len());
        // Frames the controller ran unarmed since the first delivered one. The last look has not yet counted those of the
        // two iTDs it could not arm again (a few at most).
        let lost = model.now - got[0] - got.len() as u64;
        assert!(ring.late > 0 && ring.late <= lost && lost <= ring.late + 8, "{frames} frames: {} counted late, {lost} lost", ring.late);
    }
}

#[test]
fn a_look_in_the_same_frame_changes_nothing() {
    let mut model = Model::new(32, 100);
    let mut ring = Ring::new(32, model.frame());
    ring.pump(model.frame(), &mut model);
    let armed = ring.armed;
    assert_eq!(armed.count_ones(), 30, "every iTD but this frame's and the next");
    ring.pump(model.frame(), &mut model);
    assert_eq!((ring.armed, model.collected.len()), (armed, 0));
    for _ in 0..3 { model.run_frame(); }
    ring.pump(model.frame(), &mut model);
    assert_eq!(model.collected, vec![102], "frame 102 ran; 100 and 101 were never armed");
}

// A controller that runs `hurry` frames between the look's reading of the frame and its first question about an iTD: the
// driver was kept from the processor there (205-DRV-0170, seen in QEMU on a loaded machine).
struct Hurried { model: std::cell::RefCell<Model>, hurry: std::cell::Cell<u64> }
impl Descriptors for Hurried {
    fn active(&self, k: usize) -> bool { for _ in 0..self.hurry.take() { self.model.borrow_mut().run_frame(); } self.model.borrow().active(k) }
    fn lost(&mut self) { self.model.get_mut().lost(); }
    fn collect(&mut self, k: usize) { self.model.get_mut().collect(k); }
    fn arm(&mut self, k: usize) { self.model.get_mut().arm(k); }
}

#[test]
fn an_itd_that_ran_during_the_look_keeps_its_place_and_counts_none_lost() {
    for (frames, high, hurry) in [(8usize, 2u64, 2u64), (32, 10, 7), (64, 30, 16)] {
        let (mut gap, mut late) = (gaps(frames as u64, 1, high), gaps(9, 0, hurry));
        let mut ring = Ring::new(frames, 40);
        let mut hurried = Hurried { model: std::cell::RefCell::new(Model::new(frames, 40)), hurry: Default::default() };
        for _ in 0..2000 {
            hurried.hurry.set(late());
            let frame = hurried.model.get_mut().frame();
            ring.pump(frame, &mut hurried);
            for _ in 0..gap() { hurried.model.get_mut().run_frame(); }
        }
        let model = hurried.model.into_inner();
        assert!(model.collected.len() > 2000 && model.collected.windows(2).all(|w| w[1] == w[0] + 1), "{frames} frames: a frame lost or out of order");
        assert_eq!((ring.late, model.too_near, model.gaps.len()), (0, 0, 0), "{frames} frames");
    }
}
