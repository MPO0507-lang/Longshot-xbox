//! Counts in the check entry only. A row is updated after its lifted call returns.

use std::sync::Mutex;

#[derive(Clone, Copy, Default)]
pub(crate) struct Counts {
    pub(crate) calls: u64,
    pub(crate) answered: u64,
    pub(crate) stepwise: u64,
    // C reasons: range, boundary, value, gate.
    pub(crate) declined: [u64; 4],
    pub(crate) mismatches: u64,
    last_log: i64,
}

static COUNTS: Mutex<Counts> =
    Mutex::new(Counts { calls: 0, answered: 0, stepwise: 0, declined: [0; 4], mismatches: 0, last_log: 0 });

impl Counts {
    fn log(self) {
        let [range, boundary, value, gate] = self.declined;
        host_sys::log::info(&format!(
            "spatial (HOS_NATIVE_SPATIAL=check) distWalk: calls {}, answered {}, stepwise {}, declined {} (range {range}, boundary {boundary}, value {value}, gate {gate}), MISMATCHES {}",
            self.calls,
            self.answered,
            self.stepwise,
            self.calls - self.answered,
            self.mismatches,
        ));
    }
}

pub(crate) fn record(path: i32, reason: i32, difference: Option<&str>) {
    let (first, due) = {
        let mut counts = COUNTS.lock().expect("spatial counts");
        counts.calls += 1;
        if path != 0 {
            counts.answered += 1;
            counts.stepwise += u64::from(path == 2);
        } else if let Some(n) = counts.declined.get_mut(reason.wrapping_sub(1) as usize) {
            *n += 1;
        }
        let first = difference.is_some() && counts.mismatches == 0;
        counts.mismatches += u64::from(difference.is_some());
        let mut due = None;
        if counts.calls % u64::from(native_hook::stats::FLUSH_CALLS) == 1 {
            let now = host_sys::time::now_ns();
            if counts.last_log == 0 {
                counts.last_log = now;
            } else if now - counts.last_log >= native_hook::stats::LOG_NS {
                counts.last_log = now;
                due = Some(*counts);
            }
        }
        (first, due)
    };
    if let Some(what) = difference.filter(|_| first) {
        host_sys::log::info(&format!("spatial: MISMATCH (the first) in distWalk: {what}"));
    }
    if let Some(counts) = due {
        counts.log();
    }
}

pub(crate) fn end() {
    let counts = *COUNTS.lock().expect("spatial counts");
    counts.log();
}

#[cfg(test)]
pub(crate) fn reset() {
    *COUNTS.lock().expect("spatial counts") = Counts::default();
}

#[cfg(test)]
pub(crate) fn snapshot() -> Counts {
    *COUNTS.lock().expect("spatial counts")
}
