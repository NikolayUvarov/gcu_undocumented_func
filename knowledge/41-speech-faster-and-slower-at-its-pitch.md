# Speech played faster and slower at its own pitch

What [269-APP-0271](../issues-done/269-APP-0271-rec-plays-renames-and-keeps-its-recordings.done) learned while writing `mind::stretch` (`libmind/src/stretch.rs`), by which `rec` plays a recording at 0.5 to 2 times its speed.

## The method

WSOLA, as W. Verhelst and S. Hermans describe it ("Waveform similarity overlap-add (WSOLA) for time-scale modification of speech", ICASSP 1993). Pieces of the sound are laid one after another, nearer together or farther apart than they were. Each is taken from where, near its due place, the waveform is most like what followed the piece before, and is faded in over that. No Fourier transform and no pitch detection are needed, and integers are enough. The code was written from that description; no other program's source was used.

What `mind::stretch` takes, at any rate:

| | Milliseconds | Why |
|---|---|---|
| A piece | 40 | several periods of a voice, and shorter than a sound of speech |
| The fade between two | 10 | |
| The search for the best place | 15 | a period of a voice of 70 Hz fits it |

The likeness is the correlation divided by the root of the energy there: without the division a louder place is taken for a likelier one. The search compares every sixth frame first, then every frame about the best place found.

## What it gives

`tests/stretch_host.rs`, on the host, at 48 kHz:

- **Pitch:** tones of 80, 140, 440, 1000 and 3000 Hz stay within 0.3 % at nine speeds from 50 to 200 %.
- **A voice's pulses,** 100 a second, stay 10 ms apart to within 2 samples of 480, and none is lost or doubled beyond 3 % of them.
- **No clicks:** no step between two samples is more than a quarter above the tone's own steepest.
- **Length:** within 80 ms of what the speed says. What is left at the end, up to a piece, a search and a fade (65 ms), is given as it is.
- **At 100 %** the sound comes out sample for sample, because each piece then follows the one before with no search.

In QEMU (x86-64, TCG, 4 CPUs) `rec_list_check` heard a recording whose second k is a tone of 1000 + 50 k Hz: at twice the speed each tone lasted 0.50 to 0.54 s at its own pitch, and the device never ran dry.

## What was not checked

- How real speech sounds: no person has listened to it. Tones and pulses say nothing about how natural it is.
- Music: pieces of 40 ms are chosen for one voice, and chords are expected to suffer (a guess, from the method).
- The time it takes on a real machine.

## A trap in the test

The first count of a voice's pulses gave twice as many as there were. Each pulse was a ring at 700 Hz whose first two peaks, 10,800 and 7,000, were both above the test's threshold of 6,000. The sound was right; the threshold is 8,500 now.
