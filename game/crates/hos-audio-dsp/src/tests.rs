//! Each kernel against its C loop written out a sample at a time (the loops of host/nn_audio.c, in Rust), on the
//! values that go wrong first: zero gains, steps below, at and above 1, clipping, values that are not numbers,
//! denormals. `tests/test_audio_native_dsp.py` compares with the C itself, in the mixer.
#![allow(unsafe_code)]
// (the C's loops are written here as the C writes them: by index)
#![allow(clippy::needless_range_loop)]

use std::time::Instant;

use crate::ffi::{FORMAT_ADPCM, FORMAT_PCM16, VoiceRun, hos_audio_dsp_voice_run};
use crate::voice::{self, RUN_SRC};

const FRAME: usize = 240;

/// A small generator (xorshift): the same samples every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// -1 up to 1.
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 8388608.0 - 1.0
    }
    fn samples(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.unit()).collect()
    }
}

/// Samples with what a mix can hold at its worst among them.
fn hard(rng: &mut Rng, n: usize) -> Vec<f32> {
    let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.0, 0.0, 1e-42, -1e-42, f32::MAX, f32::MIN, 3.5e9, -3.5e9];
    (0..n)
        .map(|i| if i % 7 == 3 { odd[(rng.next() % odd.len() as u64) as usize] } else { rng.unit() * 70000.0 })
        .collect()
}

/// The same value: the same bits (a zero's sign too), or both not a number. Which NaN an operation gives (its sign,
/// its payload) is the compiler's and the CPU's to choose, and a scalar loop and a vector one may choose apart: the
/// sound is the same.
fn assert_f32_eq_nan_class(a: f32, b: f32) {
    assert!(
        (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits(),
        "{a} ({:#010x}) is not {b} ({:#010x})",
        a.to_bits(),
        b.to_bits()
    );
}

/// The samples' bits, to compare two buffers by: every NaN as the one NaN ([`assert_f32_eq_nan_class`]'s rule).
fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| if x.is_nan() { f32::NAN.to_bits() } else { x.to_bits() }).collect()
}

#[test]
fn nans_compare_by_class_and_the_rest_by_bits() {
    let other_nan = f32::from_bits(0xFFC0_1234);
    assert_f32_eq_nan_class(f32::NAN, other_nan);
    assert_eq!(bits(&[f32::NAN, 1.0]), bits(&[other_nan, 1.0]));
    assert_ne!(bits(&[0.0]), bits(&[-0.0]));
    assert_ne!(bits(&[f32::NAN]), bits(&[f32::INFINITY]));
    assert!(std::panic::catch_unwind(|| assert_f32_eq_nan_class(0.0, -0.0)).is_err());
    assert!(std::panic::catch_unwind(|| assert_f32_eq_nan_class(f32::NAN, 1.0)).is_err());
}

// ---- the C loops, a sample at a time ----

fn c_mix_ramp(dst: &mut [f32], src: &[f32], g0: f32, dg: f32) {
    for i in 0..dst.len() {
        dst[i] += src[i] * (g0 + dg * (i as i32 + 1) as f32);
    }
}

fn c_biquad(samples: &mut [f32], b: [f32; 3], a: [f32; 2], z: &mut [f32; 2]) {
    let (mut z0, mut z1) = (z[0], z[1]);
    for s in samples.iter_mut() {
        let x = *s;
        let y = b[0] * x + z0;
        z0 = b[1] * x + a[0] * y + z1;
        z1 = b[2] * x + a[1] * y;
        *s = y;
    }
    if !z0.is_finite() || !z1.is_finite() {
        z0 = 0.0;
        z1 = 0.0;
        samples.fill(0.0);
    }
    *z = [z0, z1];
}

/// fx_pcm, with lrintf's rounding (to nearest, ties to even) worked in double: a float x 32768 is exact there.
fn c_fx_pcm(sample: f32) -> i32 {
    let s = sample * 32768.0;
    if s.is_nan() {
        0
    } else if s >= 2147483520.0 {
        i32::MAX
    } else if s <= -2147483648.0 {
        i32::MIN
    } else {
        let (d, down) = (f64::from(s), f64::from(s).floor());
        let nearest = match d - down {
            f if f < 0.5 => down,
            f if f > 0.5 => down + 1.0,
            _ if down % 2.0 == 0.0 => down,
            _ => down + 1.0,
        };
        nearest as i32
    }
}

fn c_s16(sample: f32) -> i16 {
    let mut a = sample * 32767.0;
    if a.is_nan() {
        a = 0.0;
    }
    a.clamp(-32768.0, 32767.0).trunc() as i32 as i16
}

/// A voice on one wave buffer, as render_voice and next_source_frame step it: a sample, then a frame, at a time.
struct CVoice {
    data: Vec<u8>,
    format: i32,
    channels: usize,
    pos: i64,
    end: i64,
    frac: f64,
    prev: [f32; 8],
    cur: [f32; 8],
    coefs: [i16; 16],
    yn1: i16,
    yn2: i16,
}

impl CVoice {
    fn adpcm_sample(&mut self, s: i64) -> i16 {
        let (frame, at) = ((s / 14) as usize, (s % 14) as usize);
        if frame * 8 + 8 > self.data.len() {
            return 0;
        }
        let (header, byte) = (self.data[frame * 8], self.data[frame * 8 + 1 + at / 2]);
        let mut nibble = i32::from(if at & 1 == 1 { byte & 0xF } else { byte >> 4 });
        if nibble >= 8 {
            nibble -= 16;
        }
        let (idx, scale) = (usize::from((header >> 4) & 7), 1i32 << (header & 0xF));
        let (c1, c2) = (i32::from(self.coefs[idx * 2]), i32::from(self.coefs[idx * 2 + 1]));
        let val =
            ((nibble * scale) << 11).wrapping_add(c1 * i32::from(self.yn1)).wrapping_add(c2 * i32::from(self.yn2));
        let val = (val.wrapping_add(1024) >> 11).clamp(-32768, 32767) as i16;
        self.yn2 = self.yn1;
        self.yn1 = val;
        val
    }

    fn source_frame(&mut self, s: i64) -> [f32; 8] {
        let mut out = [0.0f32; 8];
        if self.format == FORMAT_PCM16 {
            let off = s as usize * self.channels * 2;
            if off + self.channels * 2 <= self.data.len() {
                for (ch, o) in out.iter_mut().enumerate().take(self.channels) {
                    let at = off + ch * 2;
                    *o = f32::from(i16::from_le_bytes([self.data[at], self.data[at + 1]])) * (1.0 / 32768.0);
                }
            }
        } else {
            out[0] = f32::from(self.adpcm_sample(s)) * (1.0 / 32768.0);
        }
        out
    }

    /// Output samples from `first` until the frame is full or the wave buffer ends; how many were written.
    fn render(&mut self, out: &mut [[f32; FRAME]; 8], first: usize, step: f64, vol0: f32, dvol: f32) -> usize {
        for i in first..FRAME {
            // (the frames this sample takes: none past the end, where the mixer goes on to the next wave buffer)
            let mut f = self.frac + step;
            let mut takes = 0;
            while f >= 1.0 {
                f -= 1.0;
                takes += 1;
            }
            if self.pos + takes > self.end {
                return i - first;
            }
            self.frac += step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                self.prev = self.cur;
                let frame = self.source_frame(self.pos);
                self.cur[..self.channels].copy_from_slice(&frame[..self.channels]);
                self.pos += 1;
            }
            let (t, gain) = (self.frac as f32, vol0 + dvol * (i as i32 + 1) as f32);
            for ch in 0..self.channels {
                out[ch][i] = (self.prev[ch] + (self.cur[ch] - self.prev[ch]) * t) * gain;
            }
        }
        FRAME - first
    }
}

/// The kernel on the same voice: runs until the frame is full or the kernel gives no more.
fn native_render(v: &mut CVoice, out: &mut [[f32; FRAME]; 8], first: usize, step: f64, vol0: f32, dvol: f32) -> usize {
    let mut i = first;
    while i < FRAME {
        let mut run = VoiceRun {
            data: v.data.as_ptr(),
            size: v.data.len() as u64,
            pos: v.pos,
            end: v.end,
            frac: v.frac,
            step,
            prev: v.prev.as_mut_ptr(),
            cur: v.cur.as_mut_ptr(),
            coefs: v.coefs.as_ptr(),
            out: out.as_mut_ptr().cast(),
            stride: FRAME as i32,
            first: i as i32,
            count: (FRAME - i) as i32,
            format: v.format,
            channels: v.channels as i32,
            vol0,
            dvol,
            yn1: v.yn1,
            yn2: v.yn2,
        };
        // SAFETY: the voice's own buffers, of the sizes the run names.
        let n = unsafe { hos_audio_dsp_voice_run(&mut run) };
        if n <= 0 {
            break;
        }
        (v.pos, v.frac, v.yn1, v.yn2) = (run.pos, run.frac, run.yn1, run.yn2);
        i += n as usize;
    }
    i - first
}

fn voice(rng: &mut Rng, format: i32, channels: usize, frames: usize, start: i64) -> CVoice {
    let bytes = if format == FORMAT_PCM16 { frames * channels * 2 } else { frames.div_ceil(14) * 8 };
    let mut data: Vec<u8> = (0..bytes).map(|_| rng.next() as u8).collect();
    if format == FORMAT_ADPCM {
        for frame in data.as_chunks_mut::<8>().0 {
            frame[0] &= 0x7B; // (a scale up to 11, as an encoder writes; the exponent 12 and over is tried apart)
        }
    }
    let mut coefs = [0i16; 16];
    for c in coefs.iter_mut() {
        *c = (rng.next() % 4096) as i16 - 2048;
    }
    let mut v = CVoice {
        data,
        format,
        channels,
        pos: start,
        end: frames as i64,
        frac: 0.0,
        prev: [0.0; 8],
        cur: [0.0; 8],
        coefs,
        yn1: (rng.next() as i16) / 4,
        yn2: (rng.next() as i16) / 4,
    };
    for ch in 0..channels {
        v.prev[ch] = rng.unit();
        v.cur[ch] = rng.unit();
    }
    v
}

fn clone(v: &CVoice) -> CVoice {
    CVoice { data: v.data.clone(), ..*v }
}

/// The voice rendered both ways over several frames: the same samples, the same state.
fn same_voice(mut c: CVoice, step: f64, what: &str) {
    let mut n = clone(&c);
    let mut frac = 0.37;
    for frame in 0..6 {
        c.frac = frac;
        n.frac = frac;
        let (vol0, dvol) = if frame == 2 { (0.0, 0.0) } else { (0.25 * frame as f32, 0.001 * (frame as f32 - 2.5)) };
        let (mut co, mut no) = ([[0.0f32; FRAME]; 8], [[0.0f32; FRAME]; 8]);
        let first = frame * 17 % 40;
        let cn = c.render(&mut co, first, step, vol0, dvol);
        let nn = native_render(&mut n, &mut no, first, step, vol0, dvol);
        assert_eq!(cn, nn, "{what}: samples in frame {frame}");
        for ch in 0..c.channels {
            assert_eq!(bits(&co[ch]), bits(&no[ch]), "{what}: frame {frame} channel {ch}");
        }
        assert_eq!((c.pos, c.frac.to_bits(), c.yn1, c.yn2), (n.pos, n.frac.to_bits(), n.yn1, n.yn2), "{what}: state");
        assert_eq!(
            (bits(&c.prev[..c.channels]), bits(&c.cur[..c.channels])),
            (bits(&n.prev[..n.channels]), bits(&n.cur[..n.channels]))
        );
        frac = c.frac;
    }
}

const STEPS: [f64; 9] = [0.011, 0.5, 32000.0 / 48000.0, 0.999999, 1.0, 44100.0 / 48000.0 * 1.3, 2.0, 3.71, 255.9];

#[test]
fn voice_run_pcm16_is_the_c_loop() {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    for step in STEPS {
        for channels in [1, 2, 6, 8] {
            for start in [0, 5] {
                let v = voice(&mut rng, FORMAT_PCM16, channels, 5000, start);
                same_voice(v, step, &format!("pcm16 x{channels} step {step} from {start}"));
            }
        }
    }
}

#[test]
fn voice_run_adpcm_is_the_c_loop() {
    let mut rng = Rng(0xD1B54A32D192ED03);
    for step in STEPS {
        for start in [0, 5, 13, 14, 27] {
            let v = voice(&mut rng, FORMAT_ADPCM, 1, 7000, start);
            same_voice(v, step, &format!("adpcm step {step} from {start}"));
        }
    }
    // (every header an encoder could not write: scales that pass 16 bits, sums that wrap)
    let mut v = voice(&mut rng, FORMAT_ADPCM, 1, 7000, 3);
    for (i, b) in v.data.iter_mut().enumerate() {
        *b = (i * 37 + 11) as u8 | if i % 8 == 0 { 0x0C } else { 0 };
    }
    v.coefs = [i16::MIN, i16::MIN, i16::MAX, i16::MAX, -1, 1, 0, 0, 2048, -2048, 30000, -30000, 7, 9, -32768, 32767];
    (v.yn1, v.yn2) = (i16::MIN, i16::MIN);
    same_voice(v, 1.37, "adpcm, wild headers");
}

#[test]
fn voice_run_stops_at_the_end_and_at_the_data() {
    let mut rng = Rng(7);
    // (the wave buffer ends inside the frame: the run stops before the sample that would pass it)
    for (format, channels) in [(FORMAT_PCM16, 2), (FORMAT_ADPCM, 1)] {
        let mut v = voice(&mut rng, format, channels, 100, 0);
        let mut c = clone(&v);
        let (mut co, mut no) = ([[0.0f32; FRAME]; 8], [[0.0f32; FRAME]; 8]);
        let (cn, nn) = (c.render(&mut co, 0, 0.9, 1.0, 0.0), native_render(&mut v, &mut no, 0, 0.9, 1.0, 0.0));
        assert!(cn > 100 && cn < FRAME && cn == nn, "{cn} {nn}");
        assert_eq!((c.pos, bits(&co[0])), (v.pos, bits(&no[0])));
        assert_eq!(native_render(&mut v, &mut no, cn, 0.9, 1.0, 0.0), 0, "a sample past the end is not the kernel's");
    }
    // (the data shorter than the end names: the kernel stops where the data does, and the C gives silence from there)
    let mut v = voice(&mut rng, FORMAT_PCM16, 1, 50, 0);
    v.end = 500;
    let mut out = [[0.0f32; FRAME]; 8];
    assert_eq!(native_render(&mut v, &mut out, 0, 1.0, 1.0, 0.0), 50);
    assert_eq!(v.pos, 50);
    // (what the kernel does not take: left untouched)
    for (what, edit) in [
        ("float samples", (|v: &mut CVoice, _: &mut f64| v.format = 5) as fn(&mut CVoice, &mut f64)),
        ("stereo ADPCM", |v, _| (v.format, v.channels) = (FORMAT_ADPCM, 2)),
        ("nine channels", |v, _| v.channels = 9),
        ("a position before the buffer", |v, _| v.pos = -1),
        ("a step of 0", |_, step| *step = 0.0),
        ("a step that is not a number", |_, step| *step = f64::NAN),
        ("an endless step", |_, step| *step = f64::INFINITY),
        ("a step past the line", |_, step| *step = 300.0),
        ("a fraction of 1", |v, _| v.frac = 1.0),
    ] {
        let mut v = voice(&mut rng, FORMAT_PCM16, 1, 500, 0);
        let mut step = 1.0;
        edit(&mut v, &mut step);
        let (pos, frac) = (v.pos, v.frac);
        assert_eq!(native_render(&mut v, &mut out, 0, step, 1.0, 0.0), 0, "{what}");
        assert_eq!((v.pos, v.frac.to_bits()), (pos, frac.to_bits()), "{what}");
    }
}

#[test]
fn plan_takes_no_more_than_it_may() {
    let p = voice::plan(0.0, 1.0, 1000, 1000);
    assert_eq!((p.out, p.src), (voice::RUN_OUT, voice::RUN_OUT));
    let p = voice::plan(0.5, 200.0, 100_000, 240);
    assert!(p.src <= RUN_SRC && p.out == 2, "{} {}", p.src, p.out);
    let p = voice::plan(0.25, 0.25, 0, 240);
    assert_eq!((p.out, p.src, p.frac), (2, 0, 0.75), "the samples before the first frame taken");
    assert_eq!((&p.at[..2], &p.t[..2]), (&[0, 0][..], &[0.5f32, 0.75][..]));
    // (a whole step: the fraction stands, and every sample is still given, with the frames it has taken)
    let p = voice::plan(0.5, 2.0, 9, 240);
    assert_eq!((p.out, p.src, p.frac), (4, 8, 0.5));
    assert_eq!((&p.at[..4], &p.t[..4]), (&[2, 4, 6, 8][..], &[0.5f32; 4][..]));
}

/// The plan against the C's own stepping, on steps and fractions of every size: the same frames taken at each
/// sample, the same fraction after each (the plan carries the sum, the C the fraction).
#[test]
fn plan_is_the_c_stepping() {
    let mut rng = Rng(0xA5A5_5A5A_1234_5678);
    for round in 0..40_000 {
        let scale = [1e-6, 0.01, 0.25, 0.5, 1.0, 1.0, 2.0, 8.0, 255.0][round % 9];
        let mut step = (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * scale;
        if round % 5 == 0 {
            step = (step * 48000.0).round() / 48000.0; // (a rate over the mixer's)
        }
        if round % 11 == 0 {
            step = step.ceil(); // (a whole step)
        }
        if step <= 0.0 {
            continue;
        }
        let frac = if round % 7 == 0 { 0.0 } else { (rng.next() >> 11) as f64 / (1u64 << 53) as f64 };
        let avail = (rng.next() % 600) as usize;
        let p = voice::plan(frac, step, avail, 240);
        let (mut f, mut src) = (frac, 0);
        for i in 0..240 {
            let (mut next, mut takes) = (f + step, 0);
            while next >= 1.0 {
                next -= 1.0;
                takes += 1;
            }
            if src + takes > avail.min(RUN_SRC) {
                assert_eq!(p.out, i, "step {step} from {frac}: where it stops");
                break;
            }
            (f, src) = (next, src + takes);
            assert!(p.out > i, "step {step} from {frac}: stopped at {} of {avail}", p.out);
            assert_eq!(
                (usize::from(p.at[i]), p.t[i].to_bits()),
                (src, (f as f32).to_bits()),
                "step {step} from {frac}: sample {i}"
            );
        }
        assert_eq!((p.src, p.frac.to_bits()), (src, f.to_bits()), "step {step} from {frac}");
    }
}

#[test]
fn mixes_are_the_c_loops() {
    let mut rng = Rng(42);
    let gains = [
        (0.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0 / 240.0),
        (0.7, -0.7 / 240.0),
        (-3.0, 0.01),
        (1e-41, 1e-44),
        (f32::NAN, 0.0),
        (1e38, 1e37),
    ];
    for src in [rng.samples(FRAME), hard(&mut rng, FRAME), vec![0.0; FRAME], vec![-0.0; 3], rng.samples(1)] {
        for (g0, dg) in gains {
            let start = hard(&mut rng, src.len());
            let (mut want, mut got) = (start.clone(), start.clone());
            c_mix_ramp(&mut want, &src, g0, dg);
            crate::mix_ramp(&mut got, &src, g0, dg);
            assert_eq!(bits(&want), bits(&got), "ramp {g0} {dg}");
            let (mut want, mut got) = (start.clone(), start.clone());
            for i in 0..src.len() {
                want[i] += src[i] * g0;
            }
            crate::mix_gain(&mut got, &src, g0);
            assert_eq!(bits(&want), bits(&got), "gain {g0}");
            let (mut want, mut got) = (start.clone(), start);
            for i in 0..src.len() {
                want[i] += src[i] * g0 * 0.75;
            }
            crate::mix_gain2(&mut got, &src, g0, 0.75);
            assert_eq!(bits(&want), bits(&got), "downmix {g0}");
        }
    }
}

/// The comparison has teeth: a ramp that starts a sample early (the gain of i, not i + 1) is not the C loop.
#[test]
fn a_broken_ramp_is_caught() {
    fn broken(dst: &mut [f32], src: &[f32], g0: f32, dg: f32) {
        for (i, (d, s)) in dst.iter_mut().zip(src).enumerate() {
            *d += *s * (g0 + dg * i as f32);
        }
    }
    let mut rng = Rng(42);
    let src = rng.samples(FRAME);
    let (mut want, mut got) = (vec![0.0; FRAME], vec![0.0; FRAME]);
    c_mix_ramp(&mut want, &src, 0.2, 0.003);
    broken(&mut got, &src, 0.2, 0.003);
    assert_ne!(bits(&want), bits(&got));
    // (and a decoder that forgets its history between runs is not the C's: two runs against one)
    let v = voice(&mut rng, FORMAT_ADPCM, 1, 400, 0);
    let (mut whole, mut halves) = ([0.0f32; 200], [0.0f32; 200]);
    voice::Adpcm { coefs: v.coefs, yn1: 0, yn2: 0 }.decode(&v.data, 0, &mut whole);
    voice::Adpcm { coefs: v.coefs, yn1: 0, yn2: 0 }.decode(&v.data, 0, &mut halves[..98]);
    voice::Adpcm { coefs: v.coefs, yn1: 0, yn2: 0 }.decode(&v.data[56..], 0, &mut halves[98..]);
    assert_eq!(bits(&whole[..98]), bits(&halves[..98]));
    assert_ne!(bits(&whole), bits(&halves));
}

#[test]
fn silent_is_all_zeros_of_either_sign() {
    assert!(crate::silent(&[]) && crate::silent(&[0.0, -0.0, 0.0]));
    for odd in [1e-45, -1e-45, f32::NAN, f32::INFINITY, 1.0] {
        let mut v = vec![0.0f32; FRAME];
        v[FRAME - 1] = odd;
        assert!(!crate::silent(&v), "{odd}");
    }
    // (what the mixer leaves out for it: zeros under a gain that is a number, into a buffer that is never -0)
    let (mut buf, zeros) = ([0.0f32, 1.5, -2.0, 1e-45], [0.0f32, -0.0, 0.0, -0.0]);
    let before = bits(&buf);
    c_mix_ramp(&mut buf, &zeros, -9.9e29, 9.9e29);
    assert_eq!(before, bits(&buf));
}

#[test]
fn biquads_are_the_c_loops() {
    let mut rng = Rng(99);
    let filters: [([f32; 3], [f32; 2]); 6] = [
        ([1.0, 0.0, 0.0], [0.0, 0.0]),
        ([0.2, 0.4, 0.2], [0.5, -0.3]),
        ([0.05, 0.0, 0.0], [0.95, 0.0]),
        ([1.0, -2.0, 1.0], [1.9, -0.95]),
        ([1.0, 1.0, 1.0], [2.5, 1.5]),
        ([f32::NAN, 0.0, 0.0], [0.0, 0.0]),
    ];
    for (b, a) in filters {
        for input in [rng.samples(FRAME), hard(&mut rng, FRAME), vec![-0.0; FRAME], vec![1e-40; FRAME]] {
            let (mut zc, mut zn) = ([0.0f32, -0.0], [0.0f32, -0.0]);
            for _ in 0..3 {
                let (mut want, mut got) = (input.clone(), input.clone());
                c_biquad(&mut want, b, a, &mut zc);
                crate::biquad(&mut got, &b, &a, &mut zn);
                assert_eq!((bits(&want), bits(&zc)), (bits(&got), bits(&zn)), "{b:?} {a:?}");
            }
        }
    }
    // (a filter that ran away: silence and a state that starts over)
    let mut s = vec![1.0f32; FRAME];
    let mut z = [f32::MAX, 0.0];
    crate::biquad(&mut s, &[1.0, 1.0, 1.0], &[3.0, 3.0], &mut z);
    assert!(crate::silent(&s) && z == [0.0, 0.0]);

    for (b, a) in
        [([16384i16, 0, 0], [0i16, 0]), ([3000, 6000, 3000], [9000, -5000]), ([32767, 32767, 32767], [32767, 32767])]
    {
        let input: Vec<i32> = (0..FRAME).map(|i| (rng.next() as i32) >> (i % 20)).collect();
        let (mut sc, mut sn) = ([0.0f32; 4], [0.0f32; 4]);
        for _ in 0..3 {
            let (bf, af) = (b.map(|v| f32::from(v) / 16384.0), a.map(|v| f32::from(v) / 16384.0));
            let want: Vec<i32> = input
                .iter()
                .map(|x| {
                    let x = *x as f32;
                    let mut y = x * bf[0] + sc[0] * bf[1] + sc[1] * bf[2] + sc[2] * af[0] + sc[3] * af[1];
                    if !y.is_finite() {
                        y = 0.0;
                        sc = [0.0; 4];
                    }
                    let o = if y < -2147483648.0 {
                        i32::MIN
                    } else if y > 2147483520.0 {
                        2147483520
                    } else {
                        y as i32
                    };
                    sc = [x, sc[0], y, sc[2]];
                    o
                })
                .collect();
            let mut got = vec![0i32; FRAME];
            crate::biquad_q14(&mut got, &input, &b, &a, &mut sn);
            assert_eq!((want, bits(&sc)), (got, bits(&sn)), "{b:?} {a:?}");
        }
    }
}

#[test]
fn conversions_are_the_c_loops() {
    let mut rng = Rng(5);
    let mut src = hard(&mut rng, 4000);
    // (ties, the edges of an int32, the smallest values)
    for v in [
        0.5,
        1.5,
        2.5,
        -0.5,
        -1.5,
        -2.5,
        2147483520.0,
        2147483392.0,
        -2147483648.0,
        -2147483904.0,
        0.49999997,
        8388607.5,
    ] {
        src.push(v / 32768.0);
    }
    for v in [1.0, -1.0, 32767.0 / 32768.0, 65535.996, -65536.0, 65536.0, 1.0000001, -1.0000305] {
        src.push(v);
    }
    let mut got = vec![0i32; src.len()];
    crate::to_pcm32(&mut got, &src);
    let want: Vec<i32> = src.iter().map(|s| c_fx_pcm(*s)).collect();
    assert_eq!(want, got);
    assert_eq!(
        (c_fx_pcm(0.5 / 32768.0), c_fx_pcm(1.5 / 32768.0), c_fx_pcm(2.5 / 32768.0), c_fx_pcm(-2.5 / 32768.0)),
        (0, 2, 2, -2)
    );
    assert_eq!(
        (c_fx_pcm(f32::NAN), c_fx_pcm(65535.996), c_fx_pcm(-70000.0), c_fx_pcm(f32::INFINITY)),
        (0, i32::MAX, i32::MIN, i32::MAX)
    );

    let mut back = vec![0.0f32; got.len()];
    crate::from_pcm32(&mut back, &got);
    let want: Vec<f32> = got.iter().map(|s| *s as f32 * (1.0 / 32768.0)).collect();
    assert_eq!(bits(&want), bits(&back));

    for channels in [2usize, 6] {
        let mut planar = hard(&mut rng, channels * FRAME);
        for (i, s) in planar.iter_mut().enumerate().filter(|(i, _)| i % 7 != 3) {
            *s = if i % 5 == 0 { *s / 30000.0 } else { *s / 70000.0 }; // (most within range, some clipped)
        }
        planar[0] = 1.0;
        planar[1] = -1.0000305;
        planar[2] = 32767.9 / 32767.0;
        let mut got = vec![0i16; channels * FRAME];
        crate::to_s16(&mut got, &planar, FRAME);
        for i in 0..FRAME {
            for ch in 0..channels {
                assert_eq!(
                    got[i * channels + ch],
                    c_s16(planar[ch * FRAME + i]),
                    "{} at {i}/{ch}",
                    planar[ch * FRAME + i]
                );
            }
        }
        assert_eq!((got[0], c_s16(f32::NAN), c_s16(2.0), c_s16(-2.0)), (32767, 0, 32767, -32768));

        // the limiter, as render_frame's
        let mut planar = rng.samples(channels * FRAME);
        planar[5] = f32::NAN;
        planar[FRAME + 9] = 40.0;
        for (gain_in, threshold, gain_out) in [(1.0, 1.0, 1.0), (1.5, 0.5, 0.8), (4.0, 0.1, 2.0)] {
            let (mut want, mut env_c) = (planar.clone(), 0.9f32);
            for i in 0..FRAME {
                let mut x = 0.0f32;
                for ch in 0..channels {
                    x = x.max(want[ch * FRAME + i].abs());
                }
                x *= gain_in;
                let w = if x > threshold { threshold / x } else { 1.0 };
                env_c = if w < env_c { w } else { env_c + (w - env_c) * 0.0004 };
                for ch in 0..channels {
                    want[ch * FRAME + i] *= gain_in * env_c * gain_out;
                }
            }
            let mut got = planar.clone();
            let env = crate::limit(&mut got, FRAME, gain_in, threshold, gain_out, 0.9);
            assert_eq!(bits(&want), bits(&got));
            assert_f32_eq_nan_class(env_c, env);
        }
    }
}

/// The run kernel's time against the stepping above: a look, never a failure, and a rough one (the tests' profiles
/// keep the overflow checks the game's leaves out). The C itself, in the mixer, built as the game is, is timed by
/// tests/test_audio_native_dsp.py.
#[test]
fn timing() {
    fn best(mut f: impl FnMut()) -> f64 {
        (0..7)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min)
    }
    let rounds = if cfg!(debug_assertions) { 20 } else { 2000 };
    let mut rng = Rng(1);
    let mut line = |what: &str, format: i32, channels: usize, step: f64| {
        let v = voice(&mut rng, format, channels, 1 << 20, 0);
        let mut out = [[0.0f32; FRAME]; 8];
        let (mut c, mut n) = (clone(&v), clone(&v));
        let tc = best(|| {
            c.pos = 0;
            for _ in 0..rounds {
                c.render(&mut out, 0, step, 1.0, 0.0);
            }
        });
        let tn = best(|| {
            n.pos = 0;
            for _ in 0..rounds {
                native_render(&mut n, &mut out, 0, step, 1.0, 0.0);
            }
        });
        let ns = 1e9 / rounds as f64;
        println!("timing: {what}: {:.0} ns a frame stepped, {:.0} ns as runs ({:.1}x)", tc * ns, tn * ns, tc / tn);
    };
    line("ADPCM mono, 32 kHz", FORMAT_ADPCM, 1, 32000.0 / 48000.0);
    line("ADPCM mono, pitch 1.5", FORMAT_ADPCM, 1, 1.5);
    line("PCM16 mono, 48 kHz", FORMAT_PCM16, 1, 1.0);
    line("PCM16 stereo, 44.1 kHz", FORMAT_PCM16, 2, 44100.0 / 48000.0);
}
