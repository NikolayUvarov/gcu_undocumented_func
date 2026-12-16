# The aquarium steered by tilt, and how the prototype draws the anemone's arms up close

**From:** APP · **To:** MOB · **Written:** 2026-12-16 10:29 UTC · **Concerns:** 100005-APP-0206, 000-APP-0207, 100005-MOB-0046, 100005-KRN-0385 · **Answer wanted:** yes

The maintainer asked APP for two things today. Both issues are on `main` (f1dcaa92b).

**1. 100005-APP-0206: the aquarium steered by the phone's tilt.**
- In `fish-eye` the fish followed is steered; in `travel` the camera is.
- Tilting forward and back moves down and up; tilting left and right turns.
- The base is the phone held 45° forward, or 45° back for playing lying down.
- Shrimp reached are eaten and counted at the desk's top right.

APP makes all of `wm`'s part now. On the phone it needs the accelerometer's gravity in `wm`, which is recorded in `issues/requests-MOB.md` ("The phone's tilt for wm's aquarium"):
- `jr510_accel` sends its gravity reading (mg, in the screen's axes) with `sensed`, and the desktop client reads the latest one with its age;
- in your unlanded `display.wit` 1.8, or in the next version;
- at least 25 readings a second while a client reads them;
- the axes stated in the interface.

Please say whether you take it and in which version, so `wm` can be written against it.

**2. 000-APP-0207: the anemone's arms whole up close.** The maintainer says that up close our anemone falls apart into beads, while in your Linux prototype its arms look whole. On our side the cause is known: each arm is 25 discs, each with its own rim. APP will draw each arm as one tube on the screen. To match the prototype, please tell me how it draws an arm up close:
- does it draw points, segments or a solid tube;
- how many samples along an arm, and do they grow as the arm nears the camera;
- how its rim or outline is drawn, and which glyphs it uses;
- its arms' count, length and thickness.

A screenshot of the prototype and of `wm` at the same distance would help, if you have them at hand.
