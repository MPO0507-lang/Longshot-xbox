//! Whether a piece can answer for the guest code it skips. A piece names the spans its kernel stands in for. On
//! first use [`Stock::is_stock`] checks for ExeFS writes and evaluates any additional build-time guard. The result is
//! cached, so later calls pay one load.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

const UNASKED: u8 = 0;
const STOCK: u8 = 1;
const NOT_STOCK: u8 = 2;

/// A piece's code spans, (address, length) each, and whether they are stock, once asked.
#[derive(Debug)]
pub struct Stock {
    spans: &'static [(u64, u64)],
    state: AtomicU8,
    extra: fn() -> bool,
}

impl Stock {
    /// The piece's code: the spans its kernel stands in for.
    #[must_use]
    pub const fn new(spans: &'static [(u64, u64)]) -> Self {
        Self::guarded(spans, || true)
    }

    /// Also require a build-time admission condition, evaluated with the patch ranges on the first call.
    #[must_use]
    pub const fn guarded(spans: &'static [(u64, u64)], extra: fn() -> bool) -> Self {
        Self { spans, state: AtomicU8::new(UNASKED), extra }
    }

    /// Verify admission against the loaded module, without reading or updating the per-call cache.
    #[must_use]
    pub fn verify(&self) -> bool {
        host_sys::info::exefs_overlaps(self.spans) == Some(false) && (self.extra)()
    }

    /// Whether the build reports no ExeFS writes to these spans and the additional guard, if any, passes.
    /// Concurrent first calls can evaluate the same immutable build metadata and store the same answer.
    #[must_use]
    pub fn is_stock(&self) -> bool {
        match self.state.load(Relaxed) {
            STOCK => true,
            NOT_STOCK => false,
            _ => {
                let stock = self.verify();
                self.state.store(if stock { STOCK } else { NOT_STOCK }, Relaxed);
                stock
            }
        }
    }

    /// The spans it was given.
    #[must_use]
    pub const fn spans(&self) -> &'static [(u64, u64)] {
        self.spans
    }

    /// Forget the answer so tests can change the build metadata between cases.
    pub fn forget(&self) {
        self.state.store(UNASKED, Relaxed);
    }
}
