// mindc/examples/theme.ma (105000-MVM-0005..0006):
// Imported layout & palette helper module for the portable MindApp (.ma) dashboard application.

const WIN_W: i32 = 160;
const WIN_H: i32 = 96;
const COLOR_BG: i32 = 0x0f172a;
const COLOR_HEADER: i32 = 0x1e3a8a;
const COLOR_BAR: i32 = 0x38bdf8;
const COLOR_ACCENT: i32 = 0x34d399;
const COLOR_TEXT: i32 = 0xf8fafc;

struct BarRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn compute_turn_bar(turn: i32) -> BarRect {
    // Deterministic app-fp v1.1 IEEE-754 layout math: sqrt(256.0) * 2.25 = 36.0 px per turn, clamped to 144 px.
    let step_px = (std::math::sqrt(256.0) * 2.25) as i32;
    let mut width: i32 = step_px * turn;
    if width > 144 {
        width = 144;
    }
    return BarRect {
        x: 8,
        y: 30,
        w: width,
        h: 18,
    };
}
