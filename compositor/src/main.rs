#![no_std]
#![no_main]
// Ring 3 compositor: copies changed pixels of the active screen into the GOP framebuffer. Between frames it serves
// idl/display.wit on its service endpoint: the mode, and a sealed copy of the screen in front (the shell's
// `screenshot`, issue 086; `record`, issue 093). While the screen is being captured a red dot in its top right corner
// says so (issue 165), and while a camera stream is open a green camera mark left of it (issue 158); left of that, the
// marks of who can reach the machine from outside, the link and the Effector agent (800-KRN-0156): drawn here, on the
// framebuffer only, so no capture holds them and no program can hide them. It logs the screen, each screen put in
// front and its first seconds of frames (213-KRN-0098), and whose screen is in front (750-KRN-0192).
// A display driver may offer a second screen (display.wit 1.3, 213-KRN-0272): the first is mirrored into it, scaled to
// fit and centred, or stretched over it as the shell chooses (1.4, 213-KRN-0273), with the same marks; and a third
// through its second client, each at its own size (1.5, 213-KRN-0285).
// A driver that scans the first screen from buffers it flips at vertical blank takes its frames instead of the framebuffer
// (1.6, 100004-KRN-0323, the H5's sunxi_display): each drawn into a buffer it neither scans nor holds (flip.rs).
use mind::abi::{pixel_to_device, BootInfo, CAP_KIND_DMA, ERR_TIMEOUT, PIXEL_BGR, PIXEL_BITMASK, PIXEL_RGB, SLOT_MEM};
use mind::dev::{compositor_pull, compositor_pull_frame, compositor_release, Frame};
use mind::display::{placed, remote_center, remote_of, remote_pixel, sampled, screen_name, screen_of, shown, taps_of, Remote, BADGE_FLIP, DRIVER_SCREENS, SLOT_FLIP};
use mind::idl::display::{self, Error, Fit, Mirror, Mode, PixelFormat, RemoteState, Request};
use mind::idl::wire;
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};

mod flip;
mod second;
use second::{Budget, Shape};

const RECEIVED_CAP: usize = 10;
const FRAME_MS: u32 = 15;
// A screen whose task has not waited for this long is copied while it runs, torn or not (000-KRN-0086).
const FORCE_MS: usize = 250;
// The dot stays this long after a capture: a recording at one frame a second keeps it lit.
const DOT_MS: usize = 1500;
const DOT_RADIUS: usize = 6;
// A remote mark stays this long after its last call: a service that stops or hangs loses it (800-KRN-0156).
const REMOTE_MS: usize = 3000;

// The pixels of the dot: a red disc in the top right corner of a `width`-wide screen.
fn dot(width: usize, height: usize) -> impl Iterator<Item = (usize, usize, u32)> {
    let (cx, cy, r) = (width.saturating_sub(4 * DOT_RADIUS), 3 * DOT_RADIUS, DOT_RADIUS as isize);
    (cy - DOT_RADIUS..=cy + DOT_RADIUS).flat_map(move |y| (cx.saturating_sub(DOT_RADIUS)..=cx + DOT_RADIUS).map(move |x| (x, y)))
        .filter(move |&(x, y)| x < width && y < height && (x as isize - cx as isize).pow(2) + (y as isize - cy as isize).pow(2) <= r * r)
        .map(|(x, y)| (x, y, 0x00E0_2020))
}

// What the log says of the screen in front (213-KRN-0098): its first frame, then each second it changed in WATCH_MS.
const WATCH_MS: usize = 10_000;
const LOG_LINES: u32 = 24; // in all, so screens that change often cannot fill the system log's ring

#[derive(Default)]
struct Watch { screens: u32, since: usize, second: usize, frames: u32, longest: usize, held: usize, written: usize, lines: u32 }

// A minute of copies, said once a minute while frames came: whole, forced while the task ran, busy answers (100004-KRN-0334).
#[derive(Default)]
struct Minute { at: usize, frames: u32, held: u32, forced: u32, busy: u32, copy_ms: usize, hold_ms: usize, fronts: u32 }

// One line of the watch while lines are left.
fn say(lines: &mut u32, line: core::fmt::Arguments) { if *lines < LOG_LINES { *lines += 1; mind::println!("{}", line); } }

// A line of the second screen or the remote marks while the budget has one (213-KRN-0278), with those it held back before.
fn tell(budget: &mut Budget, line: core::fmt::Arguments) {
    match budget.take(mind::time::uptime_ms()) {
        Some(0) => mind::println!("{}", line),
        Some(unsaid) => mind::println!("{} ({} LINES BEFORE IT UNSAID: {} AT ONCE, THEN ONE A MINUTE)", line, unsaid, Budget::LINES),
        None => {}
    }
}

// Pixels of the visible screen that are not black, in the shadow copy.
#[inline(never)]
fn lit(info: &BootInfo, shadow: *const u32) -> usize {
    (0..info.height).map(|y| (y * info.stride..y * info.stride + info.width).filter(|&i| unsafe { core::ptr::read(shadow.add(i)) } & 0xFF_FFFF != 0).count()).sum()
}

// The camera mark left of the dot: a green body 16 × 12 with a dark lens in its middle.
fn camera(width: usize, height: usize) -> impl Iterator<Item = (usize, usize, u32)> {
    let (cx, cy) = (width.saturating_sub(8 * DOT_RADIUS), 3 * DOT_RADIUS);
    (cy - 6..cy + 6).flat_map(move |y| (cx.saturating_sub(8)..cx + 8).map(move |x| (x, y))).filter(move |&(x, y)| x < width && y < height)
        .map(move |(x, y)| (x, y, if (x as isize - cx as isize).pow(2) + (y as isize - cy as isize).pow(2) <= 9 { 0x0010_2010 } else { 0x0020_C040 }))
}

// A mark over the framebuffer while `lit`, else the screen under it put back from the shadow copy. Kept out of the
// main loop, whose copy of the screen it would otherwise slow down (about half again on one CPU under TCG).
#[inline(never)]
fn mark(info: &BootInfo, gop: *mut u32, shadow: *const u32, valid: bool, lit: bool, shape: impl Iterator<Item = (usize, usize, u32)>) {
    let device = |pixel: u32| if info.pixel_format == PIXEL_BGR { pixel } else { pixel_to_device(pixel, info.pixel_format, info.pixel_masks) };
    for (x, y, color) in shape {
        let at = y * info.stride + x;
        let pixel = if lit { color } else if valid { unsafe { core::ptr::read(shadow.add(at)) } } else { 0 };
        unsafe { core::ptr::write_volatile(gop.add(at), device(pixel)); }
    }
}

// A remote mark's pixels: grey, yellow or red for what its path may do, in its fixed place.
fn remote(mark: Remote, state: RemoteState, width: usize, height: usize) -> impl Iterator<Item = (usize, usize, u32)> {
    let ((cx, cy), r) = (remote_center(mark, width, DOT_RADIUS), DOT_RADIUS as isize);
    let color = match state { RemoteState::Changing => 0x00E0_2020, RemoteState::Reading => 0x00E0_C020, RemoteState::Unconnected => 0x0080_8080 };
    (cy - DOT_RADIUS..=cy + DOT_RADIUS).flat_map(move |y| (cx.saturating_sub(DOT_RADIUS)..=cx + DOT_RADIUS).map(move |x| (x, y)))
        .filter(move |&(x, y)| x < width && y < height && remote_pixel(mark, x as isize - cx as isize, y as isize - cy as isize, r))
        .map(move |(x, y)| (x, y, color))
}

// A second screen a driver lent (213-KRN-0272): its mapping, its shape, where the first screen's picture lies on it,
// and for each of the picture's columns and rows the first screen's columns and rows it blends (taps_of, 213-KRN-0290).
struct Second { map: Mapping, shape: Shape, pitch: usize, format: u32, cols: Pages, rows: Pages }

impl Second {
    // A driver's offer checked against what it lent: the shape inside the mapping, a format drawn here.
    fn new(info: &BootInfo, width: u16, height: u16, pitch: u32, format: PixelFormat, pixels: usize, fit: Fit) -> Result<Second, Error> {
        let (width, height, pitch) = (width as usize, height as usize, pitch as usize);
        let offered = |lent| Shape::offered(width, height, pitch, lent, (info.width, info.height), fit == Fit::Stretch);
        if offered(usize::MAX).is_none() { return Err(Error::BadScreen); }
        let map = Mapping::new(pixels).map_err(|_| Error::NoMemory)?;
        let shape = offered(map.len()).ok_or(Error::BadScreen)?;
        let (Some(cols), Some(rows)) = (Pages::new(width * 4), Pages::new(height * 4)) else { return Err(Error::NoMemory) };
        let second = Second { map, shape, pitch: pitch / 4, format: if format == PixelFormat::Rgb { PIXEL_RGB } else { PIXEL_BGR }, cols, rows };
        second.tables(info);
        Ok(second)
    }
    // The picture for a fit, and the first screen's column and row each of its columns and rows shows (the tables hold the
    // whole screen's width and height, the largest picture).
    fn place(&mut self, info: &BootInfo, fit: Fit) {
        self.shape.place((info.width, info.height), fit == Fit::Stretch);
        self.tables(info);
    }
    fn tables(&self, info: &BootInfo) {
        let (w, h) = self.shape.size;
        for c in 0..w { unsafe { core::ptr::write((self.cols.address() as *mut u32).add(c), taps_of(c, w, info.width)); } }
        for r in 0..h { unsafe { core::ptr::write((self.rows.address() as *mut u32).add(r), taps_of(r, h, info.height)); } }
    }
    fn mirror(&self, fit: Fit) -> Mirror {
        Mirror { width: self.shape.width as u16, height: self.shape.height as u16, fit, picture_width: self.shape.size.0 as u16, picture_height: self.shape.size.1 as u16 }
    }
    fn col(&self, c: usize) -> u32 { unsafe { core::ptr::read((self.cols.address() as *const u32).add(c)) } }
    fn row(&self, r: usize) -> u32 { unsafe { core::ptr::read((self.rows.address() as *const u32).add(r)) } }
    // The picture's pixel at column `c` of the row whose taps are `row`: the first screen's pixels it covers, blended.
    fn pixel(&self, info: &BootInfo, shadow: *const u32, c: usize, row: u32) -> u32 {
        sampled(self.col(c), row, |x, y| unsafe { core::ptr::read(shadow.add(y * info.stride + x)) })
    }
    fn put(&self, x: usize, y: usize, pixel: u32) {
        let device = if self.format == PIXEL_BGR { pixel & 0x00FF_FFFF } else { pixel_to_device(pixel, self.format, [0; 3]) };
        unsafe { core::ptr::write_volatile(self.map.as_ptr::<u32>().add((self.shape.at.1 + y) * self.pitch + self.shape.at.0 + x), device); }
    }
    // Everything: black around the picture, the picture from the shadow when it holds a frame (each pixel written once).
    #[inline(never)]
    fn redraw(&self, info: &BootInfo, shadow: *const u32, valid: bool) {
        let (target, (x0, y0), (w, h)) = (self.map.as_ptr::<u32>(), self.shape.at, self.shape.size);
        for y in 0..self.shape.height {
            let picture = valid && y >= y0 && y < y0 + h;
            for x in 0..self.shape.width {
                if picture && x >= x0 && x < x0 + w { continue; }
                unsafe { core::ptr::write_volatile(target.add(y * self.pitch + x), 0); }
            }
        }
        if !valid { return; }
        for r in 0..self.shape.size.1 {
            let row = self.row(r);
            for c in 0..self.shape.size.0 { self.put(c, r, self.pixel(info, shadow, c, row)); }
        }
    }
    // The picture's pixels that show what changed: the changed columns of the first-screen rows each picture row blends,
    // from `spans`, and the picture columns whose taps reach them (up to two columns before).
    #[inline(never)]
    fn update(&self, info: &BootInfo, shadow: *const u32, spans: *const [u32; 2]) {
        for r in 0..self.shape.size.1 {
            let row = self.row(r);
            let (sy, weights) = ((row >> 16) as usize, [(row >> 8) & 0xFF, row & 0xFF]);
            let mut changed = unsafe { core::ptr::read(spans.add(sy)) };
            for (i, &w) in weights.iter().enumerate() {
                if w == 0 { continue; }
                let [first, last] = unsafe { core::ptr::read(spans.add(sy + 1 + i)) };
                changed = [changed[0].min(first), changed[1].max(last)];
            }
            let [first, last] = changed;
            let Some((c0, c1)) = shown((first as usize).saturating_sub(2), last as usize, self.shape.size.0, info.width) else { continue };
            for c in c0..=c1 { self.put(c, r, self.pixel(info, shadow, c, row)); }
        }
    }
    // A mark on the picture while `lit`, else what the shadow shows under it.
    #[inline(never)]
    fn mark(&self, info: &BootInfo, shadow: *const u32, valid: bool, lit: bool, shape: impl Iterator<Item = (usize, usize, u32)>) {
        for (x, y, color) in shape {
            let pixel = if lit { color } else if valid { self.pixel(info, shadow, x, self.row(y)) } else { 0 };
            self.put(x, y, pixel);
        }
    }
}

// A driver's offer or its screen gone, answered after that screen changed (213-KRN-0272): the caller's badge names which
// (213-KRN-0285).
fn second_screen(info: &BootInfo, request: Request, call: wire::Call, badge: u16, sender: u64, screens: &mut [Option<Second>; DRIVER_SCREENS], fit: Fit, shadow: *const u32, valid: bool, lines: &mut Budget) {
    let Some(which) = screen_of(badge) else {
        tell(lines, format_args!("[COMPOSITOR] DRIVER SCREEN REFUSED: PID {} (BADGE {}) IS NO DISPLAY DRIVER (MC-3.11)", sender, badge));
        if let Request::OfferScreen { pixels, .. } = request { let _ = mind::ipc::drop_cap(pixels); }
        let _ = if matches!(request, Request::ScreenGone) { display::reply_screen_gone(call, Err(Error::Denied)) } else { display::reply_offer_screen(call, Err(Error::Denied)) };
        return;
    };
    let (second, name) = (&mut screens[which], screen_name(which));
    match request {
        Request::OfferScreen { width, height, pitch, format, pixels } => {
            // Each part's time is said (213-KRN-0285): a 64 ms hold of the CPU was seen at an offer on the Ryzen.
            let start = mind::time::monotonic_ns();
            drop(second.take()); // the screen before, unmapped first
            let unmapped = mind::time::monotonic_ns();
            let made = Second::new(info, width, height, pitch, format, pixels, fit);
            let _ = mind::ipc::drop_cap(pixels); // the mapping keeps the range
            let mapped = mind::time::monotonic_ns();
            match &made {
                Ok(s) => {
                    s.redraw(info, shadow, valid);
                    let drawn = mind::time::monotonic_ns();
                    tell(lines, format_args!("[COMPOSITOR] {} SCREEN {}X{}, PITCH {}, {:?}, FROM PID {}: THE FIRST MIRRORED AT {}X{} FROM {},{}{}; THE ONE BEFORE LET GO IN {} US, MAPPED IN {} US, DRAWN IN {} US",
                                            name, width, height, pitch, format, sender, s.shape.size.0, s.shape.size.1, s.shape.at.0, s.shape.at.1, stretched(fit),
                                            (unmapped - start) / 1000, (mapped - unmapped) / 1000, (drawn - mapped) / 1000));
                }
                Err(error) => tell(lines, format_args!("[COMPOSITOR] {} SCREEN {}X{}, PITCH {}, FROM PID {} REFUSED: {:?}", name, width, height, pitch, sender, error)),
            }
            let answer = made.as_ref().map(|_| ()).map_err(|e| *e);
            *second = made.ok();
            let _ = display::reply_offer_screen(call, answer);
        }
        _ => {
            let start = mind::time::monotonic_ns();
            let was = second.take().is_some();
            let gone = (mind::time::monotonic_ns() - start) / 1000;
            if was { tell(lines, format_args!("[COMPOSITOR] {} SCREEN GONE (PID {}): LET GO IN {} US", name, sender, gone)); }
            else { tell(lines, format_args!("[COMPOSITOR] {} SCREEN GONE (PID {}): THERE WAS NONE", name, sender)); }
            let _ = display::reply_screen_gone(call, Ok(()));
        }
    }
}

fn stretched(fit: Fit) -> &'static str { if fit == Fit::Stretch { ", STRETCHED" } else { "" } }

// The fit chosen or asked for (213-KRN-0273): only a client with no badge chooses; the driver screens now are drawn
// again. `mirror` answers for the second screen alone (display.wit 1.5).
fn mirror(info: &BootInfo, request: Request, call: wire::Call, badge: u16, sender: u64, screens: &mut [Option<Second>; DRIVER_SCREENS], fit: &mut Fit, shadow: *const u32, valid: bool, lines: &mut Budget) {
    let Request::MirrorFit { fit: chosen } = request else {
        let _ = display::reply_mirror(call, screens[0].as_ref().map(|s| s.mirror(*fit)).as_ref().ok_or(Error::NoScreen));
        return;
    };
    if badge != 0 {
        tell(lines, format_args!("[COMPOSITOR] MIRROR FIT REFUSED: PID {} (BADGE {}) MAY NOT CHOOSE IT (MC-3.11)", sender, badge));
        let _ = display::reply_mirror_fit(call, Err(Error::Denied));
        return;
    }
    if chosen != *fit {
        *fit = chosen;
        for (which, s) in screens.iter_mut().enumerate().filter_map(|(w, s)| s.as_mut().map(|s| (w, s))) {
            s.place(info, chosen);
            s.redraw(info, shadow, valid);
            tell(lines, format_args!("[COMPOSITOR] MIRROR FIT {:?} (PID {}): THE FIRST AT {}X{} FROM {},{} ON THE {} SCREEN'S {}X{}", chosen, sender, s.shape.size.0, s.shape.size.1, s.shape.at.0, s.shape.at.1, screen_name(which), s.shape.width, s.shape.height));
        }
        if screens.iter().all(Option::is_none) { tell(lines, format_args!("[COMPOSITOR] MIRROR FIT {:?} (PID {}): FOR A SCREEN OFFERED LATER", chosen, sender)); }
    }
    let _ = display::reply_mirror_fit(call, Ok(()));
}

// What a request lit: the capture dot, the camera mark or a remote mark.
enum Lit { Capture, Camera, Remote(Remote, RemoteState) }

// One display.wit request: the mode, a sealed read-only copy of what `source` shows, the camera mark, or the caller's
// remote mark, which its badge from init names (MC-3.11).
fn serve(info: &BootInfo, source: Option<&Mapping>, request: Request, call: wire::Call, badge: u16, sender: u64, lines: &mut Budget) -> Option<Lit> {
    let lit = match request {
        Request::Capture => Some(Lit::Capture), Request::Camera => Some(Lit::Camera), Request::Mode => None,
        Request::Remote { state } => remote_of(badge).map(|mark| Lit::Remote(mark, state)),
        Request::OfferScreen { .. } | Request::ScreenGone | Request::MirrorFit { .. } | Request::Mirror => None, // second_screen's and mirror's
        Request::OfferBuffers { .. } | Request::NextFrame { .. } => None, // flip_request's
    };
    let _ = match request {
        Request::Camera => display::reply_camera(call),
        Request::Remote { .. } if lit.is_none() => {
            tell(lines, format_args!("[COMPOSITOR] REMOTE MARK REFUSED: PID {} (BADGE {}) HAS NO MARK (MC-3.11)", sender, badge));
            display::reply_remote(call, Err(Error::Denied))
        }
        Request::Remote { .. } => display::reply_remote(call, Ok(())),
        Request::Mode => display::reply_mode(call, &Mode { width: info.width as u32, height: info.height as u32, stride: info.stride as u32 }),
        Request::Capture => {
            let bytes = info.stride * info.height * 4;
            let copy = match source {
                Some(screen) if screen.len() >= bytes => mind::mem::sealed_copy(&screen.as_slice()[..bytes]).map_err(|_| Error::NoMemory),
                _ => Err(Error::NoScreen),
            };
            display::reply_capture(call, copy)
        }
        Request::OfferScreen { .. } | Request::ScreenGone | Request::MirrorFit { .. } | Request::Mirror => Ok(()),
        Request::OfferBuffers { .. } | Request::NextFrame { .. } => Ok(()),
    };
    lit
}

const SOURCE_SLOT: usize = 9; // the kernel puts the active screen capability here

// The flip a driver asked for (1.6): what each buffer holds, its damage table, the driver's PID and its waiting call.
struct Flip { book: flip::Book, damage: Pages, pid: u64, waiting: Option<wire::Call> }
impl Flip {
    fn table<'a>(&self) -> &'a mut [[u32; 2]] {
        unsafe { core::slice::from_raw_parts_mut(self.damage.address() as *mut [u32; 2], self.book.count * self.book.height) }
    }
}
// The marks lit now: the capture dot, the camera, the remote marks with their states.
#[derive(Clone, Copy)]
struct Lits { dot: bool, camera: bool, remotes: [Option<RemoteState>; 2] }
impl Lits {
    fn draw(&self, info: &BootInfo, target: *mut u32, shadow: *const u32, valid: bool) {
        if self.dot { mark(info, target, shadow, valid, true, dot(info.width, info.height)); }
        if self.camera { mark(info, target, shadow, valid, true, camera(info.width, info.height)); }
        for (slot, which) in [Remote::Link, Remote::Effector].into_iter().enumerate() {
            if let Some(state) = self.remotes[slot] { mark(info, target, shadow, valid, true, remote(which, state, info.width, info.height)); }
        }
    }
}
// The corner every mark lies in, as columns and rows (x0, y0, x1, y1): put back in each buffer while marks come and go.
fn corner(info: &BootInfo) -> (u32, usize, u32, usize) {
    let (w, h) = (info.width, info.height);
    let shapes = dot(w, h).chain(camera(w, h)).chain(remote(Remote::Link, RemoteState::Changing, w, h)).chain(remote(Remote::Effector, RemoteState::Changing, w, h));
    shapes.fold((u32::MAX, usize::MAX, 0, 0), |(x0, y0, x1, y1), (x, y, _)| (x0.min(x as u32), y0.min(y), x1.max(x as u32), y1.max(y)))
}
// Buffer `b`: 0 the framebuffer, the others one after the other in the region.
fn buffer(info: &BootInfo, gop: *mut u32, region: *mut u32, b: usize) -> *mut u32 {
    if b == 0 { gop } else { unsafe { region.add((b - 1) * info.stride * info.height) } }
}
// The waiting next-frame answered when a frame came since the one the DE scans: the buffer after it drawn with its own
// damage from the shadow, the lit marks over it, and handed over.
fn present(info: &BootInfo, f: &mut Flip, gop: *mut u32, region: *mut u32, shadow: *const u32, valid: bool, lits: Lits) {
    let Some(b) = f.book.next().filter(|_| f.book.pending() && f.waiting.is_some()) else { return };
    let (target, table) = (buffer(info, gop, region, b), f.table());
    for (y, &[first, last]) in f.book.damage_of(table, b).iter().enumerate() {
        if first > last { continue; }
        let row = y * info.stride;
        for i in row + first as usize..row + last as usize + 1 {
            let pixel = unsafe { core::ptr::read(shadow.add(i)) };
            let device = if info.pixel_format == PIXEL_BGR { pixel } else { pixel_to_device(pixel, info.pixel_format, info.pixel_masks) };
            unsafe { core::ptr::write_volatile(target.add(i), device); }
        }
    }
    lits.draw(info, target, shadow, valid);
    f.book.drawn(table, b);
    if let Some(call) = f.waiting.take() { let _ = display::reply_next_frame(call, Ok(b as u8)); }
}
// The flip ended (screen-gone, the driver's end, a new offer): the framebuffer brought up to date and drawn alone again.
fn unflip(info: &BootInfo, flip: &mut Option<Flip>, gop: *mut u32, shadow: *const u32, valid: bool, lits: Lits, why: &str, lines: &mut Budget) {
    let Some(f) = flip.take() else { return };
    let table = f.table();
    for (y, &[first, last]) in f.book.damage_of(table, 0).iter().enumerate() {
        if first > last { continue; }
        let row = y * info.stride;
        for i in row + first as usize..row + last as usize + 1 {
            let pixel = unsafe { core::ptr::read(shadow.add(i)) };
            let device = if info.pixel_format == PIXEL_BGR { pixel } else { pixel_to_device(pixel, info.pixel_format, info.pixel_masks) };
            unsafe { core::ptr::write_volatile(gop.add(i), device); }
        }
    }
    lits.draw(info, gop, shadow, valid);
    tell(lines, format_args!("[COMPOSITOR] FLIP BY PID {} ENDED: {}; THE FRAMEBUFFER ALONE AGAIN", f.pid, why));
}
// A flipping driver's call (1.6): its badge from init alone (MC-3.11); an offer checked against the region held here.
#[allow(clippy::too_many_arguments)]
fn flip_request(info: &BootInfo, request: Request, mut call: wire::Call, badge: u16, sender: u64, flip: &mut Option<Flip>, region: Option<&Mapping>,
                gop: *mut u32, shadow: *const u32, valid: bool, lits: Lits, lines: &mut Budget) {
    if badge != BADGE_FLIP {
        tell(lines, format_args!("[COMPOSITOR] FLIP REFUSED: PID {} (BADGE {}) IS NO FLIPPING DRIVER (MC-3.11)", sender, badge));
        let _ = match request { Request::NextFrame { .. } => display::reply_next_frame(call, Err(Error::Denied)), _ => display::reply_offer_buffers(call, Err(Error::Denied)) };
        return;
    }
    match request {
        Request::OfferBuffers { count, width, height, pitch } => {
            unflip(info, flip, gop, shadow, valid, lits, "OFFERED AGAIN", lines);
            let answer = match region {
                None => Err(Error::NoScreen),
                Some(r) if !flip::fits(count, width, height, pitch, (info.width, info.height, info.stride), r.len()) => Err(Error::BadScreen),
                Some(_) => match Pages::new((count as usize + 1) * info.height * 8) {
                    None => Err(Error::NoMemory),
                    Some(mut damage) => {
                        let table = unsafe { core::slice::from_raw_parts_mut(damage.as_mut_slice().as_mut_ptr() as *mut [u32; 2], (count as usize + 1) * info.height) };
                        let book = flip::Book::new(count as usize + 1, info.width, info.height, table);
                        *flip = Some(Flip { book, damage, pid: sender, waiting: None });
                        Ok(())
                    }
                },
            };
            match answer {
                Ok(()) => tell(lines, format_args!("[COMPOSITOR] FLIP BY PID {}: THE FRAMEBUFFER AND {} BUFFERS OF {}X{}, PITCH {}", sender, count, width, height, pitch)),
                Err(e) => tell(lines, format_args!("[COMPOSITOR] FLIP BY PID {} REFUSED: {} BUFFERS OF {}X{}, PITCH {}: {:?}", sender, count, width, height, pitch, e)),
            }
            let _ = display::reply_offer_buffers(call, answer);
        }
        Request::NextFrame { shown } => {
            let Some(f) = flip.as_mut().filter(|f| f.pid == sender) else { let _ = display::reply_next_frame(call, Err(Error::NoScreen)); return };
            if !f.book.shown(shown as usize) { let _ = display::reply_next_frame(call, Err(Error::BadScreen)); return; }
            if let Some(old) = f.waiting.take() { let _ = display::reply_next_frame(old, Err(Error::Denied)); }
            if call.defer().is_err() { let _ = display::reply_next_frame(call, Err(Error::NoMemory)); return; }
            f.waiting = Some(call);
            let target = region.map_or(core::ptr::null_mut(), |r| r.as_ptr::<u32>());
            present(info, f, gop, target, shadow, valid, lits);
        }
        _ => {}
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let pixels = info.stride * info.height;
    // Mapping errors no longer turn into writes to address usize::MAX.
    let Ok(gop) = Mapping::new(SLOT_MEM) else { mind::println!("[COMPOSITOR] NO FRAMEBUFFER MAPPING"); return };
    let Some(mut shadow) = Pages::new(pixels * 4) else { mind::println!("[COMPOSITOR] NO MEMORY FOR SHADOW"); return };
    let Some(mut spans) = Pages::new(info.height * 8) else { mind::println!("[COMPOSITOR] NO MEMORY FOR SHADOW"); return };
    let (gop, shadow) = (gop.as_ptr::<u32>(), shadow.as_mut_slice().as_mut_ptr() as *mut u32);
    let spans = spans.as_mut_slice().as_mut_ptr() as *mut [u32; 2]; // each row's changed columns, first and last
    let mut source: Option<Mapping> = None;
    let mut valid = false;
    let native = info.pixel_format == PIXEL_BGR; // screens already hold the framebuffer's layout
    let mut captured = None::<usize>; // when the last capture was, while the dot is shown
    let mut filmed = None::<usize>; // when the video gateway last said a stream is open, while the mark is shown
    let mut remotes = [None::<(usize, RemoteState)>; 2]; // the link's and the Effector's: the last call and its state
    let mut remote_lines = Budget::new(); // the remote marks' changes and refusals logged (213-KRN-0278)
    let mut busy = None::<usize>; // since when the screen changed while its task ran
    let (mut front, mut front_lines) = (0u64, 0u32); // the PID whose screen is in front (750-KRN-0192), and its lines logged
    let mut watch = Watch::default();
    let mut minute = Minute { at: mind::time::uptime_ms(), ..Minute::default() };
    let mut screens: [Option<Second>; DRIVER_SCREENS] = [None, None]; // the second and third screens a driver lent (213-KRN-0272, 0285)
    let mut second_lines = Budget::new();
    let mut fit = Fit::Keep; // how the first screen is shown on the second (213-KRN-0273), until the shell chooses
    // The region init lends for a flipping driver's buffers (1.6, 100004-KRN-0323), and the flip once it offers them.
    let region = if mind::dev::cap_info(SLOT_FLIP).0 == CAP_KIND_DMA { Mapping::new(SLOT_FLIP).ok() } else { None };
    let mut flip: Option<Flip> = None;
    let (marks_box, mut marks_were, mut flip_lines) = (corner(info), false, Budget::new());
    let format = match info.pixel_format { PIXEL_BGR => "BGR", PIXEL_RGB => "RGB", PIXEL_BITMASK => "BIT MASKS", _ => "UNKNOWN" };
    say(&mut watch.lines, format_args!("[COMPOSITOR] SCREEN {}X{}, STRIDE {}, FORMAT {}", info.width, info.height, info.stride, format));
    loop {
        // Whole frames only: a changed screen is copied while its task waits, and the task is held meanwhile; a task
        // found drawing is held at its next wait (000-KRN-0186); one that never waits is copied as it is after FORCE_MS
        // (000-KRN-0086).
        let (mut frame, mut owner) = compositor_pull_frame(SOURCE_SLOT).unwrap_or((Frame::Unchanged, front));
        let mut forced = false;
        if frame == Frame::Busy {
            minute.busy += 1;
            let since = *busy.get_or_insert(mind::time::uptime_ms());
            if mind::time::uptime_ms() - since >= FORCE_MS { (frame, owner) = compositor_pull(SOURCE_SLOT).unwrap_or((Frame::Unchanged, owner)); forced = true; }
        } else {
            busy = None;
        }
        if owner != front {
            front = owner; minute.fronts += 1;
            if front == 0 { say(&mut front_lines, format_args!("[COMPOSITOR] NO SCREEN IN FRONT")); }
            else { say(&mut front_lines, format_args!("[COMPOSITOR] SCREEN OF PID {} IN FRONT", front)); }
        }
        // Released after any dirty copy: a task that waited after a busy answer is held even when FORCE_MS's pull finds it.
        let mut held = frame == Frame::Dirty;
        if frame == Frame::NewSource {
            drop(source.take()); // unmap the old mapping first (shared memory quota)
            source = Mapping::new(SOURCE_SLOT).ok();
            let _ = mind::ipc::drop_cap(SOURCE_SLOT); // the capability is no longer needed: the mapping keeps the memory
        }
        if let (Some(screen), Frame::Dirty | Frame::NewSource) = (source.as_ref(), frame) {
            let screen = screen.as_ptr::<u32>();
            let (start, mut written) = (mind::time::monotonic_ns(), 0usize);
            // The visible width of each row only: the stride may be far wider (4096 for 2880 on the MacBook Pro). Pixels
            // are compared one by one, as a slice comparison is a byte-wise memcmp here (000-KRN-0081).
            // While the task is held its changes go to the shadow only; the framebuffer, far slower to write, is
            // written after the release, so the hold never ends mid-copy (000-KRN-0186).
            for y in 0..info.height {
                let row = y * info.stride;
                let mut span = [info.width as u32, 0];
                for x in 0..info.width {
                    let pixel = unsafe { core::ptr::read_volatile(screen.add(row + x)) };
                    if !valid || pixel != unsafe { core::ptr::read(shadow.add(row + x)) } {
                        unsafe { core::ptr::write(shadow.add(row + x), pixel); }
                        span = [span[0].min(x as u32), x as u32];
                    }
                }
                unsafe { core::ptr::write(spans.add(y), span); }
            }
            let held_ms = if held { (mind::time::monotonic_ns() - start) / 1_000_000 } else { 0 };
            if core::mem::take(&mut held) { let _ = compositor_release(SOURCE_SLOT); }
            // Flipping: what changed goes to every buffer's damage, drawn when the driver asks for a frame (1.6).
            if let Some(f) = flip.as_mut() { let table = f.table(); f.book.add(table, |y| unsafe { core::ptr::read(spans.add(y)) }); }
            else { for y in 0..info.height {
                let ([first, last], row) = (unsafe { core::ptr::read(spans.add(y)) }, y * info.stride);
                for i in row + first as usize..row + last as usize + 1 {
                    let pixel = unsafe { core::ptr::read(shadow.add(i)) };
                    let device = if native { pixel } else { pixel_to_device(pixel, info.pixel_format, info.pixel_masks) };
                    unsafe { core::ptr::write_volatile(gop.add(i), device); }
                    written += 1;
                }
            } }
            for screen2 in screens.iter().flatten() { if valid { screen2.update(info, shadow, spans); } else { screen2.redraw(info, shadow, true); } }
            valid = true;
            let (now, took) = (mind::time::uptime_ms(), (mind::time::monotonic_ns() - start) / 1_000_000);
            if frame == Frame::NewSource {
                watch.screens += 1; watch.since = now; watch.second = now; watch.frames = 0; watch.longest = 0; watch.held = 0; watch.written = 0;
                let shown = lit(info, shadow);
                say(&mut watch.lines, format_args!("[COMPOSITOR] SCREEN IN FRONT #{}: FIRST FRAME IN {} MS, {} OF {} PIXELS NOT BLACK", watch.screens, took, shown, info.width * info.height));
            } else {
                watch.frames += 1; watch.longest = watch.longest.max(took as usize); watch.held = watch.held.max(held_ms as usize); watch.written += written;
            }
            minute.frames += 1; minute.copy_ms = minute.copy_ms.max(took as usize);
            if forced { minute.forced += 1; } else if frame == Frame::Dirty { minute.held += 1; minute.hold_ms = minute.hold_ms.max(held_ms as usize); }
        }
        if held { let _ = compositor_release(SOURCE_SLOT); }
        // Each watched second the screen changed, after the release: its frames, the longest copy, what it shows.
        let now = mind::time::uptime_ms();
        if now - minute.at >= 60_000 {
            if minute.frames > 0 {
                mind::println!("[COMPOSITOR] A MINUTE OF COPIES, PID {} IN FRONT: {} FRAMES, {} WHOLE (THE TASK HELD), {} FORCED WHILE IT RAN, {} BUSY ANSWERS, LONGEST COPY {} MS, LONGEST HOLD {} MS, {} CHANGES IN FRONT",
                    front, minute.frames, minute.held, minute.forced, minute.busy, minute.copy_ms, minute.hold_ms, minute.fronts);
            }
            minute = Minute { at: now, ..Minute::default() };
        }
        if watch.screens > 0 && now - watch.since < WATCH_MS + 1000 && now - watch.second >= 1000 {
            if watch.written > 0 {
                let shown = lit(info, shadow);
                say(&mut watch.lines, format_args!("[COMPOSITOR] SCREEN IN FRONT #{}: {} FRAMES IN {} MS, LONGEST {} MS (THE TASK HELD {} MS AT MOST), {} PIXELS WRITTEN, {} NOT BLACK", watch.screens, watch.frames, now - watch.second, watch.longest, watch.held, watch.written, shown));
            }
            watch.second = now; watch.frames = 0; watch.longest = 0; watch.held = 0; watch.written = 0;
        }
        // The capture dot: drawn over every frame while captures come, then the screen under it put back once.
        let marks_on = captured.is_some() || filmed.is_some() || remotes.iter().any(Option::is_some);
        if let Some(at) = captured {
            let capturing = mind::time::uptime_ms() - at < DOT_MS;
            if flip.is_none() { mark(info, gop, shadow, valid, capturing, dot(info.width, info.height)); }
            for s2 in screens.iter().flatten() { s2.mark(info, shadow, valid, capturing, dot(s2.shape.size.0, s2.shape.size.1)); }
            if !capturing { captured = None; }
        }
        if let Some(at) = filmed {
            let streaming = mind::time::uptime_ms() - at < DOT_MS;
            if flip.is_none() { mark(info, gop, shadow, valid, streaming, camera(info.width, info.height)); }
            for s2 in screens.iter().flatten() { s2.mark(info, shadow, valid, streaming, camera(s2.shape.size.0, s2.shape.size.1)); }
            if !streaming { filmed = None; }
        }
        for (slot, which) in [Remote::Link, Remote::Effector].into_iter().enumerate() {
            if let Some((at, state)) = remotes[slot] {
                let shown = mind::time::uptime_ms() - at < REMOTE_MS;
                if flip.is_none() { mark(info, gop, shadow, valid, shown, remote(which, state, info.width, info.height)); }
                for s2 in screens.iter().flatten() { s2.mark(info, shadow, valid, shown, remote(which, state, s2.shape.size.0, s2.shape.size.1)); }
                if !shown { remotes[slot] = None; tell(&mut remote_lines, format_args!("[COMPOSITOR] REMOTE MARK {:?}: OFF", which)); }
            }
        }
        // Flipping (1.6): the marks' corner put back in each buffer while marks come and go; the driver's end gives the
        // framebuffer back; a waiting driver gets the next frame.
        let lits = Lits { dot: captured.is_some(), camera: filmed.is_some(), remotes: [remotes[0].map(|(_, s)| s), remotes[1].map(|(_, s)| s)] };
        if let Some(f) = flip.as_mut() { if marks_on || marks_were { let table = f.table(); f.book.add_box(table, marks_box); } }
        marks_were = marks_on;
        if flip.as_ref().is_some_and(|f| !mind::process::alive(f.pid)) { unflip(info, &mut flip, gop, shadow, valid, lits, "THE DRIVER ENDED", &mut flip_lines); }
        let region_at = region.as_ref().map_or(core::ptr::null_mut(), |r| r.as_ptr::<u32>());
        if let Some(f) = flip.as_mut() { present(info, f, gop, region_at, shadow, valid, lits); }
        // Wait for the next frame, answering requests meanwhile (without a service endpoint: just wait).
        match Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, if frame == Frame::Busy { 1 } else { FRAME_MS }) {
            Ok(request) => match display::decode(&request, RECEIVED_CAP) {
                Ok((decoded @ (Request::OfferBuffers { .. } | Request::NextFrame { .. }), call)) =>
                    flip_request(info, decoded, call, request.badge, request.sender, &mut flip, region.as_ref(), gop, shadow, valid, lits, &mut flip_lines),
                Ok((Request::ScreenGone, call)) if request.badge == BADGE_FLIP => {
                    unflip(info, &mut flip, gop, shadow, valid, lits, "SCREEN GONE", &mut flip_lines);
                    let _ = display::reply_screen_gone(call, Ok(()));
                }
                Ok((decoded @ (Request::OfferScreen { .. } | Request::ScreenGone), call)) =>
                    second_screen(info, decoded, call, request.badge, request.sender, &mut screens, fit, shadow, valid, &mut second_lines),
                Ok((decoded @ (Request::MirrorFit { .. } | Request::Mirror), call)) =>
                    mirror(info, decoded, call, request.badge, request.sender, &mut screens, &mut fit, shadow, valid, &mut second_lines),
                Ok((decoded, call)) => match serve(info, source.as_ref(), decoded, call, request.badge, request.sender, &mut remote_lines) {
                    Some(Lit::Capture) => captured = Some(mind::time::uptime_ms()),
                    Some(Lit::Camera) => filmed = Some(mind::time::uptime_ms()),
                    Some(Lit::Remote(mark, state)) => {
                        let slot = mark as usize;
                        if remotes[slot].map(|(_, was)| was) != Some(state) { tell(&mut remote_lines, format_args!("[COMPOSITOR] REMOTE MARK {:?}: {:?}", mark, state)); }
                        remotes[slot] = Some((mind::time::uptime_ms(), state));
                    }
                    None => {}
                },
                Err(reason) => if request.is_call { let _ = wire::reject(reason); },
            },
            Err(mind::Error::Other(ERR_TIMEOUT)) => {}
            Err(_) => { mind::time::sleep(FRAME_MS as usize); }
        }
    }
}
