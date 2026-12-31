//! The pointer for INPUT (800-LNK-0035): steps in words, `at 50 25 click move 40 0 wheel 3`, as the input words a mouse's
//! driver posts on MIND Core (`common/abi.rs`: `pointer_event`, and `pointer_absolute` for a place on the screen).
use crate::abi::{event_key, event_mods, pointer_absolute, pointer_event, pointer_scroll, KEY_POINTER, POINTER_LEFT, POINTER_MIDDLE, POINTER_RIGHT, POINTER_SCALE};

/// One event's largest movement each way, and its largest wheel: a longer one goes as several.
const STEP: i32 = 255;
const WHEEL: i32 = 7;
/// The longest move and wheel one step may ask, so that a slip in a number does not hold the line for minutes.
const MOVE_MAX: i32 = 20_000;
const WHEEL_MAX: i32 = 500;

/// The words of `steps`, one group an event, to be sent `pace` apart as a hand's would come:
/// - `at X Y`: to a place on the screen, in percent from its left and top edges (`at 50 12.5`);
/// - `move DX DY`: by so many counts, as a mouse; positive: right and down;
/// - `click [left|right|middle]`, `double [button]`;
/// - `down [button]` and `up [button]`: held between them, `at` and `move` drag;
/// - `wheel N` (positive: towards the user), `across N` (the horizontal wheel; positive: to the right).
///
/// Steps that leave a button held are refused: nobody at that machine would let it go.
pub fn steps(steps: &[&str]) -> Result<Vec<Vec<u64>>, String> {
    let mut words = steps.iter().flat_map(|w| w.split_whitespace()).peekable();
    let (mut events, mut held) = (Vec::new(), 0u8);
    while let Some(step) = words.next() {
        match step {
            "at" => {
                let mut place = |what| -> Result<usize, String> {
                    let word = words.next().ok_or(format!("at takes two percentages: {what} is missing"))?;
                    let share: f64 = word.parse().ok().filter(|p| (0.0..=100.0).contains(p)).ok_or(format!("{word:?} is not a percentage, 0 to 100"))?;
                    Ok((share / 100.0 * (POINTER_SCALE - 1) as f64).round() as usize)
                };
                let (x, y) = (place("X")?, place("Y")?);
                events.push(pointer_absolute(held, x, y, 0));
            }
            "move" => {
                let (dx, dy) = (count(words.next(), "move", MOVE_MAX)?, count(words.next(), "move", MOVE_MAX)?);
                // Each event an even share of the way, so that a long move is a straight line.
                let parts = (dx.abs().max(dy.abs()) + STEP - 1) / STEP;
                for i in 0..parts {
                    let part = |d: i32| d * (i + 1) / parts - d * i / parts;
                    events.push(pointer_event(held, part(dx), part(dy), 0));
                }
            }
            "click" | "double" => {
                let button = words.next_if(|w| button(w).is_some()).and_then(button).unwrap_or(POINTER_LEFT);
                if held & button != 0 { return Err(format!("{step}: that button is held down already")); }
                for _ in 0..if step == "double" { 2 } else { 1 } { events.extend([pointer_event(held | button, 0, 0, 0), pointer_event(held, 0, 0, 0)]); }
            }
            "down" | "up" => {
                let button = words.next_if(|w| button(w).is_some()).and_then(button).unwrap_or(POINTER_LEFT);
                if (held & button != 0) == (step == "down") { return Err(format!("{step}: that button is {} already", if step == "down" { "held down" } else { "up" })); }
                held ^= button;
                events.push(pointer_event(held, 0, 0, 0));
            }
            "wheel" | "across" => {
                let mut left = count(words.next(), step, WHEEL_MAX)?;
                while left != 0 {
                    let n = left.clamp(-WHEEL, WHEEL);
                    events.push(if step == "wheel" { pointer_event(held, 0, 0, n) } else { pointer_scroll(held, 0, 0, 0, n) });
                    left -= n;
                }
            }
            _ => return Err(format!("{step:?} is not a pointer's step: at X Y, move DX DY, click, double, down, up (left, right or middle), wheel N, across N")),
        }
    }
    if held != 0 { return Err("a button is still held down at the end: add up".into()); }
    if events.is_empty() { return Err("no step: at 50 50 click".into()); }
    Ok(events.into_iter().map(|e| vec![e as u64]).collect())
}

/// After `last`, sent when the steps are stopped halfway: the word that lets the buttons it held go, if it held any.
pub fn release(last: u64) -> Option<u64> { (event_key(last as usize) == KEY_POINTER && event_mods(last as usize) != 0).then(|| pointer_event(0, 0, 0, 0) as u64) }

fn button(word: &str) -> Option<u8> {
    match word { "left" => Some(POINTER_LEFT), "right" => Some(POINTER_RIGHT), "middle" => Some(POINTER_MIDDLE), _ => None }
}

fn count(word: Option<&str>, step: &str, most: i32) -> Result<i32, String> {
    let word = word.ok_or(format!("{step}: a number is missing"))?;
    word.parse().ok().filter(|n: &i32| n.abs() <= most).ok_or(format!("{step}: {word:?} is not a whole number from -{most} to {most}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{input_event, pointer_absolute_fields, pointer_across, pointer_fields, KEY_CHAR, MOD_CTRL, POINTER_ABSOLUTE};

    fn flat(line: &str) -> Vec<usize> {
        let groups = steps(&[line]).unwrap();
        assert!(groups.iter().all(|g| g.len() == 1), "one event a frame, so that the pace is between them");
        groups.concat().into_iter().map(|w| w as usize).collect()
    }
    fn relative(line: &str) -> Vec<(u8, i32, i32, i32)> {
        flat(line).into_iter().map(|e| { assert!(event_key(e) == KEY_POINTER && e & POINTER_ABSOLUTE == 0); pointer_fields(e) }).collect()
    }

    #[test]
    fn a_click_is_a_press_and_a_release() {
        assert_eq!(relative("click"), [(1, 0, 0, 0), (0, 0, 0, 0)]);
        assert_eq!(relative("click right"), [(2, 0, 0, 0), (0, 0, 0, 0)]);
        assert_eq!(relative("double middle"), [(4, 0, 0, 0), (0, 0, 0, 0), (4, 0, 0, 0), (0, 0, 0, 0)]);
        // The words may come as one text or apart, as the two tools hand them over.
        assert_eq!(steps(&["click", "right"]).unwrap(), steps(&["click right"]).unwrap());
    }

    #[test]
    fn a_long_move_goes_in_straight_even_parts() {
        assert_eq!(relative("move 10 -5"), [(0, 10, -5, 0)]);
        assert_eq!(relative("move 255 0").len(), 1);
        assert_eq!(relative("move -256 1").len(), 2);
        for (dx, dy) in [(1000, -300), (-2000, 7), (0, 511), (20_000, -20_000)] {
            let parts = relative(&format!("move {dx} {dy}"));
            assert!(parts.iter().all(|p| p.1.abs() <= STEP && p.2.abs() <= STEP), "none is cut short by the event's field");
            assert_eq!((parts.iter().map(|p| p.1).sum::<i32>(), parts.iter().map(|p| p.2).sum::<i32>()), (dx, dy));
            // Never more than a count off the line.
            let mut at = (0i64, 0i64);
            for p in parts { at.0 += p.1 as i64; at.1 += p.2 as i64; assert!((at.0 * dy as i64 - at.1 * dx as i64).abs() <= dx.abs().max(dy.abs()) as i64 * 2); }
        }
    }

    #[test]
    fn a_place_is_a_share_of_the_screen() {
        let place = |line| flat(line).into_iter().map(|e| pointer_absolute_fields(e).unwrap()).collect::<Vec<_>>();
        assert_eq!(place("at 0 100"), [(0, 0, POINTER_SCALE - 1, 0)]);
        assert_eq!(place("at 50 12.5"), [(0, 2048, 512, 0)]);
    }

    #[test]
    fn a_drag_holds_its_button_from_down_to_up() {
        let e = flat("at 10 10 down at 20 20 move 5 5 up click");
        assert_eq!(e.len(), 7);
        assert_eq!(pointer_absolute_fields(e[0]).unwrap().0, 0);
        assert_eq!(pointer_fields(e[1]), (1, 0, 0, 0));
        assert_eq!(pointer_absolute_fields(e[2]).unwrap().0, 1);
        assert_eq!(pointer_fields(e[3]), (1, 5, 5, 0));
        assert_eq!(pointer_fields(e[4]), (0, 0, 0, 0));
        assert_eq!(relative("down right click up right"), [(2, 0, 0, 0), (3, 0, 0, 0), (2, 0, 0, 0), (0, 0, 0, 0)]);
    }

    #[test]
    fn steps_stopped_halfway_leave_no_button_held() {
        let e = steps(&["at 10 10 down at 20 20 up"]).unwrap().concat();
        assert_eq!(e.iter().map(|&w| release(w).map(|r| pointer_fields(r as usize))).collect::<Vec<_>>(), [None, Some((0, 0, 0, 0)), Some((0, 0, 0, 0)), None]);
        assert_eq!(release(input_event(0, KEY_CHAR, MOD_CTRL, true, 'c' as u32) as u64), None, "a chord is whole in its frame");
    }

    #[test]
    fn the_wheel_goes_in_parts() {
        assert_eq!(relative("wheel -10"), [(0, 0, 0, -7), (0, 0, 0, -3)]);
        let across = flat("across 9");
        assert_eq!(across.iter().map(|&e| pointer_across(e)).collect::<Vec<_>>(), [7, 2]);
        assert!(across.iter().all(|&e| pointer_fields(e) == (0, 0, 0, 0)));
    }

    #[test]
    fn what_is_no_step_is_refused_before_the_line() {
        for (line, why) in [("", "no step"), ("wheel 0", "no step"), ("move 0 0", "no step"), ("jump", "is not a pointer's step"), ("at 50", "Y is missing"), ("at 50 101", "not a percentage"),
                            ("at NaN 1", "not a percentage"), ("move 5", "a number is missing"), ("move 5 20001", "from -20000 to 20000"), ("move 1.5 0", "not a whole number"), ("wheel 501", "from -500 to 500"),
                            ("down", "add up"), ("down down up", "held down already"), ("up", "up already"), ("down click up", "held down already"), ("click 3", "is not a pointer's step")] {
            let e = steps(&[line]).unwrap_err();
            assert!(e.contains(why), "{line:?}: {e}");
        }
    }
}
