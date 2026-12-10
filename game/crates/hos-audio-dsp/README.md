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
  `plan` steps the position as the C does (carried as the sum, so a step is one add) and says how many source frames
  the run takes; those, and no others, are read from the wave buffer and decoded into a line (`sample` for PCM16,
  `Adpcm`), and each channel's samples are read from the line (`interpolate`). The mixer steps the samples at a wave buffer's ends itself, and the formats a
  run does not take (PCM8, float, ADPCM of more than one channel).
- `src/lib.rs`: the flat loops. `mix_ramp`, `mix_gain`, `mix_gain2` (a buffer into another under a gain), `silent` (a
  channel of zeros, which the mixer then leaves out of the mixes), `biquad` (a voice's or a splitter route's filter),
  `biquad_q14`, `to_pcm32`, `from_pcm32` (a mix's biquad filter effect and the effects' edges), `limit` and `to_s16` (the
  light limiter and the PCM16 for the device).
- `src/ffi.rs`: the C side, `hos_audio_dsp_*` (`host/audio_dsp.h`): the only `unsafe`. Slices are made of the mixer's
  own buffers; a voice's output frame, which the mixer does not clear, is borrowed as `MaybeUninit` and only written;
  the game's wave data is never borrowed, but loaded through its pointer, each byte once, the frames a run takes alone
  (`nn::audio` has the game leave a wave buffer's data alone from the append to the release).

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
    [--c-march x86-64-v3] [--rust-cpu x86-64]
```

The first holds each kernel to its C loop written out a sample at a time in Rust: steps below, at and above 1 and 40 000
made-up ones, every channel count, wave buffers that end within a frame, zero gains, clipping, values that are not
numbers, denormals, and a ramp and a decoder broken on purpose, which must not pass.

The second is the mixer itself: `host/nn_audio.c` from its constants to `render_frame`'s end compiled around authored
voices, run with the switch off, on and flipped every frame, every PCM sample and the state after every frame compared;
six changes that break it must each fail. The fixture runs without the shell's `HOS_` switches. It then times a frame
of 64 voices both ways, in turn, on a monotonic clock, and prints the medians and every round.

Each side's CPU level is its own: `--c-march` for the C, `--rust-cpu` for the kernels, `--march` for both. A release
compiles the C for x86-64-v3 and carries its Rust at Rust's baseline (`scripts/longshot_builder.py`), so the pairing
players run is the first below; a build from the checkout gives the Rust the C's level (the builder's `rust.rs`), the
second. 2026-12-10, a Ryzen 7 5700X3D, Windows, llvm-mingw 20261104's clang, Rust 1.99.1, us for a frame:

| built as | the C loops, median | the kernels, median | |
| --- | --- | --- | --- |
| a release: `--c-march x86-64-v3 --rust-cpu x86-64` | 220.8 | 149.7 | 1.47x |
| both at v3: `--march x86-64-v3` | 224.4 | 130.2 | 1.72x |

| built as | the C loops, each round | the kernels, each round |
| --- | --- | --- |
| a release | 222.2 220.8 220.2 220.4 232.8 | 148.5 149.4 149.7 150.2 162.8 |
| both at v3 | 224.4 231.0 226.4 218.7 216.9 | 130.2 129.7 131.4 130.4 128.6 |

These are the last of four runs of each, taken in turn; the PC was busier in the earlier ones. All four medians, in the
order run: a release, 283.6, 240.1, 223.7, 220.8 on the C loops and 195.2, 156.4, 160.2, 149.7 on the kernels (1.45x,
1.54x, 1.40x, 1.47x); both at v3, 225.5, 222.8, 227.1, 224.4 and 136.6, 133.0, 131.3, 130.2 (1.65x, 1.68x, 1.73x,
1.72x). The C is the same build in both, so its spread between them is the PC's. At the baseline the kernels are 15
to 22 % slower than at v3 in the three quieter runs, and still ahead of the C loops in every run, by 1.40x at the least.

The kernels read a wave buffer's frames only after the steps say which ones the run takes, which costs the first
channel its place inside the stepping loop (99 us before, both at v3).
