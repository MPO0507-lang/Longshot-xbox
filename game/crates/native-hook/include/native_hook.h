/* What a native area's adapters share, in C (native-hook's C side; the crate's README, "Adapters").

   A native piece's adapter is `void native_<area>_<piece>(Ctx *c, A64Fn body)`: the lift's thin wrapper of the
   piece's function jumps to it behind the area's switch byte (builder/crates/edits, `Wrap::Native`), with the
   function's own body, which the adapter runs when it declines. The adapter maps the guest's registers and memory onto its kernel's interface
   and back, and asks nothing per call that the build already decided (the build, the ExeFS patches: the lift wrote no
   wrapper otherwise) nor anything the switch byte holds. What stays per call is what exactness needs, all inline here:

   - the float-mode gate (FPCR at the Arm's default but FZ): nh_gate_open, nh_fz;
   - a guest range in the window, the host's check (host/hos.h hos_guest_range): nh_range, and nh_resolver for a kernel
     that takes a resolver;
   - an output outside the game's loaded image (every module, then the main module): nh_in_image;
   - a store marked for the renderer's write watch, as the lifted stores mark theirs (builder/rt/a64.h A64_MARK): nh_mark;
   - MXCSR at the word a kernel's proof had, around a kernel that does not set it itself (native_hook::fp::at_default):
     nh_default_enter, nh_default_leave.

   NATIVE_HOOK_FAKE builds an adapter over the stand-in host instead (host-sys's fake, for the crates' game-free tests and
   the offline proofs): the window, the image and the marks are then native-hook's `fake_c` functions; everything else is
   the same code. An adapter built so is named by NH_NAME (`fake_native_...`) and never linked into the game. */
#ifndef NATIVE_HOOK_H
#define NATIVE_HOOK_H
#include <immintrin.h>
#include <stdint.h>

#ifndef A64_RUNTIME
#define A64_RUNTIME 1   /* (the adapters are the runtime's, beside the host's C: the page marks through its pointers) */
#endif
#include "a64.h"

#ifdef NATIVE_HOOK_FAKE
#define NH_NAME(name) fake_##name
#else
#define NH_NAME(name) name
#endif

/* FPCR's bits a kernel written for the Arm's default float mode with FZ does not follow (native_hook::regs::
   FPCR_NOT_PLAIN), FPSR's cumulative flags (FPSR_FLAGS: what a kernel is told is set already) */
#define NH_FPCR_NOT_PLAIN (UINT64_C(0x06C8FF07) | UINT64_C(1) << 32)
#define NH_FPSR_FLAGS 0x9fu

static inline int nh_gate_open(uint64_t fpcr) { return (fpcr & NH_FPCR_NOT_PLAIN) == 0; }
static inline uint32_t nh_fz(uint64_t fpcr) { return (uint32_t)(fpcr >> 24) & 1u; }

/* whether [a, a + an) and [b, b + bn) meet (native_hook::mem::overlaps: wrapping sums) */
static inline int nh_overlaps(uint64_t a, uint64_t an, uint64_t b, uint64_t bn) { return a < b + bn && b < a + an; }

#ifdef NATIVE_HOOK_FAKE
void *nh_fake_range(uint64_t a, uint64_t n);
int nh_fake_in_image(uint64_t a, uint64_t n);
void nh_fake_mark(uint64_t a, uint64_t n);
static inline void *nh_range(uint64_t a, uint64_t n) { return nh_fake_range(a, n); }
static inline int nh_in_image(uint64_t a, uint64_t n) { return nh_fake_in_image(a, n); }
static inline void nh_mark(uint64_t a, uint64_t n) { nh_fake_mark(a, n); }
#else
/* (host/hos.h's guest window: A64_PTR of an address below its end) */
#define NH_SPACE_END UINT64_C(0x8000000000)
static inline void *nh_range(uint64_t a, uint64_t n) {
    return a < NH_SPACE_END && n <= NH_SPACE_END - a ? (void *)A64_PTR(a) : (void *)0;
}
/* (the host's: host/game_module.c, set when the game module loads, before the game's threads) */
extern uint64_t hos_image_base, hos_image_end, hos_main_base, hos_main_size;
static inline int nh_in_image(uint64_t a, uint64_t n) {
    const uint64_t base = hos_image_base, end = hos_image_end, size = end > base ? end - base : 0;
    return (size && nh_overlaps(a, n, base, size)) || (hos_main_size && nh_overlaps(a, n, hos_main_base, hos_main_size));
}
/* the pages of the first and the last byte, as a lifted store marks its own: for n up to a page */
static inline void nh_mark(uint64_t a, uint64_t n) { A64_MARK(a, n); }
#endif

/* a kernel's resolver of guest ranges (`void *(*)(uint64_t, uint64_t)`): nh_range, a function of each adapter's file */
static void *nh_resolver(uint64_t a, uint64_t n) __attribute__((unused));
static void *nh_resolver(uint64_t a, uint64_t n) { return nh_range(a, n); }

/* MXCSR at its default (0x1F80, round to nearest, every exception masked, no FTZ or DAZ) with the caller's six flags,
   for a kernel proven at that word: the caller's word, to give nh_default_leave. On a thread already there no write;
   on a game thread with FZ (FTZ and DAZ set) one ldmxcsr each way (native_hook::fp::at_default) */
static inline unsigned nh_default_enter(void) {
    const unsigned caller = _mm_getcsr(), entry = 0x1F80u | (caller & 0x3Fu);
    if (caller != entry) _mm_setcsr(entry);
    return caller;
}
/* the caller's whole word back, its flags as they were (the kernel's own left out), unless it was the default */
static inline void nh_default_leave(unsigned caller) {
    if (caller != (0x1F80u | (caller & 0x3Fu))) _mm_setcsr(caller);
}

#endif
