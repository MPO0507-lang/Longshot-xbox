/* The dispatcher is built for baseline x86-64. The vendored functions live in
   separate x86-64-v3 objects. Guest cumulative flags are never synthesized. */
#include "maths.h"
#define A64_RUNTIME
#include "a64.h"
#include <cpuid.h>
#include <immintrin.h>
#include <stdatomic.h>
#pragma STDC FENV_ACCESS ON
#include <string.h>

float libm_or_powf(float, float), libm_or_expf(float), libm_or_exp2f(float);
float libm_or_sinf(float), libm_or_cosf(float), libm_or_logf(float), libm_or_log2f(float);
void libm_or_sincosf(float, float *, float *);
double libm_mu_acos(double);
float libm_mu_acosf(float), libm_mu_atan2f(float, float), libm_mu_log10f(float);
float libm_mu_atanf(float), libm_mu_tanf(float), libm_mu_asinf(float);
uint32_t libm_mu_fmodf_bits(uint32_t, uint32_t);

static float as_float(uint32_t u) {
    float f;
    memcpy(&f, &u, sizeof f);
    return f;
}

static uint32_t as_uint(float f) {
    uint32_t u;
    memcpy(&u, &f, sizeof u);
    return u;
}

/* Round the magnitude at the half-integer bit, then clear its fraction.
   Carry into the next binade produces the correct exponent and sign. */
static inline uint64_t round_bits(uint64_t a) {
    const unsigned exponent = (a >> 52) & 0x7ffu;
    if (exponent >= 1023 + 52) return a;
    if (exponent < 1023) {
        const uint64_t sign = a & (UINT64_C(1) << 63);
        return sign | (exponent == 1022 ? UINT64_C(0x3ff0000000000000) : 0);
    }
    const unsigned shift = 1023 + 52 - exponent;
    const uint64_t half = UINT64_C(1) << (shift - 1);
    return (a + half) & (UINT64_MAX << shift);
}

double libm_round(double x) {
    uint64_t bits;
    memcpy(&bits, &x, sizeof bits);
    if ((bits & INT64_MAX) > UINT64_C(0x7ff0000000000000))
        bits |= UINT64_C(0x0008000000000000);
    bits = round_bits(bits);
    memcpy(&x, &bits, sizeof x);
    return x;
}

static int trivial(unsigned id, uint64_t a, uint32_t b) {
    switch (id) {
    case LM_POWF: return (b & 0x7fffffffu) == 0x3f800000u;
    case LM_ACOS: return (a & INT64_MAX) == UINT64_C(0x3ff0000000000000);
    case LM_ATAN2F: return ((uint32_t)a & INT32_MAX) == 0;
    case LM_LOGF: case LM_LOG2F: case LM_LOG10F: return (uint32_t)a == 0x3f800000u;
    default: return 0;
    }
}

static float one_float(unsigned id, float x, float y) {
    switch (id) {
    case LM_POWF: return libm_or_powf(x, y);
    case LM_EXPF: return libm_or_expf(x);
    case LM_EXP2F: return libm_or_exp2f(x);
    case LM_SINF: return libm_or_sinf(x);
    case LM_COSF: return libm_or_cosf(x);
    case LM_ACOSF: return libm_mu_acosf(x);
    case LM_ATAN2F: return libm_mu_atan2f(x, y);
    case LM_LOGF: return libm_or_logf(x);
    case LM_LOG2F: return libm_or_log2f(x);
    case LM_LOG10F: return libm_mu_log10f(x);
    case LM_ATANF: return libm_mu_atanf(x);
    case LM_TANF: return libm_mu_tanf(x);
    case LM_ASINF: return libm_mu_asinf(x);
    default: __builtin_unreachable();
    }
}

/* x86-64-v3 includes the v2 features. Check the OS saves both XMM and YMM
   before entering a v3 object. Nothing here depends on a particular libgcc. */
__attribute__((target("xsave"))) static int ymm_saved(void) {
    return (_xgetbv(0) & 6) == 6;
}

static int has_v3(void) {
    unsigned a, b, c, d;
    const unsigned leaf1 = bit_CMPXCHG16B | bit_SSE3 | bit_SSSE3 | bit_SSE4_1 |
        bit_SSE4_2 | bit_POPCNT | bit_AVX | bit_F16C | bit_FMA | bit_MOVBE | bit_OSXSAVE;
    if (!__get_cpuid(1, &a, &b, &c, &d) || (c & leaf1) != leaf1 || !ymm_saved()) return 0;
    const unsigned leaf7 = bit_AVX2 | bit_BMI | bit_BMI2;
    if (!__get_cpuid_count(7, 0, &a, &b, &c, &d) || (b & leaf7) != leaf7) return 0;
    const unsigned extended = bit_LAHF_LM | bit_LZCNT;
    return __get_cpuid(0x80000001, &a, &b, &c, &d) && (c & extended) == extended;
}

/* The host's window and image span stay fixed once the game starts. Only sincosf uses them.
   clear_from and clear_span give the longest run of guest addresses where a four-byte word
   is in the window, off the image and at a host address that is not null. */
static uintptr_t guest_base;
static uint64_t guest_end, image_base, image_end, clear_from, clear_span;

void ls_libm_set_memory(uintptr_t base, uint64_t end, uint64_t first, uint64_t last) {
    guest_base = base;
    guest_end = end;
    image_base = first;
    image_end = last;
    const uint64_t top = end < 4 ? 0 : end - 3;
    uint64_t from = 0, to = top;
    if (first < last) {
        /* A word at first - 3 or later reaches the image. Keep the longer side of it. */
        const uint64_t reach = first < 3 ? 0 : first - 3;
        const uint64_t below = reach < top ? reach : top, above = last < top ? last : top;
        if (below >= top - above) to = below;
        else from = above;
    }
    const uint64_t null_at = 0 - (uint64_t)base;
    if (null_at >= from && null_at < to) {
        if (null_at - from >= to - null_at - 1) to = null_at;
        else from = null_at + 1;
    }
    clear_from = from;
    clear_span = to - from;
}

/* The host range check, then the image and overlap gates, before either store. */
static inline int resolve_pair(const Ctx *c, LibmOutput *out) {
    const uint64_t a = c->x[0], b = c->x[1];
    const uintptr_t base = guest_base;
    void *const first = (void *)(base + a), *const second = (void *)(base + b);
    const uint64_t from = clear_from, span = clear_span;
    if (__builtin_expect(a - from >= span || b - from >= span, 0)) {
        const uint64_t end = guest_end;
        if (a >= end || 4 > end - a || b >= end || 4 > end - b) return LM_GUEST_RANGE;
        if (!first || !second) return LM_GUEST_RANGE;
        const uint64_t lo = image_base, hi = image_end;
        if (lo < hi && ((a < hi && lo < a + 4) || (b < hi && lo < b + 4))) return LM_IMAGE;
    }
    if (a - b + 3 < 7) return LM_OVERLAP;
    out->addresses[0] = a;
    out->addresses[1] = b;
    out->words[0] = first;
    out->words[1] = second;
    return LM_ANSWER;
}

static inline unsigned residue_size(unsigned id) {
    return id == LM_SINF ? 24 : id == LM_SINCOSF ? 8 : id == LM_ATAN2F ? 4 : 0;
}

/* Preserve the callee saves that a later frame can read. The bytes come from the
   incoming ABI registers, independently of the libm result or the FZ mode. */
static inline int resolve_residue(unsigned id, const Ctx *c, LibmOutput *out) {
    const unsigned frame = id == LM_ATAN2F ? 80 : 64;
    const uint64_t sp = c->x[31];
    const uint64_t bottom = sp - frame;
    if (__builtin_expect(sp < frame || sp > guest_end || (sp & 15), 0)) return LM_GUEST_RANGE;
    if (__builtin_expect(image_base < image_end && bottom < image_end && image_base < sp, 0)) return LM_IMAGE;
    if (id == LM_SINCOSF) {
        const uint64_t a = out->addresses[0], b = out->addresses[1];
        if (__builtin_expect(a - (bottom - 3) < frame + 3 || b - (bottom - 3) < frame + 3, 0)) return LM_OVERLAP;
        out->stack = (void *)(guest_base + bottom);
        out->residue[0] = c->vreg[9][0];
    } else if (id == LM_SINF) {
        out->stack = (void *)(guest_base + sp - 40);
        out->residue[0] = c->vreg[8][0];
        out->residue[1] = c->x[29];
        out->residue[2] = c->x[30];
    } else {
        out->stack = (void *)(guest_base + sp - 20);
        out->residue[0] = c->x[30] >> 32;
    }
    return out->stack ? LM_ANSWER : LM_GUEST_RANGE;
}

int ls_libm_residue_matches(unsigned id, const LibmOutput *out) {
    const unsigned size = residue_size(id);
    return !size || memcmp(out->stack, out->residue, size) == 0;
}

/* MXCSR reaches a kernel's result through three controls: the rounding mode,
   FTZ and DAZ. One packed add shows all three without reading the register,
   which costs more than these kernels on some CPUs. Lanes 0 and 1 round to
   (1, 1 + ulp) under round-to-nearest alone. Lane 2 has normal operands and
   an exact subnormal sum that FTZ flushes. Lane 3 adds a subnormal that DAZ
   reads as zero. The probe raises no invalid, divide or overflow flag. */
static const _Alignas(16) uint32_t probe_addend[2][4] = {
    {0x3f800000u, 0x3f800000u, 0x00c00000u, 0x00400000u},
    {0x32800000u, 0x33c00000u, 0x80800000u, 0x00800000u}};
static const _Alignas(16) uint32_t probe_sum[2][4] = {
    {0x3f800000u, 0x3f800001u, 0x00400000u, 0x00c00000u},   /* nearest, no flush */
    {0x3f800000u, 0x3f800001u, 0x00000000u, 0x00800000u}};  /* nearest, FTZ and DAZ */

static inline __attribute__((always_inline)) int controls_match(uint64_t fpcr) {
    __m128 sum = _mm_load_ps((const float *)probe_addend[0]);
    __asm__("addps %1, %0" : "+x"(sum) : "m"(*(const __m128 *)probe_addend[1]));
    /* fpcr is 0 or FZ (bit 24): shifted, it is the byte offset of the mode's row. */
    const __m128i *const expected = (const __m128i *)((const char *)probe_sum + (fpcr >> 20));
    const __m128i same = _mm_cmpeq_epi32(_mm_castps_si128(sum), _mm_load_si128(expected));
    return _mm_movemask_epi8(same) == 0xffff;
}

/* Not a decline: the probe found other controls, and the caller runs the call again under the kernel's. */
enum { LM_CONTROLS = -1 };

/* Inline into each entry so only that export's inputs, gates and kernel remain.
   fpcr is 0 or FZ alone. Every unary export declines on its argument bits alone:
   a scan of all 2^32 arguments in both modes found the kernels' NaN and
   FZ-tiny results at exactly the arguments tested here.
   Both modes run one path with no taken branch before the kernel: FZ enters
   as data. As a float pattern FZ (bit 24) is twice the smallest normal, the
   bound of the tiny gates, so those compare with fpcr itself; the other FZ
   gates test the rare argument range first and the mode after it. */
_Static_assert((UINT64_C(1) << 24) == 2 * 0x00800000u, "FZ is the float tiny bound");
static inline __attribute__((always_inline))
int eligible(unsigned id, const Ctx *c, int checked_trivial, uint64_t fpcr) {
    const int flush = fpcr != 0;
    const int inverse_cosine = id == LM_ACOS || id == LM_ACOSF;
    const int wide = id == LM_ACOS || id == LM_ROUND;
    const int pair = id == LM_ATAN2F || id == LM_POWF || id == LM_FMODF;
    /* These five return an argument below twice the smallest normal unchanged. */
    const int small_through = id == LM_ATANF || id == LM_SINF || id == LM_SINCOSF || id == LM_TANF || id == LM_ASINF;
    const uint64_t a = c->vreg[0][0], b = pair ? c->vreg[1][0] : 0;
    const uint64_t mask = wide ? INT64_MAX : INT32_MAX;
    const uint64_t normal = wide ? UINT64_C(0x0010000000000000) : 0x00800000u;
    const uint64_t inf = wide ? UINT64_C(0x7ff0000000000000) : 0x7f800000u;
    const uint64_t x = a & mask, y = pair ? b & INT32_MAX : 0;
    if (small_through) {
        /* Answered from fpcr (0, or the tiny bound under FZ) up to top. Doubling drops the
           sign; counted from just past top, the declined arguments are one run from zero. */
        const uint32_t top = id == LM_ASINF ? 0x3f800000u : id == LM_ATANF ? 0x7f800000u : 0x7f7fffffu;
        const uint32_t past = 2 * top + 2;
        if (__builtin_expect(2 * (uint32_t)a - past < 2 * (uint32_t)fpcr - past, 0)) {
            if (x > top) return x > inf ? LM_NAN_INPUT : LM_NAN_OUTPUT;
            return x && x < normal ? LM_SUBNORMAL_INPUT : LM_TINY_OUTPUT;
        }
    } else if (inverse_cosine) {
        const uint64_t one = wide ? UINT64_C(0x3ff0000000000000) : 0x3f800000u;
        if (x > one) return x > inf ? LM_NAN_INPUT : LM_NAN_OUTPUT;
        if ((!checked_trivial || id == LM_ACOSF) && x == one) return LM_TRIVIAL;
    } else if (id == LM_LOGF || id == LM_LOG2F || id == LM_LOG10F) {
        if ((uint32_t)a > inf) {
            if (x > inf) return LM_NAN_INPUT;
            if (x) return flush && x < normal ? LM_SUBNORMAL_INPUT : LM_NAN_OUTPUT;
        }
    } else if (id == LM_COSF) {
        if (x >= inf) return x > inf ? LM_NAN_INPUT : LM_NAN_OUTPUT;
    } else if (x > inf || y > inf) {
        return LM_NAN_INPUT;
    }
    if (!checked_trivial && !inverse_cosine && trivial(id, a, (uint32_t)b)) return LM_TRIVIAL;
    if (!small_through && __builtin_expect((x - 1 < normal - 1) | (pair && y - 1 < normal - 1), 0) && flush) {
        return LM_SUBNORMAL_INPUT;      /* a subnormal that is not zero */
    }

    /* The first arguments whose result is below twice the smallest normal. */
    if (__builtin_expect((id == LM_EXPF && (uint32_t)a >= 0xc2ad496cu) ||      /* near -86.6 */
                         (id == LM_EXP2F && (uint32_t)a >= 0xc2fa0001u), 0) && /* below -125 */
        flush)
        return LM_TINY_OUTPUT;
    return LM_ANSWER;
}

static inline __attribute__((always_inline))
int eval_at(unsigned id, const Ctx *c, LibmOutput *o, int checked_trivial, int controls_set, uint64_t fpcr, int direct) {
    const int why = eligible(id, c, checked_trivial, fpcr);
    if (why != LM_ANSWER) return why;
    uint64_t *const out = o->values;
    const int pair = id == LM_ATAN2F || id == LM_POWF || id == LM_FMODF;
    const uint64_t a = c->vreg[0][0], b = pair ? c->vreg[1][0] : 0;

    if (id == LM_ROUND) {
        const uint64_t rounded = round_bits(a);
        /* A zero result under FZ: both terms are zero only then. */
        if (!((rounded & INT64_MAX) | (fpcr ^ (UINT64_C(1) << 24)))) return LM_TINY_OUTPUT;
        out[0] = rounded;
        out[1] = 0;
        return LM_ANSWER;
    }
    if (id == LM_FMODF) {
        const uint32_t remainder = libm_mu_fmodf_bits((uint32_t)a, (uint32_t)b);
        const uint32_t magnitude = remainder & INT32_MAX;
        if (magnitude > 0x7f800000u) return LM_NAN_OUTPUT;
        if (magnitude < c->fpcr) return LM_TINY_OUTPUT;
        out[0] = remainder;
        out[1] = 0;
        return LM_ANSWER;
    }

    /* A game thread already runs at the kernel's controls (MXCSR follows
       FPCR.FZ), so the kernel runs as the thread is and leaves the flags it
       raises. Nothing reads the host's flags: FPSR is guest state. */
    const int writes = direct && id == LM_SINCOSF;
    if (id == LM_SINCOSF) {
        const int why = resolve_pair(c, o);
        if (why != LM_ANSWER) return why;
    }
    if (!controls_set && __builtin_expect(!controls_match(fpcr), 0)) return LM_CONTROLS;
    if (id == LM_SINF || id == LM_SINCOSF) {
        const int why = resolve_residue(id, c, o);
        if (why != LM_ANSWER) return why;
    }
    uint64_t result = 0, second = 0;
    if (id == LM_ACOS) {
        double arg, value;
        memcpy(&arg, &a, sizeof arg);
        value = libm_mu_acos(arg);
        memcpy(&result, &value, sizeof result);
    } else if (writes) {
        libm_or_sincosf(as_float((uint32_t)a), o->words[0], o->words[1]);
        return LM_ANSWER;
    } else if (id == LM_SINCOSF) {
        float s, c;
        libm_or_sincosf(as_float((uint32_t)a), &s, &c);
        result = as_uint(s);
        second = as_uint(c);
    } else {
        result = as_uint(one_float(id, as_float((uint32_t)a), as_float((uint32_t)b)));
    }
    /* The two-argument results are tested themselves. */
    if (pair) {
        const uint64_t magnitude = result & INT32_MAX;
        if (magnitude > 0x7f800000u) return LM_NAN_OUTPUT;
        if (magnitude < c->fpcr) return LM_TINY_OUTPUT;
    }
    if (id == LM_ATAN2F) {
        const int why = resolve_residue(id, c, o);
        if (why != LM_ANSWER) return why;
    }
    out[0] = result;
    out[1] = second;
    return LM_ANSWER;
}

static inline __attribute__((always_inline))
int eval(unsigned id, const Ctx *c, LibmOutput *out, int checked_trivial, int controls_set, int direct) {
    const uint64_t fpcr = c->fpcr;
    if (fpcr & ~(UINT64_C(1) << 24)) return LM_FPCR;
    return eval_at(id, c, out, checked_trivial, controls_set, fpcr, direct);
}

/* Published before the lift's enable byte. Fold CPU support into the byte the C entry already tests. */
enum { LM_DISABLED, LM_DIRECT, LM_DIAGNOSTICS, LM_DIAGNOSTICS_NO_CPU };
static atomic_uchar path;

int ls_libm_cpu_supported(void) { return has_v3(); }

void ls_libm_set_path(int diagnostics, int supported) {
    const unsigned char mode = diagnostics ? (supported ? LM_DIAGNOSTICS : LM_DIAGNOSTICS_NO_CPU)
                                           : (supported ? LM_DIRECT : LM_DISABLED);
    atomic_store_explicit(&path, mode, memory_order_relaxed);
}

/* Any other caller's controls: run every gate and the kernel again at the
   word the kernel needs, then put the caller's word back. */
__attribute__((cold, noinline))
static int prepare_at_controls(unsigned id, const Ctx *c, LibmOutput *out) {
    const unsigned saved = _mm_getcsr();
    _mm_setcsr(c->fpcr ? 0x9fc0u : 0x1f80u);
    const int why = eval(id, c, out, 0, 1, 0);
    _mm_setcsr(saved);
    return why;
}

/* From host/game_host.h. Match the write watch used by the lifted stores. */
void hos_guest_mark(uint64_t a, unsigned size);

static inline void mark_page(uint64_t a) {
    if (A64_GPU_PAGE(a)) __atomic_store_n(&A64_DIRTY[A64_DIRTY_AT(a)], 1, __ATOMIC_RELEASE);
}

__attribute__((cold, noinline))
static void mark_multiple_pages(uint64_t a, uint64_t b) {
    const uint64_t first = a < b ? a : b, second = a < b ? b : a;
    mark_page(first);
    if ((first ^ (first + 3)) >> 12) mark_page(first + 3);
    if (((first + 3) ^ second) >> 12) mark_page(second);
    if ((second ^ (second + 3)) >> 12) mark_page(second + 3);
}

static inline void mark_pair(uint64_t a, uint64_t b) {
    const int multiple = (((a ^ (b + 3)) | (b ^ (a + 3))) >> 12) != 0;
    if (__builtin_expect(!A64_GPU_PAGES, 0)) {
        /* The host stand-in records ranges instead of publishing page tables. */
        hos_guest_mark(a, 4);
        if (multiple) hos_guest_mark(b, 4);
    } else if (__builtin_expect(multiple, 0)) {
        mark_multiple_pages(a, b);
    } else {
        mark_page(a);
    }
}

static inline __attribute__((always_inline))
void store(unsigned id, Ctx *c, const LibmOutput *out, int written) {
    const unsigned size = residue_size(id);
    if (size) memcpy(out->stack, out->residue, size);
    if (id == LM_SINCOSF) {
        const uint64_t a = out->addresses[0], b = out->addresses[1];
        const uint32_t sine = (uint32_t)out->values[0], cosine = (uint32_t)out->values[1];
        if (!written) {
            memcpy(out->words[0], &sine, sizeof sine);
            memcpy(out->words[1], &cosine, sizeof cosine);
        }
        /* Both stores come before their marks. Two words on one page share its mark. */
        mark_pair(a, b);
    } else {
        _mm_storeu_si128((__m128i *)c->vreg[0], _mm_cvtsi64_si128((long long)out->values[0]));
    }
}

int ls_libm_prepare(unsigned id, const Ctx *c, LibmOutput *out) {
    const unsigned char mode = atomic_load_explicit(&path, memory_order_relaxed);
    if (mode == LM_DISABLED || mode == LM_DIAGNOSTICS_NO_CPU) return LM_CPU;
    const int why = eval(id, c, out, 0, 0, 0);
    return why == LM_CONTROLS ? prepare_at_controls(id, c, out) : why;
}

void ls_libm_store(unsigned id, Ctx *c, const LibmOutput *out) {
    store(id, c, out, 0);
}

int ls_libm_diagnostics(Ctx *c, uint64_t entry, unsigned id);

/* Keep the distinction between a CPU decline and diagnostics out of the direct entry,
   which only compares the byte. It was published before any entry ran. */
__attribute__((cold, noinline))
static int diagnostic_entry(Ctx *c, uint64_t entry, unsigned id) {
    const unsigned char mode = atomic_load_explicit(&path, memory_order_relaxed);
    if (mode == LM_DISABLED || mode == LM_DIRECT) return 0;
    return ls_libm_diagnostics(c, entry, id);
}

__attribute__((cold, noinline))
static int entry_at_controls(Ctx *c, unsigned id) {
    LibmOutput out;
    if (prepare_at_controls(id, c, &out) != LM_ANSWER) return 0;
    store(id, c, &out, 0);
    return 1;
}

static inline __attribute__((always_inline))
int kernel_entry(Ctx *c, uint64_t entry, unsigned id, int checked_trivial) {
    if (atomic_load_explicit(&path, memory_order_relaxed) != LM_DIRECT) return diagnostic_entry(c, entry, id);
    LibmOutput out;
    const int why = eval(id, c, &out, checked_trivial, 0, 1);
    if (why != LM_ANSWER) return __builtin_expect(why == LM_CONTROLS, 0) ? entry_at_controls(c, id) : 0;
    store(id, c, &out, 1);
    return 1;
}

/* The lift passes each hook its function's own context, never a null one. */
#define LIBM_ENTRY(name, id) \
    int entry_sym_##name(Ctx *c, uint64_t entry) { \
        return kernel_entry(c, entry, id, 0); \
    }

/* The vendored unit computes and stores the scalar. No host frame is needed
   before the jump, and the kernel returns directly to the lift. */
#define LIBM_TAIL(name, id, checked_trivial) \
    extern int libm_store_##name(Ctx *, uint64_t); \
    if (atomic_load_explicit(&path, memory_order_relaxed) != LM_DIRECT) return diagnostic_entry(c, entry, id); \
    const uint64_t fpcr = c->fpcr; \
    if (fpcr & ~(UINT64_C(1) << 24) || eligible(id, c, checked_trivial, fpcr) != LM_ANSWER) return 0; \
    if (__builtin_expect(!controls_match(fpcr), 0)) return entry_at_controls(c, id); \
    __attribute__((musttail)) return libm_store_##name(c, entry);

#define LIBM_TAIL_ENTRY(name, id) \
    int entry_sym_##name(Ctx *c, uint64_t entry) { LIBM_TAIL(name, id, 0) }

/* Keep the frame for the kernel off the shortcut path. Diagnostics still
   runs the usual gates and records the original decline reason. */
#define LIBM_SHORTCUT_ENTRY(name, id, run) \
    __attribute__((noinline)) static int entry_##name(Ctx *c, uint64_t entry) { \
        run(name, id, 1) \
    } \
    int entry_sym_##name(Ctx *c, uint64_t entry) { \
        if (!trivial(id, c->vreg[0][0], (uint32_t)c->vreg[1][0])) return entry_##name(c, entry); \
        if (atomic_load_explicit(&path, memory_order_relaxed) != LM_DIRECT) return diagnostic_entry(c, entry, id); \
        return 0; \
    }

#define LIBM_CALL(name, id, checked_trivial) return kernel_entry(c, entry, id, checked_trivial);

LIBM_SHORTCUT_ENTRY(powf, LM_POWF, LIBM_CALL)
LIBM_ENTRY(expf, LM_EXPF)
LIBM_TAIL_ENTRY(exp2f, LM_EXP2F)
LIBM_ENTRY(sinf, LM_SINF)
LIBM_TAIL_ENTRY(cosf, LM_COSF)
LIBM_ENTRY(sincosf, LM_SINCOSF)
LIBM_SHORTCUT_ENTRY(acos, LM_ACOS, LIBM_CALL)
LIBM_ENTRY(acosf, LM_ACOSF)
LIBM_SHORTCUT_ENTRY(atan2f, LM_ATAN2F, LIBM_CALL)
LIBM_SHORTCUT_ENTRY(logf, LM_LOGF, LIBM_CALL)
LIBM_SHORTCUT_ENTRY(log2f, LM_LOG2F, LIBM_CALL)
LIBM_SHORTCUT_ENTRY(log10f, LM_LOG10F, LIBM_TAIL)
LIBM_ENTRY(atanf, LM_ATANF)
LIBM_ENTRY(tanf, LM_TANF)
LIBM_TAIL_ENTRY(asinf, LM_ASINF)
LIBM_ENTRY(fmodf, LM_FMODF)
LIBM_ENTRY(round, LM_ROUND)
