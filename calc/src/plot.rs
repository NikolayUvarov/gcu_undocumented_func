//! Charts drawn in pixels (259-APP-0300): shapes with smooth edges, the font of 8 × 16, the scales and the marks.
//!
//! It draws into memory, whole, for a white ground; a window or a screen shows what was drawn.
use crate::chart::{labels, Bounds, Chart, Data, Kind, Line, Scale, Stack};
use crate::font16;
use crate::maths;
use crate::value::general;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const GROUND: u32 = 0xFF_FF_FF;
const INK: u32 = 0x19_19_19;
const DIM: u32 = 0x66_66_66;
const AXIS: u32 = 0x9A_9A_9A;
const GRID: u32 = 0xE4_E4_E4;
/// The thickest a bar is, how round its end is, and what is left between two.
const THICKEST: f32 = 44.0;
const ROUND: f32 = 4.0;
const GAP: f32 = 2.0;

type Point = (f32, f32);
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Frame { x: f32, y: f32, right: f32, bottom: f32 }
impl Frame {
    fn new(x: f32, y: f32, right: f32, bottom: f32) -> Self { Self { x, y, right, bottom } }
    fn width(&self) -> f32 { self.right - self.x }
    fn height(&self) -> f32 { self.bottom - self.y }
    fn has(&self, (x, y): Point) -> bool { x >= self.x && x < self.right && y >= self.y && y < self.bottom }
}

fn low(a: f32) -> f32 { maths::floor(a as f64) as f32 }
fn high(a: f32) -> f32 { maths::ceil(a as f64) as f32 }
fn near(a: f32) -> f32 { maths::round(a as f64) as f32 }
fn root(a: f32) -> f32 { maths::sqrt(a as f64) as f32 }

pub struct Canvas<'a> { pixels: &'a mut [u32], stride: usize, width: usize, height: usize, /** How much of each pixel the shape being drawn covers, as steps from the one before it in its row. */ cover: Vec<f32>, /** Pixels of a font's pixel. */ scale: usize }

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u32], width: usize, height: usize, stride: usize) -> Self {
        let height = height.min(pixels.len() / stride.max(1));
        let width = width.min(stride);
        Self { pixels, stride, width, height, cover: vec![0.0; (width + 2) * height], scale: if width >= 1500 && height >= 900 { 2 } else { 1 } }
    }
    fn blend(&mut self, x: usize, y: usize, colour: u32, share: f32) {
        let Some(pixel) = self.pixels.get_mut(y * self.stride + x) else { return };
        if share >= 0.998 { *pixel = colour; return; }
        let share = (share * 256.0) as u32;
        let mix = |shift: u32| ((*pixel >> shift & 0xFF) * (256 - share) + (colour >> shift & 0xFF) * share) >> 8;
        *pixel = mix(16) << 16 | mix(8) << 8 | mix(0);
    }
    /// Whole pixels.
    fn fill(&mut self, area: Frame, colour: u32) {
        let (left, right) = (area.x.max(0.0) as usize, (area.right.max(0.0) as usize).min(self.width));
        for y in area.y.max(0.0) as usize..(area.bottom.max(0.0) as usize).min(self.height) { if left < right { self.pixels[y * self.stride + left..y * self.stride + right].fill(colour); } }
    }
    fn whole(&self) -> Frame { Frame::new(0.0, 0.0, self.width as f32, self.height as f32) }

    /// Fills the shapes as one, what of them is within `clip`: where two of them overlap it is as in one.
    fn shapes<'b>(&mut self, shapes: impl Iterator<Item = &'b [Point]>, clip: Frame, colour: u32) {
        let whole = self.whole();
        let clip = Frame::new(clip.x.max(0.0), clip.y.max(0.0), clip.right.min(whole.right), clip.bottom.min(whole.bottom));
        if clip.width() <= 0.0 || clip.height() <= 0.0 { return; }
        let mut seen = Frame::new(whole.right, whole.bottom, 0.0, 0.0);
        for shape in shapes {
            let shape = clipped(shape, clip);
            // All go round the same way, so that they add up.
            let area: f32 = (0..shape.len()).map(|at| { let (a, b) = (shape[at], shape[(at + 1) % shape.len()]); a.0 * b.1 - b.0 * a.1 }).sum();
            for at in 0..shape.len() {
                let (a, b) = (shape[at], shape[(at + 1) % shape.len()]);
                if area >= 0.0 { self.edge(a, b); } else { self.edge(b, a); }
                seen = Frame::new(seen.x.min(a.0), seen.y.min(a.1), seen.right.max(a.0), seen.bottom.max(a.1));
            }
        }
        if seen.right < seen.x { return; }
        let row = self.width + 2;
        let (left, right) = (seen.x as usize, (high(seen.right) as usize + 2).min(row));
        for y in seen.y as usize..(high(seen.bottom) as usize).min(self.height) {
            let mut sum = 0.0;
            for x in left..right {
                sum += core::mem::take(&mut self.cover[y * row + x]);
                let share = if sum < 0.0 { -sum } else { sum };
                if share > 0.004 && x < self.width { self.blend(x, y, colour, share); }
            }
        }
    }
    // Adds what is to the right of a line, pixel by pixel; the ends are within the canvas.
    fn edge(&mut self, a: Point, b: Point) {
        if a.1 == b.1 { return; }
        let (way, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (b.0 - a.0) / (b.1 - a.1);
        let mut x = a.0;
        let end = self.width as f32;
        for y in a.1 as usize..(high(b.1) as usize).min(self.height) {
            let part = (y as f32 + 1.0).min(b.1) - (y as f32).max(a.1);
            let next = (x + slope * part).clamp(0.0, end);
            let step = part * way;
            let (from, to) = if x < next { (x, next) } else { (next, x) };
            let row = &mut self.cover[y * (self.width + 2)..][..self.width + 2];
            let (first, last) = (from as usize, high(to) as usize);
            if last <= first + 1 {
                let middle = 0.5 * (from + to) - first as f32;
                row[first] += step - step * middle;
                row[first + 1] += step * middle;
            } else {
                // The share of each pixel the line goes through.
                let by = 1.0 / (to - from);
                let mut done = 0.0;
                for at in first..last {
                    let (start, stop) = (from.max(at as f32) - at as f32, to.min(at as f32 + 1.0) - at as f32);
                    // Up to here the line came down so far; within the pixel it goes on.
                    let before = (from.max(at as f32) - from) * by;
                    let within = (stop - start) * by;
                    let share = before * 1.0 + within * (1.0 - 0.5 * (start + stop));
                    row[at] += step * (share - done);
                    done = share;
                }
                row[last] += step * (1.0 - done);
            }
            x = next;
        }
    }
    fn shape(&mut self, shape: &[Point], clip: Frame, colour: u32) { self.shapes([shape].into_iter(), clip, colour); }
    fn disc(&mut self, at: Point, radius: f32, clip: Frame, colour: u32) { self.shape(&disc(at, radius), clip, colour); }

    /// A line of a width through the points, round where it turns.
    fn line(&mut self, points: &[Point], width: f32, clip: Frame, colour: u32) {
        let half = width / 2.0;
        let quads: Vec<[Point; 4]> = points.windows(2).filter_map(|two| {
            let ((x, y), (to_x, to_y)) = (two[0], two[1]);
            let length = root((to_x - x) * (to_x - x) + (to_y - y) * (to_y - y));
            if length < 0.01 { return None; }
            let (across, along) = (half * (to_y - y) / length, half * (to_x - x) / length);
            Some([(x + across, y - along), (to_x + across, to_y - along), (to_x - across, to_y + along), (x - across, y + along)])
        }).collect();
        let joints: Vec<Vec<Point>> = points.iter().map(|at| disc(*at, half)).collect();
        self.shapes(quads.iter().map(|quad| &quad[..]).chain(joints.iter().map(|joint| &joint[..])), clip, colour);
    }

    fn letter(&self) -> (f32, f32) { (8.0 * self.scale as f32, 16.0 * self.scale as f32) }
    fn wide(&self, text: &str) -> f32 { text.chars().count() as f32 * self.letter().0 }
    /// A line of text from its upper left corner; `up`: it goes up from its lower left corner, turned.
    fn text(&mut self, at: Point, text: &str, colour: u32, up: bool) {
        let (mut x, mut y) = (near(at.0) as i64, near(at.1) as i64);
        let scale = self.scale as i64;
        for letter in text.chars() {
            for (row, bits) in font16::glyph(letter).iter().enumerate() {
                for column in (0..8).filter(|column| bits & (0x80 >> column) != 0) {
                    let (across, down) = if up { (row as i64, -1 - column as i64) } else { (column as i64, row as i64) };
                    for by in 0..scale * scale {
                        let (px, py) = (x + across * scale + by % scale, y + down * scale + by / scale);
                        if px >= 0 && py >= 0 && (px as usize) < self.width && (py as usize) < self.height { self.pixels[py as usize * self.stride + px as usize] = colour; }
                    }
                }
            }
            if up { y -= 8 * scale; } else { x += 8 * scale; }
        }
    }
}

// The part of a shape within a box, side by side of it.
fn clipped(shape: &[Point], clip: Frame) -> Vec<Point> {
    let mut points = Vec::from(shape);
    if points.iter().all(|&(x, y)| x >= clip.x && x <= clip.right && y >= clip.y && y <= clip.bottom) { return points; }
    for side in 0..4 {
        let inside = |(x, y): Point| match side { 0 => x - clip.x, 1 => clip.right - x, 2 => y - clip.y, _ => clip.bottom - y };
        let mut kept = Vec::with_capacity(points.len() + 2);
        for at in 0..points.len() {
            let (a, b) = (points[at], points[(at + 1) % points.len()]);
            let (from, to) = (inside(a), inside(b));
            if from >= 0.0 { kept.push(a); }
            if (from >= 0.0) != (to >= 0.0) { let part = from / (from - to); let (x, y) = (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part); kept.push((x.clamp(clip.x, clip.right), y.clamp(clip.y, clip.bottom))); }
        }
        points = kept;
    }
    points
}

fn turn(part: f64) -> Point { let angle = part * core::f64::consts::TAU; (maths::sin(angle) as f32, -maths::cos(angle) as f32) }
fn disc((x, y): Point, radius: f32) -> Vec<Point> {
    let sides = (6.0 + radius * 2.0).min(64.0) as usize;
    (0..sides).map(|at| { let (across, down) = turn(at as f64 / sides as f64); (x + across * radius, y + down * radius) }).collect()
}
fn cut(text: &str, letters: usize) -> String { if text.chars().count() <= letters { String::from(text) } else { text.chars().take(letters.saturating_sub(1)).chain(['…']).collect() } }
/// White or black, whichever is read better on a colour.
fn on(colour: u32) -> u32 { let part = |shift: u32| colour >> shift & 0xFF; if part(16) * 299 + part(8) * 587 + part(0) * 114 > 150_000 { INK } else { GROUND } }

// What the pointer is at: the place's name, and what it says of each series.
struct Tip { title: String, rows: Vec<(u32, String, String)> }

/// Draws a chart over the whole canvas. With the pointer over a value it says what it is.
pub fn draw(canvas: &mut Canvas, chart: &Chart, data: &Data, pointer: Option<(usize, usize)>) {
    let whole = canvas.whole();
    canvas.fill(whole, GROUND);
    let (cw, ch) = canvas.letter();
    let pad = near(cw * 1.5);
    let mut area = Frame::new(pad, pad, whole.right - pad, whole.bottom - pad);
    if !data.title(chart).is_empty() && area.height() > ch * 4.0 {
        let title = cut(data.title(chart), (area.width() / cw) as usize);
        let x = near((whole.right - canvas.wide(&title)) / 2.0);
        // Twice, a pixel apart: the font has no bold letters.
        canvas.text((x, area.y), &title, INK, false);
        canvas.text((x + 1.0, area.y), &title, INK, false);
        area.y += near(ch * 1.6);
    }
    if data.more > 0 { let text = format!("and {} more", data.more); let at = (area.right - canvas.wide(&text), area.bottom - ch); canvas.text(at, &text, DIM, false); area.bottom -= ch * 1.3; }
    let pointer = pointer.map(|(x, y)| (x as f32 + 0.5, y as f32 + 0.5));
    if area.width() < 60.0 || area.height() < 40.0 { return; }
    if !data.has_numbers() {
        let text = "The chart's cells have no numbers";
        let at = ((whole.right - canvas.wide(text)) / 2.0, (area.y + area.bottom - ch) / 2.0);
        canvas.text(at, text, DIM, false);
        return;
    }
    let tip = if chart.kind == Kind::Pie { pie(canvas, area, data, pointer) } else { plot(canvas, area, chart, data, pointer) };
    if let (Some(tip), Some(at)) = (tip, pointer) { tell(canvas, &tip, at); }
}

// The names of the series with their colours, on up to three lines; gives how high they are.
fn legend(canvas: &mut Canvas, area: Frame, chart: &Chart, data: &Data) -> f32 {
    let (cw, ch) = canvas.letter();
    let (sign, line) = (cw * 1.5, near(ch * 1.25));
    let names: Vec<(String, f32)> = data.lines.iter().map(|line| { let name = cut(&line.name, 28); let wide = canvas.wide(&name); (name, sign + cw * 0.75 + wide + cw * 2.0) }).collect();
    let mut rows: Vec<(usize, usize, f32)> = Vec::new();
    for (at, (_, wide)) in names.iter().enumerate() {
        match rows.last_mut() { Some(row) if row.2 + wide <= area.width() + cw * 2.0 => { row.1 = at + 1; row.2 += wide; } _ => rows.push((at, at + 1, *wide)) }
    }
    let most = ((area.height() / line / 4.0) as usize).clamp(1, 3);
    let left_out = rows.get(most).map_or(0, |row| names.len() - row.0);
    rows.truncate(most);
    for (at, &(from, to, wide)) in rows.iter().enumerate() {
        let y = area.y + at as f32 * line;
        let mut x = near(area.x + (area.width() - wide + cw * 2.0).max(0.0) / 2.0);
        for (index, (name, wide)) in names.iter().enumerate().take(to).skip(from) {
            let (colour, middle) = (data.lines[index].colour, y + ch / 2.0);
            match chart.kind {
                Kind::Lines => canvas.fill(Frame::new(x, middle - 1.0, x + sign, middle + 2.0), colour),
                Kind::Points => canvas.disc((x + sign / 2.0, middle), 4.0, area, colour),
                _ => canvas.fill(Frame::new(x + 1.0, near(middle - sign / 2.0) + 1.0, x + sign - 1.0, near(middle + sign / 2.0) - 1.0), colour),
            }
            canvas.text((x + sign + cw * 0.75, y), name, DIM, false);
            x += near(*wide);
        }
    }
    if left_out > 0 { let text = format!("+{}", left_out); let at = (area.right - canvas.wide(&text), area.y + (rows.len() - 1) as f32 * line); canvas.fill(Frame::new(at.0 - cw, at.1, area.right, at.1 + ch), GROUND); canvas.text(at, &text, DIM, false); }
    near(rows.len() as f32 * line + ch * 0.35)
}

// The numbers along a side: as many as have room.
fn scale_across(canvas: &Canvas, wide: f32, data: &Data, across: bool, share: bool, make: impl Fn(usize) -> Scale) -> (Scale, Vec<String>) {
    let cw = canvas.letter().0;
    let mut count = ((wide / (cw * 6.0)) as usize).max(1);
    loop {
        let scale = make(count);
        let texts = labels(&scale, data, across, share);
        let longest = texts.iter().map(|text| canvas.wide(text)).fold(0.0, f32::max) + cw * 2.0;
        if count == 1 || texts.len() < 2 || longest * (texts.len() - 1) as f32 <= wide { return (scale, texts); }
        count = (count * 3 / 4).max(1);
    }
}

fn plot(canvas: &mut Canvas, mut area: Frame, chart: &Chart, data: &Data, pointer: Option<Point>) -> Option<Tip> {
    let (cw, ch) = canvas.letter();
    let (points, lying) = (chart.kind == Kind::Points, chart.kind == Kind::Bars);
    let bars = matches!(chart.kind, Kind::Columns | Kind::Bars);
    let stack = if points { Stack::Beside } else { chart.stack };
    let share = stack == Stack::Share;
    let count = data.places();
    if data.lines.len() > 1 { area.y += legend(canvas, area, chart, data); }

    // How far the values go.
    let stands: Vec<Vec<Option<(f64, f64)>>> = if points { Vec::new() } else { (0..count).map(|place| data.stand(place, stack)).collect() };
    let span = |numbers: &mut dyn Iterator<Item = f64>| numbers.filter(|number| number.is_finite()).fold((f64::INFINITY, f64::NEG_INFINITY), |(least, most), number| (least.min(number), most.max(number)));
    let (least, most) = if points { span(&mut data.lines.iter().flat_map(|line| line.values.iter().zip(&line.across).filter(|(_, x)| x.is_some()).filter_map(|(y, _)| *y))) } else { span(&mut stands.iter().flatten().flatten().map(|stand| stand.1)) };
    let zero = bars || stack != Stack::Beside;
    let bounds = if share { Bounds::default() } else { chart.bounds };

    // Titles under it and at its side; of bars that lie the values are under them.
    let (under, side) = if lying { (&chart.titles[1], &chart.titles[0]) } else { (&chart.titles[0], &chart.titles[1]) };
    if !under.is_empty() { let text = cut(under, (area.width() / cw) as usize); area.bottom -= ch; let at = ((area.x + area.right - canvas.wide(&text)) / 2.0, area.bottom); canvas.text(at, &text, DIM, false); area.bottom -= near(ch * 0.4); }
    if !side.is_empty() { let text = cut(side, (area.height() / cw) as usize); let at = (area.x, (area.y + area.bottom + canvas.wide(&text)) / 2.0); canvas.text(at, &text, DIM, true); area.x += near(ch * 1.4); }
    // Room for the numbers and names under it.
    area.bottom -= near(ch * 1.4);
    area.y += near(ch * 0.5);

    let single = data.lines.len() == 1 && bars && count <= 40 && !share;
    let names = |most: usize| -> Vec<String> { data.names.iter().map(|name| cut(name, most)).collect() };
    let texts_wide = |canvas: &Canvas, texts: &[String]| texts.iter().map(|text| canvas.wide(text)).fold(0.0, f32::max);

    // The two scales, and the box the marks are in.
    let (value, value_texts, across, across_texts, side_texts);
    if lying {
        side_texts = names(((area.width() / 3.0 / cw) as usize).max(4));
        area.x += texts_wide(canvas, &side_texts) + cw;
        if single { area.right -= (0..count).filter_map(|place| Some(canvas.wide(&data.text(data.lines[0].values[place]?, false)))).fold(0.0, f32::max) + cw * 0.5; } else { area.right -= cw * 2.0; }
        (value, value_texts) = scale_across(canvas, area.width(), data, false, share, |lines| Scale::new(least, most, zero, bounds, lines));
        (across, across_texts) = (None, Vec::new());
    } else {
        value = Scale::new(least, most, zero, bounds, ((area.height() / (ch * 2.5)) as usize).clamp(1, 9));
        value_texts = labels(&value, data, false, share);
        area.x += texts_wide(canvas, &value_texts) + cw;
        if points {
            let (from, to) = span(&mut data.lines.iter().flat_map(|line| line.across.iter().flatten().copied()));
            area.right -= cw * 2.0;
            let (scale, texts) = scale_across(canvas, area.width(), data, true, false, |lines| Scale::new(from, to, false, Bounds::default(), lines));
            (across, across_texts) = (Some(scale), texts);
        } else { (across, across_texts) = (None, Vec::new()); }
        side_texts = Vec::new();
    }
    let area = Frame::new(near(area.x), near(area.y), near(area.right), near(area.bottom));
    if area.width() < 20.0 || area.height() < 20.0 { return None; }
    let at_value = |number: f64| if lying { area.x + value.at(number) as f32 * area.width() } else { area.bottom - value.at(number) as f32 * area.height() };
    let slot = if lying { area.height() } else { area.width() } / count.max(1) as f32;
    // The middle of a place.
    let middle = |place: usize| if lying { if chart.upwards { area.bottom - (place as f32 + 0.5) * slot } else { area.y + (place as f32 + 0.5) * slot } } else { area.x + (place as f32 + 0.5) * slot };

    // Lines and what they are called.
    for (number, text) in value.lines().zip(&value_texts) {
        let at = near(at_value(number));
        if lying {
            canvas.fill(Frame::new(at, area.y, at + 1.0, area.bottom), GRID);
            canvas.text((at - canvas.wide(text) / 2.0, area.bottom + ch * 0.4), text, DIM, false);
        } else {
            canvas.fill(Frame::new(area.x, at, area.right, at + 1.0), GRID);
            canvas.text((area.x - cw * 0.75 - canvas.wide(text), at - ch / 2.0), text, DIM, false);
        }
    }
    if let Some(scale) = &across {
        for (number, text) in scale.lines().zip(&across_texts) {
            let at = near(area.x + scale.at(number) as f32 * area.width());
            canvas.fill(Frame::new(at, area.y, at + 1.0, area.bottom), GRID);
            canvas.text((at - canvas.wide(text) / 2.0, area.bottom + ch * 0.4), text, DIM, false);
        }
    } else if lying {
        let every = high(ch / slot).max(1.0) as usize;
        for (place, name) in side_texts.iter().enumerate().step_by(every) { canvas.text((area.x - cw * 0.75 - canvas.wide(name), middle(place) - ch / 2.0), name, DIM, false); }
    } else {
        let longest = data.names.iter().map(|name| name.chars().count()).max().unwrap_or(0) as f32 * cw + cw;
        let every = high(longest.min(slot.max(cw * 11.0)) / slot).max(1.0);
        let most = (every * slot / cw - 1.0).max(1.0) as usize;
        for (place, name) in data.names.iter().enumerate().step_by(every as usize) {
            let name = cut(name, most);
            let at = (middle(place) - canvas.wide(&name) / 2.0).min(canvas.whole().right - canvas.wide(&name) - 2.0).max(2.0);
            canvas.text((at, area.bottom + ch * 0.4), &name, DIM, false);
        }
    }

    // The marks.
    let base = value.from.max(0.0).min(value.to);
    let mut tip = None;
    if bars {
        let beside = if stack == Stack::Beside { data.lines.len() } else { 1 };
        let gap = if slot * 0.8 / beside as f32 >= 4.0 { GAP } else { 0.0 };
        let thick = ((slot * 0.72 + gap) / beside as f32 - gap).min(THICKEST * canvas.scale as f32).max(slot * 0.72 / beside as f32 * 0.5);
        for (place, stand) in stands.iter().enumerate() {
            let start = middle(place) - ((thick + gap) * beside as f32 - gap) / 2.0;
            for (index, stand) in stand.iter().enumerate() {
                let Some((from, to)) = *stand else { continue };
                let (from, to) = (from.clamp(value.from, value.to), to.clamp(value.from, value.to));
                if from == to { continue; }
                let own = if stack == Stack::Beside { if lying && chart.upwards { beside - 1 - index } else { index } } else { 0 };
                let (first, second) = (start + own as f32 * (thick + gap), start + own as f32 * (thick + gap) + thick);
                let (mut foot, tip) = (at_value(from), at_value(to));
                // One upon another: what is left between two is taken from the foot of the upper one.
                if stack != Stack::Beside && from != 0.0 && (foot - tip).abs() > gap * 2.0 { foot += if tip < foot { -gap } else { gap }; }
                let last = stack == Stack::Beside || stands[place].iter().skip(index + 1).flatten().all(|&(_, end)| (end < 0.0) != (to < 0.0) || end == to);
                let shape = bar(foot, tip, first, second, if last { (ROUND * canvas.scale as f32).min(thick / 2.0).min((foot - tip).abs()) } else { 0.0 }, lying);
                canvas.shape(&shape, area, data.lines[index].colour);
            }
            if single {
                if let Some(number) = data.lines[0].values[place] {
                    let text = data.text(number, false);
                    let end = at_value(number).clamp(if lying { area.x } else { area.y }, if lying { area.right } else { area.bottom });
                    if lying { if slot >= ch { let x = if number < 0.0 { end - canvas.wide(&text) - cw * 0.5 } else { end + cw * 0.5 }; canvas.text((x, middle(place) - ch / 2.0), &text, INK, false); } }
                    else if canvas.wide(&text) + cw * 0.5 <= slot { canvas.text((middle(place) - canvas.wide(&text) / 2.0, if number < 0.0 { end + 2.0 } else { end - ch }), &text, INK, false); }
                }
            }
        }
    }
    // The line the values stand on, over the marks' feet.
    let foot = near(at_value(if points { value.from } else { base }));
    if lying { canvas.fill(Frame::new(foot, area.y, foot + 1.0, area.bottom), AXIS); } else { canvas.fill(Frame::new(area.x, foot, area.right, foot + 1.0), AXIS); }
    let clip = Frame::new(area.x - 5.0, area.y - 5.0, area.right + 5.0, area.bottom + 5.0);
    let thick = 2.0 * canvas.scale as f32;
    if chart.kind == Kind::Lines {
        for (index, line) in data.lines.iter().enumerate() {
            let ends: Vec<Option<f32>> = stands.iter().map(|stand| stand[index].map(|stand| at_value(stand.1))).collect();
            let mut at = 0;
            while at < count {
                let Some(first) = ends[at] else { at += 1; continue };
                let end = (at..count).find(|&place| ends[place].is_none()).unwrap_or(count);
                let path = thinned((at..end).map(|place| (middle(place), ends[place].unwrap_or(first))), slot);
                canvas.line(&path, thick, clip, line.colour);
                // One alone is no line; and where there is room each value has its dot.
                if slot >= 28.0 || end == at + 1 { for &at in &path { canvas.disc(at, thick * 2.0 + 2.0, clip, GROUND); canvas.disc(at, thick * 2.0, clip, line.colour); } }
                at = end;
            }
        }
    }
    let mut nearest: Option<(f32, usize, usize)> = None;
    if let Some(scale) = &across {
        let all: usize = data.lines.iter().map(|line| line.values.len()).sum();
        let radius = if all <= 300 { 4.0 } else if all <= 2000 { 3.0 } else { 2.0 } * canvas.scale as f32;
        let mut taken = vec![0u8; canvas.width.div_ceil(8) * canvas.height];
        for (index, line) in data.lines.iter().enumerate() {
            taken.fill(0);
            for (place, (y, x)) in line.values.iter().zip(&line.across).enumerate() {
                let (Some(y), Some(x)) = (y, x) else { continue };
                let at = (area.x + scale.at(*x) as f32 * area.width(), at_value(*y));
                if !clip.has(at) { continue; }
                if let Some(pointer) = pointer { let (across, down) = (at.0 - pointer.0, at.1 - pointer.1); let far = across * across + down * down; if far < 500.0 && nearest.is_none_or(|(other, ..)| far < other) { nearest = Some((far, index, place)); } }
                // One on another of the same colour is drawn once.
                let (slot, bit) = (at.1.max(0.0) as usize * canvas.width.div_ceil(8) + at.0 as usize / 8, 1 << (at.0 as usize % 8));
                if taken.get(slot).is_none_or(|bits| bits & bit != 0) { continue; }
                taken[slot] |= bit;
                if all <= 2000 { canvas.disc(at, radius + 1.0, clip, GROUND); }
                canvas.disc(at, radius, clip, line.colour);
            }
        }
    }
    // What the pointer is at.
    let pointer = pointer.filter(|at| clip.has(*at))?;
    let row = |line: &Line, text: String| (line.colour, line.name.clone(), text);
    if points {
        if let Some((_, index, place)) = nearest { let line = &data.lines[index]; tip = Some(Tip { title: format!("{}, {}", data.text(line.across[place]?, true), data.text(line.values[place]?, false)), rows: vec![row(line, String::new())] }); }
    } else {
        let along = if lying { if chart.upwards { area.bottom - pointer.1 } else { pointer.1 - area.y } } else { pointer.0 - area.x };
        let place = ((along / slot).max(0.0) as usize).min(count - 1);
        if chart.kind == Kind::Lines {
            let x = near(middle(place));
            canvas.fill(Frame::new(x, area.y, x + 1.0, area.bottom), AXIS);
            for (index, line) in data.lines.iter().enumerate() { if let Some(stand) = stands[place][index] { let at = (middle(place), at_value(stand.1)); canvas.disc(at, thick * 2.0 + 2.0, clip, GROUND); canvas.disc(at, thick * 2.0, clip, line.colour); } }
        }
        let rows = data.lines.iter().enumerate().map(|(index, line)| { let text = line.values.get(place).copied().flatten().map_or(String::from("–"), |number| data.text(number, false)); row(line, match stands[place][index] { Some((from, to)) if share => format!("{}  {}", text, percent(to - from, data)), _ => text }) }).collect();
        tip = Some(Tip { title: data.names.get(place).cloned().unwrap_or_default(), rows });
    }
    tip
}

fn percent(part: f64, data: &Data) -> String { format!("{} %", general(maths::round(part * 1000.0) / 10.0, 4, data.locale)) }

// A bar from its foot to its end, whose corners are round; `first` and `second` are its sides.
fn bar(foot: f32, end: f32, first: f32, second: f32, round: f32, lying: bool) -> Vec<Point> {
    let back = if end < foot { round } else { -round };
    let steps = if round >= 1.0 { 4 } else { 0 };
    // How far the edge is from the corner's two sides on its way round.
    let corner = |step: usize| { let (across, down) = turn(step as f64 / 16.0); (end + back * (1.0 - across), round * (1.0 + down)) };
    let mut points = vec![(foot, first)];
    points.extend((0..=steps).map(|step| { let (along, side) = corner(if steps == 0 { 4 } else { step }); (along, if steps == 0 { first } else { first + side }) }));
    points.extend((0..=steps).rev().map(|step| { let (along, side) = corner(if steps == 0 { 4 } else { step }); (along, if steps == 0 { second } else { second - side }) }));
    points.push((foot, second));
    if lying { points } else { points.into_iter().map(|(along, side)| (side, along)).collect() }
}

// Of many places in one column of pixels the least and the greatest are enough.
fn thinned(points: impl Iterator<Item = Point>, slot: f32) -> Vec<Point> {
    if slot >= 0.5 { return points.collect(); }
    let mut out: Vec<Point> = Vec::new();
    let mut held: Option<(Point, Point)> = None;
    let mut put = |(a, b): (Point, Point)| { let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) }; out.push(a); if b != a { out.push(b); } };
    for at in points {
        held = Some(match held { Some((least, most)) if low(least.0.min(most.0)) == low(at.0) => (if at.1 < least.1 { at } else { least }, if at.1 > most.1 { at } else { most }), other => { if let Some(done) = other { put(done); } (at, at) } });
    }
    if let Some(done) = held { put(done); }
    out
}

fn pie(canvas: &mut Canvas, area: Frame, data: &Data, pointer: Option<Point>) -> Option<Tip> {
    let (cw, ch) = canvas.letter();
    let values: Vec<f64> = data.lines[0].values.iter().map(|value| value.unwrap_or(0.0)).collect();
    let all: f64 = values.iter().filter(|value| **value > 0.0).sum();
    let share = |value: f64| if value > 0.0 && all > 0.0 { value / all } else { 0.0 };
    // The parts by name beside it: their colours, values and shares.
    let texts: Vec<[String; 3]> = values.iter().enumerate().map(|(at, value)| [cut(&data.names[at], 24), data.text(*value, false), if *value > 0.0 { percent(share(*value), data) } else { String::from("–") }]).collect();
    let line = near(ch * 1.4);
    let columns = [0, 1, 2].map(|column| texts.iter().map(|text| canvas.wide(&text[column])).fold(0.0, f32::max));
    let wide = cw * 2.0 + columns.iter().sum::<f32>() + cw * 4.0;
    let beside = area.width() - wide >= area.height().min(area.width()) * 0.6;
    let rows = if beside { area.height() } else { area.height() * 0.45 } / line;
    let rows = (rows as usize).min(texts.len());
    let round = if beside { Frame { right: area.right - wide - cw, ..area } } else { Frame { bottom: area.bottom - rows as f32 * line - ch * 0.5, ..area } };
    let radius = (round.width().min(round.height()) / 2.0 - 2.0).max(4.0);
    let (centre, start) = if beside {
        let left = ((area.width() - wide - 2.0 * radius) / 3.0).max(0.0);
        ((area.x + left + radius, (round.y + round.bottom) / 2.0), (area.x + left * 2.0 + 2.0 * radius + cw, area.y + (area.height() - rows as f32 * line) / 2.0))
    } else { (((area.x + area.right) / 2.0, round.y + radius), (area.x + ((area.width() - wide) / 2.0).max(0.0), round.bottom + ch * 0.5)) };
    let mut from = 0.0;
    let mut borders = Vec::new();
    let mut said = None;
    for (at, value) in values.iter().enumerate() {
        let part = share(*value);
        if part == 0.0 { continue; }
        let steps = (part * 180.0) as usize + 2;
        let edge = |part: f64| { let (across, down) = turn(part); (centre.0 + across * radius, centre.1 + down * radius) };
        let mut shape: Vec<Point> = (0..=steps).map(|step| edge(from + part * step as f64 / steps as f64)).collect();
        if part < 1.0 { shape.push(centre); borders.push(edge(from)); }
        canvas.shape(&shape, area, crate::chart::colour(at));
        if let Some(pointer) = pointer {
            let (across, down) = ((pointer.0 - centre.0) as f64, (pointer.1 - centre.1) as f64);
            let turned = maths::atan2(across, -down) / core::f64::consts::TAU;
            let turned = if turned < 0.0 { turned + 1.0 } else { turned };
            if across * across + down * down <= (radius * radius) as f64 && turned >= from && turned < from + part { said = Some(at); }
        }
        from += part;
    }
    for border in borders { canvas.line(&[centre, border], GAP, area, GROUND); }
    // A share is written on its part where it has room.
    from = 0.0;
    for (at, value) in values.iter().enumerate() {
        let part = share(*value);
        let text = format!("{} %", maths::round(part * 100.0));
        let (across, down) = turn(from + part / 2.0);
        if part >= 0.06 && radius * 0.65 * (part * core::f64::consts::TAU).min(2.0) as f32 > canvas.wide(&text) { canvas.text((centre.0 + across * radius * 0.65 - canvas.wide(&text) / 2.0, centre.1 + down * radius * 0.65 - ch / 2.0), &text, on(crate::chart::colour(at)), false); }
        from += part;
    }
    let cut_off = texts.len() > rows;
    for (at, text) in texts.iter().enumerate().take(if cut_off { rows.saturating_sub(1) } else { rows }) {
        let (x, y) = (near(start.0), near(start.1 + at as f32 * line));
        if share(values[at]) > 0.0 { canvas.fill(Frame::new(x, y + near(ch * 0.15), x + near(ch * 0.7), y + near(ch * 0.85)), crate::chart::colour(at)); }
        canvas.text((x + cw * 2.0, y), &text[0], INK, false);
        let value = x + cw * 4.0 + columns[0] + columns[1];
        canvas.text((value - canvas.wide(&text[1]), y), &text[1], DIM, false);
        let part = value + cw * 2.0 + columns[2];
        canvas.text((part - canvas.wide(&text[2]), y), &text[2], INK, false);
    }
    if cut_off && rows > 0 { canvas.text((near(start.0) + cw * 2.0, near(start.1 + (rows - 1) as f32 * line)), &format!("and {} more", texts.len() + 1 - rows), DIM, false); }
    said.map(|at| Tip { title: data.names[at].clone(), rows: vec![(crate::chart::colour(at), texts[at][1].clone(), texts[at][2].clone())] })
}

// What the pointer is at, in a box beside it.
fn tell(canvas: &mut Canvas, tip: &Tip, at: Point) {
    let (cw, ch) = canvas.letter();
    let whole = canvas.whole();
    let line = near(ch * 1.25);
    let title = cut(&tip.title, 40);
    let rows: Vec<(u32, String, &str)> = tip.rows.iter().map(|(colour, name, text)| (*colour, cut(name, 24), text.as_str())).collect();
    let most = ((whole.height() / line) as usize).saturating_sub(3).max(1);
    let names = rows.iter().take(most).map(|(_, name, _)| canvas.wide(name)).fold(0.0, f32::max);
    let texts = rows.iter().take(most).map(|(_, _, text)| canvas.wide(text)).fold(0.0, f32::max);
    let wide = (cw * 3.0 + names + texts).max(canvas.wide(&title)) + cw * 2.0;
    let high = (rows.len().min(most) + !title.is_empty() as usize) as f32 * line + ch * 0.75;
    let x = near(if at.0 + cw * 2.0 + wide <= whole.right { at.0 + cw * 2.0 } else { at.0 - cw * 2.0 - wide }.clamp(1.0, (whole.right - wide - 1.0).max(1.0)));
    let y = near((at.1 - high / 2.0).clamp(1.0, (whole.bottom - high - 1.0).max(1.0)));
    let area = Frame::new(x, y, x + near(wide), y + near(high));
    canvas.fill(Frame::new(area.x - 1.0, area.y - 1.0, area.right + 1.0, area.bottom + 1.0), AXIS);
    canvas.fill(area, GROUND);
    let mut y = y + ch * 0.4;
    if !title.is_empty() { canvas.text((x + cw, y), &title, INK, false); y += line; }
    for (colour, name, text) in rows.iter().take(most) {
        canvas.fill(Frame::new(x + cw, near(y + ch * 0.2), x + cw + near(ch * 0.6), near(y + ch * 0.8)), *colour);
        canvas.text((x + cw * 2.75, y), name, DIM, false);
        canvas.text((area.right - cw - canvas.wide(text), y), text, INK, false);
        y += line;
    }
}
