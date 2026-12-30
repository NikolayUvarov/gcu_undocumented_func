// Touch keys use the same slots for painting and input.
use mind::gfx::Screen;
use mind::tui::Rect;
use wm::keyboard::{Cap, Keyboard, Shift};

fn rounded(screen: &Screen, x: usize, y: usize, w: usize, h: usize, color: u32) {
    let radius = 4.min(w / 3).min(h / 3);
    for j in 0..h {
        let k = j.min(h - 1 - j);
        let inset = if k >= radius {
            0
        } else if k == 0 {
            radius - 1
        } else {
            1
        };
        screen.fill(x + inset, y + j, w - 2 * inset, 1, color);
    }
}
pub fn paint(
    screen: &Screen,
    keys: &Keyboard,
    panel: Rect,
    origin: (usize, usize),
    cell: (usize, usize),
) {
    let (cw, ch) = cell;
    let (ox, oy) = origin;
    screen.fill(
        ox + panel.x * cw,
        oy + panel.y * ch,
        panel.w * cw,
        panel.h * ch,
        0x0c1826,
    );
    for (i, slot) in keys.slots(panel).iter().enumerate() {
        let f = slot.face;
        let (x, y, w, h) = (
            ox + f.x * cw + 2,
            oy + f.y * ch + 2,
            (f.w * cw).saturating_sub(4),
            (f.h * ch).saturating_sub(5),
        );
        if w < 8 || h < 8 {
            continue;
        }
        let cap = slot.cap;
        let active = keys.pressed() == Some(i) || cap == Cap::Shift && keys.shift != Shift::Off;
        let (bg, fg) = match cap {
            _ if active => (0xabeef7, 0x081424),
            Cap::Enter => (0x72dae9, 0x081424),
            Cap::Char(_) | Cap::Space => (0x354c63, 0xf7fbff),
            Cap::Hide => (0x263e55, 0x9fe9f7),
            _ => (0x1e334a, 0xc5efff),
        };
        rounded(screen, x, y, w, h, bg);
        if let Cap::Char(c) = cap {
            if let Some(alt) = wm::keyboard::other(c).filter(|_| h >= 54 && w >= 24) {
                let alt = if keys.shift == Shift::Off {
                    alt
                } else {
                    alt.to_uppercase().next().unwrap_or(alt)
                };
                screen.glyph16(
                    x + w - 11,
                    y + 2,
                    alt,
                    if active { fg } else { 0xb5cadd },
                    Some(bg),
                );
            }
        }
        let label = keys.label(cap, (w / 11).max(3));
        let n = label.len().max(1);
        let glyph = if n == 1 {
            16
        } else if cap == Cap::Space {
            10
        } else {
            12
        };
        let a = glyph
            .min(w.saturating_sub(4) / n)
            .min(h.saturating_sub(2) / 2);
        if a < 4 {
            continue;
        }
        let start = x + (w - a * n) / 2;
        for (k, c) in label.into_iter().enumerate() {
            screen.glyph_cell(
                start + k * a,
                y + (h - 2 * a) / 2,
                a,
                a * 2,
                c,
                fg,
                Some(bg),
            );
        }
    }
}
