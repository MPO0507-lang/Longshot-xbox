# hos-audio-dsp

The audio renderer's mixing loops on host code (`HOS_NATIVE_AUDIO_DSP`, on by default): the kernels `host/nn_audio.c`
calls in place of its own C loops. Each gives its C loop's bits exactly (the same operations in the same order; the
game's C is built with no contraction), so a run with the switch at 0 sounds as one with it on, the mixer's state is the
same fields either way, and `HOS_AB` may flip it between two frames. With 0 the mixer runs its C loops alone, which
stay in `host/nn_audio.c` as they were.

It owns no state: the voices, mixes, filters and limiter stay the mixer's, and each call takes and gives back what its
loop reads and writes.

## Main parts

- `src/voice.rs`: a voice's run, the output samples that take their source frames from one wave buffer, in one call.
  `plan` steps the position as the C does (carried as the sum, so a step is one add), the frames are decoded into a line
  (`sample` for PCM16, `Adpcm`), and each sample is read from the line (`output`, within the plan's loop for the first
  channel; `interpolate` for the others). The mixer steps the samples at a wave buffer's ends itself, and the formats a
  run does not take (PCM8, float, ADPCM of more than one channel).
- `src/lib.rs`: the flat loops. `mix_ramp`, `mix_gain`, `mix_gain2` (a buffer into another under a gain), `silent` (a
  channel of zeros, which the mixer then leaves out of the mixes), `biquad` (a voice's or a splitter route's filter),
  `biquad_q14`, `to_pcm32`, `from_pcm32` (a mix's biquad filter effect and the effects' edges), `limit` and `to_s16` (the
  light limiter and the PCM16 for the device).
- `src/ffi.rs`: the C side, `hos_audio_dsp_*` (`host/audio_dsp.h`): the only `unsafe`, slices made of the mixer's
  buffers and the reads of the game's wave data.

Not here, and why: the reverb's and the delay's lines and the I3DL2 reverb stay in C. They are recurrences over their
own state in fixed point, with nothing for a flat loop to gain, and their states are C structures with their own
memory. An enabled filter whose coefficients pass the signal through is still run: its state takes the signal's signed
zeros, so leaving it out would not be the same bits.

## Used by / uses

Used by `host/nn_audio.c`, through `longshot-rs` (the game's one static library). Uses nothing but `core`.

## Tests

```
cargo test -p hos-audio-dsp
python -I -B tests/test_audio_native_dsp.py [--cc clang] [--cargo cargo] [--march x86-64-v3]
```

The first holds each kernel to its C loop written out a sample at a time in Rust: steps below, at and above 1 and 40 000
made-up ones, every channel count, wave buffers that end within a frame, zero gains, clipping, values that are not
numbers, denormals, and a ramp and a decoder broken on purpose, which must not pass.

The second is the mixer itself: `host/nn_audio.c` from its constants to `render_frame`'s end compiled around authored
voices, run with the switch off, on and flipped every frame, every PCM sample and the state after every frame compared;
six changes that break it must each fail. It then times a frame of 64 voices both ways (2026-12-10, a Ryzen 7 5700X3D,
both sides built for x86-64-v3: 225 us on the C loops, 99 us on the kernels).
