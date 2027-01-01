# 267 — The camera application and a gallery: photos and videos taken, browsed, viewed and played

**Type:** main task, tools · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (steps 1 to 3 done, 2026-12-24) · **Blocked by:** — for the player; a trial with a real camera through [158](158-video-capture.md)'s UVC driver, and the boards' own cameras (`MOB`); the camera's controls in `video.wit` (`KRN`) · **Roadmap:** track G (user services; sight) · **Constitution:** MC-3.1, MC-4.1, MC-5.1, MC-11.3, MC-11.11, MC-12.1, MC-12.3

**Recorded by:** the tools track, 2026-12-13, at the maintainer's request: an application to control the camera, for photos and videos, and a gallery.

## Problem

**`camera`** (158, `docs/tools/README.md` section 4.12) is a tool, not a camera application.
- It shows the stream, writes one still as BMP with `-s` and records an AVI of Motion JPEG frames with `-t`.
- It takes its file names on the command line.
- It has no shutter key, no timer, no photo and video modes, no JPEG photos and no sound in a video.

**There is no gallery.**
- Nothing lists the pictures and videos on a disk as pictures.
- Nothing opens one at its size, zooms it or plays a video.
- Only `wm`'s background can show a BMP, PNG or JPEG, and only as the desktop.

**What exists to build on:**
- in `libmind`: `jpegdec`, `jpeg` (the encoder), `png`, `avi` (Motion JPEG), `video` and `uvc`;
- the video gateway `video_gw` with the camera mark (158);
- `screenshot` and `record`.

## Plan

**The camera application.** `camera` grows a screen of its own when it is started without a file.
- **Photo and video modes**, switched by a key and a click:
  - a shutter (Space or Enter, or a click), with a self-timer of 3 or 10 s;
  - in video, start and stop, the time recorded and the space left.
- **Photos** are written as JPEG at the camera's full mode, and BMP on request. Videos are written as AVI with Motion JPEG frames, with sound from the microphone once `audio_gw` serves both at once, the two in step by their capture times.
- **Files:**
  - written to `data/photos/` and `data/videos/`, named by date and time (`2026-12-13_1423_07.jpg`);
  - each with its camera, mode and time in a small sidecar (`.json`) until the store's assertions (track B) hold them.
- **The camera's controls**, where `video.wit` offers them:
  - the camera and its mode (as `-c` and `-m` do now);
  - exposure, white balance, focus and zoom, as UVC's controls. Each is a request to `KRN` for `video.wit`, numbered in its turn.
- **Who gets the camera** stays the gateway's rule: the camera mark shows while a stream is open, and the shell lends the client to the program started for it (158).

**The gallery.** A new program, `gallery`, in a `wm` window or full screen.
- **The grid:**
  - thumbnails of the pictures and videos under a directory (by default `data/photos/` and `data/videos/`), newest first;
  - by date, by folder, and later by the store's tags. A gallery is a view over objects, not a tree of its own (MC-4.1).
- **Thumbnails:**
  - made once and kept in `data/apps/gallery/cache/`, checked by the file's size and time;
  - decoded a row at a time, so a large picture is never held whole.
- **The viewer:**
  - a picture at its size or fitted, zoomed and moved with keys, the mouse and a trackpad's pinch;
  - the next and the previous, turning by 90°, and a slide show;
  - BMP, PNG and JPEG first, then GIF and WebP. Each decoder is an adapter of one file, with no file system or device of its own (MC-11.3, MC-11.11).
- **The player:**
  - AVI with Motion JPEG played at its rate, with pause, a step a frame and seeking by its index;
  - its sound through `audio_gw` once the AVI carries it.

  Other video formats are separate tasks, named when wanted.
- **Files:** delete (to a trash kept 30 days), rename, copy to another disk, and open with another program (`fm`, `read`).

**In order:**
1. the gallery's grid and the picture viewer on BMP, PNG and JPEG;
2. the camera application's modes, shutter, timer and JPEG photos on the synthetic source;
3. the player for `camera`'s and `record`'s AVIs;
4. a real camera, as soon as 158's UVC driver is in `main`;
5. sound in videos, GIF and WebP, and the camera's controls.

**Progress.**
- **Step 1 is done** ([267-APP-0281](../issues-done/267-APP-0281-gallery-shows-the-pictures-on-the-disk.done), 2026-12-24): `gallery` with the grid, the viewer, a slide show, names and the trash. Its thumbnails are in the program's own directory, `system/own/gallery/`, and not under `data/apps/`.
- **GIF pictures** came with [000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done), and those that move with [267-APP-0389](../issues-done/267-APP-0389-moving-gifs-in-gallery.done) (2026-12-31).
- **WebP pictures**, those that move too, came with [000-APP-0391](../issues-done/000-APP-0391-webp-pictures.done) (2026-12-31).
- **Left of the gallery:**
  - copying to another disk (the program has only the directory of the pictures), opening with another program;
  - a trackpad's pinch;
  - buttons as high as `wm`'s own targets on a phone's screen (they take 64 pixels at 200 %, `wm`'s 72).
- **The tiles have three sizes** ([267-APP-0399](../issues-done/267-APP-0399-tiles-of-three-sizes-in-gallery.done), 2026-12-31): on a screen of a phone's size three stand side by side, where there was one.
- **Step 2 is done** ([267-APP-0282](../issues-done/267-APP-0282-camera-takes-photos-and-videos.done), 2026-12-24): `camera` without a file is an application with photo and video modes, a shutter, a timer, JPEG photos with EXIF and videos with the microphone's sound, each with a `.json` beside it, on the synthetic source. `gallery` finds its photos in the QEMU check. The microphone's sound, a part of step 5, came with it.
- **Step 3 is done** ([267-APP-0283](../issues-done/267-APP-0283-gallery-plays-videos.done), 2026-12-24): `gallery` lists and plays Motion JPEG videos in AVI with their sound, those of `camera` and `record` and of other writers.
- **JPEGs are decoded twice as fast or more** ([267-APP-0284](../issues-done/267-APP-0284-jpegs-decoded-faster.done), 2026-12-24), pixel for pixel as before: a video of 1920 × 1080 at 30 frames a second is now within reach of one core of a 2.1 GHz Xeon.
- **The whole suites on all of it** (2026-12-24, merged with `main` of round 257 and with 257-APP-0287; QEMU x86-64 without KVM, 4 CPUs): `edit`, `tools`, `shell`, `tablet`, `wm`, `audio`, `vfs`, `store`, `normal` and `cameras` pass.
- **Files are read in a worker** ([267-APP-0336](../issues-done/267-APP-0336-gallery-reads-files-in-a-worker.done), 2026-12-25): pictures and videos are decoded by a copy of `gallery` that has the bytes of one file and nothing else, and the next picture is shown while one is read.
- **Several pictures at once, and folders** ([267-APP-0395](../issues-done/267-APP-0395-several-pictures-at-once-in-gallery.done), 2026-12-31): marked by a key, the right button or a press, they go into the trash, back, away for good or into a folder together.
- **A turn given by hand is kept** ([267-APP-0396](../issues-done/267-APP-0396-turns-given-by-hand-kept-in-gallery.done), 2026-12-31), of a picture and of a video, for the next time and wherever `gallery` puts the file; the file stays as it was.
- **The next picture is read ahead** ([267-APP-0397](../issues-done/267-APP-0397-the-next-picture-read-ahead-in-gallery.done), 2026-12-31), and no key waits for a large file.
- **A video goes faster and slower** ([267-APP-0402](../issues-done/267-APP-0402-videos-faster-and-slower-in-gallery.done), 2026-12-31), from half its speed to twice, its sound at its own pitch.
- **A video of over a gigabyte is played to its end** ([267-APP-0404](../issues-done/267-APP-0404-large-videos-played-to-their-end.done), 2026-12-31): the further parts of an OpenDML file.
- **Left of the player:** other codecs.
- **Left of the application:** the camera's controls; a trial with a real camera and a real microphone; buttons of a size for a finger on a phone's screen.

**Budgets:** the gallery's memory and its cache are its own quotas (MC-5.1). The cache is cut oldest first when full, and says so.

## Acceptance criteria

- **Host tests:**
  - the thumbnail cache (made, reused, remade after a change);
  - the decoders on a stated corpus, including malformed files refused without a crash;
  - the AVI reader against `record`'s writer;
  - the file names and sidecars.
- **A QEMU suite `gallery`:**
  - three photos taken by `camera` on the synthetic source, found in the gallery, opened and compared pixel for pixel with the pattern;
  - a video recorded and played back, its frames counted;
  - a picture deleted and restored from the trash.
- **On a machine with a camera** (MC-12.1), once 158's driver is there: a photo and a video taken on the MacBook Pro or a board, named in the issue.
- **Docs:** `docs/tools/README.md` section 4.12 and a section for `gallery`, in English and Russian.

## Related

[158](158-video-capture.md) (cameras, `video_gw`, `camera`), [093](../issues-done/093-screen-recording.done) (`record`), [000-APP-0050](../issues-done/000-APP-0050-wm-background-pictures-and-pattern-settings.done) (the decoders' first use), [268](268-an-audio-player.md) (the player's sound).
