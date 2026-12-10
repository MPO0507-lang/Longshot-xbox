//! A voice's run: the output samples that take their source frames from one wave buffer, in one call.
//!
//! The C steps a voice a sample at a time: the position moves on by the pitch, each whole step takes the next source
//! frame (`prev` = `cur`, `cur` = the frame), and the sample is the two interpolated, under the ramped volume. A run
//! is the same in flat passes: the frames the run can reach are decoded into a line that starts with the voice's
//! `prev` and `cur` ([`sample`], [`Adpcm`]); [`plan`] steps the position alone and gives, for each output sample, how
//! many source frames were taken by then and where between the last two it lies; [`output`] reads the sample from
//! the line. The position is stepped exactly as the C steps it (a double, less the whole frames it passed).
//!
//! What bounds a run's time is what waits on its own last result: the position (one add a sample) and the ADPCM
//! decoder's last two samples. The first channel's samples are worked within the plan's own loop, which has the room
//! for them while it waits; a voice's other channels read the plan afterwards ([`interpolate`]).

/// Source frames a run takes at most (one call's decoded line: the mixer calls again for more).
pub const RUN_SRC: usize = 512;
/// Output samples a run gives at most (the mixer's frame is 240).
pub const RUN_OUT: usize = 256;
/// The largest step a run takes (source frames an output sample; above it the mixer steps the voice itself).
pub const STEP_MAX: f64 = 256.0;

/// A run's steps: for each output sample, the source frames taken by then and its place between the last two.
pub struct Plan {
    /// For each output sample, the source frames taken up to and with it.
    pub at: [u16; RUN_OUT],
    /// For each output sample, the fraction between the last two source frames.
    pub t: [f32; RUN_OUT],
    /// Output samples in the run.
    pub out: usize,
    /// Source frames the run takes.
    pub src: usize,
    /// The position's fraction after the run.
    pub frac: f64,
}

/// The run from the fraction `frac` (0 up to, not including, 1) by `step` (above 0, at most [`STEP_MAX`]): at most
/// `count` output samples, taking at most `avail` source frames. It ends before the first sample that would take a
/// frame past `avail`, with nothing of that sample done. `each` is called for each sample of the run, in order, with
/// its number, the source frames taken up to and with it, and its fraction.
pub fn plan(frac: f64, step: f64, avail: usize, count: usize, mut each: impl FnMut(usize, usize, f32)) -> Plan {
    let mut p = Plan { at: [0; RUN_OUT], t: [0.0; RUN_OUT], out: 0, src: 0, frac };
    let (avail, count) = (avail.min(RUN_SRC), count.min(RUN_OUT));
    // The C: frac += step; while (frac >= 1.0) frac -= 1.0, a frame taken each time. Taking a whole number from a
    // double that is at least it is exact, so the loop leaves the sum less its whole part, and takes that many
    // frames: the step's whole part, or one more (two more when the sum rounds up to that).
    //
    // What a run's time waits on is the chain from one sum to the next, so it is kept to one add. The next sum is
    // the rounded (sum - taken) + step, and sum - taken is exact: so it is the rounded sum + (step - taken) wherever
    // step - taken is exact too, being the same number rounded once. step less its whole part always is; less one
    // more it is for most steps (`exact`), and where it is not that sum is worked the long way.
    let (whole, base) = (step as usize, (step as usize) as f64);
    let (stay, carry) = (step - base, step - base - 1.0);
    let exact = carry + 1.0 == step - base;
    let (mut sum, mut src, mut i) = (frac + step, 0, 0);
    let mut frac = frac;
    while i < count {
        let carried = sum >= base + 1.0;
        let (mut next, mut takes) = if carried { (sum - (base + 1.0), whole + 1) } else { (sum - base, whole) };
        let mut after = match (carried, exact) {
            (false, _) => sum + stay,
            (true, true) => sum + carry,
            (true, false) => (sum - (base + 1.0)) + step,
        };
        if next >= 1.0 {
            next -= 1.0;
            takes += 1;
            after = next + step;
        }
        if src + takes > avail {
            break;
        }
        src += takes;
        p.at[i] = src as u16;
        p.t[i] = next as f32;
        each(i, src, next as f32);
        i += 1;
        if next == frac {
            // (a step that leaves the fraction where it was leaves it there for good: a whole step, a 48 kHz sound
            // at its own pitch. Every later sample takes the same frames at the same place)
            let more = (avail - src).checked_div(takes).map_or(count - i, |n| n.min(count - i));
            for (k, (at, t)) in p.at[i..i + more].iter_mut().zip(&mut p.t[i..i + more]).enumerate() {
                *at = (src + (k + 1) * takes) as u16;
                *t = next as f32;
                each(i + k, src + (k + 1) * takes, next as f32);
            }
            src += more * takes;
            i += more;
            break;
        }
        frac = next;
        sum = after;
    }
    p.out = i;
    p.src = src;
    p.frac = frac;
    p
}

/// An output sample. `line`: the channel's `prev`, its `cur`, then the run's source frames; `src`: the frames taken
/// up to and with the sample; `t`: its fraction between the last two; `place`: its place in the mixer's frame (the
/// volume there is `vol0 + dvol * (place + 1)`).
pub fn output(line: &[f32], src: usize, t: f32, place: usize, vol0: f32, dvol: f32) -> f32 {
    let (a, b) = (line[src], line[src + 1]);
    (a + (b - a) * t) * (vol0 + dvol * (place as i32 + 1) as f32)
}

/// One channel's output samples of a run, from its plan. `first`: the first sample's place in the mixer's frame.
pub fn interpolate(out: &mut [f32], line: &[f32], plan: &Plan, first: usize, vol0: f32, dvol: f32) {
    let steps = plan.at.iter().zip(&plan.t).take(plan.out);
    for ((place, o), (at, t)) in (first..).zip(out.iter_mut()).zip(steps) {
        *o = output(line, usize::from(*at), *t, place, vol0, dvol);
    }
}

/// A PCM16 sample as the mixer's (1.0 is 32768).
pub fn sample(s: i16) -> f32 {
    f32::from(s) * (1.0 / 32768.0)
}

/// A voice's ADPCM decoder: its coefficient pairs and the last two samples decoded.
pub struct Adpcm {
    /// Eight coefficient pairs (Q11).
    pub coefs: [i16; 16],
    /// The last sample decoded.
    pub yn1: i16,
    /// The one before it.
    pub yn2: i16,
}

impl Adpcm {
    /// The next `out.len()` samples, in order, as the mixer's. `frames`: the stream from the 8-byte frame that holds
    /// the first of them (a header byte: the coefficient pair in bits 4-6, the scale's exponent in 0-3; then 14
    /// nibbles, high first); `at`: the first sample's place in its frame, 0 to 13.
    pub fn decode(&mut self, frames: &[u8], at: usize, out: &mut [f32]) {
        let (mut yn1, mut yn2) = (i32::from(self.yn1), i32::from(self.yn2));
        let mut out = out.iter_mut();
        let mut at = at;
        'frames: for frame in frames.as_chunks::<8>().0 {
            let pair = usize::from((frame[0] >> 4) & 7) * 2;
            let scale = 1i32 << (frame[0] & 0xF);
            let (c1, c2) = (i32::from(self.coefs[pair]), i32::from(self.coefs[pair + 1]));
            for n in at..14 {
                let Some(o) = out.next() else { break 'frames };
                let byte = frame[1 + n / 2];
                let nibble = i32::from(if n & 1 == 1 { byte & 0xF } else { byte >> 4 });
                let nibble = if nibble >= 8 { nibble - 16 } else { nibble };
                // (the sum may pass 32 bits, where the C's wraps as built)
                let val = ((nibble * scale) << 11).wrapping_add(c1 * yn1).wrapping_add(c2 * yn2);
                let val = (val.wrapping_add(1024) >> 11).clamp(-32768, 32767);
                yn2 = yn1;
                yn1 = val;
                *o = sample(val as i16);
            }
            at = 0;
        }
        (self.yn1, self.yn2) = (yn1 as i16, yn2 as i16);
    }
}
