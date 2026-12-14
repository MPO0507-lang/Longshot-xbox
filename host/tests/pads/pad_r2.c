/* host/pad_sdl.c hos_pad_r2_pull: the pads' R2 pull for the Hookshot's assist, as their buttons are given (hos_sdl_pads).
   Never -1: a stale poll is no reason to drop anyone else's input (a VR controller's pull is the headset's: review F13).
   With the poll stale the builder's pads give nothing (0), as their buttons; SDL's own keep their last read, as theirs. */
#include <stdint.h>
#include "c_check.h"
typedef long LONG;
typedef int SRWLOCK;
static void AcquireSRWLockShared(SRWLOCK *l) { (void)l; }
static void ReleaseSRWLockShared(SRWLOCK *l) { (void)l; }
static LONG InterlockedCompareExchange(volatile LONG *p, LONG v, LONG c) { LONG o = *p; if (o == c) *p = v; return o; }
static SRWLOCK state_lock;
static int64_t state_sample_ns, clock_now;
static volatile LONG r2_pull;
static int remote;
static int64_t hos_now_ns(void) { return clock_now; }
static int game_builder_pads_remote(void) { return remote; }
#include "cut/pad_r2.inc"

int main(void) {
    const int64_t ms = 1000000;
    clock_now = 10000 * ms, r2_pull = 700;
    for (remote = 0; remote <= 1; remote++) {
        state_sample_ns = clock_now - 4 * ms;   /* (fresh) */
        CHECK(hos_pad_r2_pull() == 700);
        state_sample_ns = clock_now - 100 * ms;   /* (100 ms is not yet stale) */
        CHECK(hos_pad_r2_pull() == 700);
        state_sample_ns = clock_now - 101 * ms;   /* (101 ms is: the builder's give none, SDL's own keep their last) */
        CHECK(hos_pad_r2_pull() == (remote ? 0 : 700));
        state_sample_ns = clock_now - 150 * ms;
        CHECK(hos_pad_r2_pull() == (remote ? 0 : 700));
        state_sample_ns = 0;   /* (never polled: nothing to call stale) */
        CHECK(hos_pad_r2_pull() == 700);
    }
    r2_pull = 0, remote = 0, state_sample_ns = clock_now - 500 * ms;   /* (no pad open, the poll stalled: 0, never -1) */
    CHECK(hos_pad_r2_pull() == 0);
    return LS_DONE();
}
