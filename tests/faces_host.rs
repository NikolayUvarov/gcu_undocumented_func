// faces' parts that need no system (205-APP-0195): its arguments, the view chosen, the state on the wire and its lines.
extern crate alloc;
#[path = "../faces/src/state.rs"]
mod state;

use state::*;

#[test]
fn the_roles_from_the_arguments() {
    assert!(USAGE.starts_with("faces — ") && USAGE.contains("Usage: faces [--view text|window|both|none] [--auto] [SECONDS]"), "{}", USAGE);
    assert_eq!(role(""), Ok(Role::Owner { view: None, seconds: None, auto: false }));
    assert_eq!(role("--view both --auto 8"), Ok(Role::Owner { view: Some(View::Both), seconds: Some(8), auto: true }));
    assert_eq!(role(" 3600 --view none "), Ok(Role::Owner { view: Some(View::None), seconds: Some(3600), auto: false }));
    assert_eq!(role("--face text"), Ok(Role::Face { face: Face::Text, auto: false }));
    assert_eq!(role("--face window --auto"), Ok(Role::Face { face: Face::Window, auto: true }));
    for wrong in ["--view", "--view tv", "0", "3601", "1 2", "x", "--face", "--face both", "--face text 5", "--face text --view none"] {
        assert!(role(wrong).is_err(), "{}", wrong);
    }
}

#[test]
fn the_view_chosen() {
    assert_eq!(conf_view(""), Ok(None));
    assert_eq!(conf_view("# only a comment\n\n"), Ok(None));
    assert_eq!(conf_view("view = window\n"), Ok(Some(View::Window)));
    assert_eq!(conf_view("  view=none # no face\r\n"), Ok(Some(View::None)));
    assert_eq!(conf_view("view = tv"), Err(String::from("data/faces.conf line 1: view is text, window, both or none")));
    assert_eq!(conf_view("\nsize = 3"), Err(String::from("data/faces.conf line 2: size is no setting of faces (view)")));
    assert_eq!(conf_view("view"), Err(String::from("data/faces.conf line 1: not key = value")));
    assert_eq!(chosen(Some(View::Window), Some(View::None)), (View::Window, "FROM THE ARGUMENT"));
    assert_eq!(chosen(None, Some(View::None)), (View::None, "FROM data/faces.conf"));
    assert_eq!(chosen(None, None), (View::Text, "BY DEFAULT"));
    assert!(View::Both.text() && View::Both.window() && View::Text.text() && !View::Text.window() && !View::None.text() && !View::None.window());
}

#[test]
fn the_state_on_the_wire() {
    let state = State { revision: 7, recording: true, frames: 123_456 };
    assert_eq!(State::from_words(state.words()), state);
    assert_eq!(State::from_words(State::default().words()), State::default());
    let toggled = state.toggled();
    assert_eq!(toggled, State { revision: 8, recording: false, frames: 123_456 });
    assert_eq!(toggled.line(), "STATE 8: STOPPED, FRAME 123456");
    assert_eq!(State::default().toggled().line(), "STATE 1: RECORDING, FRAME 0");
    assert_eq!(frames(40, None), 40);
    assert_eq!(frames(40, Some(2_550)), 65);
    for face in [Face::Text, Face::Window] { assert_eq!(Face::of_badge(face.badge()), Some(face)); }
    assert_eq!(Face::of_badge(0), None);
    assert!(Face::Text.auto_ms() < Face::Window.auto_ms());
}
