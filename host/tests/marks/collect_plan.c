/* The scan plan (host/rx_backend.c collect_planned, RX_VK_COLLECT_PLAN) finds what the summary walk (collect_sum)
   finds.

   collect_in and the summary walk with the plan (collect_summary_wanted, marks_any, the plan, collect_sum) are cut out of
   the source (cuts.toml) and compiled against rt/a64.h itself, its config scaled to 65,536 pages (256 groups); built
   twice (tests.cmake): with the vector walk as built, and with the word walk alone (HOS_MARKS_VECTOR 0). The checks:
   - a shadow of every walk: the same marks walked by collect_sum with the plan off and with it on (the plans kept from
     walk to walk, as in the game): the pages, their order, and every mark and group byte left are the same. 4,000 walks
     over random sorted lists (aligned or not, short, sharing a page (often a group's first page), starting and ending on
     a group's first page and next to it, near page 0 and the table's end, past the guest's end, empty; and out of order,
     which the plan leaves to collect_sum's own walk), with marks by the lifted code's mark (both pages, the first page's
     group's byte alone) in and out of the ranges; between walks the list is kept, swapped with a second one, changed by
     one byte of one range, replaced, or the guest's size changed; with every page taken marked again at once (a writer
     right behind the walk) in half of them, except a page two ranges share (collect_sum visits it for each range and
     takes a mark set between twice; the plan takes it once and leaves that mark, covered, to the next walk: checked on
     its own);
   - lists meeting at a group's first page (one at the table's last group): sharing it, so the range after starts in the
     window of the group before too; sharing the page before; touching; three ranges over two group edges; with every
     set of marks of eight pages around the edge, walked twice with the plan kept (a group planned twice, out of order,
     skipped a mark on every walk);
   - after each walk every mark left is covered by its group's byte (or the group before's, for a group's first page),
     and no list in order is left to collect_sum's own walk;
   - plans: a list walked again makes no plan, a list changed in any range (the first, the last, by one byte) or a guest
     size changed makes one, the size back finds its plan kept, and two lists in turn make none after their first;
   - every take by the plan (a group's byte, a page's mark) asks for acquire;
   - RX_VK_COLLECT_PLAN: off unset, on at 1, off by the switches' one rule, logged once; off makes no plan; the plan's
     line reads follow HOS_COLLECT_VECTOR (logged once), and the checks pass with it off too.
   With no argument it runs the checks, then itself for each switch value (argv[1] "switch", "reads" or "checks").
   The mutants (cuts.toml, plan_summary) are the mutations the checks must catch. FIXTURE_VERBOSE=1: the ranges and
   marks at a shadow's first difference. */
#define _CRT_SECURE_NO_WARNINGS
#define _POSIX_C_SOURCE 200112L
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
/* (rt/a64.h itself, its a64_config.h scaled: A64_DIRTY_PAGES 0x10000) */
#include "cut/plan_a64.inc"
#include "gpu/vk/compat/longshot_env.h"   /* (env_value_off: the switches' one rule) */

uint8_t a64_dirty[A64_DIRTY_BYTES];
uint8_t a64_gpu_pages[A64_DIRTY_PAGES / 8];
static uint64_t guest_size = A64_DIRTY_PAGES << 12;
static uint64_t hos_guest_size(void) { return guest_size; }
static int logged;   /* (the scan plan's lines: the last one in log_line) */
static char log_line[256], reads_line[256];   /* (reads_line: the plan's line reads, logged once) */
void hos_log(const char *fmt, ...) {
    char line[256];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(line, sizeof line, fmt, ap);
    va_end(ap);
    if (strstr(line, "scan plan")) logged++, memcpy(log_line, line, sizeof line);
    if (strstr(line, "line reads")) memcpy(reads_line, line, sizeof line);
}
static int plan_side = -1;   /* (the shadow's side for RX_VK_COLLECT_PLAN; -1: the switch's own value) */
static int hos_ab_value(const char *name, int normal) { return !strcmp(name, "RX_VK_COLLECT_PLAN") && plan_side >= 0 ? plan_side : normal; }
static int hos_ab_names(const char *name, int *value) { (void)name, (void)value; return 0; }
void *hos_xrealloc(void *old, size_t size, const char *what) {
    void *p = realloc(old, size);
    if (!p) { printf("out of memory: %s\n", what); exit(2); }
    return p;
}

/* the lifted code's mark, as builder/crates/llvm `mark` writes it: its first and last pages' marks, then the byte of the
   first page's group alone */
static void lifted_mark(uint64_t a, uint64_t n) {
    const uint64_t first = A64_DIRTY_AT(a), last = A64_DIRTY_AT(a + n - 1);
    __atomic_store_n(&A64_DIRTY[first], 1, __ATOMIC_RELEASE);
    __atomic_store_n(&A64_DIRTY[last], 1, __ATOMIC_RELEASE);
    __atomic_store_n(&A64_DIRTY[A64_DIRTY_PAGES + (first >> A64_DIRTY_SUM_SHIFT)], 1, __ATOMIC_RELEASE);
}
/* (the seams on the takes: the order each asks for, and with remark set a page taken marked again at once, except a page
   two ranges of the list share: collect_sum visits that page once for each range, so a mark set between its visits is
   taken twice in its walk, where the plan, one visit, leaves it for the next walk (both within the walk's promise: a mark
   set during a walk is taken by it or by the next; shared_page checks the plan's side) */
static int weak_take, remark;
static const uint64_t (*seam_list)[2];
static int seam_nlist;
static int shared(uint64_t p) {
    for (int j = 0; j + 1 < seam_nlist; j++)
        if (((seam_list[j][1] + 4095) >> 12) - 1 == p && seam_list[j + 1][0] >> 12 == p && seam_list[j][1] > seam_list[j][0]) return 1;
    return 0;
}
static inline void seam_order(int o) {
    if (o != __ATOMIC_ACQUIRE && o != __ATOMIC_ACQ_REL && o != __ATOMIC_SEQ_CST) weak_take = 1;
}
static inline uint8_t seam_exchange(uint8_t *m, uint8_t v, int o) {
    seam_order(o);
    const uint8_t old = __atomic_exchange_n(m, v, __ATOMIC_ACQUIRE);
    if (old && remark && m >= a64_dirty && m < a64_dirty + A64_DIRTY_PAGES && !shared((uint64_t)(m - a64_dirty)))
        lifted_mark((uint64_t)(m - a64_dirty) << 12, 1);
    return old;
}
static inline uint8_t seam_fetch_and(uint8_t *m, uint8_t v, int o) {
    seam_order(o);
    return __atomic_fetch_and(m, v, __ATOMIC_ACQUIRE);
}
#define __atomic_exchange_n(m, v, o) seam_exchange((m), (v), (o))
#define __atomic_fetch_and(m, v, o) seam_fetch_and((m), (v), (o))
#include "cut/marks_clear_256.inc"
#include "cut/marks_vector.inc"
#include "cut/marks_collect_in.inc"
/* (the summary walk and the plan: the mutants' cut in the build as built, the same text without them in the word walk's) */
#if FIXTURE_WORD
#include "cut/plan_summary_word.inc"
#else
#include "cut/plan_summary.inc"
#endif
#include "cut/plan_collect_sum.inc"
#undef __atomic_exchange_n
#undef __atomic_fetch_and

static uint64_t rng = 0x9E3779B97F4A7C15ull;
static uint64_t rnd(void) {
    rng ^= rng << 13, rng ^= rng >> 7, rng ^= rng << 17;
    return rng;
}
static int bad;
#define FAIL(...) do { printf(__VA_ARGS__); printf("\n"); bad = 1; return; } while (0)

static int covered(uint64_t p) {
    const uint64_t c = p >> A64_DIRTY_SUM_SHIFT;
    return a64_dirty[A64_DIRTY_PAGES + c] || (!(p & ((1u << A64_DIRTY_SUM_SHIFT) - 1)) && c && a64_dirty[A64_DIRTY_PAGES + c - 1]);
}
static int64_t uncovered(void) {
    for (uint64_t p = 0; p < A64_DIRTY_PAGES; p++)
        if (a64_dirty[p] && !covered(p)) return (int64_t)p;
    return -1;
}
static int64_t walk(const uint64_t (*r)[2], int n, uint32_t *out) {
    uint32_t *pages = 0;
    const int64_t k = collect_sum(r, n, &pages);
    if (k > 0 && out) memcpy(out, pages, (size_t)k * sizeof *out);
    free(pages);
    return k;
}

#define MAXR 48
static uint64_t lists[2][MAXR][2];   /* (the list walked and a second one it is swapped with) */
static int nlist[2];
static uint8_t before[A64_DIRTY_BYTES], after_off[A64_DIRTY_BYTES];
static uint32_t got_off[A64_DIRTY_PAGES + 1], got_on[A64_DIRTY_PAGES + 1];

/* (a page near a group's edge, or anywhere) */
static uint64_t some_page(void) {
    const uint64_t g = (uint64_t)1 << A64_DIRTY_SUM_SHIFT, c = rnd() % (A64_DIRTY_PAGES / g);
    static const int64_t near[] = {-2, -1, 0, 1, 2, 255, 256, 257};
    switch (rnd() % 4) {
    case 0: return rnd() % A64_DIRTY_PAGES;
    case 1: return rnd() % 600;
    case 2: return A64_DIRTY_PAGES - 1 - rnd() % 600;
    default: {
        const int64_t p = (int64_t)(c * g) + near[rnd() % 8];
        return p < 0 ? 0 : p >= (int64_t)A64_DIRTY_PAGES ? A64_DIRTY_PAGES - 1 : (uint64_t)p;
    }
    }
}
static int cmp_u64(const void *a, const void *b) {
    const uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return x < y ? -1 : x > y;
}
/* (a list of ranges, sorted and disjoint as the renderer gives them: page-aligned or not, sharing a page, empty; past the
   table's end now and then; out of order or overlapping in one list of twelve) */
static int make_list(uint64_t (*r)[2]) {
    const int n = (int)(rnd() % MAXR);
    uint64_t pts[2 * MAXR];
    for (int i = 0; i < 2 * n; i++) {
        pts[i] = some_page() << 12;
        if (rnd() % 3 == 0) pts[i] |= rnd() & 4095;
    }
    qsort(pts, (size_t)(2 * n), sizeof *pts, cmp_u64);
    for (int i = 0; i < n; i++) r[i][0] = pts[2 * i], r[i][1] = pts[2 * i + 1];
    for (int i = 0; i + 1 < n; i++) {   /* (two ranges sharing a page, in half of them a group's first page) */
        if (rnd() % 4 || !r[i][1]) continue;
        uint64_t q = (r[i][1] - 1) >> 12;
        const uint64_t g0 = q & ~(((uint64_t)1 << A64_DIRTY_SUM_SHIFT) - 1);
        if ((rnd() & 1) && g0 >= r[i][0] >> 12) q = g0;
        const uint64_t hi = q << 12 | (1 + rnd() % 2000), lo = q << 12 | (2100 + rnd() % 1900);
        if (hi < r[i][0] || lo > r[i + 1][1]) continue;
        r[i][1] = hi, r[i + 1][0] = lo;
    }
    if (n && rnd() % 8 == 0) r[n - 1][1] = (A64_DIRTY_PAGES + 50) << 12;   /* (past the table and the guest) */
    if (n > 1 && rnd() % 12 == 0) {   /* (out of order or overlapping) */
        const int i = (int)(rnd() % (uint64_t)(n - 1));
        const uint64_t t = r[i][0];
        if (rnd() & 1) r[i][0] = r[i + 1][0], r[i + 1][0] = t;
        else r[i + 1][0] = r[i][1] > 4096 ? r[i][1] - 4096 : 0;
    }
    return n;
}
/* (one range of the list moved by a byte or a page at one end, the list kept sorted where it was) */
static void nudge(uint64_t (*r)[2], int n) {
    if (!n) return;
    const int i = (rnd() & 1) ? 0 : (rnd() & 1) ? n - 1 : (int)(rnd() % (uint64_t)n);
    const uint64_t d = (rnd() & 1) ? 1 : 4096;
    if (rnd() & 1) {
        if (r[i][1] >= r[i][0] + d) r[i][1] -= d;
        else r[i][1] += d;   /* (it may meet the next range: a list out of order) */
    } else if (r[i][0] >= d && (!i || r[i][0] - d >= r[i - 1][1]))
        r[i][0] -= d;
    else if (r[i][0] + d <= r[i][1])
        r[i][0] += d;
}
static void some_marks(const uint64_t (*r)[2], int n) {
    const int k = (int)(rnd() % 60);
    for (int i = 0; i < k; i++) {
        uint64_t p;
        if (n && rnd() % 3) {   /* (in a range, or at its ends) */
            const int j = (int)(rnd() % (uint64_t)n);
            const uint64_t p0 = r[j][0] >> 12, p1 = (r[j][1] + 4095) >> 12;
            p = p1 > p0 ? p0 + rnd() % (p1 - p0 + 1) : p0;
            if (rnd() % 4 == 0) p = (rnd() & 1) ? p0 : p1;
        } else
            p = some_page();
        if (p >= A64_DIRTY_PAGES) continue;
        const uint64_t a = p << 12 | (rnd() & 4095), len = 1 + rnd() % 4096;   /* (a store of up to 4 KB: two pages at most) */
        if (a + len <= A64_DIRTY_PAGES << 12) lifted_mark(a, len);
    }
}

/* (the shadow: the marks as they are walked by collect_sum with the plan off, then the same marks with it on) */
static void shadow(const uint64_t (*r)[2], int n, const char *what) {
    memcpy(before, a64_dirty, sizeof before);
    plan_side = 0;
    const uint64_t made = plans_made;
    const int64_t k0 = walk(r, n, got_off);
    if (plans_made != made) FAIL("%s: the walk without the plan made a plan", what);
    memcpy(after_off, a64_dirty, sizeof after_off);
    memcpy(a64_dirty, before, sizeof before);
    plan_side = 1;
    const int64_t k1 = walk(r, n, got_on);
    plan_side = -1;
    for (int64_t i = 0; i < (k0 < k1 ? k0 : k1) || (k0 != k1 && i == (k0 < k1 ? k0 : k1)); i++)
        if (i == k0 || i == k1 || got_off[i] != got_on[i]) {
            if (getenv("FIXTURE_VERBOSE")) {
                printf("size %llu pages + %llu; ranges:", (unsigned long long)(guest_size >> 12), (unsigned long long)(guest_size & 4095));
                for (int j = 0; j < n; j++) printf(" [%llx,%llx)", (unsigned long long)r[j][0], (unsigned long long)r[j][1]);
                printf("\nwithout:");
                for (int64_t j = i > 3 ? i - 3 : 0; j < k0 && j < i + 4; j++) printf(" %u", got_off[j]);
                printf("\nwith:");
                for (int64_t j = i > 3 ? i - 3 : 0; j < k1 && j < i + 4; j++) printf(" %u", got_on[j]);
                printf("\nbefore: marks");
                for (uint64_t q = got_off[i] > 300 ? got_off[i] - 300 : 0; q < got_off[i] + 300 && q < A64_DIRTY_PAGES; q++) if (before[q]) printf(" %llu", (unsigned long long)q);
                printf("; bytes");
                for (uint64_t c = 0; c < A64_DIRTY_SUMS; c++) if (before[A64_DIRTY_PAGES + c]) printf(" %llu", (unsigned long long)c);
                printf("\n");
            }
            FAIL("%s: %lld pages without the plan, %lld with it; the %lld-th is %lld without it, %lld with it", what, (long long)k0,
                 (long long)k1, (long long)i, i < k0 ? (long long)got_off[i] : -1ll, i < k1 ? (long long)got_on[i] : -1ll);
        }
    for (int64_t i = 0; i < k0; i++)
        if (got_off[i] != got_on[i]) FAIL("%s: page %lld is %u without the plan, %u with it", what, (long long)i, got_off[i], got_on[i]);
    for (uint64_t p = 0; p < A64_DIRTY_BYTES; p++)
        if (a64_dirty[p] != after_off[p])
            FAIL("%s: %s %llu left %u without the plan, %u with it", what, p < A64_DIRTY_PAGES ? "page" : "group",
                 (unsigned long long)(p < A64_DIRTY_PAGES ? p : p - A64_DIRTY_PAGES), after_off[p], a64_dirty[p]);
    const int64_t u = uncovered();
    if (u >= 0) FAIL("%s: page %lld's mark left with no byte over it", what, (long long)u);
    int sorted = 1;
    for (int i = 0; i < n; i++) sorted &= r[i][1] >= r[i][0] && (!i || r[i][0] >= r[i - 1][1]);
    for (int i = 0; i < 2; i++)
        if (plans[i].used == plan_walks && plans[i].whole && sorted) FAIL("%s: a sorted list left to collect_sum's own walk", what);
    if (weak_take) FAIL("%s: a take weaker than acquire", what);
}

static void random_walks(void) {
    static const char *ops[] = {"the same list", "the other list", "a range moved", "a new list", "the guest's size changed"};
    nlist[0] = make_list(lists[0]), nlist[1] = make_list(lists[1]);
    for (int w = 0; w < 4000 && !bad; w++) {
        const int op = w ? (int)(rnd() % 10) : 3;
        const int o = op < 5 ? 0 : op < 6 ? 1 : op < 8 ? 2 : op < 9 ? 3 : 4;
        if (o == 1) {
            uint64_t t[MAXR][2];
            const int tn = nlist[0];
            memcpy(t, lists[0], sizeof t), memcpy(lists[0], lists[1], sizeof t), memcpy(lists[1], t, sizeof t);
            nlist[0] = nlist[1], nlist[1] = tn;
        } else if (o == 2)
            nudge(lists[0], nlist[0]);
        else if (o == 3)
            nlist[0] = make_list(lists[0]);
        else if (o == 4)
            guest_size = (rnd() & 1) ? A64_DIRTY_PAGES << 12 : (A64_DIRTY_PAGES - rnd() % 3000) << 12 | (rnd() & 4095);
        remark = (int)(rnd() & 1), seam_list = (const uint64_t (*)[2])lists[0], seam_nlist = nlist[0];
        some_marks((const uint64_t (*)[2])lists[0], nlist[0]);
        char what[96];
        snprintf(what, sizeof what, "walk %d (%s, %d ranges%s)", w, ops[o], nlist[0], remark ? ", pages marked again" : "");
        shadow((const uint64_t (*)[2])lists[0], nlist[0], what);
        remark = 0, seam_nlist = 0;
    }
    guest_size = A64_DIRTY_PAGES << 12;
    memset(a64_dirty, 0, sizeof a64_dirty);
    if (!bad) printf("shadow: 4,000 walks, the plan's pages, order and marks and bytes left are collect_sum's\n");
}

/* (a plan made only for a list it has none of) */
static void plans_kept(void) {
    uint64_t a[3][2] = {{1ull << 20, 5ull << 20}, {9ull << 20 | 7, 30ull << 20}, {40ull << 20, 41ull << 20 | 9}};
    uint64_t b[3][2] = {{2ull << 20, 5ull << 20}, {9ull << 20 | 7, 30ull << 20}, {40ull << 20, 41ull << 20 | 9}};
    plan_side = 1;
    uint64_t made = plans_made;
#define MADE(want, what) do { walk((const uint64_t (*)[2])a, 3, 0); if (plans_made - made != (want)) FAIL("plans: %s made %llu plans, not %d", what, (unsigned long long)(plans_made - made), want); made = plans_made; } while (0)
    MADE(1, "a new list");
    MADE(0, "the same list again");
    a[2][1]++;
    MADE(1, "the last range one byte longer");
    a[0][0] += 4096;
    MADE(1, "the first range a page shorter");
    a[1][1] -= 1;
    MADE(1, "a middle range one byte shorter");
    guest_size = (A64_DIRTY_PAGES - 1) << 12;
    MADE(1, "the guest's size changed");
    guest_size = A64_DIRTY_PAGES << 12;
    MADE(0, "the guest's size back (its plan kept)");
    walk((const uint64_t (*)[2])b, 3, 0);
    made = plans_made;
    for (int i = 0; i < 4; i++) {
        walk((const uint64_t (*)[2])b, 3, 0);
        MADE(0, "two lists in turn");
    }
    walk((const uint64_t (*)[2])b, 2, 0);   /* (a list of fewer ranges, the same first ones) */
    if (plans_made - made != 1) FAIL("plans: the list's first two ranges alone made no plan");
    plan_side = -1;
#undef MADE
    printf("plans: a list walked again makes none; a range changed by a byte or a page, or the guest's size, makes one; two lists in turn keep theirs\n");
}

/* (lists that meet at a group's first page G, the last group's among them: sharing it (the range after starting on it, so
   in the window of the group before too), sharing the page before it, touching at it, and three ranges sharing G and the
   next group's first page; every set of marks of the pages around G, walked twice with the plan kept, pages marked again
   as they are taken in half) */
static void boundaries(void) {
    const uint64_t g = (uint64_t)1 << A64_DIRTY_SUM_SHIFT;
    const uint64_t edges[] = {g, 7 * g, A64_DIRTY_PAGES - g};
    int walks = 0;
    for (int e = 0; e < 3 && !bad; e++) {
        const uint64_t G = edges[e];
        const uint64_t lists5[5][3][2] = {
            {{(G - 1) << 12, G << 12 | 0x64}, {G << 12 | 0xc8, (G + 2) << 12}, {0, 0}},
            {{(G - 3) << 12, G << 12}, {G << 12, (G + 3) << 12}, {0, 0}},
            {{(G - 5) << 12, (G - 1) << 12 | 0x10}, {(G - 1) << 12 | 0x20, (G + 1) << 12 | 5}, {0, 0}},
            {{(G - 100) << 12, G << 12 | 0x10}, {G << 12 | 0x20, (G + g) << 12 | 5}, {(G + g) << 12 | 9, (G + g + 300) << 12}},
            {{(G - 2) << 12 | 7, (G + g) << 12 | 0x10}, {(G + g) << 12 | 0x20, (G + g + 2) << 12}, {0, 0}},
        };
        const int counts[5] = {2, 2, 2, 3, 2};
        const int64_t near[] = {-2, -1, 0, 1, 2, 255, 256, 257};
        for (int l = 0; l < 5 && !bad; l++)
            for (int set = 0; set < 256 && !bad; set++)
                for (int twice = 0; twice < 2 && !bad; twice++) {
                    memset(a64_dirty, 0, sizeof a64_dirty);
                    for (int i = 0; i < 8; i++) {
                        const int64_t q = (int64_t)G + near[i];
                        if ((set >> i & 1) && q >= 0 && q < (int64_t)A64_DIRTY_PAGES) lifted_mark((uint64_t)q << 12, 1);
                    }
                    if (set & 1) lifted_mark(((G - 1) << 12) | 4000, 200);   /* (a store across G: G's mark under G - 1's byte) */
                    remark = set >> 7 & 1;
                    seam_list = (const uint64_t (*)[2])lists5[l], seam_nlist = counts[l];
                    char what[96];
                    snprintf(what, sizeof what, "edge %llu, list %d, marks %02x, walk %d", (unsigned long long)G, l, set, twice);
                    shadow((const uint64_t (*)[2])lists5[l], counts[l], what);
                    remark = 0, seam_nlist = 0, walks++;
                }
    }
    memset(a64_dirty, 0, sizeof a64_dirty);
    if (!bad) printf("edges: %d walks of lists meeting at a group's first page, the plans kept: collect_sum's pages, marks and bytes\n", walks);
}

/* (a page two ranges share, marked again by a writer right after the plan took it: taken once, its new mark left covered
   for the next walk, which takes it) */
static void shared_page(void) {
    const uint64_t p = 3 * ((uint64_t)1 << A64_DIRTY_SUM_SHIFT) + 17;
    uint64_t r[2][2] = {{(p - 5) << 12, p << 12 | 100}, {p << 12 | 200, (p + 9) << 12}};
    memset(a64_dirty, 0, sizeof a64_dirty);
    lifted_mark(p << 12, 1);
    plan_side = 1, remark = 1;
    uint32_t out[8];
    const int64_t k = walk((const uint64_t (*)[2])r, 2, out);
    remark = 0;
    if (k != 1 || out[0] != p) FAIL("shared page: the plan took %lld pages, not the one", (long long)k);
    if (!a64_dirty[p] || !covered(p)) FAIL("shared page: the mark set after the take is not left covered");
    if (walk((const uint64_t (*)[2])r, 2, out) != 1 || out[0] != p || a64_dirty[p]) FAIL("shared page: the next walk did not take it");
    plan_side = -1;
    printf("shared page: a page two ranges share is taken once, a mark set after its take left to the next walk\n");
}

#ifdef _WIN32
static void put(const char *n, const char *v) { _putenv_s(n, v ? v : ""); }
#else
static void put(const char *n, const char *v) { if (v) setenv(n, v, 1); else unsetenv(n); }
#endif
static int self_run(const char *me);
int main(int argc, char **argv) {
    if (argc < 2) {   /* (the switches unset, as the checks expect, then the checks and the runs for each value) */
        static const char *const clear[] = {"RX_VK_COLLECT_PLAN", "HOS_COLLECT_SUMMARY", "HOS_COLLECT_VECTOR",
                                            "HOS_COLLECT_WIDE", "HOS_AB"};
        for (size_t i = 0; i < sizeof clear / sizeof *clear; i++) put(clear[i], NULL);
        return self_run(argv[0]);
    }
    if (argc > 1 && !strcmp(argv[1], "switch")) {   /* (switch <1|0>: what the switch reads as, logged once; off: no plan) */
        const int want = atoi(argv[2]);
        uint64_t r[1][2] = {{0, 1ull << 20}};
        walk((const uint64_t (*)[2])r, 1, 0);
        walk((const uint64_t (*)[2])r, 1, 0);
        const int on = strstr(log_line, "scan plan: on") != NULL;
        if (logged != 1 || !strstr(log_line, "scan plan:")) { printf("the switch logged %d times: %s\n", logged, log_line); return 1; }
        if (on != want || (plans_made != 0) != want) {
            printf("RX_VK_COLLECT_PLAN reads %d (log: %s; %llu plans made), not %d\n", on, log_line, (unsigned long long)plans_made, want);
            return 1;
        }
        return 0;
    }
    if (argc > 1 && !strcmp(argv[1], "reads")) {   /* (reads <1|0>: the plan's line reads, vector loads or one a page) */
        const int want = atoi(argv[2]);
#if !HOS_MARKS_VECTOR
        (void)want;
        return 0;   /* (no vector loads in this build: one a page alone) */
#endif
        uint64_t r[1][2] = {{0, 1ull << 20}};
        uint32_t out[1];
        plan_side = 1;
        lifted_mark(0x5000, 1);
        if (walk((const uint64_t (*)[2])r, 1, out) != 1 || out[0] != 5) { printf("the planned walk lost page 5\n"); return 1; }
        const int vector = reads_line[0] && !strstr(reads_line, "reads: a load for each page");
        if (vector != want) { printf("the plan's reads: %s, not %s\n", reads_line[0] ? reads_line : "not logged", want ? "vector" : "a load a page"); return 1; }
        return 0;
    }
    if (strcmp(argv[1], "checks")) {
        printf("unknown mode %s\n", argv[1]);
        return 2;
    }
    memset(a64_gpu_pages, 0xFF, sizeof a64_gpu_pages);
    collect_plan_wanted(), collect_summary_wanted();   /* (their log lines, before the checks') */
    plans_kept();
    if (!bad) shared_page();
    if (!bad) boundaries();
    if (!bad) random_walks();
    return bad;
}

/* (each in a run of its own, as the switches are read once: the checks, as built and with HOS_COLLECT_VECTOR=0; the
   switch's values; the plan's reads for HOS_COLLECT_VECTOR's) */
static int run(const char *me, const char *args, const char *what) {
    char cmd[4096];
    snprintf(cmd, sizeof cmd, "\"%s\" %s", me, args);
    fflush(stdout);
    if (!system(cmd)) return 0;
    printf("FAIL: %s\n", what);
    return 1;
}
static int self_run(const char *me) {
    if (run(me, "checks", "the checks")) return 1;
    put("HOS_COLLECT_VECTOR", "0");
    if (run(me, "checks", "the checks with HOS_COLLECT_VECTOR=0")) return 1;
    static const char *const vector[] = {NULL, "0", "off"};
    for (int i = 0; i < 3; i++) {
        put("HOS_COLLECT_VECTOR", vector[i]);
        if (run(me, i ? "reads 0" : "reads 1", "the plan's reads under HOS_COLLECT_VECTOR")) return 1;
    }
    printf("HOS_COLLECT_VECTOR: the plan's line reads follow it, logged once; the checks pass with it off\n");
    static const char *const values[] = {NULL, "1", "on", "0", "off", "false", "no", ""};
    static const char *const on[] = {"switch 0", "switch 1", "switch 1", "switch 0", "switch 0", "switch 0", "switch 0", "switch 0"};
    for (int i = 0; i < 8; i++) {
        put("RX_VK_COLLECT_PLAN", values[i]);
        if (run(me, on[i], values[i] ? values[i] : "RX_VK_COLLECT_PLAN unset")) return 1;
    }
    printf("RX_VK_COLLECT_PLAN: off unset, on at 1, off by the switches' one rule, logged once; off makes no plan\n");
    printf("scan plan: all checks passed\n");
    return 0;
}
