# Changing a music file's rate to 48 kHz in integers

What [268-APP-0254](../issues-done/268-APP-0254-a-music-resampler.done) chose and measured for `mind::resample` (`libmind/src/resample.rs`).

## The method

- **A polyphase windowed sinc.**
  - Changing `from` to `to` is upsampling by L = to / gcd and downsampling by M = from / gcd. Output n needs the filter at phase (n × M) mod L.
  - For 48 kHz output, the common rates need few phases: 8 kHz needs 6, 11.025 kHz 640, 16 kHz 3, 22.05 kHz 320, 32 kHz 3, 44.1 kHz 160, 88.2 kHz 80, 96 kHz 1 and 192 kHz 1.
  - An odd rate has as many phases as the output rate, 48 000 for 44 099 Hz. Its table is held at 1024 phases and interpolated linearly between them.
- **The band edges.**
  - The cutoff is half the lower of the two rates.
  - The passband ends at min(20 kHz, 45.352 % of the lower rate).
  - The stopband starts at the lower rate less the passband's edge. That is where an image (upsampling) or an alias (downsampling) of a passband tone begins to fall back into the passband.
- **Kaiser's design formulas** (Kaiser, 1974; as in Oppenheim and Schafer, *Discrete-Time Signal Processing*):
  - β = 0.1102 × (A − 8.7) for an attenuation of A dB above 50 dB;
  - length = (A − 7.95) / (14.36 × Δf / fs) + 1, with Δf / fs the transition's width in input samples.

  For A = 100 dB this gives 70 taps a phase from 44.1 kHz, and 156 from 192 kHz.
- **Integers at run time.** Programs on MIND Core are built without hardware floating point (`x86_64-unknown-none`, `aarch64-unknown-none-softfloat`).
  - Coefficients are Q30 in an i32, samples 24-bit in an i32, and products are summed in an i64.
  - Each row sums to exactly 2^30, the rounding's remainder put on its centre tap, so DC passes unchanged.
- **Cheap tables in soft floating point.**
  - The Kaiser window I0(β√(1−x²)) is a power series in 1 − x², so it is tabulated in x² at 4097 points without a square root and interpolated linearly. The error is under 2·10⁻⁷ of the window.
  - sin(a(d − φ)) is taken from the sines and cosines of ad (once per tap) and aφ (once per row).

## What was measured

In this track's container (x86-64), with `tests/resample_host.rs` (debug assertions on) and a benchmark built with `rustc -O`, 2026-12-23:
- **The passband** was flat within 0.00006 dB at worst (96 kHz) and 0.00003 dB from 44.1 kHz.
- **Images and aliases:**
  - from 44.1 kHz, everything but the tone was 109 to 122 dB down for tones of 1 to 20 kHz;
  - from 96 kHz, tones of 28 to 47 kHz were 106 to 110 dB down.
- **Speed,** stereo, 10 s of input:
  - 214 times real time from 44.1 kHz, its table in 0.2 ms;
  - 116 times from 192 kHz;
  - 96 times from 44 099 Hz.

  These are host figures with hardware floating point for the table. A board's figures are not measured.
