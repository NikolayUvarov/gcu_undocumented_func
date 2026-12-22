# Measuring the visible display (100005-MOB-0077)

Start `panelgrid` from the desktop Run dialog, or `wm panelgrid` from a
console with no wm running. Use one screen. The diagnostic temporarily
draws on its entire pixel surface without applying text scale or safe
insets. It leaves settings and the compositor's indicators alone.

The check takes over wm's event loop. While it runs, the desktop pauses
drawing, sensor and battery updates, and replies to requests for windows.
Finish or exit the check before starting another application. The screen
lease, generation and panel power are still checked.

An unattended run shows all ten pages for eight seconds each, twice. Tap and release
to advance and hold the new page for up to a minute. Tap on the last page
or press Escape to resume the desk. Rotation of the lent desk or turning
the panel off ends the measurement. For the enrolled POCO bench only,
building wm with `MIND_POCO_PANEL_GRID=1` also starts it on a trial boot
with no wm arguments. Regular confirmed boots have no automatic check.

| Page | Native pixels | Purpose |
| --- | --- | --- |
| 1 | One white pixel at the edge, frames at 4, 8, 12, 16, 24, 32, 40, 48, 64, 80 | Count where each line stops and resumes. |
| 2 | 16 px grid starting at (0, 0), major lines every 64 | Check rotation, perspective and frame scale. |
| 3 | 8 px grid starting at (4, 4), major lines every 64 | Check the transition between the first grid's lines. |
| 4 | Solid pale 96 px margin with a white outermost line | Distinguish a mask from a grid gap. |
| 5–6 | 24 px squares, phases A and B | Compare saturated red, green, blue, cyan, magenta and yellow against black. |
| 7–8 | 12 px squares, phases A and B | Check the intermediate steps around the cutout. |
| 9–10 | 6 px squares, phases A and B | Resolve smaller changes in the visible arc. |

Each pair swaps black and colour on the same lattice. The origin stays at
the top left and partial cells at the far edges stay partial. In the outer
margin, apart from the white border and markers, take the brighter channel
of the two aligned views to trace the illuminated outline. Use the pale
field as a cross-check. Use the larger pitch if the camera cannot resolve
six pixels, and the local rulers to estimate measurement uncertainty.

Use the external camera. A digital screenshot only shows the reference.
Keep the entire panel and some bezel in frame. On screens at least
480 by 480, the square markers are centred 80 pixels from each outermost
pixel, clockwise from the top left with one through four gold dots.
Coordinates start at zero. Rectify the photographed markers to the native
screen dimensions. Compare the long straight edges with the expected
border before interpreting the corners. Check the ruler ticks locally
for lens distortion. Glare, a trusted mark, a cropped edge or a blurred
line is reason to repeat the shot. Keep the previous safe bounds until
the measured arc and the actual labels have both been checked.
