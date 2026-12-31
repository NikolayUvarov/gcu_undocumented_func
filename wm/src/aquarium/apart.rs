//! The fish keep clear of one another (000-APP-0191). Each fish's body is a few points along its spine with a radius
//! (`Fish::body`). Two neighbours steer apart by the nearest points of their bodies, a pair meeting head on each to its
//! own side, the side chosen by their identities. After every fish has swum its step, a contact left over is pushed
//! apart in at most two passes, a bounded push each, never past the sand or the water's top. Fixed point: the same for
//! the same seed. The clearance is in three dimensions, so fish at other depths still pass in front on the screen.
use super::fish::{Body, Fish};
use super::math::{div, hash, mul, q, sqrt64, F, ONE, V3};
use super::world::{FLOOR, MAX_FISH};

/// The gap the fish keep beyond touching, how far beyond it they feel one another, and how hard they turn away.
pub const GAP: F = q!(0.05);
pub const FEEL: F = q!(0.4);
const AWAY: F = q!(1.5);
/// The passes that push a contact apart, and the most a pass moves a fish (units).
pub const PASSES: usize = 2;
pub const PUSH: F = q!(0.04);
/// A push moves no fish below this or above the water's top.
pub const LOW: F = FLOOR + q!(0.15);
pub const TOP: F = q!(0.9);
/// Headings this far apart (their cosine below it) meet head on.
const HEAD_ON: F = -q!(0.7);

/// The nearest points of two bodies' spines: their distance and the points, the first body's first.
pub fn nearest(a: &Body, b: &Body) -> (F, V3, V3) {
    let mut best = (F::MAX, a.at[0], b.at[0]);
    for i in 0..a.n.max(2) - 1 {
        for j in 0..b.n.max(2) - 1 {
            let (p, q) = segments(a.at[i], a.at[(i + 1).min(a.n - 1)], b.at[j], b.at[(j + 1).min(b.n - 1)]);
            let d = p.sub(q).len();
            if d < best.0 { best = (d, p, q); }
        }
    }
    best
}

// The nearest points of segments p1–q1 and p2–q2 (Ericson, Real-Time Collision Detection, 5.1.9), in wide integers.
fn segments(p1: V3, q1: V3, p2: V3, q2: V3) -> (V3, V3) {
    let dot = |a: V3, b: V3| a.x as i128 * b.x as i128 + a.y as i128 * b.y as i128 + a.z as i128 * b.z as i128;
    let (d1, d2, r) = (q1.sub(p1), q2.sub(p2), p1.sub(p2));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let one = ONE as i128;
    let unit = |n: i128, d: i128| if d <= 0 { 0 } else { (n * one / d).clamp(0, one) };
    let (s, t) = if a == 0 && e == 0 { (0, 0) } else if a == 0 { (0, unit(f, e)) } else {
        let c = dot(d1, r);
        if e == 0 { (unit(-c, a), 0) } else {
            let b = dot(d1, d2);
            let s = unit(b * f - c * e, a * e - b * b);
            let t = (b * s + f * one) / e;
            if t < 0 { (unit(-c, a), 0) } else if t > one { (unit(b - c, a), one) } else { (s, t) }
        }
    };
    (p1.add(d1.scale(s as F)), p2.add(d2.scale(t as F)))
}

// Whether two bodies are farther apart than `room` beyond touching, by their middles alone (squares, no root).
fn far(a: &Body, b: &Body, room: F) -> bool {
    let (d, r) = (a.mid.sub(b.mid), (a.reach + b.reach + room) as i64);
    d.x as i64 * d.x as i64 + d.y as i64 * d.y as i64 + d.z as i64 * d.z as i64 > r * r
}

// A way apart for two bodies whose nearest points coincide: across, by their identities.
fn across(a: u64, b: u64) -> V3 { if hash(a.min(b), a.max(b)) & 1 == 0 { V3::new(ONE, 0, 0) } else { V3::new(0, 0, ONE) } }

/// Each fish's wish to keep clear (`Fish::avoid`), from the neighbours within FEEL of it beyond the gap: away from
/// their nearest points, harder the nearer; a pair meeting head on also to its own side, the same for both.
pub fn steer_apart(fish: &mut [Fish]) {
    let n = fish.len().min(MAX_FISH);
    let mut bodies = [Body::default(); MAX_FISH];
    for i in 0..n { bodies[i] = fish[i].body(); fish[i].avoid = V3::default(); }
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&bodies[i], &bodies[j]);
            if far(a, b, GAP + FEEL) { continue; }
            let (d, pa, pb) = nearest(a, b);
            let room = d - (a.r + b.r + GAP);
            if room >= FEEL { continue; }
            let w = mul(AWAY, div(FEEL - room.max(-FEEL), FEEL).min(2 * ONE)) / 2;
            let away = if d > q!(0.001) { pa.sub(pb).scale(div(ONE, d)) } else { across(fish[i].id, fish[j].id) };
            fish[i].avoid = fish[i].avoid.add(away.scale(w));
            fish[j].avoid = fish[j].avoid.sub(away.scale(w));
            // head on: both to their right, or both to their left
            let (hi, hj) = (fish[i].heading(), fish[j].heading());
            if hi.dot(hj) < HEAD_ON && pb.sub(pa).dot(hi) > 0 && pa.sub(pb).dot(hj) > 0 {
                let side = if hash(fish[i].id.min(fish[j].id), fish[i].id.max(fish[j].id)) >> 1 & 1 == 0 { w } else { -w };
                fish[i].avoid = fish[i].avoid.add(right(hi).scale(side));
                fish[j].avoid = fish[j].avoid.add(right(hj).scale(side));
            }
        }
    }
}

// To the right of a heading, level.
fn right(h: V3) -> V3 {
    let flat = sqrt64(h.x as i64 * h.x as i64 + h.z as i64 * h.z as i64);
    if flat == 0 { V3::new(ONE, 0, 0) } else { V3::new(div(h.z, flat), 0, -div(h.x, flat)) }
}

/// The contacts left after a step pushed apart: each pass pushes both fish of every pair nearer than touching by half
/// the overlap, a fish at most PUSH a pass and never past LOW or TOP.
pub fn push_apart(fish: &mut [Fish]) {
    let n = fish.len().min(MAX_FISH);
    let mut bodies = [Body::default(); MAX_FISH];
    for i in 0..n { bodies[i] = fish[i].body(); }
    for _ in 0..PASSES {
        let mut push = [V3::default(); MAX_FISH];
        let mut left = 0;
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&bodies[i], &bodies[j]);
                if far(a, b, GAP / 4) { continue; }
                let (d, pa, pb) = nearest(a, b);
                let over = a.r + b.r + GAP / 4 - d;
                if over <= 0 { continue; }
                left += 1;
                let away = if d > q!(0.001) { pa.sub(pb).scale(div(ONE, d)) } else { across(fish[i].id, fish[j].id) };
                push[i] = push[i].add(away.scale(over / 2));
                push[j] = push[j].sub(away.scale(over / 2));
            }
        }
        if left == 0 { break; }
        for i in 0..n {
            let mut p = push[i];
            let len = p.len();
            if len > PUSH { p = p.scale(div(PUSH, len)); }
            let y = fish[i].pos.y;
            if p.y < 0 { p.y = p.y.max((LOW - y).min(0)); } else { p.y = p.y.min((TOP - y).max(0)); }
            fish[i].pos = fish[i].pos.add(p);
            bodies[i].moved(p);
        }
    }
}

/// Whether a body would touch any of `others` beyond the gap: a fish is not placed there.
pub fn crowded(body: &Body, others: &[Fish]) -> bool {
    others.iter().any(|o| { let b = o.body(); !far(body, &b, GAP) && nearest(body, &b).0 < body.r + b.r + GAP })
}

/// The rings of places tried around a fish joining the reef where another body is.
pub const RINGS: usize = 3;

/// Where a fish joining the reef goes: where it was made if no body is near it there, else the first clear place of a
/// few around it (aside, up, down, back, ahead), a ring farther each time, the order turned by its identity; never
/// below LOW or above TOP. None when every place is taken.
pub fn clear_place(f: &Fish, others: &[Fish]) -> Option<V3> {
    let body = f.body();
    if !crowded(&body, others) { return Some(f.pos); }
    let (h, up) = (f.heading(), V3::new(0, ONE, 0));
    let side = right(h);
    let ways = [side, side.scale(-ONE), up, up.scale(-ONE), h.scale(-ONE), h];
    let turn = (hash(f.id, 0x0191) % ways.len() as u64) as usize;
    for ring in 1..=RINGS {
        let far = (body.reach + GAP) * ring as F;
        for k in 0..ways.len() {
            let to = f.pos.add(ways[(k + turn) % ways.len()].scale(far));
            let to = to.with_y(to.y.clamp(LOW, TOP));
            let mut b = body;
            b.moved(to.sub(f.pos));
            if !crowded(&b, others) { return Some(to); }
        }
    }
    None
}
