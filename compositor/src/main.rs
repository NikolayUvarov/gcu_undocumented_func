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
// The screens stand side by side on one desk, laid by the places the shell gives; the task in front may lend a desk,
// whose part each screen then shows 1:1, the first included, between that task's frames (1.7, 177-KRN-0274, desk.rs).
use mind::abi::{pixel_to_device, BootInfo, CAP_KIND_DMA, ERR_TIMEOUT, PIXEL_BGR, PIXEL_BITMASK, PIXEL_RGB, SLOT_MEM};
use mind::dev::{compositor_pull, compositor_pull_frame, compositor_release, Frame};
use mind::display::{placed, remote_center, remote_of, remote_pixel, sampled, screen_name, screen_of, shown, taps_of, Remote, BADGE_FLIP, DRIVER_SCREENS, SLOT_FLIP};
use mind::idl::display::{self, Align, DeskError, Error, Fit, Mirror, Mode, PixelFormat, RemoteState, Request, Side};
use mind::idl::wire;
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};

mod compare;
#[path = "../../common/panel_turn.rs"]
mod panel_turn;
mod desk;
mod flip;
mod second;
use desk::{Desk, Laid, Name, Offered, SCREENS};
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
    fn put(&self, x: usize, y: usize, pixel: u32) { self.put_at(self.shape.at.0 + x, self.shape.at.1 + y, pixel) }
    // A pixel at a column and row of the whole screen (a desk's part, 1.7).
    fn put_at(&self, x: usize, y: usize, pixel: u32) {
        let device = if self.format == PIXEL_BGR { pixel & 0x00FF_FFFF } else { pixel_to_device(pixel, self.format, [0; 3]) };
        unsafe { core::ptr::write_volatile(self.map.as_ptr::<u32>().add(y * self.pitch + x), device); }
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
// Returns whether the desk's layout changed (1.7): any offer, and a screen that was there gone, its name with it.
fn second_screen(info: &BootInfo, request: Request, call: wire::Call, badge: u16, sender: u64, screens: &mut [Option<Second>; DRIVER_SCREENS], names: &mut [Option<Name>; DRIVER_SCREENS], fit: Fit, shadow: *const u32, valid: bool, lines: &mut Budget) -> bool {
    let Some(which) = screen_of(badge) else {
        tell(lines, format_args!("[COMPOSITOR] DRIVER SCREEN REFUSED: PID {} (BADGE {}) IS NO DISPLAY DRIVER (MC-3.11)", sender, badge));
        if let Request::OfferScreen { pixels, .. } = request { let _ = mind::ipc::drop_cap(pixels); }
        let _ = if matches!(request, Request::ScreenGone) { display::reply_screen_gone(call, Err(Error::Denied)) } else { display::reply_offer_screen(call, Err(Error::Denied)) };
        return false;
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
            if second.is_none() { names[which] = None; }
            let _ = display::reply_offer_screen(call, answer);
            true
        }
        _ => {
            let start = mind::time::monotonic_ns();
            let was = second.take().is_some();
            let gone = (mind::time::monotonic_ns() - start) / 1000;
            if was { tell(lines, format_args!("[COMPOSITOR] {} SCREEN GONE (PID {}): LET GO IN {} US", name, sender, gone)); }
            else { tell(lines, format_args!("[COMPOSITOR] {} SCREEN GONE (PID {}): THERE WAS NONE", name, sender)); }
            names[which] = None;
            let _ = display::reply_screen_gone(call, Ok(()));
            was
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

// One display.wit request: the mode, a sealed copy of the first screen, the camera mark, or the caller's
// remote mark, which its badge from init names (MC-3.11).
fn serve<'a>(info: &BootInfo, capture: impl FnOnce(usize) -> Option<&'a [u8]>, request: Request, call: wire::Call, badge: u16, sender: u64, lines: &mut Budget) -> Option<Lit> {
    let lit = match request {
        Request::Gravity | Request::Measured { .. } | Request::PanelLit | Request::Backlight { .. } | Request::Orientation | Request::SafeArea | Request::SetOrientation { .. } | Request::Sensed { .. } => None,
        Request::Capture => Some(Lit::Capture), Request::Camera => Some(Lit::Camera), Request::Mode => None,
        Request::Remote { state } => remote_of(badge).map(|mark| Lit::Remote(mark, state)),
        Request::OfferScreen { .. } | Request::ScreenGone | Request::MirrorFit { .. } | Request::Mirror => None, // second_screen's and mirror's
        Request::OfferBuffers { .. } | Request::NextFrame { .. } => None, // flip_request's
        Request::Screens | Request::Place { .. } | Request::NameScreen { .. } | Request::DeskSurface { .. } | Request::DeskDrawn { .. } | Request::DeskGone => None, // desk_request's
    };
    let _ = match request {
        Request::Gravity | Request::Measured { .. } | Request::PanelLit | Request::Backlight { .. } | Request::Orientation | Request::SafeArea | Request::SetOrientation { .. } | Request::Sensed { .. } => Ok(()),
        Request::Camera => display::reply_camera(call),
        Request::Remote { .. } if lit.is_none() => {
            tell(lines, format_args!("[COMPOSITOR] REMOTE MARK REFUSED: PID {} (BADGE {}) HAS NO MARK (MC-3.11)", sender, badge));
            display::reply_remote(call, Err(Error::Denied))
        }
        Request::Remote { .. } => display::reply_remote(call, Ok(())),
        Request::Mode => display::reply_mode(call, &Mode { width: info.width as u32, height: info.height as u32, stride: info.stride as u32 }),
        Request::Capture => {
            let bytes = info.stride * info.height * 4;
            let copy = match capture(bytes) {
                Some(screen) => mind::mem::sealed_copy(screen).map_err(|_| Error::NoMemory),
                None => Err(Error::NoScreen),
            };
            display::reply_capture(call, copy)
        }
        Request::OfferScreen { .. } | Request::ScreenGone | Request::MirrorFit { .. } | Request::Mirror => Ok(()),
        Request::OfferBuffers { .. } | Request::NextFrame { .. } => Ok(()),
        Request::Screens | Request::Place { .. } | Request::NameScreen { .. } | Request::DeskSurface { .. } | Request::DeskDrawn { .. } | Request::DeskGone => Ok(()),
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
#[derive(Clone, Copy, Default, PartialEq)]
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

// A desk the task in front lent (1.7): its mapping, None once the layout changed (stale); its lender; the generation and
// the screens it was laid for; its size.
struct Lent { turn: u8, map: Option<Mapping>, pid: u64, generation: u32, laid: [Laid; SCREENS], count: usize, width: usize, height: usize }
impl Lent {
    fn shows(&self, front: u64) -> bool { self.map.is_some() && self.pid == front }
    fn pixels(&self) -> &[u32] {
        self.map.as_ref().map_or(&[], |m| unsafe { core::slice::from_raw_parts(m.as_ptr::<u32>(), self.width * self.height) })
    }
    fn part(&self, id: usize) -> Option<&Laid> { self.laid[..self.count].iter().find(|l| l.id == id) }
}

// The screens on the desk now: the first (`boot`), then each driver screen offered, by its name or `second`, `third`.
fn offered(info: &BootInfo, screens: &[Option<Second>; DRIVER_SCREENS], names: &[Option<Name>; DRIVER_SCREENS]) -> ([Offered; SCREENS], usize) {
    let named = |text| Name::new(text).unwrap_or_default();
    let mut list = [Offered { id: 0, name: named("boot"), width: info.width, height: info.height }; SCREENS];
    let mut n = 1;
    for (which, s) in screens.iter().enumerate() {
        let Some(s) = s else { continue };
        let name = names[which].unwrap_or_else(|| named(if which == 0 { "second" } else { "third" }));
        list[n] = Offered { id: which + 1, name, width: s.shape.width, height: s.shape.height };
        n += 1;
    }
    (list, n)
}

// What a desk call asks of the main loop: nothing more, the layout changed, a rectangle shown (with the drawn call
// answered after it), or the screens back to the mirror.
enum Desked { Done, Relaid, Show((usize, usize, usize, usize), Option<wire::Call>), Unshow }

// The desk's calls (1.7, 177-KRN-0274): the layout to anyone, places from a client with no badge, names from a driver
// for its own screen, and the lease of a desk from the task in front alone (MC-3.11).
#[allow(clippy::too_many_arguments)]
fn desk_request(info: &BootInfo, turn: u8, request: Request, call: wire::Call, badge: u16, sender: u64, front: u64, layout: &mut Desk, names: &mut [Option<Name>; DRIVER_SCREENS],
                screens: &[Option<Second>; DRIVER_SCREENS], lent: &mut Option<Lent>, lines: &mut Budget) -> Desked {
    let (mut list, n) = offered(info, screens, names);
    (list[0].width, list[0].height) = panel_turn::size(turn, info.width, info.height);
    let mut laid = [Laid::default(); SCREENS];
    let (count, width, height) = layout.lay(&list[..n], &mut laid);
    match request {
        Request::Screens => {
            let mut answer = display::Desk { width: width.min(u16::MAX as usize) as u16, height: height.min(u16::MAX as usize) as u16, generation: layout.generation, ..Default::default() };
            for l in &laid[..count] {
                let text = mind::idl::codec::Text::new(l.name.as_str()).unwrap_or_default();
                answer.screens.push(display::Screen { name: text, width: l.width as u16, height: l.height as u16, x: l.x as u16, y: l.y as u16, first: l.id == 0 });
            }
            let _ = display::reply_screens(call, &answer);
            Desked::Done
        }
        Request::Place { name, side, other, align } => {
            let side = match side { Side::RightOf => desk::Side::RightOf, Side::LeftOf => desk::Side::LeftOf, Side::Below => desk::Side::Below, Side::Above => desk::Side::Above };
            let align = if align == Align::End { desk::Align::End } else { desk::Align::Start };
            let answer = match (Name::new(name.as_str()), Name::new(other.as_str())) {
                _ if badge != 0 => Err(DeskError::Denied),
                (Some(a), Some(b)) if a != b => { let was = layout.generation; if layout.place(a, side, b, align) { Ok(was != layout.generation) } else { Err(DeskError::NoMemory) } }
                _ => Err(DeskError::BadName),
            };
            tell(lines, format_args!("[COMPOSITOR] PLACE {} {:?} {} {:?} (PID {}): {:?}", name.as_str(), side, other.as_str(), align, sender, answer));
            let _ = display::reply_place(call, answer.map(|_| ()));
            if answer == Ok(true) { Desked::Relaid } else { Desked::Done }
        }
        Request::NameScreen { name } => {
            let answer = match (screen_of(badge), Name::new(name.as_str())) {
                (None, _) => Err(DeskError::Denied),
                (Some(which), _) if screens[which].is_none() => Err(DeskError::NoScreen),
                (Some(which), Some(named)) if !laid[..count].iter().any(|l| l.name == named && l.id != which + 1) => Ok((which, named)),
                _ => Err(DeskError::BadName),
            };
            tell(lines, format_args!("[COMPOSITOR] SCREEN NAMED {} (PID {}, BADGE {}): {:?}", name.as_str(), sender, badge, answer.map(|_| ())));
            let _ = display::reply_name_screen(call, answer.map(|_| ()));
            match answer { Ok((which, named)) if names[which] != Some(named) => { names[which] = Some(named); layout.changed(); Desked::Relaid } _ => Desked::Done }
        }
        Request::DeskSurface { generation, pixels } => {
            let answer = if sender != front { Err(DeskError::Denied) } else if generation != layout.generation { Err(DeskError::Stale) } else {
                match Mapping::new(pixels) {
                    Err(_) => Err(DeskError::NoMemory),
                    Ok(map) if map.len() / 4 < width * height => Err(DeskError::BadScreen),
                    Ok(map) => Ok(map),
                }
            };
            let _ = mind::ipc::drop_cap(pixels); // the mapping keeps the memory
            tell(lines, format_args!("[COMPOSITOR] DESK {}X{}, GENERATION {}, LENT BY PID {}: {:?}", width, height, generation, sender, answer.as_ref().map(|_| ())));
            match answer {
                Ok(map) => {
                    *lent = Some(Lent { turn, map: Some(map), pid: sender, generation, laid, count, width, height });
                    let _ = display::reply_desk_surface(call, Ok(()));
                    Desked::Show((0, 0, width, height), None)
                }
                Err(error) => { let _ = display::reply_desk_surface(call, Err(error)); Desked::Done }
            }
        }
        Request::DeskDrawn { x, y, width: w, height: h } => match lent.as_ref().filter(|l| l.pid == sender) {
            None => { let _ = display::reply_desk_drawn(call, Err(DeskError::NoScreen)); Desked::Done }
            Some(l) if l.map.is_none() => { let _ = display::reply_desk_drawn(call, Err(DeskError::Stale)); Desked::Done }
            Some(l) if !l.shows(front) => { let _ = display::reply_desk_drawn(call, Ok(())); Desked::Done }
            Some(_) => Desked::Show((x as usize, y as usize, w as usize, h as usize), Some(call)),
        },
        Request::DeskGone => {
            let mine = lent.as_ref().is_some_and(|l| l.pid == sender);
            let shown = mine && lent.as_ref().is_some_and(|l| l.shows(front));
            if mine { drop(lent.take()); tell(lines, format_args!("[COMPOSITOR] DESK OF PID {} LET GO", sender)); }
            let _ = display::reply_desk_gone(call, Ok(()));
            if shown { Desked::Unshow } else { Desked::Done }
        }
        _ => Desked::Done,
    }
}

// The rows that changed on the first screen, `spans`, from the shadow to the framebuffer, or to every flipped buffer's
// damage while a driver flips (1.6). Returns the pixels written.
fn first_out(info: &BootInfo, flip: &mut Option<Flip>, gop: *mut u32, shadow: *const u32, spans: *const [u32; 2]) -> usize {
    if let Some(f) = flip.as_mut() { let table = f.table(); f.book.add(table, |y| unsafe { core::ptr::read(spans.add(y)) }); return 0; }
    let (native, mut written) = (info.pixel_format == PIXEL_BGR, 0);
    for y in 0..info.height {
        let ([first, last], row) = (unsafe { core::ptr::read(spans.add(y)) }, y * info.stride);
        for i in row + first as usize..row + last as usize + 1 {
            let pixel = unsafe { core::ptr::read(shadow.add(i)) };
            let device = if native { pixel } else { pixel_to_device(pixel, info.pixel_format, info.pixel_masks) };
            unsafe { core::ptr::write_volatile(gop.add(i), device); }
            written += 1;
        }
    }
    written
}

// A rectangle of the lent desk on each screen it covers, 1:1 (1.7): the first screen's part through the shadow, as a
// task's frame is, the driver screens' straight to their pixels.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn show_desk(info: &BootInfo, l: &Lent, rect: (usize, usize, usize, usize), screens: &[Option<Second>; DRIVER_SCREENS], flip: &mut Option<Flip>, gop: *mut u32, shadow: *mut u32, spans: *mut [u32; 2], valid: bool) {
    let pixels = l.pixels();
    for laid in &l.laid[..l.count] {
        if laid.id == 0 {
            for y in 0..info.height { unsafe { core::ptr::write(spans.add(y), [info.width as u32, 0]); } }
            let put = |c: usize, r: usize, p| {
                let at = r * info.stride + c;
                if !valid || unsafe { core::ptr::read(shadow.add(at)) } != p {
                    unsafe { core::ptr::write(shadow.add(at), p); let s = &mut *spans.add(r); *s = [s[0].min(c as u32), s[1].max(c as u32)]; }
                }
            };
            if l.turn == 0 {
                desk::show(pixels, l.width, laid, rect, put);
            } else {
                desk::show(pixels, l.width, laid, rect, |x, y, pixel| {
                    let (c, r) = panel_turn::scan(l.turn, info.width, info.height, x, y);
                    put(c, r, pixel);
                });
            }
            first_out(info, flip, gop, shadow, spans);
        } else if let Some(s) = screens[laid.id - 1].as_ref() {
            desk::show(pixels, l.width, laid, rect, |c, r, p| s.put_at(c, r, p));
        }
    }
}

// A mark on each driver screen: over its part of a desk shown, the desk's pixels under it when unlit; else over the
// first screen's picture on it, as before.
fn mark_seconds<I: Iterator<Item = (usize, usize, u32)>>(info: &BootInfo, screens: &[Option<Second>; DRIVER_SCREENS], shown: Option<&Lent>, shadow: *const u32, valid: bool, lit: bool, shape: impl Fn(usize, usize) -> I) {
    for (which, s) in screens.iter().enumerate().filter_map(|(w, s)| s.as_ref().map(|s| (w, s))) {
        match shown.and_then(|l| l.part(which + 1).map(|p| (l, p))) {
            Some((l, p)) => {
                let pixels = l.pixels();
                for (x, y, color) in shape(p.width, p.height) { s.put_at(x, y, if lit { color } else { pixels[(p.y + y) * l.width + p.x + x] }); }
            }
            None => s.mark(info, shadow, valid, lit, shape(s.shape.size.0, s.shape.size.1)),
        }
    }
}

// The layout's generation moved (an offer, a screen gone, a name, a place): a desk lent for the old one is stale, unmapped, and the
// screens mirror the first again until its lender lends one of the new generation.
#[allow(clippy::too_many_arguments)]
fn relaid(info: &BootInfo, layout: &Desk, lent: &mut Option<Lent>, front: u64, screens: &[Option<Second>; DRIVER_SCREENS], shadow: *const u32, valid: bool, refresh: &mut bool, lines: &mut Budget) {
    let Some(l) = lent.as_mut().filter(|l| l.map.is_some() && l.generation != layout.generation) else { return };
    let shown = l.shows(front);
    drop(l.map.take());
    tell(lines, format_args!("[COMPOSITOR] DESK OF PID {} STALE: GENERATION {} NOW {}", l.pid, l.generation, layout.generation));
    if shown { for s2 in screens.iter().flatten() { s2.redraw(info, shadow, valid); } *refresh = true; }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let pixels = info.stride * info.height;
    // Mapping errors no longer turn into writes to address usize::MAX.
    let Ok(gop) = Mapping::new(SLOT_MEM) else { mind::println!("[COMPOSITOR] NO FRAMEBUFFER MAPPING"); return };
    let Some(shadow_pages) = Pages::new(pixels * 4) else { mind::println!("[COMPOSITOR] NO MEMORY FOR SHADOW"); return };
    let Some(mut spans) = Pages::new(info.height * 8) else { mind::println!("[COMPOSITOR] NO MEMORY FOR SHADOW"); return };
    let (gop, shadow) = (gop.as_ptr::<u32>(), shadow_pages.address() as *mut u32);
    let spans = spans.as_mut_slice().as_mut_ptr() as *mut [u32; 2]; // each row's changed columns, first and last
    let mut source: Option<Mapping> = None;
    let mut orientation = panel_turn::State::default();
    let mut gravity = panel_turn::Gravity::default();
    let mut panel_lit = true;
    #[cfg(feature = "panel-test")]
    let mut test_dark = None;
    let insets = panel_turn::Insets::board(mind::process::args_str(), (info.width, info.height));
    let mut turn_lines = Budget::new();
    let mut samples = [0u8; 4];
    let mut valid = false;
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
    // The desk (1.7, 177-KRN-0274): the places, the driver screens' names, a desk lent, and the first screen to be copied
    // again from the task in front once a desk stops showing.
    let (mut layout, mut names, mut lent, mut desk_lines, mut refresh) = (Desk::default(), [None::<Name>; DRIVER_SCREENS], None::<Lent>, Budget::new(), false);
    // The region init lends for a flipping driver's buffers (1.6, 100004-KRN-0323), and the flip once it offers them.
    let region = if mind::dev::cap_info(SLOT_FLIP).0 == CAP_KIND_DMA { Mapping::new(SLOT_FLIP).ok() } else { None };
    let mut flip: Option<Flip> = None;
    let (marks_box, mut lits_were, mut flip_lines) = (corner(info), Lits::default(), Budget::new());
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
            let showed = lent.as_ref().is_some_and(|l| l.shows(front));
            front = owner; minute.fronts += 1;
            gravity.clear();
            if front == 0 { say(&mut front_lines, format_args!("[COMPOSITOR] NO SCREEN IN FRONT")); }
            else { say(&mut front_lines, format_args!("[COMPOSITOR] SCREEN OF PID {} IN FRONT", front)); }
            // The lender of a desk in front again: every screen its part; gone from front: the mirror, the first copied again.
            match (showed, lent.as_ref().filter(|l| l.shows(front))) {
                (false, Some(l)) => { show_desk(info, l, (0, 0, l.width, l.height), &screens, &mut flip, gop, shadow, spans, valid); valid = true; }
                (true, None) => { for s2 in screens.iter().flatten() { s2.redraw(info, shadow, valid); } refresh = true; }
                _ => {}
            }
        }
        // Released after any dirty copy: a task that waited after a busy answer is held even when FORCE_MS's pull finds it.
        let mut held = frame == Frame::Dirty;
        if frame == Frame::NewSource {
            drop(source.take()); // unmap the old mapping first (shared memory quota)
            source = Mapping::new(SOURCE_SLOT).ok();
            let _ = mind::ipc::drop_cap(SOURCE_SLOT); // the capability is no longer needed: the mapping keeps the memory
        }
        // While a lent desk shows, the first screen is its part: the task's own screen is not copied (1.7).
        let copy = !lent.as_ref().is_some_and(|l| l.shows(front)) && (matches!(frame, Frame::Dirty | Frame::NewSource) || core::mem::take(&mut refresh));
        if let (Some(screen), true) = (source.as_ref(), copy) {
            let screen = screen.as_ptr::<u32>();
            let (start, mut written) = (mind::time::monotonic_ns(), 0usize);
            // The visible width of each row only: the stride may be far wider (4096 for 2880 on the MacBook Pro). Pixels
            // are compared a u64 at a time (000-KRN-0381), not by a slice comparison, a byte-wise memcmp here (000-KRN-0081).
            // While the task is held its changes go to the shadow only; the framebuffer, far slower to write, is
            // written after the release, so the hold never ends mid-copy (000-KRN-0186).
            for y in 0..info.height {
                let row = y * info.stride;
                let span = unsafe { compare::copy_row(screen.add(row), shadow.add(row), info.width, valid) };
                unsafe { core::ptr::write(spans.add(y), span); }
            }
            let held_ms = if held { (mind::time::monotonic_ns() - start) / 1_000_000 } else { 0 };
            if core::mem::take(&mut held) { let _ = compositor_release(SOURCE_SLOT); }
            // Flipping: what changed goes to every buffer's damage, drawn when the driver asks for a frame (1.6).
            written += first_out(info, &mut flip, gop, shadow, spans);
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
        if let Some(at) = captured {
            let capturing = mind::time::uptime_ms() - at < DOT_MS;
            if flip.is_none() { mark(info, gop, shadow, valid, capturing, dot(info.width, info.height)); }
            mark_seconds(info, &screens, lent.as_ref().filter(|l| l.shows(front)), shadow, valid, capturing, dot);
            if !capturing { captured = None; }
        }
        if let Some(at) = filmed {
            let streaming = mind::time::uptime_ms() - at < DOT_MS;
            if flip.is_none() { mark(info, gop, shadow, valid, streaming, camera(info.width, info.height)); }
            mark_seconds(info, &screens, lent.as_ref().filter(|l| l.shows(front)), shadow, valid, streaming, camera);
            if !streaming { filmed = None; }
        }
        for (slot, which) in [Remote::Link, Remote::Effector].into_iter().enumerate() {
            if let Some((at, state)) = remotes[slot] {
                let shown = mind::time::uptime_ms() - at < REMOTE_MS;
                if flip.is_none() { mark(info, gop, shadow, valid, shown, remote(which, state, info.width, info.height)); }
                mark_seconds(info, &screens, lent.as_ref().filter(|l| l.shows(front)), shadow, valid, shown, |w, h| remote(which, state, w, h));
                if !shown { remotes[slot] = None; tell(&mut remote_lines, format_args!("[COMPOSITOR] REMOTE MARK {:?}: OFF", which)); }
            }
        }
        // Flipping (1.6): the marks' corner put back in each buffer when a mark comes, changes or goes, not every pass
        // while one shows (100004-KRN-0380: 56 flips a second for 2 frames on the H5); `present` draws the lit marks over
        // every buffer it hands over. The driver's end gives the framebuffer back; a waiting driver gets the next frame.
        let lits = Lits { dot: captured.is_some(), camera: filmed.is_some(), remotes: [remotes[0].map(|(_, s)| s), remotes[1].map(|(_, s)| s)] };
        if let Some(f) = flip.as_mut() { if lits != lits_were { let table = f.table(); f.book.add_box(table, marks_box); } }
        lits_were = lits;
        if flip.as_ref().is_some_and(|f| !mind::process::alive(f.pid)) { unflip(info, &mut flip, gop, shadow, valid, lits, "THE DRIVER ENDED", &mut flip_lines); }
        if lent.as_ref().is_some_and(|l| !mind::process::alive(l.pid)) {
            let l = lent.take().unwrap_or_else(|| unreachable!());
            tell(&mut desk_lines, format_args!("[COMPOSITOR] DESK OF PID {} LET GO: THE LENDER ENDED", l.pid));
            if l.shows(front) { drop(l); for s2 in screens.iter().flatten() { s2.redraw(info, shadow, valid); } refresh = true; }
        }
        let region_at = region.as_ref().map_or(core::ptr::null_mut(), |r| r.as_ptr::<u32>());
        if let Some(f) = flip.as_mut() { present(info, f, gop, region_at, shadow, valid, lits); }
        let capture = |bytes| desk::capture(lent.as_ref().is_some_and(|l| l.shows(front)), valid.then(|| shadow_pages.as_slice()),
                                            || source.as_ref().map(Mapping::as_slice), bytes);
        // Wait for the next frame, answering requests meanwhile (without a service endpoint: just wait).
        match Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, if frame == Frame::Busy { 1 } else { FRAME_MS }) {
            Ok(request) if matches!(request.data[0] & 255, 1..=58) => {
                wire::discard(&request, RECEIVED_CAP);
                let old = match request.data[0] & 255 { 1..=16 => "1.7", 17..=36 => "1.8", _ => "1.9" };
                tell(&mut turn_lines, format_args!("[COMPOSITOR] DISPLAY {} REFUSED, REBUILD WITH 1.10", old));
                if request.is_call { let _ = wire::reject(wire::Reject::Version); }
            }
            Ok(request) => match display::decode(&request, RECEIVED_CAP) {
                Ok((decoded, _)) if (request.badge == mind::display::BADGE_ORIENTATION && !matches!(decoded, Request::Sensed { .. } | Request::Measured { .. }))
                    || (request.badge == mind::display::BADGE_BACKLIGHT && !matches!(decoded, Request::Backlight { .. }))
                    || (request.badge == mind::display::BADGE_TOUCH && decoded != Request::Orientation) => {
                    wire::discard(&request, RECEIVED_CAP);
                    let _ = wire::reject(wire::Reject::Invalid);
                }
                Ok((Request::Measured { x, y, z, at_ms }, call)) => {
                    let result = if request.badge != mind::display::BADGE_ORIENTATION { Err(Error::Denied) }
                        else if !panel_lit { Ok(false) }
                        else { gravity.publish([x, y, z], at_ms, mind::time::uptime_ms() as u64).ok_or(Error::BadScreen) };
                    let _ = display::reply_measured(call, result);
                }
                Ok((Request::Gravity, call)) => {
                    let result = if request.badge != 0 || request.sender != front || !lent.as_ref().is_some_and(|l| l.shows(front)) {
                        Err(Error::Denied)
                    } else if !panel_lit {
                        Err(Error::NoScreen)
                    } else {
                        gravity.read(mind::time::uptime_ms() as u64).map(|([x, y, z], age_ms)| display::Acceleration {
                            x, y, z, age_ms, turn: display::Orientation::from_code(orientation.turn as usize).unwrap_or_default(),
                        }).ok_or(Error::NoScreen)
                    };
                    let _ = display::reply_gravity(call, result.as_ref().map_err(|e| *e));
                }
                Ok((Request::Orientation, call)) => {
                    let _ = display::reply_orientation(call, display::Orientation::from_code(orientation.turn as usize).unwrap_or_default());
                }
                Ok((Request::SafeArea, call)) => {
                    let [top, right, bottom, left, radius] = insets.turned(orientation.turn);
                    let _ = display::reply_safe_area(call, &display::SafeArea { top, right, bottom, left, radius });
                }
                Ok((Request::PanelLit, call)) => {
                    // Only the QEMU fixture pulses the panel, with no extra IPC or control in production.
                    #[cfg(feature = "panel-test")]
                    let panel_lit = {
                        let now = mind::time::uptime_ms();
                        let start = *test_dark.get_or_insert(now + 3500);
                        panel_lit && !(start..start + 61000).contains(&now)
                    };
                    let _ = display::reply_panel_lit(call, panel_lit);
                }
                Ok((Request::Backlight { lit }, call)) => {
                    let answer = if request.badge == mind::display::BADGE_BACKLIGHT {
                        if panel_lit != lit { mind::println!("[COMPOSITOR] BACKLIGHT {}", if lit { "ON" } else { "OFF" }); }
                        if panel_lit != lit { gravity.clear(); }
                        panel_lit = lit;
                        Ok(())
                    } else { Err(Error::Denied) };
                    let _ = display::reply_backlight(call, answer);
                }
                Ok((decoded @ (Request::Sensed { .. } | Request::SetOrientation { .. }), call)) => {
                    let (turn, lock, allowed) = match decoded {
                        Request::Sensed { turn } => (turn, None, request.badge == mind::display::BADGE_ORIENTATION),
                        Request::SetOrientation { turn, locked } => (turn, Some(locked), request.badge == 0),
                        _ => unreachable!(),
                    };
                    let answer = if !allowed { Err(Error::Denied) } else {
                        if orientation.set(turn as u8, lock) {
                            layout.changed();
                            relaid(info, &layout, &mut lent, front, &screens, shadow, valid, &mut refresh, &mut desk_lines);
                            let (w, h) = panel_turn::size(orientation.turn, info.width, info.height);
                            tell(&mut turn_lines, format_args!("[COMPOSITOR] TURN {:?} {}X{} GENERATION {}", turn, w, h, layout.generation));
                        }
                        Ok(())
                    };
                    let _ = if lock.is_none() { display::reply_sensed(call, answer) } else { display::reply_set_orientation(call, answer) };
                }
                Ok((decoded @ (Request::OfferBuffers { .. } | Request::NextFrame { .. }), call)) =>
                    flip_request(info, decoded, call, request.badge, request.sender, &mut flip, region.as_ref(), gop, shadow, valid, lits, &mut flip_lines),
                Ok((Request::ScreenGone, call)) if request.badge == BADGE_FLIP => {
                    unflip(info, &mut flip, gop, shadow, valid, lits, "SCREEN GONE", &mut flip_lines);
                    let _ = display::reply_screen_gone(call, Ok(()));
                }
                Ok((decoded @ (Request::OfferScreen { .. } | Request::ScreenGone), call)) => {
                    if second_screen(info, decoded, call, request.badge, request.sender, &mut screens, &mut names, fit, shadow, valid, &mut second_lines) {
                        layout.changed();
                        relaid(info, &layout, &mut lent, front, &screens, shadow, valid, &mut refresh, &mut desk_lines);
                    }
                }
                Ok((decoded @ (Request::Screens | Request::Place { .. } | Request::NameScreen { .. } | Request::DeskSurface { .. } | Request::DeskDrawn { .. } | Request::DeskGone), call)) =>
                    match desk_request(info, orientation.turn, decoded, call, request.badge, request.sender, front, &mut layout, &mut names, &screens, &mut lent, &mut desk_lines) {
                        Desked::Done => {}
                        Desked::Relaid => relaid(info, &layout, &mut lent, front, &screens, shadow, valid, &mut refresh, &mut desk_lines),
                        Desked::Show(rect, drawn) => {
                            if let Some(l) = lent.as_ref() {
                                let sample = &mut samples[l.turn as usize];
                                let start = if *sample < 2 { mind::time::monotonic_ns() } else { 0 };
                                show_desk(info, l, rect, &screens, &mut flip, gop, shadow, spans, valid);
                                valid = true;
                                if start != 0 {
                                    *sample += 1;
                                    mind::println!("[COMPOSITOR] DESK TURN {} {}X{} IN {} US", l.turn, rect.2, rect.3, (mind::time::monotonic_ns() - start) / 1000);
                                }
                            }
                            if let Some(call) = drawn { let _ = display::reply_desk_drawn(call, Ok(())); }
                        }
                        Desked::Unshow => { for s2 in screens.iter().flatten() { s2.redraw(info, shadow, valid); } refresh = true; }
                    },
                Ok((decoded @ (Request::MirrorFit { .. } | Request::Mirror), call)) =>
                    mirror(info, decoded, call, request.badge, request.sender, &mut screens, &mut fit, shadow, valid, &mut second_lines),
                Ok((decoded, call)) => match serve(info, capture, decoded, call, request.badge, request.sender, &mut remote_lines) {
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
