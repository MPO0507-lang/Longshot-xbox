/* host/nvn_native.c EndRecording's publication: its periodic log line (a stderr that may block) is written with the copy
   lock let go and a borrowed virtual core lent away, then the core taken back only if it was held. argv: core, sweep. */
#include <stdint.h>
#include <stdlib.h>
#include "c_check.h"
#include "host/game_settings.h"
#include "../../nvn_records.h"
static LsSettings settings;
static int settings_reads;
const LsSettings *game_settings_at_start(void) { settings_reads++; return &settings; }
static long long copy_bytes, seg_count, seg_bytes;
static int copy_lock, core, away_calls, back_calls, debug_sweep, drains, logs;
static void die(const char *msg) { (void)msg; abort(); }
static void *hos_xcalloc(size_t n, size_t s, const char *what) {
    (void)what;
    void *p = calloc(n, s);
    if (!p || !copy_lock) abort();
    return p;
}
static void *hos_xmalloc(size_t s, const char *what) { return hos_xcalloc(1, s, what); }
#include "cut/nvn_rec_index.inc"
static unsigned sweeps;
static size_t sweep_overwritten_copies(void) {
    CHECK(copy_lock == 1);
    ++sweeps;
    return debug_sweep ? 3 : 0;
}
#define HOS_LOG_DEBUG 0
#define hos_log_at(level, ...) hos_log(__VA_ARGS__)
static void AcquireSRWLockExclusive(int *lock) { if ((*lock)++) abort(); }
static void ReleaseSRWLockExclusive(int *lock) { if (--*lock) abort(); }
static void copy_unlock_let_go(void) { drains++; ReleaseSRWLockExclusive(&copy_lock); }
static int hos_vcore_away(void) {
    if (copy_lock) abort();
    const int held = core;
    core = 0, away_calls++;
    return held;
}
static void hos_vcore_back(void) { if (copy_lock || core++) abort(); back_calls++; }
static void hos_log(const char *fmt, ...) { (void)fmt; CHECK(copy_lock == 0 && core == 0); logs++; }   /* (the sink) */
static void publish(rec_node *n) {
#include "cut/nvn_rec_publish.inc"
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const int held = atoi(argv[1]);
    core = held, debug_sweep = atoi(argv[2]);
    const int limit = debug_sweep ? SWEEP_EVERY : 50000;
    settings.nvn_rec_shift = held ? 24 + debug_sweep : 11 + debug_sweep;
    static rec_node nodes[50000];
    static rec_node *heads[REC_BUCKETS];
    static uint64_t copies[50000];
    for (int i = 1; i <= limit; i++) {
        rec_node *current = &nodes[i - 1];
        const uint64_t ctl = i == 1 ? UINT64_MAX : ((uint64_t)i << 13);
        current->ctl = ctl;
        current->copy = (uint8_t *)&copies[i - 1];
        publish(current);
        const unsigned b = rec_bucket(ctl);
        CHECK(rec_buckets && rec_buckets[b] == current && current->next == heads[b]);
        heads[b] = current;
        CHECK(nlive == (size_t)i && live_handle_seen((uintptr_t)current->copy));
        CHECK(core == held && !copy_lock && drains == i);
        CHECK(sweeps == (unsigned)i / SWEEP_EVERY);
        if (i < limit && (away_calls || back_calls)) { CHECK(!"the line came early"); break; }
    }
    for (int i = 0; i < limit; ++i) CHECK(live_handle_seen((uintptr_t)&copies[i]));
    const unsigned shift = settings.nvn_rec_shift;
    CHECK(settings_reads == 1 && rec_shift == (shift == 12 || shift == 24 ? shift : 16));
    CHECK(logs == 1 && ncopies == (size_t)limit && away_calls == 1 && back_calls == held);
    return LS_DONE();
}
