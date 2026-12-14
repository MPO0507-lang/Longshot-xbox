/* The native NVN layer's API (HOS_NVN_NATIVE=1): TOTK's NVN calls are answered here instead of by the lifted NVN
   driver over an emulated Switch GPU (hos/gpu.c). See gpu/render/rx_nvn.h for the design; the replay of what is
   recorded here is the Vulkan back end's (gpu/vk/vk_replay.cpp).

   - Objects with semantics (device, memory pools, buffers, textures, samplers, descriptor pools, queue, window, sync,
     events, command buffer memory) are implemented as NVN defines them, in place in the game's object memory.
   - Calls that only change GPU state or do GPU work (state objects bound, draws, clears, copies...) are recorded as
     commands in host memory; a submit replays them (rx_nvn_submit) at the submit call, which is when the console reads
     what they point at: TOTK fills deferred texture tables and constant pools for a frame just before its submit and
     rewrites them just after.
   - A function TOTK has not been seen calling stops the game with its name when called (no silent wrong result).

   Calls come from lifted code: arguments are in the guest registers (x0-x7, floats in v0-v7), pointers are guest
   addresses. Adapted from the MIT-licensed NVN layer of d2r-mobile / MacNativeGames (jhaizhou), which runs TOTK on
   Metal: its semantics, TOTK findings and command records; simplified here where noted.

   mkw-recomp: TOTKPort's hos/nvn_native.c (e88744a) for Mario Kart World's NVN2 (API 231.39): the Switch 2 driver's
   device limits, GPU addresses over the 64-bit guest window (identity below 1 TB, virtual pools above), and NVN2's
   own procs (program builders, native images, sparse tile layouts, recording modes). The SDK's exports reach the
   same functions as the proc table (nvn2_dispatch, from gen/nvn2_exports.c). */
#include "hos.h"
#include "shadow_slot.h"   /* (the storage a character's shadow map reserves) */
#include <stdatomic.h>
#include "scene_format.h"   /* (the scene's light in RGBA16F with PsychoV35) */
#include "nvn_records.h"
#include "../gpu/vk/vk_api.h"
#include "../game/game.h"   /* (game_prompts_pool, game_prompts_pool_gone: the Button prompts system mod's events) */
#include "game_settings.h"   /* (HOS_SETTING_START: system/host-settings' nvn_rec_shift, shadow_bucket) */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#ifdef TRACY_ENABLE
#define HT_WRAP_LOCKS   /* (LONGSHOT_TRACY: this file's locks that have to wait are zones) */
#include "hos_tracy.h"
#endif
#ifndef LONGSHOT_ENV_H   /* (env_on: the switches' one rule) */
#include "../gpu/vk/compat/longshot_env.h"
#endif
uint64_t hos_hostcall(const char *name, void (*fn)(Ctx *, void *), void *user);   /* hos_hostcall.c */
void hos_gpu_track(uint64_t guest, uint64_t size, int on);                          /* nvdrv.c */

/* ---- calling convention: arguments from the guest registers ---- */
#define NV(name) static void n_##name(Ctx *c, void *u_)
static void die(const char *fmt, ...);
/* (longshot) guest memory this layer reads or writes for the game: the n bytes at a, which must lie in the guest window
   (die otherwise). Objects and arrays are guest memory, so their addresses and sizes are checked before use. An
   object argument of no known size (P) is checked for its start (NVN_OBJ_MIN bytes): the window's top region ends at
   the window's end, so an object there may end there too; arrays and objects of known size are checked whole. */
#define NVN_OBJ_MIN 1u
static void *gw(uint64_t a, uint64_t n) {
    void *p = hos_guest_range(a, n);
    if (!p) die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)a, (unsigned long long)n);
    return p;
}
/* (longshot) a host pointer read from guest memory (a pool or texture an object names): it must point into the window */
static int in_guest_window(const void *p, size_t n) {
    const uintptr_t q = (uintptr_t)p, base = (uintptr_t)A64_MEM;
    return q >= base && hos_guest_range(q - base, n) != NULL;
}
static const void *in_window(const void *p, size_t n) {
    if (p && !in_guest_window(p, n)) die("object pointer %p is outside the guest window", p);
    return p;
}
#define POOL(p) ((const nvn_pool *)in_window((p), sizeof(nvn_pool)))
#define P(i) ((void *)(c->x[i] ? gw(c->x[i], NVN_OBJ_MIN) : NULL))   /* host pointer of a guest pointer argument */
#define PN(i, n) ((void *)(c->x[i] ? gw(c->x[i], (n)) : NULL))     /* the same for an array of n bytes */
#define I(i) ((int)c->x[i])
#define U32(i) ((uint32_t)c->x[i])
#define U64(i) (c->x[i])
#define BOOL(i) ((int)(c->x[i] & 0xff))               /* NVNboolean: callers do not extend it */
static float fl(const Ctx *c, int i) { float f; memcpy(&f, &c->vreg[i][0], 4); return f; }
#define F(i) fl(c, i)                                  /* the i-th float argument (v0-v7) */
static void retf(Ctx *c, float f) { memset(c->vreg[0], 0, 16); memcpy(&c->vreg[0][0], &f, 4); }
static uint64_t h2g(const void *p) { return p ? (uint64_t)((const uint8_t *)p - A64_MEM) : 0; }
#define RETP(p) RET(h2g(p))

static int nvn_log_on(void) { static int v = -1; if (v < 0) v = env_on("HOS_NVN_LOG_OBJECTS"); return v; }
#define OLOG(...) do { if (nvn_log_on()) hos_log("nvn: " __VA_ARGS__); } while (0)
static void die(const char *fmt, ...) {
    char b[512];
    va_list a;
    va_start(a, fmt);
    vsnprintf(b, sizeof b, fmt, a);
    va_end(a);
    hos_fatal(NULL, "native NVN: %s", b);
}

/* ---- serials, GPU addresses, virtual pools ---- */
static volatile LONG64 serials;
static uint64_t new_serial(void) { return (uint64_t)InterlockedIncrement64(&serials); }

#define VPAGE 0x10000ull                     /* NVN virtual mapping granularity (64 KiB) */
#define VBASE 0x10000000000ull               /* virtual pools' GPU addresses start at 1 TB: past the 512 GB guest window */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
/* page[i]: guest address, 0 unmapped; run[i]: how many pages from i on are contiguous in guest memory (0 unmapped).
   A finalized pool's map stays allocated (dead), so lookups can use a map without the lock: the renderer asks
   tens of thousands of times a frame (render targets live in virtual pools; nvn_gpu_contiguous walked up to 1 GB
   page by page, each page a locked list walk: 8% of the replay thread) */
struct nvn_vmap { uint64_t gpu, size; uint64_t *page; uint32_t *run; struct nvn_vmap *next; };
static struct nvn_vmap *vmaps, *dead_vmaps;
#endif
static SRWLOCK vmap_lock = SRWLOCK_INIT;
static volatile LONG vmap_gen = 1;           /* bumped when a map is added or removed */
static volatile LONG vpage_gen = 1;          /* bumped by every virtual page (re)mapping too (the renderer's caches) */
uint32_t nvn_vmap_generation(void) {
    return (uint32_t)__atomic_load_n(&vpage_gen, __ATOMIC_ACQUIRE) + (uint32_t)__atomic_load_n(&vmap_gen, __ATOMIC_ACQUIRE);
}
/* Registry lookup */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(VPAGE == (1ull << 16) && VBASE == (1ull << 40), "hos-nvn packed page geometry");
static hos_nvn_map_view pool_vmap(const nvn_pool *o) {
    return hos_nvn_pool_view(o);
}
#else
static uint64_t next_vbase = VBASE;

static struct nvn_vmap *vmap_find(uint64_t gpu) {
    static _Thread_local struct nvn_vmap *last;
    static _Thread_local LONG last_gen;
    struct nvn_vmap *m = last;
    if (m && last_gen == __atomic_load_n(&vmap_gen, __ATOMIC_ACQUIRE) && gpu >= m->gpu && gpu < m->gpu + m->size) return m;
    AcquireSRWLockShared(&vmap_lock);
    for (m = vmaps; m; m = m->next)
        if (gpu >= m->gpu && gpu < m->gpu + m->size) break;
    last_gen = vmap_gen;
    ReleaseSRWLockShared(&vmap_lock);
    last = m;
    return m;
}
static void vmap_runs(struct nvn_vmap *m) {   /* (vmap_lock held exclusively) */
    const uint64_t n = m->size / VPAGE;
    for (uint64_t i = n; i-- > 0;)
        m->run[i] = !m->page[i] ? 0
                  : i + 1 < n && m->page[i + 1] && m->page[i + 1] == m->page[i] + VPAGE ? m->run[i + 1] + 1 : 1;
}
/* (longshot) a virtual pool's page table, from the host's list by the pool's GPU address (the pool object is guest memory) */
static struct nvn_vmap *pool_vmap(const nvn_pool *o) {
    if (!(o->flags & NVN_MEMORY_POOL_FLAGS_VIRTUAL) || o->gpu < VBASE) return NULL;
    struct nvn_vmap *m = vmap_find(o->gpu);
    return m && m->gpu == o->gpu ? m : NULL;
}
#endif
uint64_t nvn_gpu_guest(uint64_t gpu) {
    /* (mkw-recomp: nothing is mapped below the system region at 16 MB: a small address is an unbound buffer, which
       TOTK's fully committed 4 GB window read as zeros and MKW's sparse window faults on) */
    if (gpu < VBASE) return gpu >= HOS_SYSTEM_BASE && gpu < HOS_SPACE_END ? gpu : 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_virtual_address(gpu);
#else
    const struct nvn_vmap *m = vmap_find(gpu);
    if (!m) return 0;
    const uint64_t p = m->page[(gpu - m->gpu) / VPAGE];
    return p ? p + (gpu - m->gpu) % VPAGE : 0;
#endif
}
uint8_t *nvn_gpu_host(uint64_t gpu) {
    const uint64_t g = nvn_gpu_guest(gpu);
    return g ? (uint8_t *)GP(g) : NULL;
}
uint64_t nvn_gpu_contiguous(uint64_t gpu, uint64_t n) {
    if (gpu < VBASE) {   /* (longshot: up to the guest window's end, not past it) */
        if (gpu < HOS_SYSTEM_BASE || gpu >= HOS_SPACE_END) return 0;
        return n < HOS_SPACE_END - gpu ? n : HOS_SPACE_END - gpu;
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const uint64_t have = hos_nvn_virtual_span(gpu).size;
#else
    const struct nvn_vmap *m = vmap_find(gpu);
    if (!m) return 0;
    const uint64_t i = (gpu - m->gpu) / VPAGE;
    if (!m->page[i]) return 0;
    const uint64_t have = (uint64_t)m->run[i] * VPAGE - (gpu - m->gpu) % VPAGE;
#endif
    return have < n ? have : n;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(HOS_SYSTEM_BASE == 0x1000000, "hos-nvn first identity mapping");
static void guest_written(uint8_t *dst, size_t n) { HOS_WRITTEN(dst, n); }
static const hos_nvn_guest nvn_guest = {GP(0), HOS_SPACE_END, guest_written};
uint8_t *nvn_gpu_span(uint64_t gpu, uint64_t *available) {
    const uint64_t address = hos_nvn_gpu_span(&nvn_guest, gpu, available);
    return address ? GP(address) : NULL;
}
#endif
int nvn_gpu_read(uint64_t gpu, void *dst, uint64_t n) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_gpu_read(&nvn_guest, gpu, dst, n);
#else
    uint8_t *d = (uint8_t *)dst;
    while (n) {
        const uint64_t k = nvn_gpu_contiguous(gpu, n);
        const uint8_t *s = k ? nvn_gpu_host(gpu) : NULL;
        if (!s) return 0;
        memcpy(d, s, k);
        d += k, gpu += k, n -= k;
    }
    return 1;
#endif
}
/* (longshot, HOS_NVN_PROG_KEEP: a released program's stages, MkwVkHost's) nvn_gpu_read for a copy kept past the game's next
   write: a virtual pool's mapping held still through the whole copy (vmap_lock shared: a remap waits, so a run's length and its
   pages are one mapping's), and each piece read by hos_mem_copy_out, which neither faults nor commits a page (Windows: a page the
   game gave back and the host decommitted fails the read). A page the game gave back may still read: Linux keeps the window
   mapped and zeroes it, and pages under a Vulkan import stay committed, zeroed, on either system. So a piece with a page the game
   gave back and has not mapped again (hos_pages_given_back, hos_mem.c), before its copy or once it is done, is not taken either:
   its bytes are not the program's. 1 with every byte copied, 0 not */
int hos_mem_copy_out(uint64_t a, void *dst, uint64_t n);   /* (game_guest.c) */
static int snapshot_piece(uint64_t g, void *d, uint64_t k) {
    int ok = g && !hos_pages_given_back(g, k) && hos_mem_copy_out(g, d, k) && !hos_pages_given_back(g, k);
    return ok;
}
int nvn_gpu_snapshot(uint64_t gpu, void *dst, uint64_t n) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!n) return 1;
    if (!dst || n > PTRDIFF_MAX || gpu < HOS_SYSTEM_BASE) return 0;
#endif
    AcquireSRWLockShared(&vmap_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    int ok = hos_nvn_snapshot(gpu, dst, n, snapshot_piece);
#else
    uint8_t *d = (uint8_t *)dst;
    int ok = 1;
    while (ok && n) {
        uint64_t g = 0, k = n;
        if (gpu < VBASE) g = gpu >= HOS_SYSTEM_BASE ? gpu : 0;   /* (as nvn_gpu_guest; hos_mem_copy_out checks the window's end) */
        else {
            const struct nvn_vmap *m = vmaps;   /* (not vmap_find: it takes the lock again) */
            while (m && !(gpu >= m->gpu && gpu < m->gpu + m->size)) m = m->next;
            const uint64_t i = m ? (gpu - m->gpu) / VPAGE : 0, in = m ? (gpu - m->gpu) % VPAGE : 0;
            if (m && m->page[i]) g = m->page[i] + in, k = (uint64_t)m->run[i] * VPAGE - in;
            if (k > n) k = n;
        }
        ok = snapshot_piece(g, d, k);
        d += k, gpu += k, n -= k;
    }
#endif
    ReleaseSRWLockShared(&vmap_lock);
    return ok;
}
int nvn_gpu_write(uint64_t gpu, const void *src, uint64_t n) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_gpu_write(&nvn_guest, gpu, src, n);
#else
    const uint8_t *s = (const uint8_t *)src;
    while (n) {
        const uint64_t k = nvn_gpu_contiguous(gpu, n);
        uint8_t *d = k ? nvn_gpu_host(gpu) : NULL;
        if (!d) return 0;
        memcpy(d, s, k);
        HOS_WRITTEN(d, (size_t)k);
        s += k, gpu += k, n -= k;
    }
    return 1;
#endif
}

/* ---- device ---- */
uint64_t nvn_native_proc(const char *name);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void put_guest_int(Ctx *, int, int);
static nvn_dev_builder *device_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_dev_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_dev_builder)) die("invalid device builder");
    return p;
}
static nvn_dev *device_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_dev));
    if (!p || (uintptr_t)p % _Alignof(nvn_dev)) die("invalid device");
    return p;
}
int nvn_depth_minus_w(void) { return hos_nvn_depth_minus_w(); }
NV(nvnDeviceBuilderSetDefaults) { hos_nvn_device_flags(device_builder(c, 0), 0); }
NV(nvnDeviceBuilderSetFlags) { hos_nvn_device_flags(device_builder(c, 0), U32(1)); }
NV(nvnDeviceInitialize) {
    nvn_dev *o = device_object(c);
    const uint32_t flags = hos_nvn_device_init(o, device_builder(c, 1));
    hos_log("nvn: native NVN device (flags %#x): no Switch GPU emulation", flags);
    RET(1);
}
NV(nvnDeviceFinalize) { hos_nvn_device_finalize(device_object(c)); }
#else
static volatile LONG depth_minus_w = 1;   /* (the game's mode from the start: the shaders prepared before the game made its device were
                                            translated without the depth conversion, and the menu's text and logo fell outside the depth range
                                            on a first start. d3zessete, Longshot PR 54) */
int nvn_depth_minus_w(void) { return depth_minus_w != 0; }

NV(nvnDeviceBuilderSetDefaults) { memset(P(0), 0, sizeof(nvn_dev_builder)); }
NV(nvnDeviceBuilderSetFlags) { ((nvn_dev_builder *)P(0))->flags = U32(1); }
NV(nvnDeviceInitialize) {
    nvn_dev *o = (nvn_dev *)P(0);
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('D', 'E', 'V', 0);
    o->flags = ((const nvn_dev_builder *)P(1))->flags;
    hos_log("nvn: native NVN device (flags %#x): no Switch GPU emulation", o->flags);
    RET(1);
}
NV(nvnDeviceFinalize) { ((nvn_dev *)P(0))->magic = 0; }
#endif
/* (longshot) A proc name the game passes: read only inside guest memory and up to 255 characters, copied into out ("" when it
   is not a string there). It was read in place to its end, which a pointer near the window's end (or no end) took past the
   guest's memory into the host's */
static const char *guest_name(uint64_t a, char *out, size_t cap) {
    const uint64_t room = a && a < (uint64_t)HOS_SPACE_END ? (uint64_t)HOS_SPACE_END - a : 0;
    const size_t lim = room < cap ? (size_t)room : cap;
    const char *s = lim ? (const char *)hos_guest_range(a, lim) : NULL;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_guest_name(s, lim, out);
#else
    out[0] = 0;
    const char *end = s ? (const char *)memchr(s, 0, lim) : NULL;
    if (end) memcpy(out, s, (size_t)(end - s) + 1);
#endif
    return out;
}
NV(nvnDeviceGetProcAddress) {
    char name[256];
    RET(U64(1) ? nvn_native_proc(guest_name(U64(1), name, sizeof name)) : 0);
}
/* (longshot) API version 231.40: the game (SDK 22.2.8) skips its graphics setup unless the minor is >= 40 (main
   0x8348c11c); MKW's driver said 39, which MKW accepts too. */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
/* The Switch 2 NVN2 driver's device limits: its nvnDeviceGetInteger (sdk+0x65b680) run for every id under
   Unicorn with a zeroed device. The few it reads from device state (0 there) keep NVN1's value (TOTKPort). */
static const int devinfo[] = {
    [0x00] = 231, [0x01] = 40, [0x02] = 14, [0x03] = 65536, [0x04] = 256, [0x05] = 8, [0x06] = 32, [0x07] = 4,
    [0x08] = 16, [0x09] = 32, [0x0A] = 16, [0x0B] = 4, [0x0C] = 4, [0x0D] = 4, [0x0E] = 32, [0x0F] = 32,
    [0x10] = 32, [0x11] = 256, [0x12] = 256, [0x13] = 4, [0x14] = 8, [0x15] = 512, [0x16] = 256, [0x17] = 2,
    [0x18] = 256, [0x19] = 4096, [0x1A] = 16384, [0x1B] = 16, [0x1C] = 1024, [0x1D] = 1024, [0x1E] = 64,
    [0x1F] = 1024, [0x20] = 2147483647, [0x21] = 65535, [0x22] = 65535, [0x23] = 8, [0x24] = 1048576,
    [0x25] = 4096, [0x26] = 16, [0x27] = 4096, [0x28] = 1, [0x29] = 1, [0x2A] = 1, [0x2B] = 262144, [0x2C] = 16,
    [0x2D] = 2048, [0x2E] = 201, [0x2F] = 201, [0x30] = 20, [0x31] = 5, [0x32] = 1, [0x33] = 8, [0x34] = 8,
    [0x35] = 4, [0x36] = 32, [0x37] = 128, [0x38] = 32, [0x39] = 128, [0x3A] = 65536, [0x3B] = 1, [0x3C] = 4,
    [0x3D] = 16384, [0x3E] = 134217728, [0x3F] = 2048, [0x40] = 16384, [0x41] = 16384, [0x42] = 1, [0x43] = 1,
    [0x44] = 1, [0x45] = 1, [0x46] = 5, [0x47] = 1, [0x48] = 1, [0x49] = 1, [0x4A] = 1, [0x4B] = 1, [0x4C] = 1,
    [0x4D] = 16, [0x4E] = 2048, [0x4F] = 32, [0x50] = 4096, [0x51] = 65536, [0x52] = 65536, [0x53] = 256,
    [0x54] = 16384, [0x55] = 262144, [0x56] = 4096, [0x57] = 1, [0x58] = 4, [0x59] = 2, [0x5A] = 0, [0x5B] = 4096,
    [0x5C] = 16384, [0x5D] = 4096, [0x5E] = 128, [0x5F] = 32, [0x60] = 65535, [0x61] = 1, [0x62] = 0, [0x63] = 256,
    [0x64] = 16, [0x65] = 65535, [0x66] = 65535, [0x67] = 256, [0x68] = 1, [0x69] = 16, [0x6A] = 16, [0x6B] = 16,
    [0x6C] = 1, [0x6D] = 1, [0x6E] = 1, [0x6F] = 256, [0x70] = 0, [0x71] = 16, [0x72] = 8, [0x73] = 16,
    [0x74] = 32, [0x75] = 31, [0x76] = 536870912, [0x77] = 16777216, [0x78] = 16777216, [0x79] = 1073741824,
    [0x7A] = 32, [0x7B] = 1, [0x7C] = 64, [0x7D] = 0, [0x7E] = 1, [0x7F] = 2147483647, [0x80] = 32, [0x81] = 32,
    [0x82] = 4194303, [0x83] = 512, [0x84] = 256, [0x85] = 32, [0x86] = 16383, [0x87] = 0, [0x88] = 8, [0x89] = 0,
    [0x8A] = 0, [0x8B] = 4, [0x8C] = 256, [0x8D] = 16, [0x8E] = 0, [0x8F] = 1, [0x90] = 31, [0x91] = 0,
    [0x92] = 64, [0x93] = 1, [0x94] = 58368, [0x95] = 24576, [0x96] = 0, [0x97] = 256, [0x98] = 262144, [0x99] = 0,
    [0x9A] = 0, [0x9B] = 0, [0x9C] = 201, [0x9D] = 14, [0x9E] = 201, [0x9F] = 20, [0xA0] = 163840, [0xA1] = 8,
    [0xA2] = 4, [0xA3] = 256, [0xA4] = 256, [0xA5] = 4, [0xA6] = 65536, [0xA7] = 201, [0xA8] = 5, [0xA9] = 1,
    [0xAA] = 0, [0xAB] = 63, [0xAC] = 1, [0xAD] = 0, [0xAE] = 1, [0xAF] = 0, [0xB0] = 4096, [0xB1] = 32768,
    [0xB2] = 0, [0xB3] = 0, [0xB4] = 0, [0xB5] = 0, [0xB6] = 0, [0xB7] = 0, [0xB8] = 0, [0xB9] = 0, [0xBA] = 0,
    [0xBB] = 0, [0xBC] = 0, [0xBD] = 0, [0xBE] = 0, [0xBF] = 0,
};
#endif
NV(nvnDeviceGetInteger) {
    const unsigned w = U32(1);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int value = hos_nvn_device_property(w);
    if (value < 0) die("device property %#x", w);
    static _Atomic int devinfo_log = -1;
    int log = atomic_load_explicit(&devinfo_log, memory_order_relaxed);
    if (log < 0) atomic_store_explicit(&devinfo_log, log = env_on("HOS_NVN_DEVINFO_LOG"), memory_order_relaxed);
    if (log) hos_log("nvn: nvnDeviceGetInteger(%u) -> %d", w, value);
    put_guest_int(c, 2, value);
#else
    if (w >= sizeof devinfo / sizeof *devinfo) die("device property %#x", w);
    static int devinfo_log = -1;
    if (devinfo_log < 0) devinfo_log = env_on("HOS_NVN_DEVINFO_LOG");
    if (devinfo_log) hos_log("nvn: nvnDeviceGetInteger(%u) -> %d", w, devinfo[w]);
    *(int *)P(2) = devinfo[w];
#endif
}
NV(nvnDeviceRegisterFastClearColor) { RET(0); }   /* "not registered": the game keeps its normal clears */
NV(nvnDeviceRegisterFastClearColori) { RET(0); }
NV(nvnDeviceRegisterFastClearColorui) { RET(0); }
NV(nvnDeviceRegisterFastClearDepth) { RET(0); }
/* Device handles use only x0 through x2. The table selects the Rust handlers directly. */
NV(nvnDeviceGetImageHandle) { RET((uint64_t)I(1)); }
NV(nvnDeviceGetTexelFetchHandle) { RET((uint64_t)I(1)); }
NV(nvnDeviceGetSeparateTextureHandle) { RET((uint64_t)I(1)); }
NV(nvnDeviceGetSeparateSamplerHandle) { RET((uint64_t)I(1) << 20); }
/* combined handle = texture id (20 bits) | sampler id << 20: the Maxwell layout, which the shaders' handle reads expect */
NV(nvnDeviceGetTextureHandle) {
    const int t = I(1), s = I(2);
    /* The SDK sign-extends both ids before combining them, and texture 0 always means no handle.
       A missing texture can have id -1 (Castle Town's guard house): it stays the all-ones sentinel,
       rather than stopping the game here. Keep the signed ids, including their upper bits. */
    RET(t ? (uint64_t)t | (uint64_t)s << 20 : 0);
}
NV(nvnDeviceInstallDebugCallback) {}
NV(nvnDeviceSetWindowOriginMode) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_device_set_origin(device_object(c), U32(1));
#else
    ((nvn_dev *)P(0))->origin = U32(1);
#endif
    hos_log("nvn: window origin %s", U32(1) ? "upper left" : "lower left");
}
/* (longshot) what the game set (NVN's default, 0, before it sets one), as the driver answers. Without them a caller got
   the "not implemented" stub's 0: lower left to a game that set upper left, so code that lays its own drawing over the
   game's picture by the answer (a mod's overlay) drew it upside down */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnDeviceGetWindowOriginMode) { RET(hos_nvn_device_origin(device_object(c))); }
NV(nvnDeviceGetDepthMode) { RET(hos_nvn_device_depth(device_object(c))); }
#else
NV(nvnDeviceGetWindowOriginMode) { RET(((const nvn_dev *)P(0))->origin); }
NV(nvnDeviceGetDepthMode) { RET(((const nvn_dev *)P(0))->depth_mode); }
#endif
NV(nvnDeviceSetDepthMode) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int was = hos_nvn_device_set_depth(device_object(c), U32(1));
#else
    ((nvn_dev *)P(0))->depth_mode = U32(1);
    const LONG was = InterlockedExchange(&depth_minus_w, U32(1) == NVN_DEPTH_MODE_NEAR_IS_MINUS_W);
#endif
    hos_log("nvn: depth mode %s", U32(1) == NVN_DEPTH_MODE_NEAR_IS_MINUS_W ? "near = -w (GL)" : "near = 0");
    if (was != nvn_depth_minus_w())
        hos_log("nvn: the depth mode is not the one the prepared shaders were made for: their vertex stages draw wrong");
}
NV(nvnDeviceFinalizeCommandHandle) {}
/* (mkw-recomp) GPU time on the CPU's tick clock (31.25 MHz: 32 ns a tick), as on the console: MKW's frame pacer
   (0x806bced0) takes a timestamp report, ConvertToTick's it and subtracts its own GetSystemTick of the frame's start.
   From hos_now_ns (since boot, where the ticks count from the start) that came to the PC's uptime: always late, the
   game stayed at 30 fps */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(HOS_TICK_HZ == 31250000, "hos-nvn guest clock");
NV(nvnDeviceGetCurrentTimestampInNanoseconds) { RET(hos_nvn_current_ns(hos_ticks())); }
NV(nvnDeviceGetTimestampInNanoseconds) {
    const uint8_t *p = PN(1, sizeof(NVNcounterData));
    if (!p) die("missing counter report");
    uint64_t ticks;
    memcpy(&ticks, p + offsetof(NVNcounterData, timestamp), sizeof ticks);
    RET(hos_nvn_counter_ns(ticks));
}
#else
NV(nvnDeviceGetCurrentTimestampInNanoseconds) { RET(hos_ticks() * (1000000000ull / HOS_TICK_HZ)); }
/* counters hold Tegra GPU ticks (19.2 MHz): ns = ticks * 625 / 12 */
NV(nvnDeviceGetTimestampInNanoseconds) {
    const uint64_t t = ((const NVNcounterData *)P(1))->timestamp;
    RET(t / 12 * 625 + t % 12 * 625 / 12);
}
#endif
NV(nvnDeviceSetDebugLabel) {}
NV(nvnDeviceIsExternalDebuggerAttached) { RET(0); }
NV(nvnDeviceSetIntermediateShaderCache) {}

/* ---- memory pools ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_pool_builder *pool_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_pool_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_pool_builder)) die("invalid memory pool builder");
    return p;
}
static nvn_pool *pool_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_pool));
    if (!p || (uintptr_t)p % _Alignof(nvn_pool)) die("invalid memory pool");
    return p;
}
static const hos_nvn_pool_host pool_host = {hos_gpu_track, rx_nvn_pool_created, game_prompts_pool, game_prompts_pool_gone};
NV(nvnMemoryPoolBuilderSetDefaults) { hos_nvn_pool_defaults(pool_builder(c, 0)); }
NV(nvnMemoryPoolBuilderSetDevice) { hos_nvn_pool_device(pool_builder(c, 0), P(1)); }
NV(nvnMemoryPoolBuilderSetStorage) { hos_nvn_pool_storage(pool_builder(c, 0), (hos_nvn_range){U64(1), U64(2)}); }
NV(nvnMemoryPoolBuilderSetFlags) { hos_nvn_pool_flags(pool_builder(c, 0), U32(1)); }
#else
NV(nvnMemoryPoolBuilderSetDefaults) { memset(P(0), 0, sizeof(nvn_pool_builder)); }
NV(nvnMemoryPoolBuilderSetDevice) { ((nvn_pool_builder *)P(0))->dev = P(1); }
NV(nvnMemoryPoolBuilderSetStorage) { ((nvn_pool_builder *)P(0))->mem = U64(1); ((nvn_pool_builder *)P(0))->size = U64(2); }
NV(nvnMemoryPoolBuilderSetFlags) { ((nvn_pool_builder *)P(0))->flags = U32(1); }
#endif
/* Prepare output descriptors before their pool or textures are registered with replay. */
static char detached_descriptor_only;
NV(nvnMemoryPoolInitialize) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_pool_builder *b = pool_builder(c, 1);
    nvn_pool *o = pool_object(c);
    uint64_t memory;
    const hos_nvn_pool_host *host = u_ == &detached_descriptor_only ? NULL : &pool_host;
    const int kind = hos_nvn_pool_init(o, b, host, hos_guest_range, &memory);
    if (kind == HOS_NVN_POOL_MISSING_STORAGE)
        die("memory pool without storage (flags %#x size %#llx)", o->flags, (unsigned long long)o->size);
    if (kind == HOS_NVN_POOL_INVALID_VIRTUAL)
        die("virtual pool storage %#llx size %#llx", (unsigned long long)memory, (unsigned long long)o->size);
    if (kind == HOS_NVN_POOL_TOO_LARGE) die("virtual pool of %#llx bytes", (unsigned long long)o->size);
    if (kind == HOS_NVN_POOL_OUTSIDE_WINDOW)
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)memory, (unsigned long long)o->size);
    const int virtual_pool = kind == HOS_NVN_POOL_VIRTUAL;
#else
    const nvn_pool_builder *b = (const nvn_pool_builder *)P(1);
    nvn_pool *o = (nvn_pool *)P(0);
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('P', 'O', 'O', 'L');
    o->flags = b->flags;
    o->size = b->size;
    const uint64_t memory = b->mem;
    const int virtual_pool = o->flags & NVN_MEMORY_POOL_FLAGS_VIRTUAL;
#endif
    if (virtual_pool) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        AcquireSRWLockExclusive(&vmap_lock);
        const uint64_t gpu = hos_nvn_map_create(o->size);
        if (gpu) InterlockedIncrement(&vmap_gen);
        ReleaseSRWLockExclusive(&vmap_lock);
        if (!gpu) die("virtual address space exhausted");
        o->gpu = gpu;
#else
        if (memory || !o->size || o->size % VPAGE) die("virtual pool storage %#llx size %#llx", (unsigned long long)memory,
                                                       (unsigned long long)o->size);
        if (o->size >= VBASE) die("virtual pool of %#llx bytes", (unsigned long long)o->size);
        struct nvn_vmap *m = (struct nvn_vmap *)calloc(1, sizeof *m);
        if (!m) die("virtual pool allocation");
        m->page = (uint64_t *)calloc(o->size / VPAGE, sizeof(uint64_t));
        m->run = (uint32_t *)calloc(o->size / VPAGE, sizeof(uint32_t));
        if (!m->page || !m->run) die("virtual pool of %#llx bytes", (unsigned long long)o->size);
        AcquireSRWLockExclusive(&vmap_lock);
        if (next_vbase > UINT64_MAX - o->size) {
            ReleaseSRWLockExclusive(&vmap_lock);
            die("virtual address space exhausted");
        }
        m->gpu = next_vbase;
        m->size = o->size;
        next_vbase += (o->size + VPAGE - 1) & ~(VPAGE - 1);
        m->next = vmaps;
        vmaps = m;
        InterlockedIncrement(&vmap_gen);
        ReleaseSRWLockExclusive(&vmap_lock);
        o->gpu = m->gpu;
#endif
        OLOG("virtual pool %#llx bytes at GPU %#llx", (unsigned long long)o->size, (unsigned long long)o->gpu);
        if (getenv("HOS_NVN_LOG_VMAP"))
            hos_log("nvn: virtual pool %#llx bytes at GPU %#llx (flags %#x, lr %#llx)", (unsigned long long)o->size,
                    (unsigned long long)o->gpu, o->flags, (unsigned long long)c->x[30]);
        RET(1);
        return;
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (u_ == &detached_descriptor_only) { RET(1); return; }
#else
    if (!memory) die("memory pool without storage (flags %#x size %#llx)", o->flags, (unsigned long long)o->size);
    gw(memory, o->size);
    o->mem = b->mem;
    o->gpu = b->mem;
    if (u_ == &detached_descriptor_only) { RET(1); return; }
    hos_gpu_track(o->gpu, o->size, 1);   /* (the CPU's writes to it reach the renderer through write watch) */
    rx_nvn_pool_created(o->gpu, o->size);
    game_prompts_pool(o->mem, o->size);   /* (longshot: the button prompts' textures, changed in place: system/prompts) */
#endif
    OLOG("pool %#llx size %#llx flags %#x", (unsigned long long)o->gpu, (unsigned long long)o->size, o->flags);
    RET(1);
}
/* (longshot) A memory-pool call made with no pool: the game passed 0 while the banc changed (thread
   OptimizeChangeBanc, Kakariko's day/night transition), and flags at +4 of it crashed. 0 then, and who asked, once.
   P(0) returns NULL for a 0 argument, but dereferencing that NULL is undefined behaviour: the compiler folds the
   check away and reads A64_MEM + offset instead, so the guard has to come before the dereference. */
static int no_pool(Ctx *c, const char *what) {
    if (c->x[0]) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_pool_warning(0))
#else
    static int told;
    if (told++ < 4)
#endif
        hos_log("nvn: %s of no memory pool (lr %#llx): 0", what, (unsigned long long)c->x[30]);
    return 1;
}
NV(nvnMemoryPoolFinalize) {
    if (no_pool(c, "finalize")) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_pool *o = pool_object(c);
    hos_nvn_map_view vm;
    const int release = hos_nvn_pool_release(o, &pool_host, &vm);
    const int live = release != HOS_NVN_POOL_STALE;
#else
    nvn_pool *o = (nvn_pool *)P(0);
    int live = o->magic == NVN_MAGIC('P', 'O', 'O', 'L');
#endif
    /* (longshot) a pool object finalized already: the host counts pools by range (nvdrv.c), so untracking it again
       would take another live pool of the same range out of the renderer's pool table */
    if (!live) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        if (hos_nvn_pool_warning(1))
#else
        static volatile LONG told;
        if (InterlockedIncrement(&told) <= 4)
#endif
            hos_log("nvn: finalize of a memory pool not live (lr %#llx): ignored", (unsigned long long)c->x[30]);
        return;
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (release == HOS_NVN_POOL_FINISHED) return;
    if (release == HOS_NVN_POOL_NOTIFY) rx_nvn_vmap_changing(vm.gpu, vm.size);
    AcquireSRWLockExclusive(&vmap_lock);
    hos_nvn_map_retire(vm.gpu);
    InterlockedIncrement(&vmap_gen);
    ReleaseSRWLockExclusive(&vmap_lock);
    hos_nvn_pool_end(o, NULL);
#else
    struct nvn_vmap *vm = pool_vmap(o);
    if (vm) {   /* (its GPU range is not reused) */
        int mapped = 0;   /* (pages still mapped: what the GPU drew there goes into their memory first) */
        for (uint64_t k = 0; k < vm->size / VPAGE && !mapped; k++) mapped = vm->page[k] != 0;
        if (mapped) rx_nvn_vmap_changing(vm->gpu, vm->size);
        AcquireSRWLockExclusive(&vmap_lock);
        int found = 0;
        for (struct nvn_vmap **p = &vmaps; *p; p = &(*p)->next)
            if (*p == vm) {
                *p = vm->next;
                found = 1;
                break;
            }
        if (found) {   /* (kept: a lookup may still hold it) */
            vm->next = dead_vmaps;
            dead_vmaps = vm;
        }
        InterlockedIncrement(&vmap_gen);
        ReleaseSRWLockExclusive(&vmap_lock);
    } else if (o->mem) {
        hos_gpu_track(o->gpu, o->size, 0);
        game_prompts_pool_gone(o->mem);   /* (longshot: the prompts' textures no longer written there: system/prompts) */
    }
    o->magic = 0;
#endif
}
NV(nvnMemoryPoolGetFlags) {
    if (no_pool(c, "flags")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_pool_get_flags(pool_object(c)));
#else
    RET(((const nvn_pool *)P(0))->flags);
#endif
}
NV(nvnMemoryPoolGetSize) {
    if (no_pool(c, "size")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_pool_size(pool_object(c)));
#else
    RET(((const nvn_pool *)P(0))->size);
#endif
}
NV(nvnMemoryPoolMap) {
    if (no_pool(c, "map")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint64_t memory;
    if (!hos_nvn_pool_cpu(pool_object(c), &memory)) die("CPU mapping of a virtual pool");
    RET(memory);
#else
    const nvn_pool *o = (const nvn_pool *)P(0);
    if (o->magic != NVN_MAGIC('P', 'O', 'O', 'L') || (o->flags & NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS)) { RET(0); return; }
    if (!o->mem) die("CPU mapping of a virtual pool");
    RET(o->mem);
#endif
}
NV(nvnMemoryPoolGetBufferAddress) {
    if (no_pool(c, "buffer address")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_pool_gpu(pool_object(c)));
#else
    RET(((const nvn_pool *)P(0))->gpu);
#endif
}
NV(nvnMemoryPoolFlushMappedRange) {}   /* CPU writes are seen through write watch */
NV(nvnMemoryPoolInvalidateMappedRange) {   /* the CPU is about to read what the GPU wrote */
    if (no_pool(c, "invalidate mapped range")) return;
#ifdef TRACY_ENABLE
    HT_ZONE(tz, "nvnMemoryPoolInvalidateMappedRange");   /* (a readback: may wait for the GPU) */
    HT_ZONE_TEXTF(tz, "%llu bytes, lr %#llx", (unsigned long long)U64(2), (unsigned long long)c->x[30]);
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_invalidate(pool_object(c), 0, U64(1), U64(2), rx_nvn_invalidate);
#else
    const nvn_pool *o = (const nvn_pool *)P(0);
    if (U64(2) && (int64_t)U64(1) >= 0 && !(o->flags & NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS) && o->mem)
        rx_nvn_invalidate(o->gpu + U64(1), U64(2));
#endif
}
NV(nvnMemoryPoolSetDebugLabel) {}
/* NVNmappingRequest (0x28 bytes): physical pool (guest pointer), physical offset, virtual offset, size, storage class */
NV(nvnMemoryPoolMapVirtual) {
    if (no_pool(c, "map virtual")) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_pool *v = pool_object(c);
    const hos_nvn_map_view map = pool_vmap(v);
    const hos_nvn_map_view *vm = map.page ? &map : NULL;
#else
    nvn_pool *v = (nvn_pool *)P(0);
    struct nvn_vmap *vm = pool_vmap(v);
#endif
    const int n = I(1);
    if (!vm || n < 0) die("MapVirtual on a pool that is not virtual");
    const uint8_t *r = (const uint8_t *)PN(2, 0x28ull * (uint64_t)n);
    if (n && !r) die("missing virtual mapping requests");
    for (int i = 0; i < n; i++) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        hos_nvn_map_change change;
        const int status = hos_nvn_map_prepare(vm, r, (unsigned)i, hos_guest_range, &change);
        const uint64_t size = change.request.size;
        const int64_t poff = change.request.poff, voff = change.request.voff;
        if (status == HOS_NVN_MAP_INVALID_REQUEST)
            die("MapVirtual request %d: virtual %#llx physical %#llx size %#llx", i, (unsigned long long)voff,
                (unsigned long long)poff, (unsigned long long)size);
        if (status == HOS_NVN_MAP_MISSING_POOL)
            die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)change.request.pool,
                (unsigned long long)sizeof(nvn_pool));
        if (status == HOS_NVN_MAP_UNALIGNED_POOL) die("unaligned physical pool");
        if (status == HOS_NVN_MAP_INVALID_PHYSICAL) die("MapVirtual request %d: physical pool", i);
        const nvn_pool *p = change.storage;
        if (status == HOS_NVN_MAP_NOTIFY) rx_nvn_vmap_changing(v->gpu + (uint64_t)voff, size);
#else
        uint64_t pool, size;
        int64_t poff, voff;
        memcpy(&pool, r + 0x28 * i, 8);
        memcpy(&poff, r + 0x28 * i + 8, 8);
        memcpy(&voff, r + 0x28 * i + 16, 8);
        memcpy(&size, r + 0x28 * i + 24, 8);
        if (voff < 0 || poff < 0 || !size || size > vm->size || (uint64_t)voff > vm->size - size ||
            ((uint64_t)voff | (uint64_t)poff | size) % VPAGE)
            die("MapVirtual request %d: virtual %#llx physical %#llx size %#llx", i, (unsigned long long)voff,
                (unsigned long long)poff, (unsigned long long)size);
        const nvn_pool *p = pool ? (const nvn_pool *)gw(pool, sizeof(nvn_pool)) : NULL;
        /* (longshot: the physical pages must lie in guest memory; the pool object is guest memory) */
        if (p && (!p->mem || p->gpu != p->mem || size > p->size || (uint64_t)poff > p->size - size ||
                  !hos_guest_range(p->gpu + (uint64_t)poff, size)))
            die("MapVirtual request %d: physical pool", i);
        {   /* (pages mapped now that change: what the GPU drew into textures there goes into their memory first, while
               the old mapping holds: MK World draws its course maps' tiles in small pools and moves their pages) */
            int mapped = 0;
            for (uint64_t k = 0; k < size / VPAGE && !mapped; k++) mapped = vm->page[(uint64_t)voff / VPAGE + k] != 0;
            if (mapped) rx_nvn_vmap_changing(v->gpu + (uint64_t)voff, size);
        }
#endif
        {   /* (HOS_NVN_LOG_VMAP=<lowest pool GPU address, hex>: the requests into pools from there, 3000 lines; how many
               in all every 2000) */
            static int log_vmap = -1;
            static uint64_t vmap_from;
            static volatile LONG logged, total;
            if (log_vmap < 0) {
                const char *e = getenv("HOS_NVN_LOG_VMAP");
                log_vmap = e != NULL;
                vmap_from = e ? strtoull(e, NULL, 16) : 0;
                if (vmap_from == 1) vmap_from = 0;
            }
            const LONG t = InterlockedIncrement(&total);
            if (log_vmap && ((v->gpu >= vmap_from && InterlockedIncrement(&logged) <= 3000) || t % 2000 == 0)) {
                uint64_t nz = 0;   /* (what the physical pages hold as they are mapped) */
                if (p && p->mem)
                    for (uint64_t k = 0; k < size; k++) nz += ((const uint8_t *)GP(p->mem))[(uint64_t)poff + k] != 0;
                hos_log("nvn: MapVirtual #%ld: pool %#llx (%#llx bytes) +%#llx..+%#llx -> %s %#llx+%#llx (flags %#x), %llu bytes "
                        "not zero there (lr %#llx)", (long)t, (unsigned long long)v->gpu, (unsigned long long)v->size,
                        (unsigned long long)voff, (unsigned long long)((uint64_t)voff + size), p ? "pool" : "unmapped",
                        (unsigned long long)(p ? p->gpu : 0), (unsigned long long)poff, p ? p->flags : 0,
                        (unsigned long long)nz, (unsigned long long)c->x[30]);
            }
        }
        AcquireSRWLockExclusive(&vmap_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        hos_nvn_remap(vm->page, vm->size, (uint64_t)voff, size, change.physical);
#else
        for (uint64_t k = 0; k < size / VPAGE; k++)
            vm->page[(uint64_t)voff / VPAGE + k] = p ? p->gpu + (uint64_t)poff + k * VPAGE : 0;
        vmap_runs(vm);
#endif
        InterlockedIncrement(&vpage_gen);
        ReleaseSRWLockExclusive(&vmap_lock);
    }
    RET(1);
}

/* ---- buffers (a range of a pool) ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_buffer_builder *buffer_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_buffer_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_buffer_builder)) die("invalid buffer builder");
    return p;
}
static nvn_buffer *buffer_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_buffer));
    if (!p || (uintptr_t)p % _Alignof(nvn_buffer)) die("invalid buffer");
    return p;
}
static const nvn_pool *buffer_pool(const nvn_pool *p) {
    if ((uintptr_t)p % _Alignof(nvn_pool)) die("unaligned buffer pool");
    return POOL(p);
}
NV(nvnBufferBuilderSetDevice) { hos_nvn_buffer_device(buffer_builder(c, 0), P(1)); }
NV(nvnBufferBuilderSetDefaults) { hos_nvn_buffer_defaults(buffer_builder(c, 0)); }
NV(nvnBufferBuilderSetStorage) {
    hos_nvn_buffer_storage(buffer_builder(c, 0), (hos_nvn_storage){P(1), (int64_t)U64(2), U64(3)});
}
NV(nvnBufferInitialize) {
    const nvn_buffer_builder *b = buffer_builder(c, 1);
    const hos_nvn_storage s = {buffer_pool(b->pool), b->off, b->size};
    if (!hos_nvn_buffer_valid(s)) { RET(0); return; }
    hos_nvn_buffer_init(buffer_object(c), s);
    RET(1);
}
NV(nvnBufferFinalize) { hos_nvn_buffer_finalize(buffer_object(c)); }
#else
NV(nvnBufferBuilderSetDevice) { ((nvn_buffer_builder *)P(0))->dev = P(1); }
NV(nvnBufferBuilderSetDefaults) {
    nvn_buffer_builder *b = (nvn_buffer_builder *)P(0);
    void *d = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = d;
}
NV(nvnBufferBuilderSetStorage) {
    nvn_buffer_builder *b = (nvn_buffer_builder *)P(0);
    b->pool = (nvn_pool *)P(1);
    b->off = (int64_t)U64(2);
    b->size = U64(3);
}
NV(nvnBufferInitialize) {
    const nvn_buffer_builder *b = (const nvn_buffer_builder *)P(1);
    const nvn_pool *bp = POOL(b->pool);
    if (!bp || bp->magic != NVN_MAGIC('P', 'O', 'O', 'L') || b->off < 0 || (uint64_t)b->off > bp->size ||
        b->size > bp->size - (uint64_t)b->off) { RET(0); return; }
    nvn_buffer *o = (nvn_buffer *)P(0);
    o->magic = NVN_MAGIC('B', 'U', 'F', 0);
    o->pool = b->pool;
    o->off = b->off;
    o->size = b->size;
    RET(1);
}
NV(nvnBufferFinalize) { memset(P(0), 0, sizeof(nvn_buffer)); }
#endif
/* (longshot) A buffer with no memory pool, mapped: the game fills 0x3d0 bytes at what it gets back, and 0 crashes it on a
   scene change (thread OptimizeChangeBanc, right after "flags of no memory pool"). Zeroed scratch memory in the game's address space instead, as large as the biggest asked for
   (never freed: it comes rarely), and who asked, once. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void scratch_note(uint64_t lr, uint64_t size) {
    hos_log("nvn: a buffer of no memory pool mapped (lr %#llx): %#llx bytes of scratch", (unsigned long long)lr,
            (unsigned long long)size);
}
#else
static uint64_t scratch_map(uint64_t size, uint64_t lr) {
    static SRWLOCK lock = SRWLOCK_INIT;
    static uint64_t at, have;
    static int told;
    AcquireSRWLockExclusive(&lock);
    if (size > have) {
        have = (size + 0xffff) & ~0xffffull;
        at = hos_sys_xalloc(have, 0x1000);
    }
    const uint64_t r = at;
    if (told++ < 4) hos_log("nvn: a buffer of no memory pool mapped (lr %#llx): %#llx bytes of scratch", (unsigned long long)lr,
                            (unsigned long long)size);
    ReleaseSRWLockExclusive(&lock);
    return r;
}
#endif
/* (longshot) nvnBufferMap answering 0: the game may write at it unchecked (thread PlacementMgr crashed writing at guest
   0xa0, Kakariko and Castle Town). Which 0 it was (no buffer, or a pool with no storage: virtual, finalized or
   reused), and who asked, the first 4 times: a warning, so it stands out above a crash that follows. */
static void map_null(const Ctx *c, const char *why, const nvn_buffer *o, const nvn_pool *pool) {
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
    static volatile LONG told;
    if (InterlockedIncrement(&told) > 4) return;
#endif
    hos_log_at(HOS_LOG_WARN,
               "nvn: nvnBufferMap of %s (lr %#llx, buffer %#llx magic %#x, pool %#llx magic %#x flags %#x size %#llx): 0",
               why, (unsigned long long)c->x[30], (unsigned long long)c->x[0], o ? o->magic : 0u,
               (unsigned long long)h2g(pool), pool ? pool->magic : 0u, pool ? pool->flags : 0u,
               (unsigned long long)(pool ? pool->size : 0));
}
NV(nvnBufferMap) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_buffer *o = c->x[0] ? buffer_object(c) : NULL;
    const nvn_pool *pool = o ? buffer_pool(o->pool) : NULL;
    uint64_t address;
    const int status = hos_nvn_buffer_map(o, pool, c->x[30], hos_sys_xalloc, scratch_note, &address);
    if (status == HOS_NVN_BUFFER_ALLOC_FAILED) die("invalid scratch allocation size");
    if (status == HOS_NVN_BUFFER_MISSING) map_null(c, "no buffer", NULL, NULL);
    if (status == HOS_NVN_BUFFER_NO_STORAGE) map_null(c, "a pool with no storage", o, pool);
    RET(address);
#else
    if (!c->x[0]) { map_null(c, "no buffer", NULL, NULL); RET(0); return; }   /* (before P(0): see no_pool) */
    const nvn_buffer *o = (const nvn_buffer *)P(0);
    if (!o->pool) { RET(scratch_map(o->size ? o->size : 0x1000, c->x[30])); return; }
    const nvn_pool *pool = POOL(o->pool);
    if (!pool->mem) { map_null(c, "a pool with no storage", o, pool); RET(0); return; }
    RET(pool->mem + (uint64_t)o->off);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnBufferGetAddress) {
    const nvn_buffer *o = buffer_object(c);
    RET(hos_nvn_buffer_address(buffer_pool(o->pool), o->off, 0));
}
NV(nvnBufferGetMemoryPool) { RETP(hos_nvn_buffer_pool(buffer_object(c))); }
NV(nvnBufferGetMemoryOffset) { RET((uint64_t)hos_nvn_buffer_offset(buffer_object(c))); }
NV(nvnBufferGetSize) { RET(hos_nvn_buffer_size(buffer_object(c))); }
#else
NV(nvnBufferGetAddress) {
    const nvn_buffer *o = (const nvn_buffer *)P(0);
    RET(o->pool ? POOL(o->pool)->gpu + (uint64_t)o->off : 0);
}
NV(nvnBufferGetMemoryPool) { RETP(((const nvn_buffer *)P(0))->pool); }
NV(nvnBufferGetMemoryOffset) { RET((uint64_t)((const nvn_buffer *)P(0))->off); }
NV(nvnBufferGetSize) { RET(((const nvn_buffer *)P(0))->size); }
#endif
NV(nvnBufferFlushMappedRange) {}
NV(nvnBufferInvalidateMappedRange) {
#ifdef TRACY_ENABLE
    HT_ZONE(tz, "nvnBufferInvalidateMappedRange");   /* (a readback: may wait for the GPU) */
    HT_ZONE_TEXTF(tz, "%llu bytes, lr %#llx", (unsigned long long)U64(2), (unsigned long long)c->x[30]);
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_buffer *o = buffer_object(c);
    /* A skipped readback must not even validate the stored pool pointer. */
    if (o->pool && U64(2) && (int64_t)U64(1) >= 0)
        hos_nvn_invalidate(buffer_pool(o->pool), o->off, U64(1), U64(2), rx_nvn_invalidate);
#else
    const nvn_buffer *o = (const nvn_buffer *)P(0);
    if (o->pool && U64(2) && (int64_t)U64(1) >= 0) {
        const nvn_pool *p = POOL(o->pool);
        if (!(p->flags & NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS) && p->mem)
            rx_nvn_invalidate(p->gpu + (uint64_t)o->off + U64(1), U64(2));
    }
#endif
}
NV(nvnBufferSetDebugLabel) {}

/* ---- descriptor pools ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_samp *sampler_object(Ctx *c, int i);
static nvn_dpool *descriptor_pool(Ctx *c) {
    void *p = PN(0, sizeof(nvn_dpool));
    if (!p || (uintptr_t)p % _Alignof(nvn_dpool)) die("invalid descriptor pool");
    return p;
}
static void register_texture_descriptor(Ctx *c) {
    const void *t = PN(2, sizeof(nvn_tex));
    if ((uintptr_t)t % _Alignof(nvn_tex)) die("unaligned texture descriptor");
    hos_nvn_register_texture(U64(1), t, PN(3, sizeof(nvn_view)), rx_nvn_register_texture);
}
NV(nvnTexturePoolInitialize) {
    hos_nvn_descriptor_init(descriptor_pool(c), P(1), (int64_t)U64(2), I(3));
    rx_nvn_set_texture_pool_size(I(3));
    hos_log("nvn: texture pool of %d descriptors", I(3));
    RET(1);
}
NV(nvnTexturePoolRegisterTexture) { register_texture_descriptor(c); }
NV(nvnSamplerPoolInitialize) {
    hos_nvn_descriptor_init(descriptor_pool(c), P(1), (int64_t)U64(2), I(3));
    RET(1);
}
NV(nvnSamplerPoolRegisterSampler) { hos_nvn_register_sampler(U64(1), sampler_object(c, 2), rx_nvn_register_sampler); }
#else
NV(nvnTexturePoolInitialize) {
    nvn_dpool *o = (nvn_dpool *)P(0);
    o->pool = (const nvn_pool *)P(1);
    o->off = (int64_t)U64(2);
    o->n = I(3);
    rx_nvn_set_texture_pool_size(o->n);
    hos_log("nvn: texture pool of %d descriptors", o->n);
    RET(1);
}
NV(nvnTexturePoolRegisterTexture) { rx_nvn_register_texture(I(1), (const nvn_tex *)P(2), (const nvn_view *)P(3)); }
NV(nvnSamplerPoolInitialize) {
    nvn_dpool *o = (nvn_dpool *)P(0);
    o->pool = (const nvn_pool *)P(1);
    o->off = (int64_t)U64(2);
    o->n = I(3);
    RET(1);
}
NV(nvnSamplerPoolRegisterSampler) { rx_nvn_register_sampler(I(1), &((const nvn_samp *)P(2))->p); }
#endif
NV(nvnTexturePoolFinalize) {}
NV(nvnTexturePoolSetDebugLabel) {}
NV(nvnSamplerPoolFinalize) {}
NV(nvnSamplerPoolSetDebugLabel) {}

/* ---- textures ---- */
/* (longshot) A texture builder of no address: a scratch one instead, said once. The game passed 0 after a long freeze (the
   ocarina note sheet's first build, combat in Hyrule Field) and nvnTextureBuilderSetSwizzle read A64_MEM + 0x5c;
   a builder set up wrongly is a missing texture, not a crash. As for memory pools. */
static nvn_tex_builder *tb_or_scratch(void *p, uint64_t lr) {
    static _Thread_local nvn_tex_builder scratch;
    if (p) return (nvn_tex_builder *)p;
    static volatile LONG told;
    if (InterlockedIncrement(&told) <= 4) hos_log("nvn: a texture builder of no address (lr %#llx): a scratch one", (unsigned long long)lr);
    memset(&scratch, 0, sizeof scratch);
    return &scratch;
}
#define TB(p) tb_or_scratch((p), c->x[30])
#define CTB(p) ((const nvn_tex_builder *)tb_or_scratch((p), c->x[30]))
#define TX(p) ((nvn_tex *)(p))
#define CTX(p) ((const nvn_tex *)(p))
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_tex_builder *texture_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_tex_builder));
    if ((uintptr_t)p % _Alignof(nvn_tex_builder)) die("invalid texture builder");
    return TB(p);
}
NV(nvnTextureBuilderSetDefaults) { hos_nvn_tb_defaults(texture_builder(c, 0)); }
NV(nvnTextureBuilderSetDevice) { hos_nvn_tb_device(texture_builder(c, 0), P(1)); }
NV(nvnTextureBuilderSetFlags) { hos_nvn_tb_flags(texture_builder(c, 0), I(1)); }
NV(nvnTextureBuilderSetTarget) { hos_nvn_tb_target(texture_builder(c, 0), I(1)); }
NV(nvnTextureBuilderSetWidth) { hos_nvn_tb_width(texture_builder(c, 0), U32(1)); }
NV(nvnTextureBuilderSetHeight) { hos_nvn_tb_height(texture_builder(c, 0), U32(1)); }
NV(nvnTextureBuilderSetDepth) { hos_nvn_tb_depth(texture_builder(c, 0), U32(1)); }
NV(nvnTextureBuilderSetSize1D) { hos_nvn_tb_size(texture_builder(c, 0), U32(1), 1, 1); }
NV(nvnTextureBuilderSetSize3D) { hos_nvn_tb_size(texture_builder(c, 0), U32(1), U32(2), U32(3)); }
NV(nvnTextureBuilderSetLevels) { hos_nvn_tb_levels(texture_builder(c, 0), U32(1)); }
NV(nvnTextureBuilderSetFormat) { hos_nvn_tb_format(texture_builder(c, 0), I(1)); }
#else
NV(nvnTextureBuilderSetDefaults) {
    nvn_tex_builder *b = TB(P(0));
    void *dev = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = dev;
    b->d.swizzle_r = 2, b->d.swizzle_g = 3, b->d.swizzle_b = 4, b->d.swizzle_a = 5;
    b->d.target = NVN_TEXTURE_TARGET_2D;
    b->d.width = b->d.height = b->d.depth = b->d.levels = 1;
}
NV(nvnTextureBuilderSetDevice) { TB(P(0))->dev = P(1); }
NV(nvnTextureBuilderSetFlags) { TB(P(0))->d.flags = I(1); }
NV(nvnTextureBuilderSetTarget) { TB(P(0))->d.target = I(1); }
NV(nvnTextureBuilderSetWidth) { TB(P(0))->d.width = U32(1); }
NV(nvnTextureBuilderSetHeight) { TB(P(0))->d.height = U32(1); }
NV(nvnTextureBuilderSetDepth) { TB(P(0))->d.depth = U32(1); }
NV(nvnTextureBuilderSetSize1D) { nvn_tex_builder *b = TB(P(0)); b->d.width = U32(1); b->d.height = b->d.depth = 1; }
NV(nvnTextureBuilderSetSize3D) { nvn_tex_builder *b = TB(P(0)); b->d.width = U32(1); b->d.height = U32(2); b->d.depth = U32(3); }
NV(nvnTextureBuilderSetLevels) { TB(P(0))->d.levels = U32(1); }
NV(nvnTextureBuilderSetFormat) { TB(P(0))->d.format = I(1); }
#endif
NV(nvnTextureBuilderSetSize2D) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_tb_size(texture_builder(c, 0), U32(1), U32(2), 1);
#else
    nvn_tex_builder *b = TB(P(0));
    b->d.width = U32(1), b->d.height = U32(2), b->d.depth = 1;
#endif
    {   /* (longshot) HOS_SIZE_TRACE=1: who asks for the picture's sizes (the output and the scene: for wider screens) */
        static int cached = -1;
        static volatile LONG left = 24;
        int on = __atomic_load_n(&cached, __ATOMIC_RELAXED);
        if (on < 0) {
            on = env_on("HOS_SIZE_TRACE");
            __atomic_store_n(&cached, on, __ATOMIC_RELAXED);
        }
        const uint32_t w = U32(1);
        if (on && (w == 2560 || w == 2048 || w == 1536 || w == 3840 || w == 1920) && InterlockedDecrement(&left) >= 0) {
            void hos_backtrace(void);
            hos_log("nvn: texture size %ux%u (lr %#llx)", w, U32(2), (unsigned long long)c->x[30]);
            hos_backtrace();
        }
    }
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(NVN_TEXTURE_DEPTH_STENCIL_MODE_DEPTH == 0, "default texture plane");
static void reject_builder_plane(int mode) { (void)mode; die("stencil-plane texture sampling"); }
NV(nvnTextureBuilderSetDepthStencilMode) { hos_nvn_default_mode(U64(1), reject_builder_plane); }
#else
NV(nvnTextureBuilderSetDepthStencilMode) {
    if (I(1) != NVN_TEXTURE_DEPTH_STENCIL_MODE_DEPTH) die("stencil-plane texture sampling");
}
#endif
NV(nvnTextureBuilderSetSwizzle) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const uint32_t bad = hos_nvn_tb_swizzle(texture_builder(c, 0), U32(1), U32(2), U32(3), U32(4));
    if (bad) die("texture swizzle %u", bad);
#else
    nvn_tex_builder *b = TB(P(0));
    for (int i = 1; i <= 4; i++) if (U32(i) > 5) die("texture swizzle %u", U32(i));
    b->d.swizzle_r = U32(1), b->d.swizzle_g = U32(2), b->d.swizzle_b = U32(3), b->d.swizzle_a = U32(4);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnTextureBuilderSetSamples) { hos_nvn_tb_samples(texture_builder(c, 0), I(1)); }
NV(nvnTextureBuilderSetStride) { hos_nvn_tb_stride(texture_builder(c, 0), U32(1)); }
NV(nvnTextureBuilderSetStorage) {
    nvn_tex_builder *b = texture_builder(c, 0);
    const nvn_pool *pool = P(1);
    /* A null builder got a fresh scratch object for each of the two assignments. */
    if (!U64(0)) { b = TB(NULL); pool = NULL; }
    hos_nvn_tb_storage(b, pool, (int64_t)U64(2));
}
NV(nvnTextureBuilderSetPackagedTextureLayout) {
    hos_nvn_tb_package(texture_builder(c, 0), PN(1, sizeof(NVNpackagedTextureLayout)));
}
NV(nvnTextureBuilderSetPackagedTextureData) { hos_nvn_tb_data(texture_builder(c, 0), U64(1)); }
NV(nvnTextureBuilderGetPackagedTextureData) { RET(hos_nvn_tb_get_data(texture_builder(c, 0))); }
#else
NV(nvnTextureBuilderSetSamples) { TB(P(0))->d.samples = I(1); }
NV(nvnTextureBuilderSetStride) { TB(P(0))->d.stride = (uint32_t)U64(1); }
NV(nvnTextureBuilderSetStorage) { TB(P(0))->pool = (nvn_pool *)P(1); TB(P(0))->off = (int64_t)U64(2); }
NV(nvnTextureBuilderSetPackagedTextureLayout) {
    nvn_tex_builder *b = TB(P(0));
    const NVNpackagedTextureLayout *l = (const NVNpackagedTextureLayout *)P(1);
    b->has_layout = l != NULL;
    if (l) memcpy(b->layout, l->layout, 8);
    b->d.pkg_block_h = l ? l->layout[0] + 1 : 0;
}
NV(nvnTextureBuilderSetPackagedTextureData) { TB(P(0))->pkg_data = U64(1); }
NV(nvnTextureBuilderGetPackagedTextureData) { RET(CTB(P(0))->pkg_data); }
#endif
/* storage classes are opaque identifiers here: 0 buffer textures, 1 the rest (not a Tegra memory kind) */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static int storage_class(const nvn_texdesc *d) { return d->target == NVN_TEXTURE_TARGET_BUFFER ? 0 : 1; }
#endif
/* (longshot) A builder's description as its texture is made: the scene's light in RGBX16F with PsychoV35 (scene_format.h).
   The answer is kept in the builder for its description, from the first size, alignment or offset asked to the texture made
   (which forgets it): the tone mapper can change between the game's questions and its Initialize (hos_scene_rgba16f is the
   presentation thread's), and a texture made larger than the storage set aside for it would run into the next target */
extern volatile int hos_scene_rgba16f;   /* (nn_vi.c: HDR Native with the PsychoV35 tone mapper) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static int texture_scene_on(void) {
    static int enabled = -1;
    int on = __atomic_load_n(&enabled, __ATOMIC_RELAXED);
    if (on < 0) {
        on = env_on_or("HOS_SCENE_RGBA16F", 1);
        __atomic_store_n(&enabled, on, __ATOMIC_RELAXED);
    }
    return on && __atomic_load_n(&hos_scene_rgba16f, __ATOMIC_RELAXED);
}
static nvn_texdesc made_desc(nvn_tex_builder *b) {
    return hos_nvn_made_desc(b, texture_scene_on);
}
#else
static uint32_t desc_key(const nvn_texdesc *d) {
    uint32_t h = 2166136261u;
    const uint8_t *p = (const uint8_t *)d;
    for (size_t i = 0; i < sizeof *d; i++) h = (h ^ p[i]) * 16777619u;
    return h;
}
static nvn_texdesc made_desc(nvn_tex_builder *b) {
    static int on = -1;   /* (HOS_SCENE_RGBA16F=0: R11G11B10F, as before; read once, by any thread: the same answer) */
    if (on < 0) on = env_on_or("HOS_SCENE_RGBA16F", 1);
    nvn_texdesc d = b->d;
    const uint32_t key = desc_key(&d);
    if (!b->scene_set || b->scene_key != key)
        b->scene_set = 1, b->scene_key = key, b->scene_on = on && hos_scene_rgba16f;
    d.format = hos_scene_format(b->scene_on, d.format, d.target, d.flags, d.samples, d.levels, d.depth,
                                b->has_layout || b->pkg_data);
    return d;
}
#endif
NV(nvnTextureBuilderGetStorageClass) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_desc_class(&texture_builder(c, 0)->d));
#else
    RET(storage_class(&CTB(P(0))->d));
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnTextureBuilderGetFlags) { RET((uint32_t)hos_nvn_desc_flags(&texture_builder(c, 0)->d)); }
#else
NV(nvnTextureBuilderGetFlags) { RET((uint32_t)CTB(P(0))->d.flags); }
#endif
/* (longshot) A size or alignment asked of no builder: the game passes 0 here while a scene loaded (thread
   OptimizeChangeBanc, entering Castle Town), and the format read at +4 of it would crash the game. Size 0 then, and who asked, once */
static int no_builder(Ctx *c, const char *what) {
    if (c->x[0]) return 0;
    static volatile LONG told;
    if (InterlockedIncrement(&told) <= 4) hos_log("nvn: %s of no texture builder (lr %#llx): 0", what, (unsigned long long)c->x[30]);
    return 1;
}
/* (longshot) a character's shadow map reserves the storage of the next step of sides up (shadow_slot.h), so the render targets
   the game makes after it keep their addresses while its side changes from frame to frame. HOS_SHADOW_BUCKET=<step>: the step
   (384); 0: every texture its own size, as before. A start setting is the same on every calling thread. */
static uint32_t shadow_step(void) {
    static int cached = -1;
    int step = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (step < 0) {
        const int set = HOS_SETTING_START(shadow_bucket, 0);   /* (system/host-settings, HOS_SHADOW_BUCKET's: 0 Auto, n + 1 n) */
        step = set > 0 ? set - 1 : HOS_SHADOW_SLOT_STEP;
        __atomic_store_n(&cached, step, __ATOMIC_RELAXED);
    }
    return (uint32_t)step;
}
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static int shadow_slot_layout(const nvn_texdesc *d, nvn_texlayout *out) {
    const uint32_t side = hos_shadow_slot_side(d->target == NVN_TEXTURE_TARGET_2D, d->format, d->levels, d->depth, d->width,
                                               d->height, shadow_step());
    if (!side || side == d->width) return 0;
    nvn_texdesc slot = *d;
    slot.width = slot.height = side;
    nvn_tex_layout(&slot, out);
    return 1;
}
#endif
/* (longshot) shadow.characterSide: the game is about to store a character's shadow map side (w8, at its shadow object's
   +0x5e8: f_8049dd00), which its render target, viewport and matrices are made from. Rounded up to a multiple of 64 by
   shadow_slot.h hos_shadow_side_round (HOS_SHADOW_SIDE=0: the game's own), so the map keeps one size over many frames. The
   switch is read on the first call (atomic: job threads may make the first maps at once) */
int hos_site_shadow_character_side(Ctx *c) {
    static _Atomic int on = -1;
    int v = atomic_load_explicit(&on, memory_order_relaxed);
    if (v < 0) {
        v = env_on_or("HOS_SHADOW_SIDE", 1);
        int unset = -1;
        if (atomic_compare_exchange_strong(&on, &unset, v) && v)
            hos_log("nvn: a character's shadow map side is rounded up to a multiple of %d (HOS_SHADOW_SIDE)", HOS_SHADOW_SIDE_STEP);
    }
    if (v) c->x[8] = hos_shadow_side_round((uint32_t)c->x[8]);
    return 0;
}
NV(nvnTextureBuilderGetStorageSize) {
    if (no_builder(c, "storage size")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_texdesc made = made_desc(texture_builder(c, 0));
    const uint64_t size = hos_nvn_storage_size(&made, made.pkg_block_h, shadow_step());
    if (!size && !nvn_fmt_bpb(made.format, NULL, NULL)) hos_log("nvn: texture format %#x unknown: storage size 0", made.format);
    RET(size);
#else
    nvn_texlayout L, slot;
    const nvn_texdesc made = made_desc(TB(P(0)));
    nvn_tex_layout(&made, &L);
    if (!L.bpb) hos_log("nvn: texture format %#x unknown: storage size 0", CTB(P(0))->d.format);
    if (L.bpb && shadow_slot_layout(&made, &slot) && slot.size > L.size) L.size = slot.size;
    RET(L.size);
#endif
}
NV(nvnTextureBuilderGetStorageAlignment) {
    if (no_builder(c, "storage alignment")) { RET(512); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_texdesc made = made_desc(texture_builder(c, 0));
    RET(hos_nvn_storage_alignment(&made));
#else
    nvn_texlayout L, slot;
    const nvn_texdesc made = made_desc(TB(P(0)));
    nvn_tex_layout(&made, &L);
    /* (the slot's alignment where it is the larger: one alignment for every side within a step, and the texture's own still met) */
    if (L.bpb && shadow_slot_layout(&made, &slot) && slot.align > L.align) L.align = slot.align;
    RET(L.align);
#endif
}
NV(nvnTextureBuilderGetZCullStorageSize) { RET(0); }   /* no ZCull: nothing to store */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnTextureBuilderGetWidth) { RET(hos_nvn_desc_width(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetHeight) { RET(hos_nvn_desc_height(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetDepth) { RET(hos_nvn_desc_depth(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetLevels) { RET(hos_nvn_desc_levels(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetFormat) { RET((uint32_t)hos_nvn_desc_format(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetSamples) { RET((uint32_t)hos_nvn_desc_samples(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetTarget) { RET((uint32_t)hos_nvn_desc_target(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetStride) { RET(hos_nvn_desc_stride(&texture_builder(c, 0)->d)); }
NV(nvnTextureBuilderGetMemoryOffset) { RET((uint64_t)hos_nvn_tb_get_offset(texture_builder(c, 0))); }
#else
NV(nvnTextureBuilderGetTarget) { RET((uint32_t)CTB(P(0))->d.target); }
NV(nvnTextureBuilderGetWidth) { RET(CTB(P(0))->d.width); }
NV(nvnTextureBuilderGetHeight) { RET(CTB(P(0))->d.height); }
NV(nvnTextureBuilderGetDepth) { RET(CTB(P(0))->d.depth); }
NV(nvnTextureBuilderGetLevels) { RET(CTB(P(0))->d.levels); }
NV(nvnTextureBuilderGetFormat) { RET((uint32_t)CTB(P(0))->d.format); }
NV(nvnTextureBuilderGetSamples) { RET((uint32_t)CTB(P(0))->d.samples); }
NV(nvnTextureBuilderGetStride) { RET(CTB(P(0))->d.stride); }
NV(nvnTextureBuilderGetMemoryOffset) { RET((uint64_t)CTB(P(0))->off); }
#endif
NV(nvnTextureBuilderGetViewOffset) {
    if (no_builder(c, "view offset")) { RET(0); return; }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_tex_builder *b = texture_builder(c, 0);
    const nvn_view *w = PN(1, sizeof(nvn_view));
    RET(w ? hos_nvn_view_offset(&b->d, b->d.pkg_block_h, w, NULL) : 0);
#else
    const nvn_tex_builder *b = CTB(P(0));
    const nvn_view *w = (const nvn_view *)P(1);
    if (!w) { RET(0); return; }
    nvn_texlayout L;
    nvn_tex_layout(&b->d, &L);
    uint64_t off = w->set_levels ? nvn_tex_level_offset(&b->d, w->base_level) : 0;
    if (w->set_layers) off += (uint64_t)w->min_layer * L.layer_size;
    RET(off);
#endif
}

/* the texture currently initialised at each storage address (nvn_tex_live_at) */
#define LIVE_SLOTS 65536
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void live_put(const nvn_tex *t) {
    if (t->gpu) hos_nvn_live_put(t->gpu, t);
}
static void live_del(const nvn_tex *t) {
    if (t->gpu) hos_nvn_live_del(t->gpu, t->serial);
}
int nvn_tex_live_at(uint64_t gpu, nvn_tex *out) { return hos_nvn_live_at(gpu, out); }
#else
static struct { uint64_t gpu; nvn_tex t; } live[LIVE_SLOTS];
static SRWLOCK live_lock = SRWLOCK_INIT;
static unsigned live_slot(uint64_t gpu) { return (unsigned)((gpu >> 9) * 0x9E3779B97F4A7C15ull >> 48) & (LIVE_SLOTS - 1); }
static void live_put(const nvn_tex *t) {
    if (!t->gpu) return;
    AcquireSRWLockExclusive(&live_lock);
    unsigned s = live_slot(t->gpu), k;
    for (k = 0; k < 64; k++) {   /* (open addressing over a short run: a stale entry there is simply replaced) */
        const unsigned j = (s + k) & (LIVE_SLOTS - 1);
        if (live[j].gpu == t->gpu || !live[j].gpu) {
            live[j].gpu = t->gpu;
            live[j].t = *t;
            break;
        }
    }
    if (k == 64) {
        live[s].gpu = t->gpu;
        live[s].t = *t;
    }
    ReleaseSRWLockExclusive(&live_lock);
}
static void live_del(const nvn_tex *t) {
    if (!t->gpu) return;
    AcquireSRWLockExclusive(&live_lock);
    const unsigned s = live_slot(t->gpu);
    for (unsigned k = 0; k < 64; k++) {
        const unsigned j = (s + k) & (LIVE_SLOTS - 1);
        if (live[j].gpu == t->gpu) {
            if (live[j].t.serial == t->serial) live[j].gpu = 0, live[j].t.serial = 0;
            break;
        }
    }
    ReleaseSRWLockExclusive(&live_lock);
}
int nvn_tex_live_at(uint64_t gpu, nvn_tex *out) {
    int found = 0;
    AcquireSRWLockShared(&live_lock);
    const unsigned s = live_slot(gpu);
    for (unsigned k = 0; k < 64; k++) {
        const unsigned j = (s + k) & (LIVE_SLOTS - 1);
        if (live[j].gpu == gpu) {
            *out = live[j].t;
            found = 1;
            break;
        }
    }
    ReleaseSRWLockShared(&live_lock);
    return found;
}
#endif

/* The live texture table and renderer observe the same serial. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_tex *texture_object(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_tex));
    if (!p || (uintptr_t)p % _Alignof(nvn_tex)) die("invalid texture");
    return p;
}
static int texture_pool_base(const void *p, uint64_t *base) {
    if (!in_guest_window(p, sizeof(nvn_pool))) return HOS_NVN_TEX_POOL_RANGE;
    if ((uintptr_t)p % _Alignof(nvn_pool)) return HOS_NVN_TEX_POOL_ALIGN;
    *base = ((const nvn_pool *)p)->gpu;
    return 1;
}
static int texture_write_package(uint64_t gpu, uint64_t src, uint64_t size) {
    const void *data = hos_guest_range(src, size);
    if (!data) return HOS_NVN_TEX_DATA_RANGE;
    return nvn_gpu_write(gpu, data, size) != 0;
}
static const hos_nvn_texture_host texture_host = {
    live_del, rx_nvn_texture_released, new_serial, live_put, rx_nvn_texture_created,
    texture_scene_on, texture_pool_base, texture_write_package,
};
#endif
void hos_watch_guest_writes(const uint8_t *data, uint64_t size);   /* (below) */
NV(nvnTextureInitialize) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_tex_builder *b = texture_builder(c, 1);
    nvn_tex *o = texture_object(c, 0);
    int preview = u_ == &detached_descriptor_only;
    const int status = hos_nvn_texture_init(o, b, preview, &texture_host);
    if (status != 1) {
        if (status == HOS_NVN_TEX_POOL_RANGE)
            die("object pointer %p is outside the guest window", (const void *)o->pool);
        else if (status == HOS_NVN_TEX_POOL_ALIGN) die("invalid texture pool");
        else if (status == HOS_NVN_TEX_DATA_RANGE)
            die("guest memory %#llx + %#llx is outside the guest window",
                (unsigned long long)b->pkg_data, (unsigned long long)o->L.size);
        else die("packaged texture data without storage");
        return;
    }
    if (preview) { RET(1); return; }
#else
    nvn_tex_builder *b = TB(P(1));
    nvn_tex *o = TX(P(0));
    if (o->magic == NVN_MAGIC('T', 'E', 'X', 0) && o->serial) {   /* initialised again without Finalize */
        live_del(o);
        rx_nvn_texture_released(o);
    }
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('T', 'E', 'X', 0);
    o->d = made_desc(b);
    b->scene_set = 0;   /* (this texture made: the next one built from it is answered again) */
    o->pool = b->pool;
    o->off = b->off;
    o->has_layout = b->has_layout;
    memcpy(o->layout, b->layout, 8);
    nvn_tex_layout(&o->d, &o->L);
    o->gpu = b->pool ? POOL(b->pool)->gpu + (uint64_t)b->off : 0;
    if (b->pkg_data) {   /* packaged data: copied into the storage (a CPU write the dirty tracking sees) */
        if (!o->gpu || !nvn_gpu_write(o->gpu, gw(b->pkg_data, o->L.size), o->L.size)) die("packaged texture data without storage");
    }
    o->serial = new_serial();
    if (u_ == &detached_descriptor_only) { RET(1); return; }
    live_put(o);
    rx_nvn_texture_created(o);
#endif
    {   /* RX_NVN_WATCH_TEX=<w>x<h> (debugging): who writes the storage of textures that size (a page watch, with call
           stacks: hos_watch_guest_writes), for writes the dirty tracking misses */
        static int on = -1;
        static unsigned ww, wh;
        if (on < 0) on = getenv("RX_NVN_WATCH_TEX") && sscanf(getenv("RX_NVN_WATCH_TEX"), "%ux%u", &ww, &wh) == 2;
        if (on && o->d.width == ww && o->d.height == wh && o->gpu && o->gpu < VBASE)
            hos_watch_guest_writes(GP(o->gpu), o->L.size);
    }
    OLOG("texture %ux%ux%u levels %u format %#x target %d flags %#x at %#llx size %#llx", o->d.width, o->d.height,
         o->d.depth, o->d.levels, o->d.format, o->d.target, o->d.flags, (unsigned long long)o->gpu,
         (unsigned long long)o->L.size);
    RET(1);
}
NV(nvnTextureFinalize) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_texture_finalize(texture_object(c, 0), &texture_host);
#else
    nvn_tex *o = TX(P(0));
    live_del(o);
    rx_nvn_texture_released(o);
    o->magic = 0;
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void put_guest_int(Ctx *c, int i, int value) {
    void *int_out = PN(i, sizeof value);
    if (!int_out) die("missing NVN output");
    memcpy(int_out, &value, sizeof value);
}
NV(nvnTextureGetStorageClass) { RET(hos_nvn_desc_class(&texture_object(c, 0)->d)); }
NV(nvnTextureGetFlags) { RET((uint32_t)hos_nvn_desc_flags(&texture_object(c, 0)->d)); }
NV(nvnTextureGetWidth) { RET(hos_nvn_desc_width(&texture_object(c, 0)->d)); }
NV(nvnTextureGetHeight) { RET(hos_nvn_desc_height(&texture_object(c, 0)->d)); }
NV(nvnTextureGetDepth) { RET(hos_nvn_desc_depth(&texture_object(c, 0)->d)); }
NV(nvnTextureGetLevels) { RET(hos_nvn_desc_levels(&texture_object(c, 0)->d)); }
NV(nvnTextureGetFormat) { RET((uint32_t)hos_nvn_desc_format(&texture_object(c, 0)->d)); }
NV(nvnTextureGetSamples) { RET((uint32_t)hos_nvn_desc_samples(&texture_object(c, 0)->d)); }
NV(nvnTextureGetTarget) { RET((uint32_t)hos_nvn_desc_target(&texture_object(c, 0)->d)); }
NV(nvnTextureGetStride) { RET(hos_nvn_desc_stride(&texture_object(c, 0)->d)); }
NV(nvnTextureGetStorageSize) { RET(hos_nvn_texture_get_size(&texture_object(c, 0)->L)); }
NV(nvnTextureGetTextureAddress) { RET(hos_nvn_texture_get_address(texture_object(c, 0))); }
NV(nvnTextureGetMemoryOffset) { RET((uint64_t)hos_nvn_texture_get_offset(texture_object(c, 0))); }
NV(nvnTextureGetDebugID) { RET(hos_nvn_texture_get_id(texture_object(c, 0))); }
NV(nvnTextureGetSwizzle) {
    const hos_nvn_swizzle s = hos_nvn_desc_swizzle(&texture_object(c, 0)->d);
    for (int i = 0; i < 4; ++i) put_guest_int(c, i + 1, s.channels[i]);
}
NV(nvnTextureCompare) {
    const nvn_tex *x = texture_object(c, 0);
    RET(U64(0) == U64(1) || hos_nvn_texture_equal(x, texture_object(c, 1)));
}
#else
NV(nvnTextureGetStorageClass) { RET(storage_class(&CTX(P(0))->d)); }
NV(nvnTextureGetFlags) { RET((uint32_t)CTX(P(0))->d.flags); }
NV(nvnTextureGetWidth) { RET(CTX(P(0))->d.width); }
NV(nvnTextureGetHeight) { RET(CTX(P(0))->d.height); }
NV(nvnTextureGetDepth) { RET(CTX(P(0))->d.depth); }
NV(nvnTextureGetLevels) { RET(CTX(P(0))->d.levels); }
NV(nvnTextureGetFormat) { RET((uint32_t)CTX(P(0))->d.format); }
NV(nvnTextureGetSamples) { RET((uint32_t)CTX(P(0))->d.samples); }
NV(nvnTextureGetTarget) { RET((uint32_t)CTX(P(0))->d.target); }
NV(nvnTextureGetStride) { RET(CTX(P(0))->d.stride); }
NV(nvnTextureGetStorageSize) { RET(CTX(P(0))->L.size); }
NV(nvnTextureGetTextureAddress) { RET(CTX(P(0))->gpu); }
NV(nvnTextureGetMemoryOffset) { RET((uint64_t)CTX(P(0))->off); }
NV(nvnTextureGetDebugID) { RET(CTX(P(0))->serial); }
NV(nvnTextureGetSwizzle) {
    const nvn_texdesc *d = &CTX(P(0))->d;
    *(int *)P(1) = d->swizzle_r, *(int *)P(2) = d->swizzle_g, *(int *)P(3) = d->swizzle_b, *(int *)P(4) = d->swizzle_a;
}
NV(nvnTextureCompare) {
    const nvn_tex *x = CTX(P(0)), *y = CTX(P(1));
    RET(!memcmp(&x->d, &y->d, sizeof x->d) && x->gpu == y->gpu);
}
#endif
NV(nvnTextureGetZCullStorageSize) { RET(0); }
NV(nvnTextureSetDebugLabel) {}
NV(nvnTextureGetRawStorageClass) { RET(1); }   /* (no prototype; callers compare it with 1) */
#define VW(p) ((nvn_view *)(p))
#define CVW(p) ((const nvn_view *)(p))
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_view *view_object(Ctx *c) {
    nvn_view *v = PN(0, sizeof *v);
    if (!v || (uintptr_t)v % _Alignof(nvn_view)) die("invalid texture view");
    return v;
}
static void view_result(Ctx *c, hos_nvn_selection s, int pair) {
    put_guest_int(c, 1, s.first);
    if (pair) put_guest_int(c, 2, s.count);
    RET(s.set);
}
NV(nvnTextureViewSetDefaults) { hos_nvn_view_defaults(view_object(c)); }
NV(nvnTextureViewSetLevels) {
    if (U32(1) > 255 || U32(2) > 255) die("texture view levels %u/%u", U32(1), U32(2));
    hos_nvn_view_levels(view_object(c), (uint8_t)U32(1), (uint8_t)U32(2));
}
NV(nvnTextureViewSetLayers) {
    if (U32(1) > 65535 || U32(2) > 65535) die("texture view layers %u/%u", U32(1), U32(2));
    hos_nvn_view_layers(view_object(c), (uint16_t)U32(1), (uint16_t)U32(2));
}
NV(nvnTextureViewSetFormat) { hos_nvn_view_format(view_object(c), U32(1)); }
NV(nvnTextureViewSetTarget) { hos_nvn_view_target(view_object(c), U32(1)); }
NV(nvnTextureViewSetSwizzle) {
    const uint32_t bad = hos_nvn_view_swizzle(view_object(c), U32(1), U32(2), U32(3), U32(4));
    if (bad) die("texture view swizzle %u", bad);
}
NV(nvnTextureViewGetLevels) { view_result(c, hos_nvn_view_get_levels(view_object(c)), 1); }
NV(nvnTextureViewGetLayers) { view_result(c, hos_nvn_view_get_layers(view_object(c)), 1); }
NV(nvnTextureViewGetFormat) { view_result(c, hos_nvn_view_get_format(view_object(c)), 0); }
NV(nvnTextureViewGetTarget) { view_result(c, hos_nvn_view_get_target(view_object(c)), 0); }
static void reject_view_plane(int mode) { (void)mode; die("stencil-plane texture view sampling"); }
NV(nvnTextureViewSetDepthStencilMode) { hos_nvn_default_mode(U64(1), reject_view_plane); }
#else
NV(nvnTextureViewSetDefaults) { memset(P(0), 0, sizeof(nvn_view)); }
NV(nvnTextureViewSetLevels) {
    if (U32(1) > 255 || U32(2) > 255) die("texture view levels %u/%u", U32(1), U32(2));
    nvn_view *v = VW(P(0));
    v->set_levels = 1, v->base_level = (uint8_t)U32(1), v->nlevels = (uint8_t)U32(2);
}
NV(nvnTextureViewSetLayers) {
    if (U32(1) > 65535 || U32(2) > 65535) die("texture view layers %u/%u", U32(1), U32(2));
    nvn_view *v = VW(P(0));
    v->set_layers = 1, v->min_layer = (uint16_t)U32(1), v->nlayers = (uint16_t)U32(2);
}
NV(nvnTextureViewSetFormat) { VW(P(0))->set_format = 1; VW(P(0))->format = (uint16_t)U32(1); }
NV(nvnTextureViewSetTarget) { VW(P(0))->set_target = 1; VW(P(0))->target = (uint8_t)U32(1); }
NV(nvnTextureViewSetSwizzle) {
    nvn_view *v = VW(P(0));
    for (int i = 1; i <= 4; i++) if (U32(i) > 5) die("texture view swizzle %u", U32(i));
    v->set_swizzle = 1;
    for (int i = 0; i < 4; i++) v->swz[i] = (uint8_t)U32(i + 1);
}
NV(nvnTextureViewGetLevels) { const nvn_view *v = CVW(P(0)); *(int *)P(1) = v->base_level; *(int *)P(2) = v->nlevels; RET(v->set_levels); }
NV(nvnTextureViewGetLayers) { const nvn_view *v = CVW(P(0)); *(int *)P(1) = v->min_layer; *(int *)P(2) = v->nlayers; RET(v->set_layers); }
NV(nvnTextureViewGetFormat) { const nvn_view *v = CVW(P(0)); *(int *)P(1) = v->format; RET(v->set_format); }
NV(nvnTextureViewGetTarget) { const nvn_view *v = CVW(P(0)); *(int *)P(1) = v->target; RET(v->set_target); }
NV(nvnTextureViewSetDepthStencilMode) {
    if (I(1) != NVN_TEXTURE_DEPTH_STENCIL_MODE_DEPTH) die("stencil-plane texture view sampling");
}
#endif
NV(nvnTextureGetViewOffset) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_view *w = PN(1, sizeof(nvn_view));
    if (!w) { RET(0); return; }
    const nvn_tex *t = texture_object(c, 0);
    RET(hos_nvn_view_offset(&t->d, t->d.pkg_block_h, w, &t->L.layer_size));
#else
    const nvn_tex *t = CTX(P(0));
    const nvn_view *w = CVW(P(1));
    if (!w) { RET(0); return; }
    uint64_t off = w->set_levels ? nvn_tex_level_offset(&t->d, w->base_level) : 0;
    if (w->set_layers) off += (uint64_t)w->min_layer * t->L.layer_size;
    RET(off);
#endif
}
/* RX_NVN_WATCH_TEXELS_SRC=<w>x<h> (debugging): after each WriteTexels into a texture that size its source buffer's pages are made read-only, and the
   next write to them is logged with the writer's call stack (f_XXXXXXXX frames are guest code), then allowed */
static uintptr_t wts_lo[16], wts_hi[16];
static int wts_n;
static volatile LONG wts_reports;
void hos_backtrace(void);
static LONG CALLBACK wts_handler(EXCEPTION_POINTERS *e) {
    if (e->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || e->ExceptionRecord->ExceptionInformation[0] != 1)
        return EXCEPTION_CONTINUE_SEARCH;
    const uintptr_t a = (uintptr_t)e->ExceptionRecord->ExceptionInformation[1];
    for (int i = 0; i < wts_n; i++)
        if (a >= wts_lo[i] && a < wts_hi[i]) {
            HosThread *th = hos_self();
            const char *tn = th ? hos_thread_name(th) : "?";
            static ULONGLONG after = ~0ull;   /* RX_NVN_WATCH_AFTER=<seconds>: only writes after that are reported */
            if (after == ~0ull) after = GetTickCount64() + (getenv("RX_NVN_WATCH_AFTER") ? (ULONGLONG)atoi(getenv("RX_NVN_WATCH_AFTER")) * 1000 : 0);
            static int all_threads = -1;   /* RX_NVN_WATCH_ALL=1: the Resource Memory thread's writes too */
            if (all_threads < 0) all_threads = env_on("RX_NVN_WATCH_ALL");
            if ((all_threads || strcmp(tn, "Resource Memory")) && GetTickCount64() >= after && InterlockedIncrement(&wts_reports) <= 12) {   /* (not the allocation's zero fill) */
                hos_log("nvn: write to a WriteTexels source at guest %#llx by %s (host pc exe+%#llx)", (unsigned long long)(a - (uintptr_t)GP(0)), tn,
                        (unsigned long long)((uintptr_t)e->ExceptionRecord->ExceptionAddress - (uintptr_t)GetModuleHandleA(NULL)));
                hos_backtrace();
            }
            DWORD old;
            VirtualProtect((void *)(a & ~(uintptr_t)4095), 4096, PAGE_READWRITE, &old);
            return EXCEPTION_CONTINUE_EXECUTION;
        }
    return EXCEPTION_CONTINUE_SEARCH;
}
static DWORD WINAPI wts_rearm(void *p) {   /* (every 2 ms: the pages a write made writable are watched again) */
    (void)p;
    for (int k = 0; k < 300000 && wts_reports < 12; k++) {
        Sleep(2);
        for (int i = 0; i < wts_n; i++) {
            DWORD old;
            VirtualProtect((void *)wts_lo[i], wts_hi[i] - wts_lo[i], PAGE_READONLY, &old);
        }
    }
    return 0;
}
/* (also for other debugging hooks: nn_image_debug.c) the pages of [data, data + size) watched as above */
void hos_watch_guest_writes(const uint8_t *data, uint64_t size) {
    const uintptr_t lo = (uintptr_t)data & ~(uintptr_t)4095, hi = ((uintptr_t)data + size + 4095) & ~(uintptr_t)4095;
    for (int i = 0; i < wts_n; i++) if (wts_lo[i] == lo) return;
    if (wts_n >= 16) return;
    static int handler;
    if (!handler++) {
        AddVectoredExceptionHandler(1, wts_handler);
        CreateThread(NULL, 0, wts_rearm, NULL, 0, NULL);
    }
    wts_lo[wts_n] = lo, wts_hi[wts_n] = hi, wts_n++;
    DWORD old;
    VirtualProtect((void *)lo, hi - lo, PAGE_READONLY, &old);
    hos_log("nvn: watching writes to guest %#llx..%#llx", (unsigned long long)(lo - (uintptr_t)GP(0)),
            (unsigned long long)(hi - (uintptr_t)GP(0)));
}
static void watch_texels_source(const nvn_tex *t, const uint8_t *data, uint64_t size) {
    static int on = -1;
    static unsigned want_w, want_h;   /* RX_NVN_WATCH_TEXELS_SRC=<width>x<height>: only uploads into textures that size */
    if (on < 0) on = getenv("RX_NVN_WATCH_TEXELS_SRC") && sscanf(getenv("RX_NVN_WATCH_TEXELS_SRC"), "%ux%u", &want_w, &want_h) == 2;
    if (!on || t->d.width != want_w || t->d.height != want_h || size < 4096 || wts_n >= 16) return;
    const uintptr_t lo = ((uintptr_t)data + 4095) & ~(uintptr_t)4095, hi = ((uintptr_t)data + size) & ~(uintptr_t)4095;
    if (hi <= lo) return;
    for (int i = 0; i < wts_n; i++) if (wts_lo[i] == lo) return;
    static int handler;
    if (!handler++) {
        AddVectoredExceptionHandler(1, wts_handler);
        CreateThread(NULL, 0, wts_rearm, NULL, 0, NULL);
    }
    wts_lo[wts_n] = lo, wts_hi[wts_n] = hi, wts_n++;
    DWORD old;
    VirtualProtect((void *)lo, hi - lo, PAGE_READONLY, &old);
    hos_log("nvn: watching WriteTexels source guest %#llx..%#llx", (unsigned long long)(lo - (uintptr_t)GP(0)),
            (unsigned long long)(hi - (uintptr_t)GP(0)));
}
/* (longshot) the bytes of the game's buffer that ReadTexels / WriteTexels touch at row and image strides (as
   texture_read_texels walks it: depth images of height rows of wb bytes); 0 when that overflows */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static uint64_t texels_extent(uint64_t wb, uint64_t hb, uint64_t depth, uint64_t row, uint64_t img) {
    uint64_t a = 0, b = 0, n = 0;
    if (!wb || !hb) return 1;
    if (__builtin_mul_overflow(depth - 1, img, &a) || __builtin_mul_overflow(hb - 1, row, &b) ||
        __builtin_add_overflow(a, b, &n) || __builtin_add_overflow(n, wb, &n))
        return 0;
    return n;
}
#endif
static void texels(Ctx *c, int write, int strided) {
    const nvn_tex *t = CTX(PN(0, sizeof(nvn_tex)));
    const nvn_view *v = CVW(PN(1, sizeof(nvn_view)));
    const NVNcopyRegion *r = (const NVNcopyRegion *)PN(2, sizeof(NVNcopyRegion));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!t || !r || (uintptr_t)t % _Alignof(nvn_tex) || (uintptr_t)r % _Alignof(NVNcopyRegion))
        die("invalid texel transfer");
    const hos_nvn_texel_span x = hos_nvn_texels(t->d.format, v, r, strided ? U64(4) : 0, strided ? U64(5) : 0);
    const uint64_t wb = x.width_bytes, hb = x.rows, row = x.row, img = x.image, extent = x.extent;
    const unsigned level = x.level, layer0 = x.layer;
    const int changes_format = x.changes_format;
#else
    int bw, bh;
    const int bpb = nvn_fmt_bpb(t->d.format, &bw, &bh);
    const uint64_t wb = (uint64_t)((r->width > 0 ? r->width : 0) + bw - 1) / bw * (uint64_t)(bpb > 0 ? bpb : 0);
    const uint64_t hb = (uint64_t)((r->height > 0 ? r->height : 0) + bh - 1) / bh;
    uint64_t row = strided ? U64(4) : 0, img = strided ? U64(5) : 0;
    if (!row) row = wb;
    if (!img) img = row * hb;
    /* (longshot) the strides are the game's 64-bit values: the whole span they reach must lie in guest memory, not only
       the buffer's first byte (the renderer reads or writes texels at data + k * img + y * row) */
    const uint64_t extent = texels_extent(wb, hb, r->depth > 1 ? (uint64_t)r->depth : 1, row, img);
    const unsigned level = v && v->set_levels ? v->base_level : 0, layer0 = v && v->set_layers ? v->min_layer : 0;
    const int changes_format = v && v->set_format && v->format != t->d.format;
#endif
    if (!extent) die("%sTexels of %#llx rows of %#llx, %#llx apart", write ? "Write" : "Read", (unsigned long long)hb,
                     (unsigned long long)wb, (unsigned long long)row);
    uint8_t *data = (uint8_t *)PN(3, extent);
    if (changes_format) die("%sTexels through a format view", write ? "Write" : "Read");
    if (!data && wb && hb) die("missing texel transfer data");
    static int cached = -1;
    int texels_log = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (texels_log < 0) {
        texels_log = env_on("RX_NVN_TEXELS_LOG");
        __atomic_store_n(&cached, texels_log, __ATOMIC_RELAXED);
    }
    if (texels_log) {   /* (debugging: who, from where, and how much of the data is not zero) */
        size_t nz = 0;
        for (uint64_t i = 0; data && i < extent && i < (64u << 20); i++) nz += data[i] != 0;
        uint64_t chain[6] = {c->x[30]}, fp = c->x[29];
        for (int k = 1; k < 6 && fp && fp < 0x8000000000ull && !(fp & 7); k++) chain[k] = G64(fp + 8), fp = G64(fp);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        const uint64_t address = U64(3);
#else
        const uint64_t address = P(3) ? (uint8_t *)P(3) - (uint8_t *)GP(0) : 0;
#endif
        hos_log("nvn: %sTexels data %#llx (%zu nonzero) from %llx < %llx < %llx < %llx < %llx < %llx",
                write ? "Write" : "Read", (unsigned long long)address, nz,
                (unsigned long long)chain[0], (unsigned long long)chain[1], (unsigned long long)chain[2],
                (unsigned long long)chain[3], (unsigned long long)chain[4], (unsigned long long)chain[5]);
    }
#ifdef TRACY_ENABLE
    HT_ZONE(tz, "nvn texels");
    HT_ZONE_TEXTF(tz, "%s", write ? "write" : "read");
#endif
    if (write) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        rx_nvn_write_texels_checked(t, level, layer0, r, data, row, img, wb && hb ? extent : 0);
#else
        rx_nvn_write_texels(t, level, layer0, r, data, row, img);
#endif
        watch_texels_source(t, data, img);
    } else {
        /* (the texels land in a buffer of the game's choosing, which may be memory the GPU reads later, a pool it
           uploads from: marked written after the copy, as any host write of guest memory the renderer may hold) */
        rx_nvn_read_texels(t, level, layer0, r, data, row, img);
        if (data) HOS_WRITTEN(data, (size_t)extent);
    }
}
NV(nvnTextureReadTexels) { texels(c, 0, 0); }
NV(nvnTextureReadTexelsStrided) { texels(c, 0, 1); }
NV(nvnTextureWriteTexels) { texels(c, 1, 0); }
NV(nvnTextureWriteTexelsStrided) { texels(c, 1, 1); }
NV(nvnTextureFlushTexels) {}
NV(nvnTextureInvalidateTexels) {}

/* ---- samplers ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_samp_builder *sampler_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_samp_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_samp_builder)) die("invalid sampler builder");
    return p;
}
static nvn_samp *sampler_object(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_samp));
    if (!p || (uintptr_t)p % _Alignof(nvn_samp)) die("invalid sampler");
    return p;
}
static void *sampler_color(Ctx *c) {
    void *p = PN(1, 16);
    if (!p) die("missing sampler border color");
    return p;
}
static void sampler_pair(Ctx *c, hos_nvn_pair p) {
    put_guest_int(c, 1, p.first);
    put_guest_int(c, 2, p.second);
}
static void sampler_wrap(Ctx *c, hos_nvn_wrap p) {
    put_guest_int(c, 1, p.s);
    put_guest_int(c, 2, p.t);
    put_guest_int(c, 3, p.r);
}
NV(nvnSamplerBuilderSetDefaults) { hos_nvn_sampler_defaults(sampler_builder(c, 0)); }
NV(nvnSamplerBuilderSetDevice) { hos_nvn_sampler_device(sampler_builder(c, 0), P(1)); }
NV(nvnSamplerBuilderSetMinMagFilter) {
    hos_nvn_sampler_filters(sampler_builder(c, 0), (hos_nvn_pair){(uint8_t)U32(1), (uint8_t)U32(2)});
}
NV(nvnSamplerBuilderSetWrapMode) {
    hos_nvn_sampler_wrap(sampler_builder(c, 0), (hos_nvn_wrap){(uint8_t)U32(1), (uint8_t)U32(2), (uint8_t)U32(3)});
}
NV(nvnSamplerBuilderSetLodClamp) { hos_nvn_sampler_clamp(sampler_builder(c, 0), (hos_nvn_clamp){F(0), F(1)}); }
NV(nvnSamplerBuilderSetLodBias) { hos_nvn_sampler_bias(sampler_builder(c, 0), F(0)); }
NV(nvnSamplerBuilderSetCompare) {
    hos_nvn_sampler_compare(sampler_builder(c, 0), (hos_nvn_pair){(uint8_t)U32(1), (uint8_t)U32(2)});
}
NV(nvnSamplerBuilderSetBorderColor) { hos_nvn_sampler_border(sampler_builder(c, 0), sampler_color(c), 0); }
NV(nvnSamplerBuilderSetBorderColori) { hos_nvn_sampler_border(sampler_builder(c, 0), sampler_color(c), 1); }
NV(nvnSamplerBuilderSetBorderColorui) { hos_nvn_sampler_border(sampler_builder(c, 0), sampler_color(c), 2); }
NV(nvnSamplerBuilderSetMaxAnisotropy) { hos_nvn_sampler_anisotropy(sampler_builder(c, 0), F(0)); }
NV(nvnSamplerBuilderSetLodSnap) { hos_nvn_sampler_snap(sampler_builder(c, 0), F(0)); }
NV(nvnSamplerBuilderSetReductionFilter) {
    if (U32(1) > 2) die("sampler reduction %u", U32(1));
    hos_nvn_sampler_reduction(sampler_builder(c, 0), (uint8_t)U32(1));
}
NV(nvnSamplerBuilderGetMinMagFilter) { sampler_pair(c, hos_nvn_sampler_get_modes(&sampler_builder(c, 0)->p).filters); }
NV(nvnSamplerBuilderGetWrapMode) { sampler_wrap(c, hos_nvn_sampler_get_modes(&sampler_builder(c, 0)->p).wrap); }
NV(nvnSamplerBuilderGetReductionFilter) { RET(hos_nvn_sampler_get_modes(&sampler_builder(c, 0)->p).reduction); }
NV(nvnSamplerInitialize) {
    hos_nvn_sampler_init(sampler_object(c, 0), sampler_builder(c, 1));
    RET(1);
}
NV(nvnSamplerFinalize) { hos_nvn_sampler_finalize(sampler_object(c, 0)); }
NV(nvnSamplerSetDebugLabel) {}
NV(nvnSamplerGetMinMagFilter) { sampler_pair(c, hos_nvn_sampler_get_modes(&sampler_object(c, 0)->p).filters); }
NV(nvnSamplerGetWrapMode) { sampler_wrap(c, hos_nvn_sampler_get_modes(&sampler_object(c, 0)->p).wrap); }
NV(nvnSamplerGetLodClamp) {
    hos_nvn_clamp clamp = hos_nvn_sampler_get_clamp(&sampler_object(c, 0)->p);
    int bits[2];
    memcpy(bits, &clamp, sizeof bits);
    put_guest_int(c, 1, bits[0]);
    put_guest_int(c, 2, bits[1]);
}
NV(nvnSamplerGetLodBias) { retf(c, hos_nvn_sampler_get_bias(&sampler_object(c, 0)->p)); }
NV(nvnSamplerGetCompare) { sampler_pair(c, hos_nvn_sampler_get_modes(&sampler_object(c, 0)->p).compare); }
NV(nvnSamplerGetBorderColor) { hos_nvn_sampler_get_border(sampler_object(c, 0), sampler_color(c)); }
NV(nvnSamplerGetMaxAnisotropy) { retf(c, hos_nvn_sampler_get_anisotropy(&sampler_object(c, 0)->p)); }
NV(nvnSamplerGetReductionFilter) { RET(hos_nvn_sampler_get_modes(&sampler_object(c, 0)->p).reduction); }
#else
#define SB(x) (&((nvn_samp_builder *)(x))->p)
#define CSB(x) (&((const nvn_samp_builder *)(x))->p)
#define CSP(x) (&((const nvn_samp *)(x))->p)
NV(nvnSamplerBuilderSetDefaults) {
    nvn_samp_builder *b = (nvn_samp_builder *)P(0);
    void *dev = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = dev;
    b->p.minf = NVN_MIN_FILTER_NEAREST_MIPMAP_LINEAR;
    b->p.magf = NVN_MAG_FILTER_LINEAR;
    b->p.ws = b->p.wt = b->p.wr = NVN_WRAP_MODE_REPEAT;
    b->p.cmp_func = NVN_COMPARE_FUNC_LESS;
    b->p.lod_min = -1000.f, b->p.lod_max = 1000.f, b->p.aniso = 1.f;
}
NV(nvnSamplerBuilderSetDevice) { ((nvn_samp_builder *)P(0))->dev = P(1); }
NV(nvnSamplerBuilderSetMinMagFilter) { SB(P(0))->minf = (uint8_t)U32(1); SB(P(0))->magf = (uint8_t)U32(2); }
NV(nvnSamplerBuilderSetWrapMode) { nvn_samp_par *p = SB(P(0)); p->ws = (uint8_t)U32(1), p->wt = (uint8_t)U32(2), p->wr = (uint8_t)U32(3); }
NV(nvnSamplerBuilderSetLodClamp) { SB(P(0))->lod_min = F(0); SB(P(0))->lod_max = F(1); }
NV(nvnSamplerBuilderSetLodBias) { SB(P(0))->lod_bias = F(0); }
NV(nvnSamplerBuilderSetCompare) { SB(P(0))->cmp_mode = (uint8_t)U32(1); SB(P(0))->cmp_func = (uint8_t)U32(2); }
NV(nvnSamplerBuilderSetBorderColor) { memcpy(SB(P(0))->border, PN(1, 16), 16); }
NV(nvnSamplerBuilderSetBorderColori) { const int32_t *v = (const int32_t *)P(1); for (int i = 0; i < 4; i++) SB(P(0))->border[i] = (float)v[i]; }
NV(nvnSamplerBuilderSetBorderColorui) { const uint32_t *v = (const uint32_t *)P(1); for (int i = 0; i < 4; i++) SB(P(0))->border[i] = (float)v[i]; }
NV(nvnSamplerBuilderSetMaxAnisotropy) { SB(P(0))->aniso = F(0); }
NV(nvnSamplerBuilderSetLodSnap) { SB(P(0))->lod_snap = F(0); }
NV(nvnSamplerBuilderSetReductionFilter) {
    if (U32(1) > 2) die("sampler reduction %u", U32(1));
    SB(P(0))->reduction = (uint8_t)U32(1);
}
NV(nvnSamplerBuilderGetMinMagFilter) { *(int *)P(1) = CSB(P(0))->minf; *(int *)P(2) = CSB(P(0))->magf; }
NV(nvnSamplerBuilderGetWrapMode) { const nvn_samp_par *p = CSB(P(0)); *(int *)P(1) = p->ws; *(int *)P(2) = p->wt; *(int *)P(3) = p->wr; }
NV(nvnSamplerBuilderGetReductionFilter) { RET(CSB(P(0))->reduction); }
NV(nvnSamplerInitialize) {
    nvn_samp *o = (nvn_samp *)P(0);
    o->magic = NVN_MAGIC('S', 'M', 'P', 0);
    o->p = *CSB(P(1));
    RET(1);
}
NV(nvnSamplerFinalize) { ((nvn_samp *)P(0))->magic = 0; }
NV(nvnSamplerSetDebugLabel) {}
NV(nvnSamplerGetMinMagFilter) { *(int *)P(1) = CSP(P(0))->minf; *(int *)P(2) = CSP(P(0))->magf; }
NV(nvnSamplerGetWrapMode) { const nvn_samp_par *p = CSP(P(0)); *(int *)P(1) = p->ws; *(int *)P(2) = p->wt; *(int *)P(3) = p->wr; }
NV(nvnSamplerGetLodClamp) { *(float *)P(1) = CSP(P(0))->lod_min; *(float *)P(2) = CSP(P(0))->lod_max; }
NV(nvnSamplerGetLodBias) { retf(c, CSP(P(0))->lod_bias); }
NV(nvnSamplerGetCompare) { *(int *)P(1) = CSP(P(0))->cmp_mode; *(int *)P(2) = CSP(P(0))->cmp_func; }
NV(nvnSamplerGetBorderColor) { memcpy(PN(1, 16), CSP(P(0))->border, 16); }
NV(nvnSamplerGetMaxAnisotropy) { retf(c, CSP(P(0))->aniso); }
NV(nvnSamplerGetReductionFilter) { RET(CSP(P(0))->reduction); }
#endif
NV(nvnSamplerGetDebugID) { RET(U64(0)); }

/* ---- programs: the stages' code addresses and control sections (translated by the replay) ---- */
static nvn_prog *program_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_prog));
    if (!p || (uintptr_t)p % _Alignof(nvn_prog)) die("invalid program");
    return (nvn_prog *)p;
}
static void init_program(nvn_prog *o) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_program_init(o);
#else
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('P', 'R', 'O', 'G');
#endif
}
NV(nvnProgramInitialize) {
    init_program(program_object(c));
    RET(1);
}
NV(nvnProgramFinalize) {
    nvn_prog *o = program_object(c);
    rx_nvn_program_released(o);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_program_finalize(o);
#else
    o->magic = 0;
#endif
}
/* HOS_SHADER_DUMP=<dir> (mkw-recomp, debugging): each stage's code (from its GPU address, up to 64 KiB while mapped)
   and control section (0x800 bytes) as <code address>.code / .ctl, for offline inspection */
static const char *stage_dump_dir(void) {
    static const char *cached = (const char *)-1;
    const char *dir = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (dir == (const char *)-1) __atomic_store_n(&cached, dir = getenv("HOS_SHADER_DUMP"), __ATOMIC_RELAXED);
    return dir;
}
static void dump_stage(uint64_t code, uint64_t ctl) {
    const char *dir = stage_dump_dir();
    if (!dir || !code || !ctl) return;
    char path[MAX_PATH];
    snprintf(path, sizeof path, "%s/%010llx.code", dir, (unsigned long long)code);
    if (GetFileAttributesA(path) != INVALID_FILE_ATTRIBUTES) return;
    CreateDirectoryA(dir, NULL);
    uint64_t n = 0;
    MEMORY_BASIC_INFORMATION mbi;
    while (n < 0x10000 && VirtualQuery(GP(code + n), &mbi, sizeof mbi) && mbi.State == MEM_COMMIT) n += 0x1000;
    FILE *f = fopen(path, "wb");
    if (f) { fwrite(GP(code), 1, (size_t)n, f); fclose(f); }
    snprintf(path, sizeof path, "%s/%010llx.ctl", dir, (unsigned long long)code);
    f = fopen(path, "wb");
    if (f) { fwrite(GP(ctl), 1, 0x800, f); fclose(f); }
}
static void program_reserved(int i, uint64_t reserved) {
    hos_log("nvn: ProgramSetShadersExt: stage %d field %#llx", i, (unsigned long long)reserved);
}
static int set_shaders(nvn_prog *o, int n, uint64_t data, unsigned stride, const nvn_prog_builder *source_builder) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_stage_span span;
    const int action = hos_nvn_program_request(o, source_builder, n, data, stride, &span);
    const uint8_t *sd = span.bytes ? (const uint8_t *)gw(span.address, span.bytes) : NULL;
    if (action == HOS_NVN_STAGE_INITIALIZED) return 1;
    if (action == HOS_NVN_STAGE_INVALID_COUNT) return 0;
    if (action == HOS_NVN_STAGE_MISSING) die("null shader stage array");
#else
    (void)source_builder;   /* the C path initializes from the builder at the call site */
    const uint8_t *sd = data ? (const uint8_t *)gw(data, n > 0 && n <= 6 ? stride * (unsigned)n : 1) : NULL;
    if (n < 0 || n > 6) return 0;
    if (n && !sd) die("null shader stage array");
#endif
    rx_nvn_program_released(o);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_program_stages(o, sd, span.count, stride, span.count && stage_dump_dir() ? dump_stage : NULL, program_reserved);
#else
    o->nstage = (uint32_t)n;
    for (int i = 0; i < n; i++) {   /* {data (GPU address), control (guest pointer)[, reserved]} */
        memcpy(&o->sd[i].data, sd + stride * i, 8);
        memcpy(&o->sd[i].control, sd + stride * i + 8, 8);
        dump_stage(o->sd[i].data, o->sd[i].control);
        if (stride == 0x18) {
            uint64_t reserved;
            memcpy(&reserved, sd + stride * i + 16, 8);
            if (reserved) program_reserved(i, reserved);
        }
    }
#endif
    o->serial = new_serial();
    rx_nvn_program_created(o);   /* (the stages are in memory now: the back end loads what it kept ready for them) */
    return 1;
}
NV(nvnProgramSetShaders) { RET(set_shaders(program_object(c), I(1), U64(2), 16, NULL)); }
/* NVNshaderDataExt: {data, control, reserved}, 0x18 bytes (seen in TOTK's calls; reserved 0) */
NV(nvnProgramSetShadersExt) { RET(set_shaders(program_object(c), I(1), U64(2), 0x18, NULL)); }
NV(nvnProgramSetDebugLabel) {}

/* ---- sync, events ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_sync *sync_object(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_sync));
    if (!p || (uintptr_t)p % _Alignof(nvn_sync)) die("invalid sync");
    return p;
}
static uint64_t fence_for_queue(uint64_t a) {
    return rx_nvn_fence_q(a ? (uint64_t)(uintptr_t)gw(a, NVN_OBJ_MIN) : 0);
}
NV(nvnSyncInitialize) { hos_nvn_sync_init(sync_object(c, 0), 0); RET(1); }
NV(nvnSyncFinalize) { hos_nvn_sync_finalize(sync_object(c, 0)); }
#else
NV(nvnSyncInitialize) { nvn_sync *s = (nvn_sync *)P(0); s->magic = NVN_MAGIC('S', 'Y', 'N', 'C'); s->fenced = 0; s->fence = 0; RET(1); }
NV(nvnSyncFinalize) { ((nvn_sync *)P(0))->magic = 0; }
#endif
NV(nvnSyncSetDebugLabel) {}
/* a fence: everything submitted to the queue so far is done */
/* HOS_NVN_SYNC_LOG=1 or the live "!synclog" (debugging): fences, sync waits and event reads, with the caller */
volatile int hos_nvn_sync_log_on;   /* (also the live input file's "!synclog": nn_hid.c) */
static int sync_log(void) {   /* (the first 30000 calls; HOS_NVN_SYNC_LOG=<n>: from the n-th present on, 400 calls) */
    static int v = -1;
    static long long from;
    static volatile LONG n;
    extern volatile LONG64 hos_present_count;   /* display.c */
    if (v < 0) v = getenv("HOS_NVN_SYNC_LOG") != NULL, from = v ? atoll(getenv("HOS_NVN_SYNC_LOG")) : 0;
    if (v && from > 1) return hos_present_count >= from && InterlockedIncrement(&n) <= 400;
    return (v || hos_nvn_sync_log_on) && InterlockedIncrement(&n) <= 30000;
}
/* Submitted command buffers are held until the queue is flushed (nvnQueueFlush, a present, a finish or a wait on a
   fence): NVN starts a submission's work only then, and the game writes what it reads in between. Handed to the replay
   at the submit, a frame's draws read some of their constants before the game had written them: MKW's terrain tiles
   flashed as walls for a frame, we thought; measured, holding made them far more frequent (61 vs 0-9 in a 60 s drive):
   MKW writes some of a frame's data in place right after its submit, as the console's GPU has read it by then. Off by
   default; HOS_NVN_HOLD=1: held. */
/* State saved while submissions wait for their flush. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
typedef uint64_t copy_set;   /* bit i names a submission-owned copy at h[i] */
#else
typedef const int *copy_set;
#endif
typedef struct {
    int n;
    uint64_t h[64];
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    copy_set made;
#else
    int made[64];
#endif
} held_submit;
static held_submit held[256];
static volatile int32_t nheld;   /* (written under held_lock; read without it atomically: held_flush, held_count) */
static SRWLOCK held_lock = SRWLOCK_INIT;   /* (made statically: two queues' first submits or flushes may come at once) */
static int hold_seen = -1;
static int hold_on(void) {   /* (two threads may read the switch at once: the same value) */
    int v = __atomic_load_n(&hold_seen, __ATOMIC_RELAXED);
    if (v < 0) __atomic_store_n(&hold_seen, v = env_on("HOS_NVN_HOLD"), __ATOMIC_RELAXED);
    return v;
}
static void copies_after(const uint64_t *h, copy_set made, int n, uint64_t after);
#define HELD_RING 64
static volatile uint64_t held_flush_after[HELD_RING];   /* (rx_nvn_pushed() after a flush's pushes, by its number % HELD_RING) */
static volatile uint64_t held_gen;   /* (the flushes done; a held submission's mark is HELD_MARK | the number of its flush) */
#define HELD_MARK (1ull << 63)
#define SUBMIT_MARK (1ull << 62)   /* (a submission's token on a recording it holds: SUBMIT_MARK | its number) */
/* Where a recording's mark says its last submission is: rx_nvn_pushed() after its push, or once its flush went, that flush's
   pushes; ~0 while that is not known yet (held and not flushed, or a submission holds it between its resolve and its mark) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(HELD_RING == 64 && HELD_MARK == (1ull << 63) && SUBMIT_MARK == (1ull << 62), "hos-nvn queue marks");
#else
static uint64_t mark_position(uint64_t q) {
    if (q & HELD_MARK) {
        const uint64_t g = q & ~HELD_MARK, done = __atomic_load_n(&held_gen, __ATOMIC_ACQUIRE);
        /* (a flush older than the ring: the oldest kept, later. A slot only grows: a newer flush's, read meanwhile, is later
           too) */
        const uint64_t at = done - g > HELD_RING ? done - HELD_RING : g;
        return g < done ? __atomic_load_n(&held_flush_after[at % HELD_RING], __ATOMIC_ACQUIRE) : ~0ull;
    }
    return q & SUBMIT_MARK ? ~0ull : q;
}
#endif
/* (under held_lock) what is held goes to the replay; the copies it names are let go once the replay passes the last of it, pushed
   now (a submission the replay counts is never later: another thread's push, a present, may have come in between). The game's
   recordings are not written here: the game may have released one since its submit. Their mark names this flush, read
   against held_gen and held_flush_after (submit_handle) */
static void held_go(void) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(sizeof(held_submit) == 528 && offsetof(held_submit, h) == 8 && offsetof(held_submit, made) == 520 &&
                   sizeof held / sizeof *held == 256, "hos-nvn held submissions");
    hos_nvn_flush(held, &nheld, &held_gen, held_flush_after, rx_nvn_submit, rx_nvn_pushed, copies_after);
#else
    for (LONG i = 0; i < nheld; i++) rx_nvn_submit(held[i].h, held[i].n);
    const uint64_t after = rx_nvn_pushed();
    const LONG n = nheld;
    __atomic_store_n(&held_flush_after[held_gen % HELD_RING], after, __ATOMIC_RELEASE);
    __atomic_store_n(&held_gen, held_gen + 1, __ATOMIC_RELEASE);
    __atomic_store_n(&nheld, 0, __ATOMIC_RELEASE);
    /* (the copies after nheld goes: a fence taken meanwhile counts pushed and nheld, and copy_lock may wait. held[] is the
       caller's, under held_lock) */
    for (LONG i = 0; i < n; i++) copies_after(held[i].h, held[i].made, held[i].n, after);
#endif
}
static void held_flush(void) {
    if (!__atomic_load_n(&nheld, __ATOMIC_ACQUIRE)) return;
#ifdef TRACY_ENABLE
    HT_SCOPE("nvn held_flush");
#endif
    AcquireSRWLockExclusive(&held_lock);
    held_go();
    ReleaseSRWLockExclusive(&held_lock);
}
static uint64_t held_count(void) { return (uint64_t)__atomic_load_n(&nheld, __ATOMIC_ACQUIRE); }

NV(nvnQueueFenceSync) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_sync *s = sync_object(c, 1);
    hos_nvn_sync_fence(s, U64(0), held_count, rx_nvn_fence, fence_for_queue);
#else
    nvn_sync *s = (nvn_sync *)P(1); s->fenced = 1;
    /* (longshot) the queue's own work: with nothing held, its last submission (a wait for it no longer waits for another
       queue's work stopped at an event wait) */
    s->fence = held_count() ? rx_nvn_fence() + held_count() : rx_nvn_fence_q((uint64_t)(uintptr_t)P(0));
#endif
    if (sync_log()) hos_log("nvn: FenceSync %p -> %llu (lr %#llx)", (void *)s, (unsigned long long)s->fence, (unsigned long long)c->x[30]);
}
/* (the GPU waits the game makes: count and time by kind, logged every 5 s) */
static volatile LONG64 wait_ns[3], wait_n[3];   /* sync waits that blocked, sync polls that timed out, queue finishes */
static void wait_note(int kind, int64_t t0) {
    InterlockedAdd64(&wait_ns[kind], hos_now_ns() - t0);
    InterlockedIncrement64(&wait_n[kind]);
    static volatile LONG64 last;
    const int64_t now = hos_now_ns(), l = last;
    if (now - l >= 5000000000LL && InterlockedCompareExchange64(&last, now, l) == l && l) {
        hos_log("nvn: GPU waits in 5 s: %lld sync waits (%.0f ms), %lld polls timed out (%.0f ms), %lld queue finishes (%.0f ms)",
                (long long)InterlockedExchange64(&wait_n[0], 0), InterlockedExchange64(&wait_ns[0], 0) / 1e6,
                (long long)InterlockedExchange64(&wait_n[1], 0), InterlockedExchange64(&wait_ns[1], 0) / 1e6,
                (long long)InterlockedExchange64(&wait_n[2], 0), InterlockedExchange64(&wait_ns[2], 0) / 1e6);
    } else if (!l) {
        InterlockedCompareExchange64(&last, now, 0);
    }
}
/* never fenced: times out, as on the console; fenced: released once the GPU reached the fence */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static const hos_nvn_wait_host wait_host = {
    rx_nvn_fence, held_flush, rx_nvn_wait, rx_nvn_skip_tail_wait, rx_nvn_finish,
    hos_vcore_away, hos_vcore_back, hos_now_ns, wait_note
};
#endif
NV(nvnSyncWait) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_sync *s = sync_object(c, 0);
#else
    const nvn_sync *s = (const nvn_sync *)P(0);
#endif
    if (sync_log()) hos_log("nvn: SyncWait %p fence %llu timeout %llu (lr %#llx); latest %llu, done %llu", (void *)s,
                            (unsigned long long)s->fence, (unsigned long long)U64(1), (unsigned long long)c->x[30],
                            (unsigned long long)rx_nvn_fence(), (unsigned long long)rx_nvn_replayed());
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int polled = hos_nvn_sync_poll(s, &wait_host);
    if (polled >= 0) { RET(polled); return; }
#else
    if (!s->fenced) { RET(NVN_SYNC_WAIT_RESULT_TIMEOUT_EXPIRED); return; }
    if (s->fenced == 1 && s->fence > rx_nvn_fence()) held_flush();   /* (a wait flushes what it waits for) */
    if (rx_nvn_wait(s->fence, 0)) { RET(NVN_SYNC_WAIT_RESULT_ALREADY_SIGNALED); return; }
#endif
    static int block_seen = -1;   /* HOS_NVN_SYNC_BLOCK=1 (experiment): a poll waits for the GPU */
    int block = __atomic_load_n(&block_seen, __ATOMIC_RELAXED);
    if (block < 0) __atomic_store_n(&block_seen, block = env_on("HOS_NVN_SYNC_BLOCK"), __ATOMIC_RELAXED);
#ifdef TRACY_ENABLE
    HT_WAIT(tz, "nvnSyncWait");
    HT_ZONE_TEXTF(tz, "fence %llu, timeout %.3f ms, lr %#llx", (unsigned long long)s->fence, U64(1) / 1e6,
                  (unsigned long long)c->x[30]);
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_sync_timed(s, U64(1), block, &wait_host));
#else
    const int away = hos_vcore_away();
    const int64_t t0 = hos_now_ns();
    const int ok = rx_nvn_wait(s->fence, block ? ~0ull >> 1 : U64(1));
    wait_note(ok ? 0 : 1, t0);
    if (away) hos_vcore_back();
    RET(ok ? NVN_SYNC_WAIT_RESULT_CONDITION_SATISFIED : NVN_SYNC_WAIT_RESULT_TIMEOUT_EXPIRED);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_event_builder *event_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_event_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_event_builder)) die("invalid event builder");
    return p;
}
static nvn_event *event_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_event));
    if (!p || (uintptr_t)p % _Alignof(nvn_event)) die("invalid event");
    return p;
}
NV(nvnEventBuilderSetDefaults) { hos_nvn_event_storage(event_builder(c, 0), NULL, 0); }
NV(nvnEventBuilderSetStorage) { hos_nvn_event_storage(event_builder(c, 0), P(1), (int64_t)U64(2)); }
NV(nvnEventInitialize) {
    const nvn_event_builder *b = event_builder(c, 1);
    if (!b->pool) { RET(0); return; }
    const nvn_pool *p = POOL(b->pool);
    if ((uintptr_t)p % _Alignof(nvn_pool)) die("invalid event pool");
    hos_nvn_event_init(event_object(c), p->gpu, b->off);
    RET(1);
}
NV(nvnEventFinalize) { hos_nvn_event_finalize(event_object(c)); }
NV(nvnEventGetValue) {
    const nvn_event *e = event_object(c);
    uint32_t v = hos_nvn_event_value(e->gpu, nvn_gpu_read);
    RET(v);
    if (sync_log()) hos_log("nvn: EventGetValue %p = %u (lr %#llx)", (void *)e, v, (unsigned long long)c->x[30]);
}
#else
NV(nvnEventBuilderSetDefaults) { memset(P(0), 0, sizeof(nvn_event_builder)); }
NV(nvnEventBuilderSetStorage) { nvn_event_builder *b = (nvn_event_builder *)P(0); b->pool = (const nvn_pool *)P(1); b->off = (int64_t)U64(2); }
NV(nvnEventInitialize) {
    const nvn_event_builder *b = (const nvn_event_builder *)P(1);
    if (!b->pool) { RET(0); return; }
    nvn_event *e = (nvn_event *)P(0);
    e->magic = NVN_MAGIC('E', 'V', 'N', 'T');
    e->gpu = POOL(b->pool)->gpu + (uint64_t)b->off;
    RET(1);
}
NV(nvnEventFinalize) { ((nvn_event *)P(0))->magic = 0; }
/* (longshot) the game's present reads its frame's event here (present.eventPoll, present.eventPollLoop: the sites' handler
   below), every other caller as the GPU wrote it */
NV(nvnEventGetValue) {
    uint32_t v = 0; nvn_gpu_read(((const nvn_event *)P(0))->gpu, &v, 4); RET(v);
    if (sync_log()) hos_log("nvn: EventGetValue %p = %u (lr %#llx)", P(0), v, (unsigned long long)c->x[30]);
}
#endif
/* (longshot) Whether the game's present poll is answered 1 at once (1), read from the GPU (0), or not known yet (-1): the
   switch HOS_PRESENT_NOWAIT when set (env, any value but an off one), else the renderer's answer for its render thread
   (option: LsRendererStatus.render_thread, -1 while no renderer has answered). */
int nvn_present_nowait(const char *env, int option) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_present_nowait(env ? !env_value_off(env) : -1, option);
#else
    if (env) return !env_value_off(env);
    return option < 0 ? -1 : option != 0;
#endif
}
static int present_query(void) {
    const char *e = getenv("HOS_PRESENT_NOWAIT");
    const LsRendererStatus *rx_status(void);   /* (rx_backend.c: the renderer's status, NULL with none) */
    const LsRendererStatus *st = e ? NULL : rx_status();
    return nvn_present_nowait(e, e ? 0 : st ? (st->render_thread & 1) : -1);
}
/* (longshot) present.eventPoll and present.eventPollLoop (replace of the game's present's two `blr x8` to nvnEventGetValue,
   x0 the frame's event): with the render thread, the poll sees its frame's event signalled at once (HOS_PRESENT_NOWAIT=1
   too). The event is signalled by the GPU at the end of the frame's work, so the poll held the game until the replay it
   had just handed over was recorded and run (20 of a 37 ms frame asleep here). Answered at once, the presenting thread
   goes on to its present, where the render thread holds it while the present before is not replayed
   (RX_VK_PRESENTS_AHEAD), and holds the present itself until the main thread's signal for the frame (rx_release_due);
   the replay reads memory as submitted. Whether the render thread runs is the renderer's to say, once
   (LsRendererStatus.render_thread: vk_replay.cpp async_on), so the Insert menu's Threaded rendering turns it on as RX_VK_ASYNC=1
   does. Kept once the renderer has answered; HOS_PRESENT_NOWAIT=0 with the render thread (a test): polled. Otherwise
   the call is made as the game made it. */
int hos_site_present_event_poll(Ctx *A64_NOESC c) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    int now = hos_nvn_present_poll(present_query);
#else
    static int nowait = -1;
    int now = nowait;
    if (now < 0) {
        now = present_query();
        if (now >= 0) nowait = now;
    }
#endif
    if (now > 0) {
        RET(1);
        return 0;
    }
    hos_game_icall(c, c->x[8]);
    return 0;
}
/* (longshot) frame.limiterWait (replace of the game's frame limiter's `blr x8` to nvnSyncWait, once a frame, x0 the frame before's
   sync): with the Skip Upscaler Wait row on (HOS_FRAME_SKIP_TAIL) that frame counts as done once the GPU has finished it up
   to its gameplay upscale; the renderer says where that does not hold, the row off included (gpu/vk/vk_replay.cpp
   skip_tail_wait: -1), and then the call is made as the game made it. */
int hos_site_frame_limiter_wait(Ctx *A64_NOESC c) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (c->x[0]) {
        const int result = hos_nvn_limiter(sync_object(c, 0), &c->x[1], &wait_host);
        if (result >= 0) { RET(result); return 0; }
    }
#else
    const nvn_sync *s = c->x[0] ? (const nvn_sync *)P(0) : NULL;
    if (s && s->fenced) {
        if (s->fenced == 1 && s->fence > rx_nvn_fence()) held_flush();   /* (as nvnSyncWait: a wait flushes what it waits for) */
        if (!rx_nvn_wait(s->fence, 0)) {
            const int r0 = rx_nvn_skip_tail_wait(s->fence, 0);
            if (r0 == 1) { RET(NVN_SYNC_WAIT_RESULT_CONDITION_SATISFIED); return 0; }
            if (r0 == 0) {
                const int away = hos_vcore_away();
                const int64_t t0 = hos_now_ns();
                const int r = rx_nvn_skip_tail_wait(s->fence, U64(1));
                if (away) hos_vcore_back();
                if (r >= 0) {
                    wait_note(r ? 0 : 1, t0);
                    RET(r ? NVN_SYNC_WAIT_RESULT_CONDITION_SATISFIED : NVN_SYNC_WAIT_RESULT_TIMEOUT_EXPIRED);
                    return 0;
                }
                /* (the wait as before after a part of it spent: the game's call gets what is left of its timeout, an
                   endless one, as the frame limiter's, stays endless) */
                const uint64_t t = U64(1), spent = (uint64_t)(hos_now_ns() - t0);
                if (t != UINT64_MAX) c->x[1] = t > spent ? t - spent : 0;
            }
        }
    }
#endif
    hos_game_icall(c, c->x[8]);
    return 0;
}
NV(nvnEventSignal) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_event *e = event_object(c);
#else
    const nvn_event *e = (const nvn_event *)P(0);
#endif
    {   /* (the CPU's signals, 40 then every 5000: what the GPU's waits above wait for) */
        static volatile LONG n;
        const LONG k = InterlockedIncrement(&n);
        if (k <= 40 || k % 5000 == 0)
            hos_log("nvn: EventSignal (CPU) #%ld: event %#llx mode %u value %u (lr %#llx)", (long)k,
                    (unsigned long long)(e ? e->gpu : 0), U32(1), U32(2), (unsigned long long)c->x[30]);
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_event_signal(e, U32(1), U32(2), nvn_gpu_read, nvn_gpu_write, rx_nvn_event_signal);
#else
    uint32_t v = 0;
    if (U32(1) == NVN_EVENT_SIGNAL_MODE_ADD) nvn_gpu_read(e->gpu, &v, 4);
    v = U32(1) == NVN_EVENT_SIGNAL_MODE_ADD ? v + U32(2) : U32(2);
    nvn_gpu_write(e->gpu, &v, 4);
    rx_nvn_event_signal(e->gpu, v);
#endif
}

static nvn_queue *queue_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_queue));
    if (!p || (uintptr_t)p % _Alignof(nvn_queue)) die("invalid queue");
    return p;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_queue_builder *queue_builder(Ctx *c) {
    void *p = PN(0, sizeof(nvn_queue_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_queue_builder)) die("invalid queue builder");
    return p;
}
#endif

/* ---- queue ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnQueueBuilderSetDefaults) { hos_nvn_queue_defaults(queue_builder(c)); }
NV(nvnQueueBuilderSetDevice) { hos_nvn_queue_device(queue_builder(c), P(1)); }
NV(nvnQueueBuilderSetFlags) { hos_nvn_queue_flags(queue_builder(c), U32(1)); }
NV(nvnQueueBuilderSetCommandMemorySize) { hos_nvn_queue_command_size(queue_builder(c), U64(1)); }
NV(nvnQueueBuilderSetComputeMemorySize) { hos_nvn_queue_compute_size(queue_builder(c), U64(1)); }
NV(nvnQueueBuilderSetControlMemorySize) { hos_nvn_queue_control_size(queue_builder(c), U64(1)); }
NV(nvnQueueBuilderSetCommandFlushThreshold) { hos_nvn_queue_threshold(queue_builder(c), U64(1)); }
NV(nvnQueueBuilderGetQueueMemorySize) { RET(hos_nvn_queue_memory_size(queue_builder(c))); }
NV(nvnQueueBuilderSetQueueMemory) { hos_nvn_queue_memory(queue_builder(c), U64(1), U64(2)); }
NV(nvnQueueInitialize) { hos_nvn_queue_init(queue_object(c)); RET(1); }
NV(nvnQueueFinalize) { hos_nvn_queue_finalize(queue_object(c)); }
NV(nvnQueueGetError) { RET(hos_nvn_queue_error(PN(1, sizeof(NVNqueueErrorInfo)))); }
#else
#define QB(p) ((nvn_queue_builder *)(p))
NV(nvnQueueBuilderSetDefaults) {
    nvn_queue_builder *b = QB(P(0));
    void *dev = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = dev;
    b->cmd_sz = 65536, b->comp_sz = 262144, b->ctl_sz = 16384, b->flush = 4096;   /* the device's defaults */
}
NV(nvnQueueBuilderSetDevice) { QB(P(0))->dev = P(1); }
NV(nvnQueueBuilderSetFlags) { QB(P(0))->flags = U32(1); }
NV(nvnQueueBuilderSetCommandMemorySize) { QB(P(0))->cmd_sz = U64(1); }
NV(nvnQueueBuilderSetComputeMemorySize) { QB(P(0))->comp_sz = U64(1); }
NV(nvnQueueBuilderSetControlMemorySize) { QB(P(0))->ctl_sz = U64(1); }
NV(nvnQueueBuilderSetCommandFlushThreshold) { QB(P(0))->flush = U64(1); }
/* the game allocates this much (we do not use it): the three blocks, rounded to 4 KiB */
NV(nvnQueueBuilderGetQueueMemorySize) { const nvn_queue_builder *b = QB(P(0)); RET((b->cmd_sz + b->comp_sz + b->ctl_sz + 4095) & ~4095ull); }
NV(nvnQueueBuilderSetQueueMemory) { QB(P(0))->mem = U64(1); QB(P(0))->mem_sz = U64(2); }
NV(nvnQueueInitialize) { nvn_queue *q = (nvn_queue *)P(0); q->magic = NVN_MAGIC('Q', 'U', 'E', 'U'); q->submits = 0; RET(1); }
NV(nvnQueueFinalize) { ((nvn_queue *)P(0))->magic = 0; }
NV(nvnQueueGetError) { if (P(1)) memset(P(1), 0, sizeof(NVNqueueErrorInfo)); RET(NVN_QUEUE_GET_ERROR_RESULT_GPU_NO_ERROR); }
#endif
NV(nvnQueueFlush) { held_flush(); }
NV(nvnQueueFinish) {
#ifdef TRACY_ENABLE
    HT_WAIT(tz, "nvnQueueFinish");
    HT_ZONE_TEXTF(tz, "lr %#llx", (unsigned long long)c->x[30]);
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_queue_finish(&wait_host);
#else
    held_flush();
    const int away = hos_vcore_away();
    const int64_t t0 = hos_now_ns();
    rx_nvn_finish();
    wait_note(2, t0);
    if (away) hos_vcore_back();
#endif
}
NV(nvnQueueSetDebugLabel) {}

/* ---- command buffers ---- */
static nvn_cmd *cmd_object(Ctx *c) {
    void *p = PN(0, sizeof(nvn_cmd));
    if (!p || (uintptr_t)p % _Alignof(nvn_cmd)) die("invalid command buffer");
    return (nvn_cmd *)p;
}
#define OP_RESERVE 24

/* Recording copies and command buffer segments come from power-of-two free lists and go back to them. Through the
   process heap (~13k copies a frame, segments freed at Finalize and made again), the frees decommitted pages that the
   next allocations faulted in again: NtFreeVirtualMemory ~0.6% of the recording thread (ModuleSystemWorker1), more in
   page faults. A class keeps at most POOL_KEEP bytes; the rest goes back to the heap. NVN_NO_POOL=1: the heap. */
#define POOL_MIN 6       /* 64 bytes */
#define POOL_MAX 26      /* 64 MiB: bigger blocks use the heap */
#define POOL_KEEP (64ull << 20)
static int pool_off(void) {
    static int cached = -1;
    int off = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (off < 0) __atomic_store_n(&cached, off = env_on("NVN_NO_POOL"), __ATOMIC_RELAXED);
    return off;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(POOL_MIN == 6 && POOL_MAX == 26 && POOL_KEEP == (64ull << 20), "hos-nvn recording pool");
static unsigned pool_class(size_t n) { return hos_nvn_pool_class(n); }
static void pool_put(void *b, unsigned cls) {
    if (b && !hos_nvn_pool_put(b, cls)) free(b);
}
#else
static SRWLOCK pool_lock = SRWLOCK_INIT;
static void *pool_head[POOL_MAX + 1];
static uint64_t pool_bytes[POOL_MAX + 1];
static unsigned pool_class(size_t n) {
    unsigned c = POOL_MIN;
    while (c <= POOL_MAX && ((size_t)1 << c) < n) c++;
    return c;
}
/* a block of at least n bytes; *cls its class (POOL_MAX + 1: from the heap, n bytes) */
static void *pool_get(size_t n, unsigned *cls, const char *what) {   /* (never NULL: hos_xmalloc) */
    const unsigned c = pool_off() ? POOL_MAX + 1 : pool_class(n);
    *cls = c;
    if (c > POOL_MAX) return hos_xmalloc(n, what);
    AcquireSRWLockExclusive(&pool_lock);
    void *b = pool_head[c];
    if (b) {
        pool_head[c] = *(void **)b;
        pool_bytes[c] -= (uint64_t)1 << c;
    }
    ReleaseSRWLockExclusive(&pool_lock);
    return b ? b : hos_xmalloc((size_t)1 << c, what);
}
static void pool_put(void *b, unsigned cls) {
    if (!b) return;
    if (cls > POOL_MAX) {
        free(b);
        return;
    }
    AcquireSRWLockExclusive(&pool_lock);
    const int keep = pool_bytes[cls] + ((uint64_t)1 << cls) <= POOL_KEEP;
    if (keep) {
        *(void **)b = pool_head[cls];
        pool_head[cls] = b;
        pool_bytes[cls] += (uint64_t)1 << cls;
    }
    ReleaseSRWLockExclusive(&pool_lock);
    if (!keep) free(b);
}
#endif

/* (longshot) A command buffer's recording buffer lives in host memory, and its pointers in this table, not in the
   object (guest memory). The object holds its slot's number; a slot names the object it belongs to, so a slot number
   that is not the object's own is not used: the object gets a new slot, as an object never initialized does. Slots are
   in chunks that are never freed, so a lookup needs no lock (a command buffer records on one thread at a time). */
typedef struct { uint64_t owner; uint8_t *seg, *cur, *end; uint64_t *progs; uint32_t nprogs, cap_progs; SRWLOCK plock; } cmd_rec;   /* (progs, plock: rec_prog) */
#define PSEEN 64   /* (rec_prog's filter: PSEEN words before progs, in its allocation; none while nothing is listed) */
#define CMD_CHUNK_BITS 10
#define CMD_CHUNKS 4096u                     /* (4M command buffers at once) */
static cmd_rec *cmd_chunks[CMD_CHUNKS];
static SRWLOCK cmd_lock = SRWLOCK_INIT;
static uint32_t cmd_next = 1;   /* (slot 0: none) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(CMD_CHUNK_BITS == 10 && CMD_CHUNKS == 4096 && offsetof(cmd_rec, owner) == 0 &&
               offsetof(cmd_rec, seg) == 8 && offsetof(cmd_rec, cur) == 16 && offsetof(cmd_rec, end) == 24 &&
               offsetof(cmd_rec, progs) == 32 && offsetof(cmd_rec, nprogs) == 40 &&
               offsetof(cmd_rec, cap_progs) == 44 && offsetof(cmd_rec, plock) == 48, "hos-nvn command slot");
static uint32_t cmd_available;
static const nvn_cmd_slots cmd_slots = {cmd_chunks, sizeof(cmd_rec)};
#else
static uint32_t *cmd_free;
static size_t ncmd_free, cap_cmd_free;
#endif
/* The C path also uses raw slot numbers while scanning pending programs. */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static cmd_rec *cmd_slot(uint32_t s) {
    if (!s || (s >> CMD_CHUNK_BITS) >= CMD_CHUNKS) return NULL;
    cmd_rec *k = __atomic_load_n(&cmd_chunks[s >> CMD_CHUNK_BITS], __ATOMIC_ACQUIRE);
    return k ? &k[s & ((1u << CMD_CHUNK_BITS) - 1)] : NULL;
}
#endif
static cmd_rec *cmd_adopt(nvn_cmd *o) {
    const uint64_t me = h2g(o);
    AcquireSRWLockExclusive(&cmd_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint32_t s = 0;
    cmd_rec *r = hos_nvn_cmd_claim(&cmd_slots, &cmd_next, &cmd_available, me, hos_xcalloc, &s);
    if (!r) die("too many command buffers");
#else
    const uint32_t s = ncmd_free ? cmd_free[--ncmd_free] : cmd_next++;
    if ((s >> CMD_CHUNK_BITS) >= CMD_CHUNKS) die("too many command buffers");
    if (!cmd_chunks[s >> CMD_CHUNK_BITS]) {
        cmd_rec *k = (cmd_rec *)hos_xcalloc((size_t)1 << CMD_CHUNK_BITS, sizeof *k, "native NVN: command buffer table");
        __atomic_store_n(&cmd_chunks[s >> CMD_CHUNK_BITS], k, __ATOMIC_RELEASE);
    }
    cmd_rec *r = cmd_slot(s);
    __atomic_store_n(&r->owner, me, __ATOMIC_RELEASE);
#endif
    ReleaseSRWLockExclusive(&cmd_lock);
    o->slot = s;
    return r;
}
static void *cmd_recover(nvn_cmd *o) {
    static volatile LONG told;
    if (o->slot && InterlockedIncrement(&told) <= 4)
        hos_log("nvn: command buffer %#llx names slot %u, which is not its own: a new one", (unsigned long long)h2g(o), o->slot);
    return cmd_adopt(o);
}
static cmd_rec *cmd_lookup(nvn_cmd *o, void *(*recover)(nvn_cmd *)) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_cmd_lookup(&cmd_slots, o, h2g(o), recover);
#else
    cmd_rec *r = cmd_slot(o->slot);
    if (r && __atomic_load_n(&r->owner, __ATOMIC_ACQUIRE) == h2g(o)) return r;
    return recover ? recover(o) : NULL;
#endif
}
static cmd_rec *cmd_host(nvn_cmd *o) { return cmd_lookup(o, cmd_recover); }
static volatile LONG64 seg_bytes, seg_count;   /* (the command buffers' segments, for the recordings' log line) */
static void unpublish_progs(void *slot);
static void rec_progs_let_go(cmd_rec *r);
static void cmd_release(nvn_cmd *o) {   /* the object's slot and recording buffer back */
    const uint32_t slot = o->slot;
    cmd_rec *r = cmd_lookup(o, NULL);
    if (!r) {
        o->slot = 0;
        return;
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_cmd_retired retired = hos_nvn_cmd_retire(r, r->seg && pool_off(), unpublish_progs);
    if (retired.programs) free(retired.programs);
    if (retired.discard) free(retired.discard);
    const size_t capacity = retired.capacity;
#else
    rec_progs_let_go(r);
    if (r->progs) free(r->progs - PSEEN);
    const size_t capacity = r->seg ? (size_t)(r->end - r->seg) : 0;
#endif
    if (capacity) {
        InterlockedAdd64(&seg_bytes, -(LONG64)capacity);
        InterlockedDecrement64(&seg_count);
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
        pool_put(r->seg, pool_off() ? POOL_MAX + 1 : pool_class(capacity));
#endif
    }
    AcquireSRWLockExclusive(&cmd_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_cmd_recycle(r, slot, &cmd_available);
#else
    __atomic_store_n(&r->owner, 0, __ATOMIC_RELEASE);
    memset((uint8_t *)r + offsetof(cmd_rec, seg), 0, offsetof(cmd_rec, plock) - offsetof(cmd_rec, seg));
    if (ncmd_free == cap_cmd_free) {
        cap_cmd_free = cap_cmd_free ? cap_cmd_free * 2 : 256;
        cmd_free = (uint32_t *)hos_xrealloc(cmd_free, cap_cmd_free * sizeof *cmd_free, "native NVN: command buffer table");
    }
    cmd_free[ncmd_free++] = slot;
#endif
    ReleaseSRWLockExclusive(&cmd_lock);
    o->slot = 0;
}
NV(nvnCommandBufferInitialize) {
    nvn_cmd *o = cmd_object(c);
    cmd_release(o);   /* (initialized again without Finalize: its recording buffer back) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_cmd_initialize(o);
#else
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('C', 'M', 'D', 'B');
    o->inline_cur = ~0ull;
    o->inline_end = 0;
#endif
    cmd_adopt(o);
    RET(1);
}
NV(nvnCommandBufferFinalize) {
    nvn_cmd *o = cmd_object(c);
    cmd_release(o);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_cmd_finalize(o);
#else
    o->magic = 0;
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnCommandBufferSetMemoryCallback) { hos_nvn_cmd_callback(cmd_object(c), U64(1), 0); }
NV(nvnCommandBufferSetMemoryCallbackData) { hos_nvn_cmd_callback(cmd_object(c), U64(1), 1); }
NV(nvnCommandBufferGetMemoryCallback) { RET(hos_nvn_cmd_get_callback(cmd_object(c))); }
NV(nvnCommandBufferGetMemoryCallbackData) { RET(hos_nvn_cmd_get_data(cmd_object(c))); }
#else
NV(nvnCommandBufferSetMemoryCallback) { cmd_object(c)->cb = U64(1); }
NV(nvnCommandBufferSetMemoryCallbackData) { cmd_object(c)->cb_data = U64(1); }
NV(nvnCommandBufferGetMemoryCallback) { RET(cmd_object(c)->cb); }
NV(nvnCommandBufferGetMemoryCallbackData) { RET(cmd_object(c)->cb_data); }
#endif
NV(nvnCommandBufferSetCommandMemoryCallbackEnabled) {}
NV(nvnCommandBufferSetControlMemoryCallbackEnabled) {}
NV(nvnCommandBufferSetDebugLabel) {}

#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void put_hdr(uint8_t *p, uint32_t op, uint32_t size) { nvn_op_hdr h = {op, size}; memcpy(p, &h, sizeof h); }
#endif
static __attribute__((noinline, cold)) void cmd_grow_rec(void *slot, size_t need) {
    cmd_rec *o = slot;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(OP_RESERVE == 24, "hos-nvn recording reserve");
    const nvn_segment_growth growth = hos_nvn_segment_grow(o, need, pool_off(), hos_xmalloc);
    if (!growth.capacity) die("recording segment too large");
    if (growth.discard) free(growth.discard);
    const size_t old = growth.previous;
    const size_t cap = growth.capacity;
#else
    const size_t used = o->seg ? (size_t)(o->cur - o->seg) : 0;
    const size_t old = o->seg ? (size_t)(o->end - o->seg) : 0;
    if (need > PTRDIFF_MAX - OP_RESERVE || used > PTRDIFF_MAX - OP_RESERVE - need) die("recording segment too large");
    size_t cap = old ? old : 64 << 10;
    while (used + need + OP_RESERVE > cap) cap *= 2;
    if (cap > PTRDIFF_MAX) die("recording segment too large");
    unsigned cls;
    uint8_t *b = (uint8_t *)pool_get(cap, &cls, "native NVN: recording buffer");
    if (o->seg) {
        memcpy(b, o->seg, used);
        pool_put(o->seg, pool_off() ? POOL_MAX + 1 : pool_class(old));
    }
    o->seg = b, o->cur = b + used, o->end = b + cap;
#endif
    if (!old) InterlockedIncrement64(&seg_count);
    InterlockedAdd64(&seg_bytes, (LONG64)cap - (LONG64)old);
}
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static __attribute__((noinline)) void cmd_reserve_rec(cmd_rec *o, size_t need) {
    if (o->seg && need <= PTRDIFF_MAX && need + OP_RESERVE <= (size_t)(o->end - o->cur)) return;
    cmd_grow_rec(o, need);
}
#endif
/* Reserve an already aligned byte count. A null command leaves accounting
   to the caller. Each writer fills its header before publishing. */
static uint8_t *cmd_space_rec(cmd_rec *r, size_t size, nvn_cmd *o) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_cmd_space(r, size, o, cmd_grow_rec);
#else
    cmd_reserve_rec(r, size);
    uint8_t *p = r->cur;
    r->cur += size;
    if (o) {
        o->cmd_used += size;
        o->hw_used += size;
        o->last_rec = size;
    }
    return p;
#endif
}
static uint8_t *cmd_alloc(nvn_cmd *o, size_t size) {
    if (size > SIZE_MAX - 7) die("record too large");
    size = (size + 7) & ~(size_t)7;
    return cmd_space_rec(cmd_host(o), size, o);
}
/* the game sums GetCommandMemoryUsed over recordings to size its resource heaps: report the real encoding's size where
   it is known (Maxwell methods of a real recording, from the reference) instead of our record's */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void hw_fix(nvn_cmd *o, uint64_t bytes) { o->hw_used += bytes; o->hw_used -= o->last_rec; o->last_rec = bytes; }
#endif

NV(nvnCommandBufferAddCommandMemory) {
    nvn_cmd *o = cmd_object(c);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_cmd_memory(o, U64(3));
#else
    o->game_size = U64(3);
    o->cmd_used = o->hw_used = 0;
#endif
}

/* Recordings: a handle is a host copy of the finished recording. Games reuse command memory for later recordings while
   still calling earlier handles, so the copy lives until the control memory it was made in is added again (the console
   driver's handle is a descriptor in that control memory). (The reference also drops copies whose control memory was
   reused for other data or unmapped, by a mark written there; not done here yet: long sessions can keep more copies.) */
/* live copies by the 64 KiB block of their control memory position: AddControlMemory releases a range's copies without
   looking at the others (a scan of every copy at each call was ~4% of TOTK's frame threads: ~22000 live copies). By
   4 KiB page a 2 MiB range walked ~500 buckets under the exclusive lock the recording threads also take
   (totk-pc-recomp dc69797: 1.4.3 field walk 72-77 -> 78-80 fps with 64 KiB blocks). HOS_NVN_REC_SHIFT=12 (system/host-settings:nvn_rec_shift): by page. */
typedef struct rec_node { uint64_t ctl; uint8_t *copy; struct rec_node *next; int marked, embedded; } rec_node;
#define REC_BUCKETS 65536u
#define SWEEP_EVERY 1024u
static rec_node **rec_buckets;
static size_t ncopies;
static size_t npins;   /* (tex_copy: the texture copies, logged with the recordings) */
static unsigned rec_shift = 16;   /* (set when the buckets are made) */
static unsigned rec_bucket(uint64_t ctl) { return (unsigned)(((ctl >> rec_shift) * 0x9E3779B97F4A7C15ull) >> 48) & (REC_BUCKETS - 1); }
static SRWLOCK copy_lock = SRWLOCK_INIT;
static volatile LONG64 copy_bytes;
#define COPY_MAGIC 0x59504f43444d43ull   /* "CMDCOPY" */
/* (cls: its pool class; queued: the latest submission that replays it itself, which the replay must pass, 0 before its first;
   held (HOS_NVN_HOLD), HELD_MARK | the number of the flush that pushes it; from a submission's resolve to its mark, its token
   (SUBMIT_MARK | n): submit_handle, submitted) */
typedef struct { uint64_t magic, bytes; uint32_t cls, nprogs; uint64_t queued; } copy_prefix;   /* (nprogs: flatten's) */
/* (HOS_NVN_PROG_KEEP) the serials of the programs a copy binds, nprogs of them, after its records (flatten) */
static const uint64_t *copy_progs(const copy_prefix *p) { return (const uint64_t *)((const uint8_t *)p + p->bytes); }
/* released copies wait until the replay passed every submit made before their release (the replay runs behind) */
typedef struct { copy_prefix *p; uint64_t after; int own; } dead_copy;   /* (own: a copy submit_handle made, no game handle) */
static dead_copy *dead;
static size_t ndead, cap_dead;
/* (longshot) HOS_NVN_PROG_KEEP: the program serials the live recordings bind. A program the game releases (nvnProgramSetShaders,
   nvnProgramFinalize) while a recording binds it has its code kept by the renderer, read at the release (nvn_program_bound,
   MkwVkHost's): that recording, replayed after the release, draws with the program's code as it was, not with what the game
   has written in that memory since. A recording's serials: listed on its command buffer while it records (rec_prog; recording_lists
   looks there), counted when they become its copy's at its end (recording_copy; after its records, flatten), let go with
   the copy once the replay passed it (free_dead_copies; counted down after copy_lock, copy_unlock_let_go). Counted by serial
   exactly (prog_tab), so no other serial's recordings keep a program's code. Each slot of serial % PROG_SLOTS also holds the
   highest serial a recording bound in it (prog_seen): a released serial at or below it may have been bound once, all its
   recordings let go since, and still be bound in a queue's state, which the renderer knows (nvn_program_bound 1); a serial above
   it never was. Serials (every NVN object's) are made in order, so two share a slot only 65536 serials apart; a shared slot only
   answers 1 for a serial no recording bound, whose code the next present lets go unless a queue's state binds it.
   HOS_NVN_PROG_KEEP=0 (or HOS_NVN_PROG_COPY=0): none counted, no code kept, as before */
#define PROG_SLOTS 65536u
static uint64_t prog_seen[PROG_SLOTS];
static int64_t prog_moved;   /* (inline_recording's moves of counted serials into a list: nvn_program_bound looks again) */
/* the live recordings' count of each serial they bind: open addressing (serial 0: empty), at most half full, an entry out once
   its count is down (the entries after it moved back: no tombstones). prog_lock: a leaf, nothing is taken under it */
typedef struct { uint64_t serial; int32_t n; } prog_ref;
static prog_ref *prog_tab;
static size_t prog_cap, prog_used;
static SRWLOCK prog_lock = SRWLOCK_INIT;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(sizeof(prog_ref) == 16 && offsetof(prog_ref, n) == 8, "hos-nvn program count");
static prog_ref *prog_at(uint64_t s) {
    if (!prog_cap) return NULL;
    size_t i = hos_nvn_prog_find(prog_tab, prog_cap, s);
    return i == prog_cap ? NULL : &prog_tab[i];
}
static void prog_grow_locked(void) {
    if (prog_cap > PTRDIFF_MAX / sizeof(prog_ref) / 2) die("too many program counts");
    const size_t cap = prog_cap ? prog_cap * 2 : 1024;
    prog_ref *table = (prog_ref *)hos_xrealloc(NULL, cap * sizeof *table, "native NVN: programs' counts");
    memset(table, 0, cap * sizeof *table);
    if (prog_cap) hos_nvn_prog_rehash(prog_tab, prog_cap, table);
    free(prog_tab);
    prog_tab = table;
    prog_cap = cap;
}
#else
static size_t prog_home(uint64_t s) { return (size_t)((s * 0x9E3779B97F4A7C15ull) >> 32) & (prog_cap - 1); }
static prog_ref *prog_at(uint64_t s) {   /* (prog_lock held) */
    if (prog_cap)
        for (size_t i = prog_home(s);; i = (i + 1) & (prog_cap - 1)) {
            if (prog_tab[i].serial == s) return &prog_tab[i];
            if (!prog_tab[i].serial) break;
        }
    return NULL;
}
static void prog_add_locked(uint64_t s, int32_t d) {
    prog_ref *e = prog_at(s);
    if (!e) {
        if (d <= 0) return;
        if ((prog_used + 1) * 2 > prog_cap) {
            prog_ref *old = prog_tab;
            const size_t had = prog_cap;
            prog_cap = had ? had * 2 : 1024;
            prog_tab = (prog_ref *)hos_xrealloc(NULL, prog_cap * sizeof *prog_tab, "native NVN: programs' counts");
            memset(prog_tab, 0, prog_cap * sizeof *prog_tab);
            for (size_t j = 0; j < had; j++) {
                if (!old[j].serial) continue;
                size_t i = prog_home(old[j].serial);
                while (prog_tab[i].serial) i = (i + 1) & (prog_cap - 1);
                prog_tab[i] = old[j];
            }
            free(old);
        }
        size_t i = prog_home(s);
        while (prog_tab[i].serial) i = (i + 1) & (prog_cap - 1);
        prog_tab[i].serial = s, prog_tab[i].n = 0, prog_used++;
        e = &prog_tab[i];
    }
    if ((e->n += d) > 0) return;
    size_t i = (size_t)(e - prog_tab), j = i;
    for (;;) {
        j = (j + 1) & (prog_cap - 1);
        if (!prog_tab[j].serial) break;
        const size_t h = prog_home(prog_tab[j].serial);
        if (i <= j ? (i < h && h <= j) : (i < h || h <= j)) continue;   /* (j's home is past the gap: it stays) */
        prog_tab[i] = prog_tab[j], i = j;
    }
    prog_tab[i].serial = 0, prog_tab[i].n = 0, prog_used--;
}
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static int recording_lists_locked(void *slot, uint64_t serial) {
    cmd_rec *r = (cmd_rec *)slot;
    AcquireSRWLockShared(&r->plock);
    /* Growth or reset can invalidate the first count. In-place appends publish
       one more immutable word without taking plock. */
    const uint32_t count = __atomic_load_n(&r->nprogs, __ATOMIC_ACQUIRE);
    const int found = count && hos_nvn_prog_listed(r->progs, count, serial);
    ReleaseSRWLockShared(&r->plock);
    return found;
}
#endif
/* (a recording still being made that lists the serial: its command buffer's list, read under the slot's plock, the slots under
   cmd_lock, so none is reset meanwhile. The binds take no lock another thread takes: a list is counted at its recording's
   end, and a release or a present looks here) */
static int recording_lists(uint64_t serial) {
    AcquireSRWLockShared(&cmd_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int found = hos_nvn_cmd_pending(cmd_chunks, sizeof(cmd_rec), cmd_next, serial, recording_lists_locked);
#else
    int found = 0;
    for (uint32_t s = 1; s < cmd_next && !found; s++) {
        cmd_rec *r = cmd_slot(s);
        if (!r) continue;
        AcquireSRWLockShared(&r->plock);
        for (uint32_t i = 0; i < r->nprogs && !found; i++) found = r->progs[i] == serial;
        ReleaseSRWLockShared(&r->plock);
    }
#endif
    ReleaseSRWLockShared(&cmd_lock);
    return found;
}
/* recording_copy counts its list before emptying it. Read the lists first, without nesting locks. */
static int program_live(uint64_t serial) {
    if (recording_lists(serial)) return 1;
    AcquireSRWLockShared(&prog_lock);
    const prog_ref *e = prog_at(serial);
    const int live = e && e->n > 0;
    ReleaseSRWLockShared(&prog_lock);
    return live;
}
int nvn_program_bound(uint64_t serial) {   /* (MkwVkHost's: 2 a live recording binds it, 1 a recording may have bound it once, 0 none did) */
    const int64_t *moves = &prog_moved;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_program_bound(serial, moves, prog_seen, program_live);
#else
    if (!serial) return 0;
    /* A called recording can move from a counted copy to a list between the probes.
       After eight unstable misses keep the code for one more present. */
    for (int tries = 1;; tries++) {
        const int64_t moved = __atomic_load_n(moves, __ATOMIC_ACQUIRE);
        if (program_live(serial)) return 2;
        if (__atomic_load_n(moves, __ATOMIC_ACQUIRE) == moved) break;
        if (tries == 8) return 2;
    }
    return __atomic_load_n(&prog_seen[serial % PROG_SLOTS], __ATOMIC_ACQUIRE) >= serial;
#endif
}
static void progs_count(const uint64_t *s, size_t n, int32_t d) {
    if (!n) return;
    AcquireSRWLockExclusive(&prog_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    for (;;) {
        size_t done = hos_nvn_prog_adjust(prog_tab, prog_cap, &prog_used, s, n, d);
        if (done == n) break;
        if (done > n) die("too many recordings bound to one program");
        s += done;
        n -= done;
        prog_grow_locked();
    }
#else
    for (size_t i = 0; i < n; i++)
        if (s[i]) prog_add_locked(s[i], d);
#endif
    ReleaseSRWLockExclusive(&prog_lock);
}
/* (a bind recorded: its serial listed on the recording, once but for the filter's collisions. The filter: the serials in the
   list, one per word, cleared with it, as an empty word says nothing is listed; PSEEN words before the list, in its
   allocation, made at the first bind listed: with HOS_NVN_PROG_KEEP=0 a slot has neither. plock: recording_lists reads
   the list; only this thread writes it, so no other thread's lock is taken here. Counted at the recording's end: counted at each bind, 12 of a
   recording's 14 binds took prog_lock exclusively on the recording threads, 0.84 ms at p99 in the Market) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void publish_progs(void *slot, uint64_t *grown, uint32_t cap) {
    cmd_rec *r = (cmd_rec *)slot;
    uint64_t *old = r->progs;
    AcquireSRWLockExclusive(&r->plock);
    r->progs = grown;
    r->cap_progs = cap;
    __atomic_store_n(&r->nprogs, r->nprogs + 1, __ATOMIC_RELEASE);
    ReleaseSRWLockExclusive(&r->plock);
    if (old) free(old - PSEEN);
}
#else
static uint64_t *append_prog(void *slot, uint64_t serial) {
    cmd_rec *r = (cmd_rec *)slot;
    uint64_t *grown = NULL, *old = NULL;
    uint32_t cap = r->cap_progs;
    if (r->nprogs == cap) {   /* (made outside plock: recording_lists waits for no allocation) */
        if (cap > UINT32_MAX / 2) die("too many programs in one recording");
        cap = cap ? cap * 2 : 16;
        grown = (uint64_t *)hos_xrealloc(NULL, (PSEEN + cap) * sizeof *grown, "native NVN: recordings' programs") + PSEEN;
        if (r->progs) memcpy(grown - PSEEN, r->progs - PSEEN, (PSEEN + r->nprogs) * sizeof *grown);
        else memset(grown - PSEEN, 0, PSEEN * sizeof *grown);
    }
    AcquireSRWLockExclusive(&r->plock);
    if (grown) old = r->progs, r->progs = grown, r->cap_progs = cap;
    r->progs[r->nprogs] = serial;
    __atomic_store_n(&r->nprogs, r->nprogs + 1, __ATOMIC_RELEASE);
    ReleaseSRWLockExclusive(&r->plock);
    if (old) free(old - PSEEN);
    return r->progs - PSEEN;
}
#endif
static void rec_prog(cmd_rec *r, uint64_t serial) {
    uint64_t *seen = &prog_seen[serial % PROG_SLOTS];
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(PSEEN == 64, "hos-nvn program filter");
    if (!hos_nvn_prog_record(r, serial, seen, hos_xrealloc, publish_progs))
        die("too many programs in one recording");
#else
    const uint64_t *filter = r->progs ? r->progs - PSEEN : NULL;
    const unsigned h = (unsigned)((serial * 0x9E3779B97F4A7C15ull) >> 58);
    if (filter && filter[h] == serial) return;
    append_prog(r, serial)[h] = serial;
    uint64_t had = __atomic_load_n(seen, __ATOMIC_RELAXED);
    while (had < serial && !__atomic_compare_exchange_n(seen, &had, serial, 1, __ATOMIC_RELEASE, __ATOMIC_RELAXED)) {}
#endif
}
static void unpublish_progs(void *slot) {
    cmd_rec *r = slot;
    AcquireSRWLockExclusive(&r->plock);
    __atomic_store_n(&r->nprogs, 0, __ATOMIC_RELEASE);
    ReleaseSRWLockExclusive(&r->plock);
}
/* A finished recording already moved its counts to its copy. A restarted
   or released recording has no counts to transfer. Only the writer uses
   the filter. Readers of the list itself still synchronize on plock. */
static void rec_progs_let_go(cmd_rec *r) {
    if (!r->nprogs) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_prog_clear(r);
#else
    memset(r->progs - PSEEN, 0, PSEEN * sizeof *r->progs);
#endif
    unpublish_progs(r);
}
/* (longshot) The live handles, a host set (open addressing, copy_lock held): a handle the game passes back is a host
   address, so it is used only when it is in the set, never on what the memory at that address holds. */
static uint64_t *live_handles;
static size_t live_cap, nlive;
/* (longshot) The set as check_handle reads it without copy_lock (live_handle_seen): the table and its size, published together
   at each growth. A table is never freed, since a reader may still be in an older one; growth doubles it, so the old ones take
   at most as much again. The slots are written with atomic stores, so a reader sees each slot whole */
typedef struct { uint64_t *slots; size_t cap; } live_table;
static live_table *live_pub;
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static size_t live_at(uint64_t h, size_t cap) { return (size_t)((h * 0x9E3779B97F4A7C15ull) >> 24) & (cap - 1); }
#endif
static __attribute__((cold, noinline)) void live_handle_grow(void) {   /* copy_lock held exclusively */
    if (live_cap > PTRDIFF_MAX / sizeof(uint64_t) / 2) die("too many recording handles");
    const size_t cap = live_cap ? live_cap * 2 : 65536;
    uint64_t *t = (uint64_t *)hos_xcalloc(cap, sizeof *t, "native NVN: recording handle set");
    live_table *pub = (live_table *)hos_xmalloc(sizeof *pub, "native NVN: recording handle set");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (live_cap) hos_nvn_handles_rehash(live_handles, live_cap, t);
#else
    for (size_t i = 0; i < live_cap; i++) {
        if (!live_handles[i]) continue;
        size_t k = live_at(live_handles[i], cap);
        while (t[k]) k = (k + 1) & (cap - 1);
        t[k] = live_handles[i];
    }
#endif
    live_handles = t, live_cap = cap;   /* (the old table stays: live_pub) */
    pub->slots = t, pub->cap = cap;
    __atomic_store_n(&live_pub, pub, __ATOMIC_RELEASE);
}
static void live_handle_add(uint64_t h) {   /* (copy_lock held exclusively) */
    if (!h) return;
    if (nlive >= live_cap / 2) live_handle_grow();
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_handles_add(live_handles, live_cap, h)) nlive++;
#else
    size_t k = live_at(h, live_cap);
    while (live_handles[k] && live_handles[k] != h) k = (k + 1) & (live_cap - 1);
    if (!live_handles[k]) __atomic_store_n(&live_handles[k], h, __ATOMIC_RELEASE), nlive++;
#endif
}
static nvn_publication publish_recording(rec_node *n) {   /* copy_lock held exclusively */
    static uint64_t made;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (nlive >= live_cap / 2) live_handle_grow();
    const nvn_publication step = hos_nvn_publish_command(rec_buckets, rec_shift, n, live_handles, live_cap, made);
    nlive += step.inserted;
#else
    const unsigned b = rec_bucket(n->ctl);
    n->next = rec_buckets[b];
    rec_buckets[b] = n;
    const size_t before = nlive;
    live_handle_add((uint64_t)(uintptr_t)n->copy);
    const uint64_t next = made + 1;
    const nvn_publication step = {next, nlive != before, next % SWEEP_EVERY == 0, next % 50000 == 0};
#endif
    made = step.number;
    ncopies++;
    return step;
}
/* Whether h is in the set, without copy_lock: a hit is a handle EndRecording added (the game got it from that call, so its
   store is seen), a miss is not final. A removal running beside the probe can move an entry back past it (live_handle_remove's
   backward shift), so check_handle asks a miss again under the lock. The probe ends at an empty slot or after the whole table */
static inline int live_handle_seen(uint64_t h) {
    const live_table *t = __atomic_load_n(&live_pub, __ATOMIC_ACQUIRE);
    if (!h || !t) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_handles_has(t->slots, t->cap, h);
#else
    for (size_t k = live_at(h, t->cap), n = 0; n < t->cap; k = (k + 1) & (t->cap - 1), n++) {
        const uint64_t v = __atomic_load_n(&t->slots[k], __ATOMIC_ACQUIRE);
        if (v == h) return 1;
        if (!v) return 0;
    }
    return 0;
#endif
}
static int live_handle_has(uint64_t h) {   /* (copy_lock held) */
    if (!h || !live_cap) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_handles_has(live_handles, live_cap, h);
#else
    for (size_t k = live_at(h, live_cap); live_handles[k]; k = (k + 1) & (live_cap - 1))
        if (live_handles[k] == h) return 1;
    return 0;
#endif
}
static void live_handle_remove(uint64_t h) {   /* (copy_lock held exclusively; backward shift, no tombstones) */
    if (!h || !live_cap) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_handles_remove(live_handles, live_cap, h)) nlive--;
#else
    size_t k = live_at(h, live_cap);
    while (live_handles[k] && live_handles[k] != h) k = (k + 1) & (live_cap - 1);
    if (!live_handles[k]) return;
    __atomic_store_n(&live_handles[k], 0, __ATOMIC_RELEASE), nlive--;
    for (size_t j = (k + 1) & (live_cap - 1); live_handles[j]; j = (j + 1) & (live_cap - 1)) {
        const size_t want = live_at(live_handles[j], live_cap);
        /* (move it into the hole when its probe run starts at or before the hole: into the hole first, then out of its slot, so a
           reader without the lock sees it twice for a moment rather than not at all where it stops) */
        if (((j - want) & (live_cap - 1)) >= ((j - k) & (live_cap - 1))) {
            __atomic_store_n(&live_handles[k], live_handles[j], __ATOMIC_RELEASE);
            __atomic_store_n(&live_handles[j], 0, __ATOMIC_RELEASE);
            k = j;
        }
    }
#endif
}
/* (longshot) The least `after` of the dead copies (UINT64_MAX: none): every AddControlMemory went through all of them under the
   exclusive lock, though none could go before the replay passed that one */
static uint64_t dead_first = UINT64_MAX;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static uint64_t dead_first_owned = UINT64_MAX;   /* submission-only walks cannot release original handles */
#endif
/* (HOS_NVN_PROG_KEEP: the serials of the copies free_dead_copies let go, listed under copy_lock and counted down once its
   caller let the lock go, copy_unlock_let_go: counted down under it, the free path held copy_lock 16 us more a walk, every
   EndRecording waiting behind it. Late, a count only stays up longer: a program released meanwhile keeps its code, as while
   the copy lived. One list, not a thread's: an exiting thread leaves none behind, and a caller that let the lock go without
   counting leaves its serials to the next) */
static uint64_t *let_go;
static size_t nlet_go, cap_let_go;
static void unlock_and_count_down(const uint64_t *s, size_t n) {
    ReleaseSRWLockExclusive(&copy_lock);
    if (n) progs_count(s, n, -1);
}
static void copy_unlock_let_go(void) {   /* (copy_lock held: let go, then the let-go copies' serials counted down) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!nlet_go) {
        unlock_and_count_down(NULL, 0);
        return;
    }
    uint64_t *discard = hos_nvn_drain_retired(&let_go, &nlet_go, &cap_let_go, unlock_and_count_down);
    if (discard) free(discard);
#else
    uint64_t few[256], *s = few;
    const size_t n = nlet_go;
    if (n > 256) s = let_go, let_go = NULL, cap_let_go = 0;   /* (the list itself, taken) */
    else if (n) memcpy(few, let_go, n * sizeof *few);
    nlet_go = 0;
    unlock_and_count_down(s, n);
    if (s != few) free(s);
#endif
}
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void retire_copy(copy_prefix *p) {
    const size_t k = p->nprogs;
    InterlockedAdd64(&copy_bytes, -(LONG64)(p->bytes + k * 8));
    if (k) {   /* counted down after copy_lock by copy_unlock_let_go */
        if (nlet_go > PTRDIFF_MAX / sizeof *let_go / 2 - k) die("too many retired program serials");
        if (nlet_go + k > cap_let_go) {
            cap_let_go = (nlet_go + k) * 2 > 256 ? (nlet_go + k) * 2 : 256;
            let_go = (uint64_t *)hos_xrealloc(let_go, cap_let_go * sizeof *let_go, "native NVN: let-go copies' serials");
        }
        memcpy(let_go + nlet_go, copy_progs(p), k * sizeof *let_go);
        nlet_go += k;
    }
    pool_put(p, p->cls);
}
#endif
static void free_dead_copies(int own_only) {   /* (copy_lock held; own_only: submit_handle's copies alone) */
    const uint64_t done = rx_nvn_replayed();
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (own_only && done < dead_first_owned) return;
#endif
    if (done < dead_first) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(sizeof(dead_copy) == 24 && offsetof(dead_copy, after) == 8 && offsetof(dead_copy, own) == 16,
                   "hos-nvn dead copy");
    nvn_retirement retired = {let_go, nlet_go, cap_let_go, 0, hos_xrealloc};
    const size_t pending = hos_nvn_retire(dead, ndead, done, own_only, &held_gen, held_flush_after,
                                          &dead_first, &dead_first_owned, &retired);
    if (pending == SIZE_MAX) die("too many retired program serials");
    if (pending == ndead) return;
    let_go = retired.serials;
    nlet_go = retired.len;
    cap_let_go = retired.capacity;
    InterlockedAdd64(&copy_bytes, -(LONG64)retired.bytes);
    const size_t discard = hos_nvn_recycle_copies(dead + pending, ndead - pending);
    for (size_t i = 0; i < discard; ++i) free(dead[--ndead].p);
    ndead = pending;
#else
    uint64_t first = UINT64_MAX;
    for (size_t i = 0; i < ndead;) {
        /* (a game's recording waits for its own mark too: its last submission may be pushed after the release read after, a held
           one flushed later or one between its resolve and its push; not known yet, it is looked at again at the next walk: it
           may settle without the replay moving) */
        const uint64_t mark = dead[i].own ? 0 : mark_position(__atomic_load_n(&dead[i].p->queued, __ATOMIC_ACQUIRE));
        const uint64_t at = mark > dead[i].after ? mark : dead[i].after;
        if (at <= done && (dead[i].own || !own_only)) {
            retire_copy(dead[i].p);
            dead[i] = dead[--ndead];
        } else {
            const uint64_t again = at == ~0ull ? done : at;
            if (again < first) first = again;
            i++;
        }
    }
    dead_first = first;
#endif
}
static void *dead_grow(size_t *capacity) {   /* copy_lock held, C oracle */
    if (cap_dead > PTRDIFF_MAX / sizeof *dead / 2) die("too many retired recordings");
    cap_dead = cap_dead ? cap_dead * 2 : 1024;
    dead = (dead_copy *)hos_xrealloc(dead, cap_dead * sizeof *dead, "native NVN: recording copies let go");
    *capacity = cap_dead;
    return dead;
}
static void dead_reserve(size_t count) {   /* copy_lock held, at most 64 new entries per submission */
    if (count > cap_dead - ndead) dead_grow(&cap_dead);
}
static void dead_copy_add(copy_prefix *p, uint64_t after, int own) {   /* (copy_lock held) */
    dead_reserve(1);
    dead[ndead].p = p;
    dead[ndead].after = after;
    dead[ndead].own = own;
    ndead++;
    if (after < dead_first) dead_first = after;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (own && after < dead_first_owned) dead_first_owned = after;
#endif
}
/* Under copy_lock. An embedded node lives in its copy until replay permits retirement. */
static void queue_recording_release(rec_node **link, uint64_t after) {
    rec_node *n = *link;
    copy_prefix *p = (copy_prefix *)n->copy - 1;
    dead_copy_add(p, after, 0);
    *link = n->next;
    if (!n->embedded) free(n);
    ncopies--;
}
static void unlink_recording(rec_node **link, uint64_t after) {
    uint8_t *copy = (*link)->copy;
    copy_prefix *p = (copy_prefix *)copy - 1;
    __atomic_store_n(&p->magic, 0, __ATOMIC_RELEASE);
    live_handle_remove((uint64_t)(uintptr_t)copy);
    queue_recording_release(link, after);
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_releases release_batch(uint64_t after) {
    /* copy_lock keeps dead private through any reallocations until finish_releases. */
    return (nvn_releases){dead, ndead, cap_dead, after, hos_xrealloc, ncopies, dead_first, dead_first_owned};
}
static size_t finish_releases(const nvn_releases *out, rec_node *removed) {
    if (out->len == SIZE_MAX) { die("too many retired recordings"); return 0; }
    const size_t count = out->len - ndead;
    if (!count) return 0;
    dead = out->entries;
    cap_dead = out->capacity;
    ndead = out->len;
    ncopies = out->originals;
    dead_first = out->first;
    dead_first_owned = out->first_owned;
    while (removed) {
        rec_node *next = removed->next;
        free(removed);
        removed = next;
    }
    return count;
}
#endif
static void release_copies(uint64_t lo, uint64_t hi) {
    if (hi <= lo || !__atomic_load_n(&rec_buckets, __ATOMIC_ACQUIRE)) return;
    const uint64_t after = rx_nvn_pushed() + held_count();   /* (held submits name them too) */
    AcquireSRWLockExclusive(&copy_lock);
    free_dead_copies(0);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A one-page miss needs neither a Rust call nor a table walk. */
    if (ncopies && ((lo >> rec_shift) != ((hi - 1) >> rec_shift) || rec_buckets[rec_bucket(lo)])) {
        nvn_releases out = release_batch(after);
        rec_node *removed = hos_nvn_release_range(rec_buckets, rec_shift, lo, hi, live_handles, live_cap, &nlive, &out);
        finish_releases(&out, removed);
    }
#else
    /* With no live nodes, only the retirement pass above is needed. A large
       range visits each bucket at most once after it exceeds the table size. */
    const uint64_t pages = ((hi - 1) >> rec_shift) - (lo >> rec_shift) + 1;
    const uint64_t steps = pages > REC_BUCKETS ? REC_BUCKETS : pages;
    for (uint64_t k = 0; k < steps && ncopies; k++) {
        const unsigned b = pages > REC_BUCKETS ? (unsigned)k : rec_bucket(((lo >> rec_shift) + k) << rec_shift);
        for (rec_node **pn = &rec_buckets[b]; *pn;) {
            rec_node *n = *pn;
            if (n->ctl < lo || n->ctl >= hi) {
                pn = &n->next;
                continue;
            }
            unlink_recording(pn, after);
        }
    }
#endif
    copy_unlock_let_go();
}
/* Copies whose control memory the game reused for other data: the console driver's handle is a descriptor written in
   the 64 bytes of control memory a recording takes; a mark written there in its place (the copy's address, and a magic)
   that the game has overwritten means it reused that memory, and the handle is dead on the console too. Copies whose
   control memory was never added again (MKW frees and reallocates its control memory) were kept for good otherwise:
   ~40 per 1000 recordings, ~100,000 after 20 minutes. Swept every 25,000 recordings. HOS_NVN_NO_SWEEP=1: not. */
#define COPY_MARK 0x4b52414d59504f43ull   /* "COPYMARK" */
/* (longshot) A slice of the buckets at a time: SWEEP_SLICE of them every SWEEP_EVERY recordings, every bucket once in
   REC_BUCKETS / SWEEP_SLICE * SWEEP_EVERY (~25,000) recordings, as the whole sweep every 25,000 was. That one read every live
   copy's mark (~68,000 in the Market, scattered in guest memory) with copy_lock held exclusively, and every thread recording
   or calling a recording waited behind it */
#define SWEEP_SLICE 2688u   /* (65536 / 2688 * 1024: every bucket once in ~25,000 recordings) */
static size_t sweep_overwritten_copies(void) {   /* (copy_lock held) */
    static int off = -1;
    if (off < 0) off = env_on("HOS_NVN_NO_SWEEP");
    if (off || !rec_buckets) return 0;
    free_dead_copies(0);
    const uint64_t after = rx_nvn_pushed() + held_count();
    size_t swept = 0;
    static unsigned next_slice;   /* (the next slice's first bucket) */
    const unsigned from = next_slice;
    next_slice = (next_slice + SWEEP_SLICE) % REC_BUCKETS;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(REC_BUCKETS == 65536 && SWEEP_SLICE == 2688 && COPY_MARK == 0x4b52414d59504f43ull,
                   "hos-nvn recording sweep");
    if (ncopies) {
        nvn_releases out = release_batch(after);
        rec_node *removed = hos_nvn_sweep(rec_buckets, from, A64_MEM, HOS_SPACE_END, live_handles, live_cap, &nlive, &out);
        swept = finish_releases(&out, removed);
    }
#else
    for (unsigned s = 0; s < SWEEP_SLICE; s++) {
        const unsigned b = (from + s) % REC_BUCKETS;
        for (rec_node **pn = &rec_buckets[b]; *pn;) {
            rec_node *n = *pn;
            uint64_t mark[2];
            if (!n->marked) {
                pn = &n->next;
                continue;
            }
            void *at = hos_guest_range(n->ctl, sizeof mark);
            if (!at) {
                pn = &n->next;
                continue;
            }
            memcpy(mark, at, sizeof mark);
            if (mark[0] == COPY_MARK && mark[1] == (uint64_t)(uintptr_t)n->copy) {
                pn = &n->next;
                continue;
            }
            unlink_recording(pn, after);
            swept++;
        }
    }
#endif
    static int logged;
    if (!swept || logged == 12) return 0;
    logged++;
    return swept;
}
NV(nvnCommandBufferAddControlMemory) {
    nvn_cmd *o = cmd_object(c);
    release_copies(U64(1), U64(1) + U64(2));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_cmd_control(o, U64(1), U64(2));
#else
    o->ctl = U64(1);
    o->ctl_size = U64(2);
    o->ctl_used = 0;
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnCommandBufferGetControlMemorySize) { RET(hos_nvn_cmd_control_size(cmd_object(c))); }
NV(nvnCommandBufferGetControlMemoryUsed) { RET(hos_nvn_cmd_control_used(cmd_object(c))); }
NV(nvnCommandBufferGetControlMemoryFree) { RET(hos_nvn_cmd_control_free(cmd_object(c))); }
NV(nvnCommandBufferGetCommandMemorySize) { RET(hos_nvn_cmd_memory_size(cmd_object(c))); }
NV(nvnCommandBufferGetCommandMemoryUsed) { RET(hos_nvn_cmd_memory_used(cmd_object(c))); }
NV(nvnCommandBufferGetCommandMemoryFree) { RET(hos_nvn_cmd_memory_free(cmd_object(c))); }
#else
NV(nvnCommandBufferGetControlMemorySize) { RET(cmd_object(c)->ctl_size); }
NV(nvnCommandBufferGetControlMemoryUsed) { const nvn_cmd *o = cmd_object(c); RET(o->ctl_used < o->ctl_size ? o->ctl_used : o->ctl_size); }
NV(nvnCommandBufferGetControlMemoryFree) { const nvn_cmd *o = cmd_object(c); RET(o->ctl_size - (o->ctl_used < o->ctl_size ? o->ctl_used : o->ctl_size)); }
NV(nvnCommandBufferGetCommandMemorySize) { RET(cmd_object(c)->game_size); }
NV(nvnCommandBufferGetCommandMemoryUsed) { const nvn_cmd *o = cmd_object(c); RET(o->hw_used < o->game_size ? o->hw_used : o->game_size); }
NV(nvnCommandBufferGetCommandMemoryFree) { const nvn_cmd *o = cmd_object(c); RET(o->game_size - (o->hw_used < o->game_size ? o->hw_used : o->game_size)); }
#endif

static void cmd_boundary(nvn_cmd *o, cmd_rec *r, uint32_t op) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (op == NOP_BEGIN) hos_nvn_cmd_begin(r, o, cmd_grow_rec, unpublish_progs);
    else hos_nvn_cmd_end(r, o, cmd_grow_rec);
#else
    if (op == NOP_BEGIN) {
        r->cur = r->seg;
        rec_progs_let_go(r);   /* (a recording begun again before its end: its binds' serials) */
        o->rec_start = o->cmd_used;
    }
    put_hdr(cmd_alloc(o, 8), op, 8);
    o->hw_used -= 8;   /* BEGIN / END have no hardware equivalent */
    if (op == NOP_BEGIN) o->hw_start = o->hw_used;
    else o->recording = 0;
#endif
}
NV(nvnCommandBufferBeginRecording) {
    nvn_cmd *o = cmd_object(c);
    if (o->recording) hos_log("nvn: BeginRecording while recording");
    o->recording = 1;
    cmd_boundary(o, cmd_host(o), NOP_BEGIN);
}
/* the recording, BEGIN to END, is contiguous in the command buffer's segment: one copy of it, and after it the serials of the
   programs it binds (HOS_NVN_PROG_KEEP; counted by the caller) */
static uint8_t *flatten(const uint8_t *p, size_t n, const uint64_t *progs, size_t nprogs) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(sizeof(copy_prefix) == 32 && offsetof(copy_prefix, queued) == 24 &&
                   offsetof(copy_prefix, nprogs) == 20 && COPY_MAGIC == 0x59504f43444d43ull, "hos-nvn copy prefix");
    uint8_t *out = hos_nvn_copy_recording(p, n, progs, nprogs, pool_off(), hos_xmalloc);
    if (!out) die("invalid recording size");
#else
    if ((n & 7) || nprogs > UINT32_MAX || n > PTRDIFF_MAX - sizeof(copy_prefix) - nprogs * 8)
        die("invalid recording size");
    unsigned cls;
    uint8_t *out = (uint8_t *)pool_get(sizeof(copy_prefix) + n + nprogs * 8, &cls, "native NVN: recording copy");
    memcpy(out + sizeof(copy_prefix), p, n);
    copy_prefix *pre = (copy_prefix *)out;
    pre->nprogs = (uint32_t)nprogs;
    if (nprogs) memcpy(out + sizeof(copy_prefix) + n, progs, nprogs * 8);   /* (copy_progs; n: whole records, 8-byte aligned) */
    pre->cls = cls;
    pre->magic = COPY_MAGIC;
    pre->bytes = sizeof(copy_prefix) + n;
    pre->queued = 0;
#endif
    InterlockedAdd64(&copy_bytes, (LONG64)(sizeof(copy_prefix) + n + nprogs * 8));
    return out + sizeof(copy_prefix);
}
/* Tie the copy to the descriptor's position in control memory before publication. */
static rec_node *recording_node(nvn_cmd *o, uint8_t *copy) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(sizeof(rec_node) == 32 && _Alignof(rec_node) == 8 && offsetof(rec_node, copy) == 8 &&
                   offsetof(rec_node, next) == 16 && offsetof(rec_node, marked) == 24 &&
                   offsetof(rec_node, embedded) == 28, "hos-nvn recording node");
    rec_node *n = hos_nvn_record_node(o, copy, hos_xmalloc);
    if (!n) die("recording node allocation failed");
#else
    const uint64_t at = o->ctl + (o->ctl_used < o->ctl_size ? o->ctl_used : 0);
    o->ctl_used += 64;
    rec_node *n = (rec_node *)hos_xmalloc(sizeof *n, "native NVN: recording node");
    n->ctl = o->ctl ? at : ~0ull;
    n->copy = copy;
    n->marked = o->ctl && o->ctl_used <= o->ctl_size;
    n->embedded = 0;
#endif
    if (n->marked) {
        const uint64_t mark[2] = {COPY_MARK, (uint64_t)(uintptr_t)copy};
        memcpy(gw(n->ctl, sizeof mark), mark, sizeof mark);
    }
    return n;
}
static rec_node *finish_recording(nvn_cmd *o, cmd_rec *r) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    static const nvn_end_host host = {cmd_grow_rec, hos_xmalloc, progs_count, unpublish_progs, hos_guest_range};
    const nvn_finished done = hos_nvn_end_recording(r, o, pool_off(), &host, (volatile int64_t *)&copy_bytes);
    if (!done.copy) die("invalid recording size");
    if (!done.node) die("recording node allocation failed");
    rec_node *n = done.node;
    if (n->marked == HOS_NVN_MARK_RANGE)
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)n->ctl, 16ull);
#else
    cmd_boundary(o, r, NOP_END);
    progs_count(r->progs, r->nprogs, 1);   /* the list or the count has each serial throughout */
    uint8_t *copy = flatten(r->seg, (size_t)(r->cur - r->seg), r->progs, r->nprogs);
    rec_progs_let_go(r);
    rec_node *n = recording_node(o, copy);
#endif
    return n;
}
/* (the watches below) the guest's call chain, by frame pointers: "lr < caller < ..." */
static void guest_chain(Ctx *c, char *b, size_t cap) {
    uint64_t lr = c->x[30], fp = c->x[29];
    int n = snprintf(b, cap, "%llx", (unsigned long long)lr);
    for (int k = 1; k < 12 && fp && fp < 0x8000000000ull && !(fp & 7) && n < (int)cap; k++)
        n += snprintf(b + n, cap - n, " < %llx", (unsigned long long)G64(fp + 8)), fp = G64(fp);
}
/* (HOS_NVN_WATCH_DRAW: watch_draw below) */
static SRWLOCK watch_draw_lock = SRWLOCK_INIT;
static void *watch_draw_cmd;
static uint64_t watch_handles[16];
static unsigned nwatch_handles;
/* Multiple recorders can finish at once. Claim the matching command once,
   then publish the initialized, immutable prefix before anyone can read it. */
static __attribute__((noinline, cold)) void watch_recording(void *cmd, uint64_t h) {
    AcquireSRWLockExclusive(&watch_draw_lock);
    const unsigned n = __atomic_load_n(&nwatch_handles, __ATOMIC_RELAXED);
    const int claimed = n < 16 && __atomic_compare_exchange_n(&watch_draw_cmd, &cmd, NULL, 0,
                                                              __ATOMIC_RELAXED, __ATOMIC_RELAXED);
    if (claimed) {
        watch_handles[n] = h;
        __atomic_store_n(&nwatch_handles, n + 1, __ATOMIC_RELEASE);
    }
    ReleaseSRWLockExclusive(&watch_draw_lock);
    if (claimed) hos_log("nvn: watched draw's recording is %llx", (unsigned long long)h);
}
static __attribute__((noinline, cold)) void watch_handle_called(Ctx *c, uint64_t h, const char *how, unsigned n) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const unsigned lines = hos_nvn_watch_calls(watch_handles, n, h);
    for (unsigned i = 0; i < lines; ++i) {
#else
    static volatile LONG logged;
    for (unsigned i = 0; i < n; i++) {
        if (watch_handles[i] != h || InterlockedIncrement(&logged) > 60) continue;
#endif
        char b[400];
        guest_chain(c, b, sizeof b);
        hos_log("nvn: watched recording %llx %s at %.3f s from %s", (unsigned long long)h, how, hos_now_ns() * 1e-9, b);
    }
}
NV(nvnCommandBufferEndRecording) {
#ifdef TRACY_ENABLE
    HT_ZONE(tz, "nvnCommandBufferEndRecording");   /* (the recorded commands' copy) */
    HT_ZONE_TEXTF(tz, "lr %#llx", (unsigned long long)c->x[30]);
#endif
    nvn_cmd *o = cmd_object(c);
    cmd_rec *r = cmd_host(o);
    rec_node *n = finish_recording(o, r);
    uint8_t *copy = n->copy;
    AcquireSRWLockExclusive(&copy_lock);
    if (!rec_buckets) {
        /* Process lifetime. Only release_copies' early check reads the pointer
           outside copy_lock. Bucket contents still require the lock. */
        static rec_node *buckets[REC_BUCKETS];
        const int shift = HOS_SETTING_START(nvn_rec_shift, 0);   /* (system/host-settings, HOS_NVN_REC_SHIFT's; 0 Auto: 16) */
        if (shift >= 12 && shift <= 24) rec_shift = (unsigned)shift;
        __atomic_store_n(&rec_buckets, buckets, __ATOMIC_RELEASE);
    }
    const nvn_publication step = publish_recording(n);
    const uint64_t recording = step.number;
    const size_t swept = step.sweep ? sweep_overwritten_copies() : 0;
    const int report = step.report;
    const size_t live_copies = (report || swept) ? ncopies : 0;
    copy_unlock_let_go();   /* (and the sweep's let-go copies counted down) */
    if (report || swept) {
        /* stderr can block for hundreds of milliseconds. Other recorders and guests pinned to
           this thread's virtual core must be able to run while the line is being written. */
        const int away = hos_vcore_away();
        if (swept)
            hos_log_at(HOS_LOG_DEBUG, "nvn: %zu copies of recordings whose control memory was reused let go (%zu live)", swept, live_copies);
        if (report)
            hos_log("nvn: %llu recordings made, %zu live copies (%.1f MB), %zu texture copies; %lld command buffers' segments "
                    "(%.1f MB)", (unsigned long long)recording, live_copies, __atomic_load_n(&copy_bytes, __ATOMIC_RELAXED) / 1048576.0,
                    __atomic_load_n(&npins, __ATOMIC_RELAXED), (long long)__atomic_load_n(&seg_count, __ATOMIC_RELAXED),
                    __atomic_load_n(&seg_bytes, __ATOMIC_RELAXED) / 1048576.0);
        if (away) hos_vcore_back();
    }
    if (__atomic_load_n(&watch_draw_cmd, __ATOMIC_RELAXED) == o && __atomic_load_n(&nwatch_handles, __ATOMIC_RELAXED) < 16)
        watch_recording(o, (uint64_t)(uintptr_t)copy);
    RET((uint64_t)(uintptr_t)copy);
}
NV(nvnCommandBufferIsRecording) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(hos_nvn_cmd_is_recording(cmd_object(c)));
#else
    RET(cmd_object(c)->recording != 0);
#endif
}
/* (longshot) Without copy_lock first: every CallCommands handle took it shared, and while a recording thread held it or waited
   for it (EndRecording, AddControlMemory) the callers slept on it, about 5% of the time of the job workers on the frame's path in
   the Market (RTX 3090, 7900X, Linux: the SRW lock is a pthread rwlock). A miss is asked again under the lock, as before. A hit
   beside a removal of the same handle (the game calling a recording whose control memory it is adding again) reads the copy's
   magic, which the removal cleared first; the copy itself is freed only once the replay passes the submits made before it */
static int live_handle_retry(uint64_t h) {
    AcquireSRWLockShared(&copy_lock);
    const int live = live_handle_has(h);
    ReleaseSRWLockShared(&copy_lock);
    return live;
}
static void check_handle(uint64_t h) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const live_table *t = __atomic_load_n(&live_pub, __ATOMIC_ACQUIRE);
    if (!hos_nvn_check_handle(t ? t->slots : NULL, t ? t->cap : 0, h, live_handle_retry))
#else
    const int live = live_handle_seen(h) || live_handle_retry(h);
    if (!live || __atomic_load_n(&((const copy_prefix *)(uintptr_t)h - 1)->magic, __ATOMIC_ACQUIRE) != COPY_MAGIC)
#endif
        die("command handle %#llx is not a live recording", (unsigned long long)h);
}
/* a called recording is copied into the caller at the call (it is complete now; the game may retire it before the
   caller is submitted) */
static cmd_rec *inline_recording(nvn_cmd *o, uint64_t h, cmd_rec *r) {
    check_handle(h);
    const copy_prefix *pre = (const copy_prefix *)(uintptr_t)h - 1;
    const size_t total = (size_t)pre->bytes - sizeof *pre;   /* BEGIN, the records, END: the records in one copy */
    if (total <= 16) return r;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    _Static_assert(PROG_SLOTS == 65536 && sizeof(nvn_op_hdr) == 8, "hos-nvn program tail");
    static const hos_nvn_inline_host host = {prog_seen, &prog_moved, hos_xrealloc, publish_progs, cmd_grow_rec};
    /* Reuse the slot, never the segment pointer. Growth may replace it. */
    if (!r) r = cmd_host(o);
    const int copied = hos_nvn_inline_copy(o, r, pre, &host);
    if (copied < 0) die("invalid size of called recording");
    if (!copied) die("too many programs in one recording");
#else
    const size_t n = total - 16;
    const uint8_t *src = (const uint8_t *)(uintptr_t)h + 8;
    const uint32_t programs = pre->nprogs;
    r = cmd_host(o);
    cmd_reserve_rec(r, n);
    memcpy(r->cur, src, n);
    for (uint32_t i = 0; i < programs; i++) rec_prog(r, copy_progs(pre)[i]);
    if (programs) __atomic_fetch_add(&prog_moved, 1, __ATOMIC_SEQ_CST);   /* (after they are listed: nvn_program_bound) */
    size_t hw = n;   /* (longshot) a program bind's record carries the program: charged as its pointer record, as at the bind */
    for (size_t at = 0; at + 8 <= n;) {
        nvn_op_hdr hd;
        memcpy(&hd, r->cur + at, sizeof hd);
        if (hd.size < 8) break;
        if (hd.op == NOP_BIND_PROGRAM) hw -= hd.size - (8 + sizeof(nvn_p_bind_program));
        at += hd.size;
    }
    r->cur += n;
    o->cmd_used += n;
    o->hw_used += hw;
    o->last_rec = 0;
#endif
    return r;
}
/* Guest events, texture/view addresses and bind handles need not be aligned. */
static uint64_t guest_array_word(const void *array, int i) {
    uint64_t value = 0;
    if (array) memcpy(&value, (const uint8_t *)array + i * sizeof value, sizeof value);
    return value;
}
/* Both calls inline at record time. Check the array once, but read each
   handle in order: recording can update guest memory shared with the array. */
static void inline_commands(Ctx *c, const char *how) {
    const int count = I(1);
    const uint8_t *handles = PN(2, 8ull * (uint32_t)count);
    if (count > 0 && !handles) die("null command handle array");
    nvn_cmd *o = NULL;
    cmd_rec *r = NULL;
    for (int i = 0; i < count; ++i) {
        uint64_t h;
        memcpy(&h, handles + 8ull * i, sizeof h);
        const unsigned n = __atomic_load_n(&nwatch_handles, __ATOMIC_ACQUIRE);
        if (n) watch_handle_called(c, h, how, n);
        if (!o) o = cmd_object(c);
        r = inline_recording(o, h, r);
    }
}
NV(nvnCommandBufferCallCommands) { inline_commands(c, "called"); }
NV(nvnCommandBufferCopyCommands) { inline_commands(c, "copied"); }

/* records: payload after the header, zeroed */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void *rec(nvn_cmd *o, uint32_t op, size_t payload) {
    const uint32_t sz = (uint32_t)((8 + payload + 7) & ~(size_t)7);
    uint8_t *p = cmd_alloc(o, sz);
    put_hdr(p, op, sz);
    memset(p + 8, 0, sz - 8);
    return p + 8;
}
#define REC(o, OP, T) ((T *)rec((o), (OP), sizeof(T)))
#define RECN(o, OP, T, ARR, N) ((T *)rec((o), (OP), offsetof(T, ARR) + sizeof(((T *)0)->ARR[0]) * (size_t)(N)))
#endif

NV(nvnCommandBufferSignalEvent) {
    const void *e = PN(1, sizeof(nvn_event));
    if (!e) die("SignalEvent at guest address 0");
    {   /* (the GPU's signals as recorded, 40 then every 5000) */
        static volatile LONG n;
        const LONG k = InterlockedIncrement(&n);
        if (k <= 40 || k % 5000 == 0)
            hos_log("nvn: CommandBufferSignalEvent #%ld: event %#llx mode %u value %u (lr %#llx)", (long)k,
                    (unsigned long long)guest_array_word(e, 1), U32(2), U32(5), (unsigned long long)c->x[30]);
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_event(cmd_host(o), o, NOP_SIGNAL_EVENT, e, c->x, cmd_grow_rec);
#else
    nvn_p_signal *s = REC(cmd_object(c), NOP_SIGNAL_EVENT, nvn_p_signal);
    s->gpu = guest_array_word(e, 1);
    s->mode = U32(2);
    s->value = U32(5);
#endif
}
/* recorded: the Vulkan back end replays the game's queues on one, and a command buffer that waits for another queue's
   event goes on once that queue's work has signalled it (vk_replay.cpp, submit_job). MK World's worker queue and its
   presentation queue pass stages back and forth this way several times a frame. (Logged, 40 calls then every 5000) */
NV(nvnCommandBufferWaitEvent) {
    static volatile LONG n;
    const LONG k = InterlockedIncrement(&n);
    const void *e = PN(1, sizeof(nvn_event));
    if (k <= 40 || k % 5000 == 0) {
        uint32_t now = 0;
        if (e) nvn_gpu_read(guest_array_word(e, 1), &now, 4);
        hos_log("nvn: CommandBufferWaitEvent #%ld: event %#llx mode %u value %u (now %u) (lr %#llx)", (long)k,
                (unsigned long long)guest_array_word(e, 1), U32(2), U32(3), now, (unsigned long long)c->x[30]);
    }
    if (!e) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_event(cmd_host(o), o, NOP_WAIT_EVENT, e, c->x, cmd_grow_rec);
#else
    nvn_p_wait_event *w = REC(cmd_object(c), NOP_WAIT_EVENT, nvn_p_wait_event);
    w->gpu = guest_array_word(e, 1), w->mode = U32(2), w->value = U32(3);
#endif
}
NV(nvnCommandBufferWaitSync) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    int32_t k;
    if (!hos_nvn_wait_sync_log(&k)) return;
#else
    static volatile LONG n;
    const LONG k = InterlockedIncrement(&n);
    if (k > 40 && k % 5000 != 0) return;
#endif
    hos_log("nvn: CommandBufferWaitSync #%ld (lr %#llx)", (long)k, (unsigned long long)c->x[30]);
}
/* (longshot) nvnCommandBufferPushComputeConstants(cmdbuf, int ?, offset, size, const void* data): compute push
   constants, which NVN2 compute programs read from their driver bank (c0) after the workgroup counts. The game pushes a
   colour matrix (0x40 bytes) for the shader that turns its movie's NV12 planes into RGBA. Copied at record time, as
   UpdateUniformBuffer; the replay keeps them in the compute state (vk_bank.cpp serves them). */
NV(nvnCommandBufferPushComputeConstants) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!P(4)) return;   /* Even an ignored push checks the first byte. */
    const hos_nvn_payload payload = hos_nvn_push_payload(c->x);
    if (!payload.bytes) return;
    nvn_cmd *o = cmd_object(c);
    if (!hos_nvn_record_payload(cmd_host(o), o, &payload, U64(4), hos_guest_range, cmd_grow_rec))
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)U64(4),
            (unsigned long long)payload.bytes);
#else
    const uint64_t off = U64(2), n = U32(3);
    if (!P(4) || !n || n > 0x400 || off > 0x400) return;
    nvn_cmd *o = cmd_object(c);
    const uint32_t sz = (uint32_t)(8 + sizeof(nvn_p_push_const) + n);
    uint8_t *p = cmd_alloc(o, sz);
    put_hdr(p, NOP_PUSH_CONST, (sz + 7) & ~7u);
    nvn_p_push_const u = {(uint32_t)off, (uint32_t)n};
    memcpy(p + 8, &u, sizeof u);
    memcpy(p + 8 + sizeof u, PN(4, n), n);
#endif
}
/* (longshot) nvnQueueWaitSync(queue, sync): the queue's later work waits on the GPU for the sync's fence. Every
   NVN queue replays in one stream in submit order, so a fence submitted before this already came first; a sync not
   fenced yet (a wait on a fence another queue submits later) cannot be honored that way and is logged. */
NV(nvnQueueWaitSync) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_sync *s = c->x[1] ? sync_object(c, 1) : NULL;
    if (s && hos_nvn_queue_wait_warning(s->fenced))
#else
    const nvn_sync *s = (const nvn_sync *)P(1);
    static volatile LONG n;
    if (s && !s->fenced && InterlockedIncrement(&n) <= 8)
#endif
        hos_log("nvn: QueueWaitSync on a sync not fenced yet (%p, lr %#llx): not waited for", (void *)s,
                (unsigned long long)c->x[30]);
}
NV(nvnCommandBufferResetCounter) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_transfer(cmd_host(o), o, NOP_RESET_COUNTER, c->x, cmd_grow_rec);
#else
    REC(cmd_object(c), NOP_RESET_COUNTER, nvn_p_counter)->type = U32(1);
#endif
}
/* HOS_COND_RECORD (a test, default 0: conditions read at replay). 1: words seen holding 1 read at record, 2: every condition, 3 and 4:
   and reports written at record. All of them gave a wrong picture here: most conditions read reports earlier in the same stream
   and gate single lights, so an early read leaves the scene white or throws white blobs over it. */
#define COND_FLAGS 4096
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static uint64_t cond_flags[COND_FLAGS];
#endif
static int cond_on_cpu_timeline(void) {
    static int on = -1;
    int mode = __atomic_load_n(&on, __ATOMIC_RELAXED);
    if (mode < 0) {
        const char *s = getenv("HOS_COND_RECORD");
        mode = s ? atoi(s) : 0;
        __atomic_store_n(&on, mode, __ATOMIC_RELAXED);
    }
    return mode;
}
NV(nvnCommandBufferReportCounter) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint8_t *p = cmd_alloc(cmd_object(c), 8 + sizeof(nvn_p_counter));
#else
    nvn_p_counter *r = REC(cmd_object(c), NOP_REPORT_COUNTER, nvn_p_counter);
    r->type = U32(1);
#endif
    {   /* (which counters the game reads: the first report of each type, with its caller) */
        static volatile LONG seen[64];
        if (U32(1) < 64 && !InterlockedExchange(&seen[U32(1)], 1))
            hos_log("nvn: the game reports counter type %u (lr %#llx)", U32(1), (unsigned long long)c->x[30]);
    }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_counter(p, NOP_REPORT_COUNTER, c->x, cond_on_cpu_timeline(), nvn_gpu_write);
#else
    r->addr = U64(2);
    if (cond_on_cpu_timeline() && cond_on_cpu_timeline() != 2 && __atomic_load_n(&cond_flags[(r->addr >> 4) & (COND_FLAGS - 1)], __ATOMIC_RELAXED) == r->addr) {
        const uint64_t zero = 0;   /* (a clear flag: reset now; the replay leaves this word alone) */
        nvn_gpu_write(r->addr, &zero, 8);
        r->type |= NVN_COUNTER_WRITTEN;
    }
#endif
}
/* (longshot) nvnCommandBufferClearBuffer(cmdbuf, BufferAddress dst, size_t size, uint32_t value): the game's gameplay
   clears small GPU buffers (counters, 8 bytes) with it */
NV(nvnCommandBufferClearBuffer) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_transfer(cmd_host(o), o, NOP_CLEAR_BUF, c->x, cmd_grow_rec);
#else
    nvn_p_clear_buf *r = REC(cmd_object(c), NOP_CLEAR_BUF, nvn_p_clear_buf);
    r->dst = U64(1), r->size = U64(2), r->value = U32(3), r->pad = 0;
#endif
}
NV(nvnCommandBufferCopyBufferToBuffer) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_transfer(cmd_host(o), o, NOP_COPY_B2B, c->x, cmd_grow_rec);
#else
    nvn_p_copy_bb *r = REC(cmd_object(c), NOP_COPY_B2B, nvn_p_copy_bb);
    r->src = U64(1), r->dst = U64(2), r->size = U64(3);
#endif
}
/* the data is copied at record time (the caller may change it afterwards); written in GPU order at replay */
NV(nvnCommandBufferUpdateUniformBuffer) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const hos_nvn_payload payload = hos_nvn_update_payload(c->x);
    if (payload.bytes == -1) die("UpdateUniformBuffer of %#llx bytes", (unsigned long long)U64(4));
    if (payload.bytes == -2) die("UpdateUniformBuffer at guest address 0");
    nvn_cmd *o = cmd_object(c);
    if (!hos_nvn_record_payload(cmd_host(o), o, &payload, U64(5), hos_guest_range, cmd_grow_rec))
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)U64(5),
            (unsigned long long)payload.bytes);
#else
    const uint64_t n = U64(4);
    /* (longshot) NVN's limit is 64 KiB an update; a larger size is not recorded (its record size is 32-bit) */
    if (n > 0x10000) die("UpdateUniformBuffer of %#llx bytes", (unsigned long long)n);
    if (n && !U64(5)) die("UpdateUniformBuffer at guest address 0");
    nvn_cmd *o = cmd_object(c);
    const uint32_t sz = (uint32_t)(8 + sizeof(nvn_p_update_ub) + n);
    uint8_t *p = cmd_alloc(o, sz);
    put_hdr(p, NOP_UPDATE_UB, (sz + 7) & ~7u);
    nvn_p_update_ub u = {U64(1) + U64(3), n};
    memcpy(p + 8, &u, sizeof u);
    if (n) memcpy(p + 8 + sizeof u, PN(5, n), n);
#endif
}

#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void set_view(nvn_view *dst, uint8_t *has, uint64_t v) {
    *has = v != 0;
    if (v) memcpy(dst, gw(v, sizeof *dst), sizeof *dst);
}
#endif
static inline void tex_copy(const nvn_tex **dst, uint64_t t);
/* HOS_NVN_WATCH_RT=<guest hex> (debugging): who sets that render target, as guest call chains (each new one once),
   with the texture's description and view */
static void watch_rt(Ctx *c, const void *ct, const void *cv, int n) {
    static SRWLOCK lock = SRWLOCK_INIT;
    static uint64_t cached = ~0ull;
    uint64_t want = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (want == ~0ull) {
        const char *s = getenv("HOS_NVN_WATCH_RT");
        want = s ? strtoull(s, NULL, 16) : 0;
        __atomic_store_n(&cached, want, __ATOMIC_RELAXED);
    }
    if (!want || !ct) return;
    for (int i = 0; i < n; i++) {
        /* Leave errors to the recorder, after reservation. Both the array and
           an object it names may be byte-aligned copies in guest memory. */
        const uint64_t texture = guest_array_word(ct, i);
        if (!texture) continue;
        nvn_tex t;
        const void *src = hos_guest_range(texture, sizeof t);
        if (!src) return;
        memcpy(&t, src, sizeof t);
        if (nvn_gpu_guest(t.gpu) != want) continue;
        nvn_view v = {0};
        const uint64_t view = guest_array_word(cv, i);
        if (view) {
            src = hos_guest_range(view, sizeof v);
            if (!src) return;
            memcpy(&v, src, sizeof v);
        }
        char b[400];
        guest_chain(c, b, sizeof b);
        static uint64_t seen[64];
        static int nseen;
        uint64_t key = 0;
        for (const char *q = b; *q; q++) key = key * 0x100000001B3ull ^ (uint8_t)*q;
        AcquireSRWLockExclusive(&lock);
        int k = 0;
        while (k < nseen && seen[k] != key) ++k;
        const int known = k < nseen;
        if (!known && nseen < 64) seen[nseen++] = key;
        ReleaseSRWLockExclusive(&lock);
        if (known) return;
        hos_log("nvn: render target %llx (target %d format %#x %ux%ux%u levels %u; view format %d:%#x layers %d:%u+%u) "
                "set from %s", (unsigned long long)want, t.d.target, t.d.format, t.d.width, t.d.height, t.d.depth,
                t.d.levels, view ? v.set_format : -1, v.format, view ? v.set_layers : -1, v.min_layer, v.nlayers, b);
        return;
    }
}
/* Report texture command errors after all guest callbacks have returned. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void check_record_image(hos_nvn_range bad) {
    if (bad.size && !bad.address)
        die("bind of %d array elements at guest address 0", 1);
    else if (bad.size)
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)bad.address, (unsigned long long)bad.size);
    else if (bad.address)
        die("recording refers to an uninitialized texture object %#llx", (unsigned long long)bad.address);
}
#endif
NV(nvnCommandBufferSetRenderTargets) {
    nvn_cmd *o = cmd_object(c);
    int n = I(1);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int span = hos_nvn_target_span(n);
    if (span < 0) die("SetRenderTargets with %d targets", n);
    const void *ct = PN(2, (size_t)span), *cv = PN(3, (size_t)span);
    watch_rt(c, ct, cv, n);
    check_record_image(hos_nvn_record_targets(cmd_host(o), o, n, ct, cv, &c->x[4], &npins, hos_guest_range, cmd_grow_rec));
#else
    if (n < 0 || n > 8) die("SetRenderTargets with %d targets", n);
    const void *ct = PN(2, 8 * (size_t)n), *cv = PN(3, 8 * (size_t)n);
    watch_rt(c, ct, cv, n);
    nvn_p_set_rt *r = REC(o, NOP_SET_RT, nvn_p_set_rt);
    r->n = n;
    for (int i = 0; i < n; i++) {
        tex_copy(&r->color[i], guest_array_word(ct, i));
        set_view(&r->cview[i], &r->has_cview[i], guest_array_word(cv, i));
    }
    tex_copy(&r->depth, U64(4));
    set_view(&r->dview, &r->has_dview, U64(5));
#endif
}
/* Check the count first, then the whole array. A null guest address is valid only for an empty bind. */
static const void *bind_span(Ctx *c, int i, int n, size_t elem) {
    if (n && !c->x[i]) die("bind of %d array elements at guest address 0", n);
    return PN(i, elem * (uint64_t)n);
}
NV(nvnCommandBufferClearColor) {
    const void *color = bind_span(c, 2, 1, 16);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_color(cmd_host(o), o, NOP_CLEAR_COLOR, color, c->x, cmd_grow_rec);
#else
    nvn_p_clear_color *r = REC(cmd_object(c), NOP_CLEAR_COLOR, nvn_p_clear_color);
    r->index = I(1);
    memcpy(r->rgba, color, 16);
    r->mask = I(3);
#endif
}
NV(nvnCommandBufferClearDepthStencil) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_vector(cmd_host(o), o, NOP_CLEAR_DS, c->x, c->vreg, cmd_grow_rec);
#else
    nvn_p_clear_ds *r = REC(cmd_object(c), NOP_CLEAR_DS, nvn_p_clear_ds);
    r->depth = F(0);
    r->depth_mask = BOOL(1);
    r->stencil = I(2);
    r->stencil_mask = I(3);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void set_raster_array(Ctx *c, uint32_t op) {
    const int first = I(1), n = I(2);
    const hos_nvn_raster plan = hos_nvn_raster_array(op, first, n);
    if (plan.read < 0) die("SetViewports %d+%d", first, n);
    const void *src = (plan.emit || plan.read) ? bind_span(c, 3, plan.read, op == NOP_DEPTH_RANGE ? 8 : 16) : P(3);
    if (op == NOP_SCISSOR && plan.read > 1) {
        const int diff = hos_nvn_scissor_warning(src, plan.read);
        if (diff) hos_log("nvn: SetScissors: scissor %d differs (index 0 used)", (int)((uint32_t)first + (uint32_t)diff));
    }
    if (!plan.emit) return;
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_raster(cmd_host(o), o, src, op, first, n, cmd_grow_rec);
}
NV(nvnCommandBufferSetViewports) { set_raster_array(c, NOP_VIEWPORTS); }
NV(nvnCommandBufferSetScissors) { set_raster_array(c, NOP_SCISSOR); }
NV(nvnCommandBufferSetDepthRanges) { set_raster_array(c, NOP_DEPTH_RANGE); }
static void record_rectangle(Ctx *c, uint32_t op) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_rectangle(cmd_host(o), o, op, c->x, cmd_grow_rec);
}
NV(nvnCommandBufferSetViewport) { record_rectangle(c, NOP_VIEWPORTS); }
NV(nvnCommandBufferSetScissor) { record_rectangle(c, NOP_SCISSOR); }
#else
NV(nvnCommandBufferSetViewports) {
    const int first = I(1), n = I(2);
    if (first < 0 || first > 16 || n < 0 || n > 16 - first) die("SetViewports %d+%d", first, n);
    const void *v = bind_span(c, 3, n, 16);
    nvn_p_viewports *r = REC(cmd_object(c), NOP_VIEWPORTS, nvn_p_viewports);
    r->first = first, r->n = n;
    if (n) memcpy(r->v, v, 16 * (size_t)n);
}
NV(nvnCommandBufferSetViewport) {
    nvn_p_viewports *r = REC(cmd_object(c), NOP_VIEWPORTS, nvn_p_viewports);
    r->first = 0, r->n = 1;
    r->v[0][0] = (float)I(1), r->v[0][1] = (float)I(2), r->v[0][2] = (float)I(3), r->v[0][3] = (float)I(4);
}
NV(nvnCommandBufferSetScissor) {
    nvn_p_scissor *r = REC(cmd_object(c), NOP_SCISSOR, nvn_p_scissor);
    r->x = I(1), r->y = I(2), r->w = I(3), r->h = I(4);
}
/* one scissor and depth range are replayed (index 0); differing others are reported */
NV(nvnCommandBufferSetScissors) {
    const int first = I(1), n = I(2);
    const uint8_t *v = (n > 1 || (first == 0 && n > 0)) ? bind_span(c, 3, n, 16) : P(3);
    for (int i = 1; i < n; i++)
        if (memcmp(v + 16 * (size_t)i, v, 16)) {
            static int once;
            if (!__atomic_exchange_n(&once, 1, __ATOMIC_RELAXED))
                hos_log("nvn: SetScissors: scissor %d differs (index 0 used)", (int)((uint32_t)first + (uint32_t)i));
            break;
        }
    if (first == 0 && n > 0) {
        nvn_p_scissor *r = REC(cmd_object(c), NOP_SCISSOR, nvn_p_scissor);
        memcpy(r, v, sizeof *r);
    }
}
#endif
NV(nvnCommandBufferSetDepthRange) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_vector(cmd_host(o), o, NOP_DEPTH_RANGE, c->x, c->vreg, cmd_grow_rec);
#else
    nvn_p_depth_range *r = REC(cmd_object(c), NOP_DEPTH_RANGE, nvn_p_depth_range);
    r->n = F(0), r->f = F(1);
#endif
}
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
NV(nvnCommandBufferSetDepthRanges) {
    const int first = I(1), n = I(2);
    const void *v = (first == 0 && n > 0) ? bind_span(c, 3, 1, 8) : P(3);
    if (first == 0 && n > 0) {
        nvn_p_depth_range *r = REC(cmd_object(c), NOP_DEPTH_RANGE, nvn_p_depth_range);
        memcpy(r, v, sizeof *r);
    }
}
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void record_flag(Ctx *c, uint32_t op) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_flags(cmd_host(o), o, op, c->x, cmd_grow_rec);
}
NV(nvnCommandBufferSetDepthClamp) { record_flag(c, NOP_DEPTH_CLAMP); }
NV(nvnCommandBufferSetRenderEnable) { record_flag(c, NOP_RENDER_ENABLE); }
#else
NV(nvnCommandBufferSetDepthClamp) { REC(cmd_object(c), NOP_DEPTH_CLAMP, nvn_p_flag)->value = BOOL(1) != 0; }
NV(nvnCommandBufferSetRenderEnable) { REC(cmd_object(c), NOP_RENDER_ENABLE, nvn_p_flag)->value = BOOL(1) != 0; }
#endif
/* rendering on when the two NVNcounterData.counter values at addr, addr + 16 are equal (mode 0) / differ (1). TOTK gates
   clears with it: the CPU writes counter = 1 to ask for a clear and the TIMESTAMP_TOP report after it resets it */
NV(nvnCommandBufferSetRenderEnableConditional) {
    if (I(1) != 0 && I(1) != 1) die("SetRenderEnableConditional mode %d", I(1));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_condition(cmd_alloc(cmd_object(c), 8 + sizeof(nvn_p_render_cond)), c->x, cond_on_cpu_timeline(), nvn_gpu_read);
#else
    nvn_p_render_cond *r = REC(cmd_object(c), NOP_RENDER_COND, nvn_p_render_cond);
    r->mode = I(1);
    r->addr = U64(2);
    r->snapped = 0;
    r->x = r->y = 0;
    if (cond_on_cpu_timeline()) {
        uint64_t *flag = &cond_flags[(r->addr >> 4) & (COND_FLAGS - 1)];
        nvn_gpu_read(r->addr, &r->x, 8);
        nvn_gpu_read(r->addr + 16, &r->y, 8);
        if ((r->x == 1 && r->y == 0) || cond_on_cpu_timeline() == 3) __atomic_store_n(flag, r->addr, __ATOMIC_RELAXED);
        r->snapped = cond_on_cpu_timeline() >= 2 || __atomic_load_n(flag, __ATOMIC_RELAXED) == r->addr;
    }
#endif
}
NV(nvnCommandBufferSetRasterizerDiscard) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    record_flag(c, NOP_RASTER_DISCARD);
#else
    REC(cmd_object(c), NOP_RASTER_DISCARD, nvn_p_flag)->value = BOOL(1) != 0;
#endif
}
/* (longshot) The program as it is at the bind goes into the record, after its pointer: the console driver writes the program's
   state into the command memory here, so a program the game sets again (nvnProgramSetShaders) or finalizes after the bind leaves
   the draws recorded before as they were. Read from the object at the replay instead, a submission still queued for the render
   thread (or held at an event wait) drew with what the game set later. HOS_NVN_PROG_COPY=0: the pointer alone, as before. The
   bind's size for GetCommandMemoryUsed stays the pointer record's */
NV(nvnCommandBufferBindProgram) {
    static int copy_on_seen = -1;   /* (two recording threads may set it at once: the same value) */
    int copy_on = __atomic_load_n(&copy_on_seen, __ATOMIC_RELAXED);
    if (copy_on < 0) __atomic_store_n(&copy_on_seen, copy_on = env_on_or("HOS_NVN_PROG_COPY", 1), __ATOMIC_RELAXED);
    nvn_cmd *o = cmd_object(c);
    if (copy_on && c->x[1]) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        cmd_rec *owner = cmd_host(o);
        uint64_t serial;
        if (!hos_nvn_record_program_snapshot(owner, o, c->x, hos_guest_range, cmd_grow_rec, &serial)) {
            die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)U64(1),
                (unsigned long long)sizeof(nvn_prog));
            return;
        }
#else
        nvn_p_bind_program_at *r = REC(o, NOP_BIND_PROGRAM, nvn_p_bind_program_at);
        r->b.prog = (const nvn_prog *)PN(1, sizeof(nvn_prog));
        r->b.stages = I(2);
        memcpy(&r->prog, r->b.prog, sizeof r->prog);
        hw_fix(o, 8 + sizeof(nvn_p_bind_program));
#endif
        static int keep_seen = -1;   /* (HOS_NVN_PROG_KEEP: the serial counted while the recording lives, rec_prog) */
        int keep_on = __atomic_load_n(&keep_seen, __ATOMIC_RELAXED);
        if (keep_on < 0) __atomic_store_n(&keep_seen, keep_on = env_on_or("HOS_NVN_PROG_KEEP", 1), __ATOMIC_RELAXED);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        if (keep_on && serial) rec_prog(owner, serial);
#else
        if (keep_on && r->prog.serial) rec_prog(cmd_host(o), r->prog.serial);
#endif
        return;
    }
    /* The pointer-only replay reads the whole program as well. */
    const nvn_prog *live = PN(1, sizeof(nvn_prog));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_live_program(cmd_host(o), o, live, I(2), cmd_grow_rec);
#else
    nvn_p_bind_program *r = REC(o, NOP_BIND_PROGRAM, nvn_p_bind_program);
    r->prog = live;
    r->stages = I(2);
#endif
}
static void bind_state(Ctx *c, int kind, size_t n) {
    const void *src = bind_span(c, 1, 1, n);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_bind_state(cmd_host(o), o, src, kind, n, cmd_grow_rec);
#else
    nvn_p_bind_state *r = REC(cmd_object(c), NOP_BIND_STATE, nvn_p_bind_state);
    r->kind = kind;
    memcpy(r->bytes, src, n);
#endif
}
NV(nvnCommandBufferBindBlendState) { bind_state(c, 0, sizeof(nvn_blend_st)); }
NV(nvnCommandBufferBindColorState) { bind_state(c, 1, sizeof(nvn_color_st)); }
NV(nvnCommandBufferBindChannelMaskState) { bind_state(c, 2, sizeof(nvn_chmask_st)); }
NV(nvnCommandBufferBindMultisampleState) { bind_state(c, 3, sizeof(nvn_ms_st)); }
NV(nvnCommandBufferBindPolygonState) { bind_state(c, 4, sizeof(nvn_poly_st)); }
NV(nvnCommandBufferBindDepthStencilState) { bind_state(c, 5, sizeof(nvn_ds_st)); }
NV(nvnCommandBufferBindVertexAttribState) {
    const int n = I(1);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!hos_nvn_array_count(NOP_BIND_VATTR, 0, n)) die("BindVertexAttribState %d", n);
#else
    if (n < 0 || n > 16) die("BindVertexAttribState %d", n);
#endif
    const void *src = bind_span(c, 2, n, 4);
    nvn_cmd *o = cmd_object(c);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_vertices(cmd_host(o), o, src, NOP_BIND_VATTR, 0, n, cmd_grow_rec);
#else
    nvn_p_bind_vattr *r = RECN(o, NOP_BIND_VATTR, nvn_p_bind_vattr, st, n);
    r->first = 0, r->n = n;
    if (n) memcpy(r->st, src, 4 * (size_t)n);
    hw_fix(o, 68);   /* the driver writes all 16 attribute formats: 17 words */
#endif
}
NV(nvnCommandBufferBindVertexStreamState) {
    const int n = I(1);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!hos_nvn_array_count(NOP_BIND_VSTREAM, 0, n)) die("BindVertexStreamState %d", n);
#else
    if (n < 0 || n > 16) die("BindVertexStreamState %d", n);
#endif
    const void *src = bind_span(c, 2, n, 8);
    nvn_cmd *o = cmd_object(c);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_vertices(cmd_host(o), o, src, NOP_BIND_VSTREAM, 0, n, cmd_grow_rec);
#else
    nvn_p_bind_vstream *r = RECN(o, NOP_BIND_VSTREAM, nvn_p_bind_vstream, st, n);
    r->first = 0, r->n = n;
    if (n) memcpy(r->st, src, 8 * (size_t)n);
    hw_fix(o, 4 * (16 + (uint64_t)n));
#endif
}
/* (longshot) BindVertexBuffer(s)' first and count, before anything is read or recorded: first 0 to 16, the count 0 to
   16 - first, each compared alone (first + n, a sum of two of the game's ints, can overflow) */
static void vbufs_check(int first, int n) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!hos_nvn_array_count(NOP_BIND_VBUF, first, n)) die("BindVertexBuffers %d+%d", first, n);
#else
    if (first < 0 || first > 16 || n < 0 || n > 16 - first) die("BindVertexBuffers %d+%d", first, n);
#endif
}
static void bind_vbufs(nvn_cmd *o, int first, int n, const void *rg) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_vertices(cmd_host(o), o, rg, NOP_BIND_VBUF, first, n, cmd_grow_rec);
#else
    vbufs_check(first, n);
    nvn_p_bind_vbuf *r = RECN(o, NOP_BIND_VBUF, nvn_p_bind_vbuf, r, n);
    r->first = first, r->n = n;
    if (n) memcpy(r->r, rg, sizeof(NVNbufferRange) * (size_t)n);   /* (no range: rg may be NULL) */
    hw_fix(o, 24 * (uint64_t)n);
#endif
}
NV(nvnCommandBufferBindVertexBuffers) {   /* (first and the count, then the whole array, before a read) */
    const int first = I(1), n = I(2);
    vbufs_check(first, n);
    bind_vbufs(cmd_object(c), first, n, bind_span(c, 3, n, sizeof(NVNbufferRange)));
}
NV(nvnCommandBufferBindVertexBuffer) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    vbufs_check(I(1), 1);
    hos_nvn_record_vertex_buffer(cmd_host(o), o, c->x, cmd_grow_rec);
#else
    NVNbufferRange r = {U64(2), U64(3)};
    bind_vbufs(cmd_object(c), I(1), 1, &r);
#endif
}
/* Immediate buffer binds produce one independent command per range. */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static void bind_buf(nvn_cmd *o, uint32_t op, int stage, int first, int n, const void *ranges) {
    for (int i = 0; i < n; ++i) {
        NVNbufferRange range;
        memcpy(&range, (const uint8_t *)ranges + (size_t)i * sizeof range, sizeof range);
        nvn_p_bind_buf *r = REC(o, op, nvn_p_bind_buf);
        r->stage = stage, r->index = (int)((uint32_t)first + (uint32_t)i);
        r->addr = range.address, r->size = range.size;
        hw_fix(o, 20);
    }
}
NV(nvnCommandBufferBindUniformBuffer) {
    const NVNbufferRange r = {U64(3), U64(4)};
    bind_buf(cmd_object(c), NOP_BIND_UBO, I(1), I(2), 1, &r);
}
NV(nvnCommandBufferBindStorageBuffer) {
    const NVNbufferRange r = {U64(3), U64(4)};
    bind_buf(cmd_object(c), NOP_BIND_SSBO, I(1), I(2), 1, &r);
}
#else
static void bind_one_buffer(Ctx *c, uint32_t op) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_buffer(cmd_host(o), o, c->x, op, cmd_grow_rec);
}
NV(nvnCommandBufferBindUniformBuffer) { bind_one_buffer(c, NOP_BIND_UBO); }
NV(nvnCommandBufferBindStorageBuffer) { bind_one_buffer(c, NOP_BIND_SSBO); }
#endif
static void bind_bufs(Ctx *c, uint32_t op) {
    const int n = I(3);
    const void *r = bind_span(c, 4, n > 0 ? n : 0, sizeof(NVNbufferRange));
    if (n <= 0) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    /* A guest range may name the command itself. The first read precedes
       cmd_host, which may adopt a slot. Later reads see prior charges. */
    NVNbufferRange first;
    const int overlap = hos_nvn_capture_ranges(o, r, (unsigned)n, &first);
    hos_nvn_record_ranges(cmd_host(o), o, r, c->x, op, (unsigned)n, overlap ? &first : NULL, cmd_grow_rec);
#else
    bind_buf(cmd_object(c), op, I(1), I(2), n, r);
#endif
}
NV(nvnCommandBufferBindUniformBuffers) { bind_bufs(c, NOP_BIND_UBO); }
NV(nvnCommandBufferBindStorageBuffers) { bind_bufs(c, NOP_BIND_SSBO); }
/* deferred: the ranges are read from the game's array at submit (TOTK fills it for the frame just before) */
static void bind_bufs_deferred(Ctx *c, int ssbo) {
    const int n = I(3);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!hos_nvn_array_count(NOP_BIND_BUFS, 0, n)) die("deferred bind of %d buffers", n);
#else
    if (n < 0 || n > 16) die("deferred bind of %d buffers", n);
#endif
    const void *src = bind_span(c, 4, n, sizeof(NVNbufferRange));
    nvn_cmd *o = cmd_object(c);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_array(cmd_host(o), o, src, NOP_BIND_BUFS, I(1), I(2), n, U64(4), ssbo, cmd_grow_rec);
#else
    nvn_p_bind_bufs *r = RECN(o, NOP_BIND_BUFS, nvn_p_bind_bufs, r, n);
    r->ssbo = ssbo, r->stage = I(1), r->first = I(2), r->n = n, r->src = U64(4);
    if (n) memcpy(r->r, src, sizeof(NVNbufferRange) * (size_t)n);
    hw_fix(o, 16 + 16 * (uint64_t)n);
#endif
}
NV(nvnCommandBufferBindUniformBuffersDeferred) { bind_bufs_deferred(c, 0); }
NV(nvnCommandBufferBindStorageBuffersDeferred) { bind_bufs_deferred(c, 1); }
static void bind_handles(nvn_cmd *o, uint32_t op, int stage, int first, int n, const void *h, uint64_t src,
                         int separate) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_record_array(cmd_host(o), o, h, op, stage, first, n, src, separate, cmd_grow_rec);
#else
    if (n < 0 || n > 32) die("bind of %d handles", n);
    nvn_p_bind_handles *r = RECN(o, op, nvn_p_bind_handles, h, n);
    r->stage = stage, r->first = first, r->n = n, r->src = src;
    memcpy(r->h, h, 8 * (size_t)n);
    hw_fix(o, 16 + (separate ? 8 : 4) * (uint64_t)n);
#endif
}
/* HOS_NVN_WATCH_TEX=<handle hex> (debugging): who binds that texture handle, as guest call chains (frame pointers),
   each new chain logged once (64 of them, then one line says new ones no longer are). Every texture bind tests
   watch_tex_want inline: ~0 until the first bind reads the switch, then the handle, or 0 when it is off (or wider than
   the 32 bits compared). The walk reads only whole frames inside the guest stack the bind's context runs on
   (hos_ctx_stack: an nn::os fiber's own, else the recording thread's, as svcQueryMemory bounds it) that are also
   mapped: a link into the heap, the image or another stack ends it. Threads recording at once: the switch is read once
   and the chains seen are looked up and added under watch_tex_lock; the lines are logged outside it */
static uint64_t watch_tex_want = ~0ull;
static SRWLOCK watch_tex_lock = SRWLOCK_INIT;
static __attribute__((noinline, cold)) void watch_tex_chains(Ctx *c, const void *h, int n);
static inline void watch_tex(Ctx *c, const void *h, int n) {
    if (__builtin_expect(__atomic_load_n(&watch_tex_want, __ATOMIC_RELAXED) != 0, 0)) watch_tex_chains(c, h, n);
}
static void watch_tex_chains(Ctx *c, const void *h, int n) {
    uint64_t want = __atomic_load_n(&watch_tex_want, __ATOMIC_RELAXED);
    if (want == ~0ull) {
        AcquireSRWLockExclusive(&watch_tex_lock);
        want = __atomic_load_n(&watch_tex_want, __ATOMIC_RELAXED);
        if (want == ~0ull) {
            const char *s = getenv("HOS_NVN_WATCH_TEX");
            want = s ? strtoull(s, NULL, 16) : 0;
            if (want > 0xFFFFFFFFull) want = 0;
            __atomic_store_n(&watch_tex_want, want, __ATOMIC_RELAXED);
        }
        ReleaseSRWLockExclusive(&watch_tex_lock);
    }
    if (!want || n < 0 || n > 32) return;   /* (a count out of range: bind_handles stops the game next) */
    for (int i = 0; i < n; i++) {
        if ((guest_array_word(h, i) & 0xFFFFFFFFull) != want) continue;
        uint64_t chain[8] = {c->x[30]}, fp = c->x[29], stk = 0, stk_n = 0;
        hos_ctx_stack(c, &stk, &stk_n);   /* (none, with no guest thread: no frame is walked) */
        for (int k = 1; k < 8 && fp && !(fp & 7) && stk_n >= 16 && fp >= stk && fp - stk <= stk_n - 16 &&
                        hos_mem_region(fp, 16); k++) {   /* (the whole frame in the stack c runs on, and mapped) */
            const uint64_t next = G64(fp);
            chain[k] = G64(fp + 8);
            if (next <= fp) break;   /* (a caller's frame lies above: any other link ends the walk) */
            fp = next;
        }
        static uint64_t seen[64];
        static int nseen, full;
        uint64_t key = 0;
        for (int k = 0; k < 8; k++) key = key * 0x9E3779B97F4A7C15ull + chain[k];
        int say = 1;   /* (1 a new chain, 2 the first new one once the table is full, 0 nothing) */
        AcquireSRWLockExclusive(&watch_tex_lock);
        for (int k = 0; k < nseen && say; k++) if (seen[k] == key) say = 0;
        if (say && nseen < 64) seen[nseen++] = key;
        else if (say) say = full ? 0 : 2, full = 1;
        ReleaseSRWLockExclusive(&watch_tex_lock);
        if (say == 2)
            hos_log("nvn: HOS_NVN_WATCH_TEX: 64 call chains logged, new ones no longer are");
        else if (say)
            hos_log("nvn: texture %llx bound from %llx < %llx < %llx < %llx < %llx < %llx < %llx < %llx",
                    (unsigned long long)want, (unsigned long long)chain[0], (unsigned long long)chain[1],
                    (unsigned long long)chain[2], (unsigned long long)chain[3], (unsigned long long)chain[4],
                    (unsigned long long)chain[5], (unsigned long long)chain[6], (unsigned long long)chain[7]);
        return;
    }
}
/* (longshot) a Bind*s call's handle array (x3 handles at x4): the count checked first (0 to 32, what bind_handles
   records), then the array (bind_span), before the watch or the record reads a handle. A count of 0 at guest address 0
   (PN's NULL) gives none, an empty array that is not NULL: bind_handles' copy of 0 handles is never given NULL */
static const void *bind_array(Ctx *c) {
    static const uint64_t none[1];
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const int n = I(3);
    if (!hos_nvn_array_count(NOP_BIND_TEX, 0, n)) die("bind of %d handles", n);
#else
    const int n = I(3);
    if (n < 0 || n > 32) die("bind of %d handles", n);
#endif
    const void *h = bind_span(c, 4, n, 8);
    return h ? h : none;
}
NV(nvnCommandBufferBindTexture) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    watch_tex(c, &c->x[3], 1);
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_handle(cmd_host(o), o, c->x, NOP_BIND_TEX, 0, cmd_grow_rec);
#else
    const uint64_t h = U64(3);
    watch_tex(c, &h, 1);
    bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), 1, &h, 0, 0);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void bind_separate_handle(Ctx *c, uint32_t op) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_handle(cmd_host(o), o, c->x, op, 1, cmd_grow_rec);
}
NV(nvnCommandBufferBindImage) { bind_separate_handle(c, NOP_BIND_IMG); }
NV(nvnCommandBufferBindSeparateTexture) { bind_separate_handle(c, NOP_BIND_TEX); }
NV(nvnCommandBufferBindSeparateSampler) { bind_separate_handle(c, NOP_BIND_SAMP); }
#else
NV(nvnCommandBufferBindImage) { const uint64_t h = U64(3); bind_handles(cmd_object(c), NOP_BIND_IMG, I(1), I(2), 1, &h, 0, 1); }
NV(nvnCommandBufferBindSeparateTexture) { const uint64_t h = U64(3); bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), 1, &h, 0, 1); }
NV(nvnCommandBufferBindSeparateSampler) { const uint64_t h = U64(3); bind_handles(cmd_object(c), NOP_BIND_SAMP, I(1), I(2), 1, &h, 0, 1); }
#endif
NV(nvnCommandBufferBindTextures) { const void *h = bind_array(c); watch_tex(c, h, I(3)); bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), I(3), h, 0, 0); }
NV(nvnCommandBufferBindImages) { bind_handles(cmd_object(c), NOP_BIND_IMG, I(1), I(2), I(3), bind_array(c), 0, 1); }
NV(nvnCommandBufferBindSeparateTextures) { bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), I(3), bind_array(c), 0, 1); }
NV(nvnCommandBufferBindSeparateSamplers) { bind_handles(cmd_object(c), NOP_BIND_SAMP, I(1), I(2), I(3), bind_array(c), 0, 1); }
/* NVN 55 *Deferred binds (what the inline fast paths call: always, see nvn_cmd.inline_cur): the console driver only
   records the game's handle array and reads it at submit; the game fills material tables after recording */
NV(nvnCommandBufferBindTexturesDeferred) { const void *h = bind_array(c); watch_tex(c, h, I(3)); bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), I(3), h, U64(4), 0); }
NV(nvnCommandBufferBindImagesDeferred) { bind_handles(cmd_object(c), NOP_BIND_IMG, I(1), I(2), I(3), bind_array(c), U64(4), 1); }
NV(nvnCommandBufferBindSeparateTexturesDeferred) { bind_handles(cmd_object(c), NOP_BIND_TEX, I(1), I(2), I(3), bind_array(c), U64(4), 1); }
NV(nvnCommandBufferBindSeparateSamplersDeferred) { bind_handles(cmd_object(c), NOP_BIND_SAMP, I(1), I(2), I(3), bind_array(c), U64(4), 1); }
static void stencil(Ctx *c, int which) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_stencil(cmd_host(o), o, c->x, which, cmd_grow_rec);
#else
    nvn_p_stencil *r = REC(cmd_object(c), NOP_STENCIL, nvn_p_stencil);
    r->face = I(1), r->which = which;
    if (which == 0) r->value_mask = I(2);
    else if (which == 1) r->mask = I(2);
    else r->ref = I(2);
#endif
}
NV(nvnCommandBufferSetStencilValueMask) { stencil(c, 0); }
NV(nvnCommandBufferSetStencilMask) { stencil(c, 1); }
NV(nvnCommandBufferSetStencilRef) { stencil(c, 2); }
NV(nvnCommandBufferSetPolygonOffsetClamp) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_vector(cmd_host(o), o, NOP_POLY_OFFSET, c->x, c->vreg, cmd_grow_rec);
#else
    nvn_p_poly_offset *r = REC(cmd_object(c), NOP_POLY_OFFSET, nvn_p_poly_offset);
    r->factor = F(0), r->units = F(1), r->clamp = F(2);
#endif
}
NV(nvnCommandBufferSetPrimitiveRestart) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    record_flag(c, NOP_PRIMITIVE_RESTART);
#else
    nvn_p_restart *r = REC(cmd_object(c), NOP_PRIMITIVE_RESTART, nvn_p_restart);
    r->enable = BOOL(1), r->index = I(2);
#endif
}
NV(nvnCommandBufferDrawArrays) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_draw(cmd_host(o), o, c->x, 0, cmd_grow_rec);
#else
    nvn_p_draw *r = REC(cmd_object(c), NOP_DRAW, nvn_p_draw);
    r->prim = I(1), r->first = I(2), r->count = I(3), r->instances = 1;
#endif
}
NV(nvnCommandBufferDrawArraysInstanced) {
    if (I(5) <= 0) return;   /* no instances: nothing */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_draw(cmd_host(o), o, c->x, 1, cmd_grow_rec);
#else
    nvn_p_draw *r = REC(cmd_object(c), NOP_DRAW, nvn_p_draw);
    r->prim = I(1), r->first = I(2), r->count = I(3), r->base_instance = I(4), r->instances = I(5);
#endif
}
/* HOS_NVN_WATCH_DRAW=<index count> (debugging): who records indexed draws of that size (the first 60, call chains);
   the recording that holds one is followed: each call of it is logged (the first 60) */
static int watch_draw_count = -1;
static __attribute__((noinline, cold)) void watch_draw_slow(Ctx *c, int count) {
    static int64_t after;
    static volatile LONG logged;
    AcquireSRWLockExclusive(&watch_draw_lock);
    int want = __atomic_load_n(&watch_draw_count, __ATOMIC_RELAXED);
    if (want < 0) {   /* (<count>,<after s>: from that much time on) */
        const char *e = getenv("HOS_NVN_WATCH_DRAW");
        want = e ? atoi(e) : 0;
        after = hos_now_ns() + (e && strchr(e, ',') ? (int64_t)(atof(strchr(e, ',') + 1) * 1e9) : 0);
        __atomic_store_n(&watch_draw_count, want, __ATOMIC_RELAXED);
    }
    const int64_t start = after;
    ReleaseSRWLockExclusive(&watch_draw_lock);
    if (!want || count != want || hos_now_ns() < start) return;
    const char *only = getenv("HOS_NVN_WATCH_DRAW_THREAD");   /* (only draws recorded on threads of that name) */
    if (only && (!hos_self() || !strstr(hos_thread_name(hos_self()), only))) return;
    if (InterlockedIncrement(&logged) > 60) return;
    __atomic_store_n(&watch_draw_cmd, P(0), __ATOMIC_RELAXED);
    char b[400];
    guest_chain(c, b, sizeof b);
    hos_log("nvn: draw of %d indices recorded from %s", count, b);
}
static inline void watch_draw(Ctx *c, int count) {
    const int want = __atomic_load_n(&watch_draw_count, __ATOMIC_RELAXED);
    if (__builtin_expect(want != 0, 0) && (want < 0 || count == want)) watch_draw_slow(c, count);
}
/* Indexed draws use 5, 6 or 8 registers including the command buffer. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void draw_idx(Ctx *c, unsigned argc) {
    nvn_cmd *o = cmd_object(c);
    watch_draw(c, I(3));
    hos_nvn_record_indexed(cmd_host(o), o, c->x, argc, cmd_grow_rec);
}
NV(nvnCommandBufferDrawElements) { draw_idx(c, 5); }
NV(nvnCommandBufferDrawElementsBaseVertex) { draw_idx(c, 6); }
NV(nvnCommandBufferDrawElementsInstanced) { if (I(7) > 0) draw_idx(c, 8); }
#else
static void draw_idx(Ctx *c, int base_vertex, int base_instance, int instances, uint64_t hw) {
    nvn_cmd *o = cmd_object(c);
    watch_draw(c, I(3));
    nvn_p_draw_idx *r = REC(o, NOP_DRAW_IDX, nvn_p_draw_idx);
    r->prim = I(1), r->itype = I(2), r->count = I(3), r->ibuf = U64(4);
    r->base_vertex = base_vertex, r->base_instance = base_instance, r->instances = instances;
    hw_fix(o, hw);
}
NV(nvnCommandBufferDrawElements) { draw_idx(c, 0, 0, 1, 48); }
NV(nvnCommandBufferDrawElementsBaseVertex) { draw_idx(c, I(5), 0, 1, 44); }
NV(nvnCommandBufferDrawElementsInstanced) { if (I(7) > 0) draw_idx(c, I(5), I(6), I(7), 44); }
#endif
NV(nvnCommandBufferDispatchCompute) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_dispatch(cmd_host(o), o, c->x, 0, cmd_grow_rec);
#else
    nvn_p_dispatch *r = REC(cmd_object(c), NOP_DISPATCH, nvn_p_dispatch);
    r->x = I(1), r->y = I(2), r->z = I(3);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnCommandBufferBarrier) { record_flag(c, NOP_BARRIER); }
NV(nvnCommandBufferSetTexturePool) { hos_nvn_set_pool(cmd_alloc(cmd_object(c), 16), NOP_SET_TEX_POOL, P(1)); }
NV(nvnCommandBufferSetSamplerPool) { hos_nvn_set_pool(cmd_alloc(cmd_object(c), 16), NOP_SET_SAMP_POOL, P(1)); }
#else
NV(nvnCommandBufferBarrier) { *(int32_t *)rec(cmd_object(c), NOP_BARRIER, 8) = I(1); }
NV(nvnCommandBufferSetTexturePool) { REC(cmd_object(c), NOP_SET_TEX_POOL, nvn_p_set_pool)->pool = (const nvn_dpool *)P(1); }
NV(nvnCommandBufferSetSamplerPool) { REC(cmd_object(c), NOP_SET_SAMP_POOL, nvn_p_set_pool)->pool = (const nvn_dpool *)P(1); }
#endif
NV(nvnCommandBufferSetShaderScratchMemory) {}

/* Records keep textures by pointer to an immutable copy: the game may finalize or reuse a texture object after
   recording, before the submit. One copy per distinct content (the object with its serial left out): TOTK initializes
   its transient targets again every frame, the same texture under a new serial, and one copy per serial filled the
   table in a long session ("texture copies table full", 2026-10-20). The replay reads the copies' contents only.
   Copies live for the session. In the C fallback the table doubles when half full. */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static nvn_tex **pins;
static size_t pin_slots;
static SRWLOCK pin_lock = SRWLOCK_INIT;
static uint64_t pin_hash(const nvn_tex *o) {   /* (FNV-1a over the object, its serial as 0) */
    nvn_tex k = *o;
    k.serial = 0;
    const uint8_t *p = (const uint8_t *)&k;
    uint64_t h = 0xcbf29ce484222325ull;
    for (size_t i = 0; i < sizeof k; i++) h = (h ^ p[i]) * 0x100000001b3ull;
    return h;
}
static int pin_same(const nvn_tex *a, const nvn_tex *b) {
    nvn_tex x = *a, y = *b;
    x.serial = y.serial = 0;
    return !memcmp(&x, &y, sizeof x);
}
static void pins_grow(void) {
    const size_t n = pin_slots ? pin_slots * 2 : (1u << 16);
    nvn_tex **t = (nvn_tex **)hos_xcalloc(n, sizeof *t, "native NVN: texture copies table");
    for (size_t i = 0; i < pin_slots; i++)
        if (pins[i]) {
            size_t s = (size_t)(pin_hash(pins[i]) >> 20) & (n - 1);
            while (t[s]) s = (s + 1) & (n - 1);
            t[s] = pins[i];
        }
    free(pins);
    pins = t, pin_slots = n;
}
#endif
/* The C oracle and the paired pin-table fixture still call this directly. */
static inline void tex_copy(const nvn_tex **dst, uint64_t t) {
    if (!t) { *dst = NULL; return; }
    const void *source = gw(t, sizeof(nvn_tex));
    /* A guest can copy a texture by value. Never borrow an unaligned C or Rust object. */
    nvn_tex aligned;
    if ((uintptr_t)source % _Alignof(nvn_tex)) {
        memcpy(&aligned, source, sizeof aligned);
        source = &aligned;
    }
    const nvn_tex *o = (const nvn_tex *)source;
    if (!o->serial) die("recording refers to an uninitialized texture object %#llx", (unsigned long long)t);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    *dst = hos_nvn_pin_texture(o, &npins);
#else
    const uint64_t h = pin_hash(o);
    AcquireSRWLockExclusive(&pin_lock);
    if (__atomic_load_n(&npins, __ATOMIC_RELAXED) * 2 >= pin_slots) pins_grow();
    size_t s = (size_t)(h >> 20) & (pin_slots - 1);
    while (pins[s] && !pin_same(pins[s], o)) s = (s + 1) & (pin_slots - 1);
    if (!pins[s]) {
        pins[s] = (nvn_tex *)malloc(sizeof(nvn_tex));
        *pins[s] = *o;
        __atomic_fetch_add(&npins, 1, __ATOMIC_RELAXED);
    }
    *dst = pins[s];
    ReleaseSRWLockExclusive(&pin_lock);
#endif
}
/* The buffer, texture and clear commands all name a texture, optional view and mandatory region. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static uint8_t *record_image(Ctx *c, uint32_t op, int is_uint) {
    nvn_cmd *o = cmd_object(c);
    const hos_nvn_recorded_image image =
        hos_nvn_record_image(cmd_host(o), o, op, c->x, is_uint, &npins, hos_guest_range, cmd_grow_rec);
    check_record_image(image.bad);
    return image.dst;
}
#endif
NV(nvnCommandBufferCopyBufferToTexture) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint8_t *p = record_image(c, NOP_COPY_B2T, 0);
    const nvn_p_copy_bt *r = (const nvn_p_copy_bt *)(p + 8);
#else
    nvn_p_copy_bt *r = REC(cmd_object(c), NOP_COPY_B2T, nvn_p_copy_bt);
    r->buf = U64(1);
    tex_copy(&r->tex, U64(2));
    set_view(&r->view, &r->has_view, U64(3));
    memcpy(&r->r, bind_span(c, 4, 1, sizeof r->r), sizeof r->r);
    r->flags = I(5);
#endif
    {   /* (longshot, RX_VK_LOG_B2T=1) who records the big copies: the caller's chain, each new source once */
        static int enabled = -1;
        int on = __atomic_load_n(&enabled, __ATOMIC_RELAXED);
        if (on < 0) {
            on = env_on("RX_VK_LOG_B2T");
            __atomic_store_n(&enabled, on, __ATOMIC_RELAXED);
        }
        if (on && r->r.width >= 960) {
            static SRWLOCK lock = SRWLOCK_INIT;
            static uint64_t seen[16];
            static int nseen;
            AcquireSRWLockExclusive(&lock);
            int k;
            for (k = 0; k < nseen && seen[k] != r->buf; k++) {}
            int log = k == nseen && nseen < 16;
            if (log) seen[nseen++] = r->buf;
            ReleaseSRWLockExclusive(&lock);
            if (!log) return;
            char b[400];
            guest_chain(c, b, sizeof b);
            hos_log("nvn: CopyBufferToTexture from %#llx (%dx%d): %s", (unsigned long long)r->buf, r->r.width, r->r.height, b);
        }
    }
}
NV(nvnCommandBufferCopyTextureToBuffer) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    record_image(c, NOP_COPY_T2B, 0);
#else
    nvn_p_copy_bt *r = REC(cmd_object(c), NOP_COPY_T2B, nvn_p_copy_bt);
    tex_copy(&r->tex, U64(1));
    set_view(&r->view, &r->has_view, U64(2));
    memcpy(&r->r, bind_span(c, 3, 1, sizeof r->r), sizeof r->r);
    r->buf = U64(4);
    r->flags = I(5);
#endif
}
NV(nvnCommandBufferCopyTextureToTexture) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    record_image(c, NOP_COPY_T2T, 0);
#else
    nvn_p_copy_tt *r = REC(cmd_object(c), NOP_COPY_T2T, nvn_p_copy_tt);
    tex_copy(&r->src, U64(1));
    set_view(&r->sv, &r->has_sv, U64(2));
    memcpy(&r->sr, bind_span(c, 3, 1, sizeof r->sr), sizeof r->sr);
    tex_copy(&r->dst, U64(4));
    set_view(&r->dv, &r->has_dv, U64(5));
    memcpy(&r->dr, bind_span(c, 6, 1, sizeof r->dr), sizeof r->dr);
    r->flags = I(7);
#endif
}
static void clear_tex(Ctx *c, int is_uint) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    record_image(c, NOP_CLEAR_TEX, is_uint);
#else
    nvn_p_clear_tex *r = REC(cmd_object(c), NOP_CLEAR_TEX, nvn_p_clear_tex);
    tex_copy(&r->tex, U64(1));
    set_view(&r->view, &r->has_view, U64(2));
    memcpy(&r->r, bind_span(c, 3, 1, sizeof r->r), sizeof r->r);
    memcpy(r->c.f, bind_span(c, 4, 1, 16), 16);
    r->mask = I(5);
    r->is_uint = (uint8_t)is_uint;
#endif
}
NV(nvnCommandBufferClearTexture) { clear_tex(c, 0); }
NV(nvnCommandBufferClearTextureui) { clear_tex(c, 1); }
NV(nvnCommandBufferSetCopyRowStride) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_stride(cmd_host(o), o, (int64_t)U64(1), cmd_grow_rec);
#else
    REC(cmd_object(c), NOP_COPY_STRIDE, nvn_p_copy_stride)->stride = (int64_t)U64(1);
#endif
}
/* (longshot) the buffer stride between layers of a 3D / array copy; the game sets 0 (tightly packed, the default the
   replay assumes). A real stride is logged: the replay would need it. */
NV(nvnCommandBufferSetCopyImageStride) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_stride_warning(U64(1)))
#else
    static int once;
    if (U64(1) && !__atomic_exchange_n(&once, 1, __ATOMIC_RELAXED))
#endif
        hos_log("nvn: SetCopyImageStride(%lld): not replayed (layers copied tightly packed)", (long long)U64(1));
}
NV(nvnCommandBufferSetBlendColor) {
    const void *color = bind_span(c, 1, 1, 16);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_color(cmd_host(o), o, NOP_BLEND_COLOR, color, c->x, cmd_grow_rec);
#else
    memcpy(REC(cmd_object(c), NOP_BLEND_COLOR, nvn_p_blend_color)->rgba, color, 16);
#endif
}

/* hints and state with no effect on the picture here: lines and points come out of the shaders, ZCull and the tiled
   cache are Tegra hardware; non-default values are reported once */
NV(nvnCommandBufferSetLineWidth) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_line_warning(F(0)))
#else
    static int once;
    if (F(0) != 1.0f && !__atomic_exchange_n(&once, 1, __ATOMIC_RELAXED))
#endif
        hos_log("nvn: SetLineWidth %g: lines are one pixel", F(0));
}
NV(nvnCommandBufferSetPointSize) {}
NV(nvnCommandBufferSetDepthBounds) {
    if (!BOOL(1)) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_bounds_warning(F(0), F(1)))
#else
    static int once;
    if ((F(0) > 0.0f || F(1) < 1.0f) && !__atomic_exchange_n(&once, 1, __ATOMIC_RELAXED))
#endif
        hos_log("nvn: SetDepthBounds [%g, %g]: no depth bounds test", F(0), F(1));
}
NV(nvnCommandBufferSetTiledCacheAction) {}
NV(nvnCommandBufferSetTiledCacheTileSize) {}
NV(nvnCommandBufferSetSubpixelPrecisionBias) {}
NV(nvnCommandBufferDiscardColor) {}
NV(nvnCommandBufferDiscardDepthStencil) {}
NV(nvnCommandBufferSaveZCullData) {}
NV(nvnCommandBufferRestoreZCullData) {}
NV(nvnCommandBufferSetAlphaRef) {}
NV(nvnCommandBufferSetSampleMask) {}
NV(nvnCommandBufferSetConservativeRasterEnable) {}
NV(nvnCommandBufferSetConservativeRasterDilate) {}
NV(nvnCommandBufferSetPatchSize) {}
NV(nvnCommandBufferPushDebugGroupStatic) {}
NV(nvnCommandBufferPushDebugGroupDynamic) {}
NV(nvnCommandBufferPushDebugGroup) {}
NV(nvnCommandBufferPopDebugGroup) {}
NV(nvnCommandBufferPopDebugGroupId) {}
NV(nvnCommandBufferInsertDebugMarkerStatic) {}
NV(nvnCommandBufferInsertDebugMarkerDynamic) {}
NV(nvnCommandBufferInsertDebugMarker) {}

/* ---- state objects: packed in place ---- */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void *state_storage(Ctx *c, size_t size) {
    void *p = PN(0, size);
    if (!p) die("missing NVN state");
    return p;
}
NV(nvnBlendStateSetDefaults) { hos_nvn_state_blend_defaults(state_storage(c, sizeof(nvn_blend_st)), c->x); }
NV(nvnBlendStateSetBlendTarget) { hos_nvn_state_blend_target(state_storage(c, sizeof(nvn_blend_st)), c->x); }
NV(nvnBlendStateSetBlendFunc) { hos_nvn_state_blend_func(state_storage(c, sizeof(nvn_blend_st)), c->x); }
NV(nvnBlendStateSetBlendEquation) { hos_nvn_state_blend_equation(state_storage(c, sizeof(nvn_blend_st)), c->x); }
static void reject_advanced_blend(int mode) { die("advanced blend mode %d", mode); }
NV(nvnBlendStateSetAdvancedMode) { hos_nvn_default_mode(U64(1), reject_advanced_blend); }
#else
#define ST(T, p) ((T *)(p))
NV(nvnBlendStateSetDefaults) {
    nvn_blend_st *b = ST(nvn_blend_st, P(0));
    memset(b, 0, sizeof *b);
    b->src_rgb = NVN_BLEND_FUNC_ONE, b->dst_rgb = NVN_BLEND_FUNC_ZERO, b->src_a = NVN_BLEND_FUNC_ONE, b->dst_a = NVN_BLEND_FUNC_ZERO;
    b->eq_rgb = NVN_BLEND_EQUATION_ADD, b->eq_a = NVN_BLEND_EQUATION_ADD;
}
NV(nvnBlendStateSetBlendTarget) { ST(nvn_blend_st, P(0))->target = U32(1); }
NV(nvnBlendStateSetBlendFunc) {
    nvn_blend_st *b = ST(nvn_blend_st, P(0));
    b->src_rgb = U32(1), b->dst_rgb = U32(2), b->src_a = U32(3), b->dst_a = U32(4);
}
NV(nvnBlendStateSetBlendEquation) { ST(nvn_blend_st, P(0))->eq_rgb = U32(1); ST(nvn_blend_st, P(0))->eq_a = U32(2); }
NV(nvnBlendStateSetAdvancedMode) { if (I(1)) die("advanced blend mode %d", I(1)); }
#endif
NV(nvnBlendStateSetAdvancedOverlap) {}
NV(nvnBlendStateSetAdvancedPremultipliedSrc) {}
NV(nvnBlendStateSetAdvancedNormalizedDst) {}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnColorStateSetDefaults) { hos_nvn_state_color_defaults(state_storage(c, sizeof(nvn_color_st)), c->x); }
NV(nvnColorStateSetBlendEnable) { hos_nvn_state_color_blend(state_storage(c, sizeof(nvn_color_st)), c->x); }
NV(nvnColorStateSetLogicOp) { hos_nvn_state_color_logic(state_storage(c, sizeof(nvn_color_st)), c->x); }
NV(nvnColorStateSetAlphaTest) { hos_nvn_state_color_alpha(state_storage(c, sizeof(nvn_color_st)), c->x); }
NV(nvnChannelMaskStateSetDefaults) { hos_nvn_state_channel_defaults(state_storage(c, sizeof(nvn_chmask_st)), c->x); }
#else
NV(nvnColorStateSetDefaults) {
    nvn_color_st *s = ST(nvn_color_st, P(0));
    memset(s, 0, sizeof *s);
    s->logic_op = NVN_LOGIC_OP_COPY;
    s->alpha_func = NVN_ALPHA_FUNC_ALWAYS;
}
NV(nvnColorStateSetBlendEnable) {
    nvn_color_st *s = ST(nvn_color_st, P(0));
    const int i = I(1);
    if (i < 0 || i > 7) return;
    s->blend_en = BOOL(2) ? (s->blend_en | 1u << i) : (s->blend_en & ~(1u << i));
}
NV(nvnColorStateSetLogicOp) { ST(nvn_color_st, P(0))->logic_op = U32(1); }
NV(nvnColorStateSetAlphaTest) { ST(nvn_color_st, P(0))->alpha_func = U32(1); }
NV(nvnChannelMaskStateSetDefaults) { ST(nvn_chmask_st, P(0))->mask = 0xffffffffu; }
#endif
NV(nvnChannelMaskStateSetChannelMask) {
    static int cached = -1;   /* (asked once: getenv on every call was 15% of the render thread) */
    int chmask_log = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (chmask_log < 0) __atomic_store_n(&cached, chmask_log = env_on("HOS_NVN_CHMASK_LOG"), __ATOMIC_RELAXED);
    if (chmask_log) {   /* (debugging: NVN2's arguments) */
        static volatile LONG n;
        if (InterlockedIncrement(&n) <= 40)
            hos_log("nvn: SetChannelMask(%#llx, %#llx, %#llx, %#llx, %#llx, %#llx) lr %#llx", (unsigned long long)c->x[0],
                    (unsigned long long)c->x[1], (unsigned long long)c->x[2], (unsigned long long)c->x[3],
                    (unsigned long long)c->x[4], (unsigned long long)c->x[5], (unsigned long long)c->x[30]);
    }
    const int i = I(1);
    if (i < 0 || i > 7) return;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_state_channel_mask(state_storage(c, sizeof(nvn_chmask_st)), c->x);
#else
    const uint32_t m = (BOOL(2) ? 1 : 0) | (BOOL(3) ? 2 : 0) | (BOOL(4) ? 4 : 0) | (BOOL(5) ? 8 : 0);
    nvn_chmask_st *s = ST(nvn_chmask_st, P(0));
    s->mask = (s->mask & ~(0xfu << (4 * i))) | m << (4 * i);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnMultisampleStateSetDefaults) { hos_nvn_state_ms_defaults(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetMultisampleEnable) { hos_nvn_state_ms_enable(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetSamples) { hos_nvn_state_ms_samples(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetAlphaToCoverageEnable) { hos_nvn_state_ms_coverage(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetAlphaToCoverageDither) { hos_nvn_state_ms_dither(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetRasterSamples) { hos_nvn_state_ms_raster(state_storage(c, sizeof(nvn_ms_st)), c->x); }
NV(nvnMultisampleStateSetSampleLocationsEnable) { hos_nvn_state_ms_locations(state_storage(c, sizeof(nvn_ms_st)), c->x); }
#else
NV(nvnMultisampleStateSetDefaults) { memset(P(0), 0, sizeof(nvn_ms_st)); ST(nvn_ms_st, P(0))->enable = 1; }
NV(nvnMultisampleStateSetMultisampleEnable) { ST(nvn_ms_st, P(0))->enable = BOOL(1) != 0; }
NV(nvnMultisampleStateSetSamples) { ST(nvn_ms_st, P(0))->samples = (uint8_t)I(1); }
NV(nvnMultisampleStateSetAlphaToCoverageEnable) { ST(nvn_ms_st, P(0))->a2c = BOOL(1) != 0; }
NV(nvnMultisampleStateSetAlphaToCoverageDither) { ST(nvn_ms_st, P(0))->a2c_dither = BOOL(1) != 0; }
NV(nvnMultisampleStateSetRasterSamples) { ST(nvn_ms_st, P(0))->raster_samples = (uint8_t)I(1); }
NV(nvnMultisampleStateSetSampleLocationsEnable) { ST(nvn_ms_st, P(0))->sl_en = BOOL(1) != 0; }
#endif
NV(nvnMultisampleStateSetSampleLocations) {}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnPolygonStateSetDefaults) { hos_nvn_state_polygon_defaults(state_storage(c, sizeof(nvn_poly_st)), c->x); }
NV(nvnPolygonStateSetCullFace) { hos_nvn_state_polygon_cull(state_storage(c, sizeof(nvn_poly_st)), c->x); }
NV(nvnPolygonStateSetFrontFace) { hos_nvn_state_polygon_front(state_storage(c, sizeof(nvn_poly_st)), c->x); }
NV(nvnPolygonStateSetPolygonMode) { hos_nvn_state_polygon_mode(state_storage(c, sizeof(nvn_poly_st)), c->x); }
NV(nvnPolygonStateSetPolygonOffsetEnables) { hos_nvn_state_polygon_offset(state_storage(c, sizeof(nvn_poly_st)), c->x); }
NV(nvnDepthStencilStateSetDefaults) { hos_nvn_state_ds_defaults(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetDepthTestEnable) { hos_nvn_state_ds_test(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetDepthWriteEnable) { hos_nvn_state_ds_write(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetDepthFunc) { hos_nvn_state_ds_depth(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetStencilTestEnable) { hos_nvn_state_ds_stencil(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetStencilFunc) { hos_nvn_state_stencil_func(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnDepthStencilStateSetStencilOp) { hos_nvn_state_stencil_op(state_storage(c, sizeof(nvn_ds_st)), c->x); }
NV(nvnVertexAttribStateSetDefaults) { hos_nvn_state_attrib_defaults(state_storage(c, sizeof(nvn_va_st)), c->x); }
#else
NV(nvnPolygonStateSetDefaults) {
    nvn_poly_st *s = ST(nvn_poly_st, P(0));
    memset(s, 0, sizeof *s);
    s->cull = NVN_FACE_NONE, s->front = NVN_FRONT_FACE_CCW, s->mode = NVN_POLYGON_MODE_FILL;
}
NV(nvnPolygonStateSetCullFace) { ST(nvn_poly_st, P(0))->cull = U32(1); }
NV(nvnPolygonStateSetFrontFace) { ST(nvn_poly_st, P(0))->front = U32(1); }
NV(nvnPolygonStateSetPolygonMode) { ST(nvn_poly_st, P(0))->mode = U32(1); }
NV(nvnPolygonStateSetPolygonOffsetEnables) { ST(nvn_poly_st, P(0))->offset_en = U32(1); }
NV(nvnDepthStencilStateSetDefaults) {
    nvn_ds_st *s = ST(nvn_ds_st, P(0));
    memset(s, 0, sizeof *s);
    s->dw = 1, s->df = NVN_DEPTH_FUNC_LESS, s->sf_f = s->sf_b = NVN_STENCIL_FUNC_ALWAYS;
    s->fail_f = s->zfail_f = s->zpass_f = s->fail_b = s->zfail_b = s->zpass_b = NVN_STENCIL_OP_KEEP;
}
NV(nvnDepthStencilStateSetDepthTestEnable) { ST(nvn_ds_st, P(0))->dt = BOOL(1) != 0; }
NV(nvnDepthStencilStateSetDepthWriteEnable) { ST(nvn_ds_st, P(0))->dw = BOOL(1) != 0; }
NV(nvnDepthStencilStateSetDepthFunc) { ST(nvn_ds_st, P(0))->df = U32(1); }
NV(nvnDepthStencilStateSetStencilTestEnable) { ST(nvn_ds_st, P(0))->st = BOOL(1) != 0; }
NV(nvnDepthStencilStateSetStencilFunc) {
    nvn_ds_st *s = ST(nvn_ds_st, P(0));
    if (U32(1) & NVN_FACE_FRONT) s->sf_f = U32(2);
    if (U32(1) & NVN_FACE_BACK) s->sf_b = U32(2);
}
NV(nvnDepthStencilStateSetStencilOp) {
    nvn_ds_st *s = ST(nvn_ds_st, P(0));
    if (U32(1) & NVN_FACE_FRONT) s->fail_f = U32(2), s->zfail_f = U32(3), s->zpass_f = U32(4);
    if (U32(1) & NVN_FACE_BACK) s->fail_b = U32(2), s->zfail_b = U32(3), s->zpass_b = U32(4);
}
NV(nvnVertexAttribStateSetDefaults) { memset(P(0), 0, sizeof(nvn_va_st)); }
#endif
NV(nvnVertexAttribStateSetFormat) {
    if (U64(2) >= (1u << 19)) hos_log("nvn: vertex attribute offset %#llx too large", (unsigned long long)U64(2));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_state_attrib_format(state_storage(c, sizeof(nvn_va_st)), c->x);
#else
    ST(nvn_va_st, P(0))->fmt = U32(1);
    ST(nvn_va_st, P(0))->offset = (uint32_t)U64(2);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnVertexAttribStateSetStreamIndex) { hos_nvn_state_attrib_stream(state_storage(c, sizeof(nvn_va_st)), c->x); }
NV(nvnVertexStreamStateSetDefaults) { hos_nvn_state_stream_defaults(state_storage(c, sizeof(nvn_vs_st)), c->x); }
NV(nvnVertexStreamStateSetStride) { hos_nvn_state_stream_stride(state_storage(c, sizeof(nvn_vs_st)), c->x); }
NV(nvnVertexStreamStateSetDivisor) { hos_nvn_state_stream_divisor(state_storage(c, sizeof(nvn_vs_st)), c->x); }
#else
NV(nvnVertexAttribStateSetStreamIndex) { ST(nvn_va_st, P(0))->stream = U32(1); }
NV(nvnVertexStreamStateSetDefaults) { memset(P(0), 0, sizeof(nvn_vs_st)); }
NV(nvnVertexStreamStateSetStride) { ST(nvn_vs_st, P(0))->stride = (uint32_t)U64(1); }
NV(nvnVertexStreamStateSetDivisor) { ST(nvn_vs_st, P(0))->divisor = U32(1); }
#endif

/* ---- submit ---- */
/* Deferred binds read the game's arrays at the submit (it fills them for the next frame as soon as the submit returns), into the
   recording. (longshot) A recording the game submits again while an earlier submission of it may still wait for the replay (the
   render thread runs behind; a submission stops at an event wait; HOS_NVN_HOLD) is not rewritten when its arrays changed: the
   earlier submission would replay this one's binds. This submission replays a copy of the recording instead, let go once the
   replay passes it. So does a submission that meets another of the same recording between its resolve and its mark (two
   threads: that one may be writing the binds, and its push may come after this one's): a submission resolving a recording in
   place holds it, its token on the mark, until its own mark. HOS_NVN_DEFER_COPY=0: rewritten in place, as before; the cases
   are counted and logged either way. Every read and write of a recording's deferred binds here is under resolve_lock: a
   submission's compare or copy never reads them while another writes them in place. ponytail: one lock for every recording,
   taken once a handle (uncontended: a few submitting threads); one per recording if they contend. */
static SRWLOCK resolve_lock = SRWLOCK_INIT;
static int defer_copy_seen = -1;   /* (two submitting threads may set it at once: the same value) */
static volatile LONG64 defer_copies;   /* (submissions that met an earlier one of the same recording queued, the arrays changed) */
static volatile LONG64 submit_tokens;
/* the arrays as the game holds them now, into the recording at p (write), or only whether one differs from the recording's */
static int resolve_deferred_c(uint8_t *p, int write) {
    int differ = 0;
    for (;;) {
        nvn_op_hdr h;
        memcpy(&h, p, sizeof h);
        if (h.size < 8 || (h.size & 7) || h.op >= NOP_COUNT_) die("corrupt recording at submit (op %u size %u)", h.op, h.size);
        if (h.op == NOP_END) return differ;
        void *to = NULL;
        uint64_t src = 0;
        size_t n = 0;
        if (h.op == NOP_BIND_TEX || h.op == NOP_BIND_IMG || h.op == NOP_BIND_SAMP) {
            nvn_p_bind_handles *b = (nvn_p_bind_handles *)(p + 8);
            if (b->src && b->n > 0 && b->n <= 32) to = b->h, src = b->src, n = 8 * (size_t)b->n;
        }
        if (h.op == NOP_BIND_BUFS) {
            nvn_p_bind_bufs *b = (nvn_p_bind_bufs *)(p + 8);
            if (b->src && b->n > 0 && b->n <= 16) to = b->r, src = b->src, n = sizeof(NVNbufferRange) * (size_t)b->n;
        }
        if (n) {
            uint64_t now[32];   /* (32 handles or 16 ranges) */
            memcpy(now, gw(src, n), n);
            if (memcmp(to, now, n)) {
                if (!write) return 1;
                differ = 1;
                memcpy(to, now, n);
            }
        }
        p += h.size;
    }
}
/* The handle the submission tok replays: h with its deferred binds read now, held by tok (on its mark) until submitted marks
   it, or (*made 1) a copy of its recording when an earlier submission of h may still wait for the replay and the arrays changed
   since, or another submission holds h (*made 2, HOS_NVN_DEFER_COPY=0: h rewritten in place without the token; mark_held
   marks it only when held). The Rust path returns *made -1 for a repeated claim, settled only at its first occurrence.
   A copy is a handle of the host's alone (not in the live set); copies_after lets it go once the
   replay passes this submit. (resolve_lock held; the line for the log into why. done: how far the replay is, ~0 not read yet:
   0 is returned, nothing changed, when it is needed) */
static uint64_t submit_resolve(uint64_t h, uint64_t tok, int *made, uint64_t done, char *why, size_t cap) {
    uint8_t *p = (uint8_t *)(uintptr_t)h;
    copy_prefix *pre = (copy_prefix *)p - 1;
    *made = 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_op_hdr bad = {0};
    uint64_t queued = 0;
    const int claim = hos_nvn_claim(pre, tok, done, &held_gen, held_flush_after, gw, &bad, &queued);
    switch (claim) {
    case HOS_NVN_PROGRESS: return 0;
    case HOS_NVN_ORIGINAL: return h;
    case HOS_NVN_REPEATED: *made = -1; return h;
    case HOS_NVN_OTHER_SUBMIT: case HOS_NVN_BEHIND: break;
    default: die("corrupt recording at submit (op %u size %u)", bad.op, bad.size);
    }
    const int other_submit = claim == HOS_NVN_OTHER_SUBMIT;
#else
    uint64_t o = __atomic_load_n(&pre->queued, __ATOMIC_ACQUIRE), queued = 0;
    for (;;) {
        if (o == tok) return h;   /* (twice in this submission: resolved at its first) */
        if (o & SUBMIT_MARK) break;   /* (another submission holds it) */
        queued = mark_position(o);   /* (held: once its flush went, that flush's pushes; else outstanding) */
        const int same = queued && !resolve_deferred_c(p, 0);   /* (the arrays as the recording has them: nothing to write) */
        if (!same && queued) {   /* (the arrays changed since its last submission) */
            if (done == ~0ull) return 0;
            if (queued > done) break;   /* (an earlier submission waits) */
        }
        if (!__atomic_compare_exchange_n(&pre->queued, &o, tok, 0, __ATOMIC_ACQUIRE, __ATOMIC_ACQUIRE)) continue;
        if (!same) resolve_deferred_c(p, 1);   /* (never submitted, or the replay has passed it: in place) */
        return h;
    }
    const int other_submit = (o & SUBMIT_MARK) != 0;
#endif
    int defer_copy_on = __atomic_load_n(&defer_copy_seen, __ATOMIC_RELAXED);
    if (defer_copy_on < 0)
        __atomic_store_n(&defer_copy_seen, defer_copy_on = env_on_or("HOS_NVN_DEFER_COPY", 1), __ATOMIC_RELAXED);
    const LONG64 k = InterlockedIncrement64(&defer_copies);
    if (k <= 20 || k % 1000 == 0) {
        char when[160];
        if (other_submit)
            snprintf(when, sizeof when, "while another submission of it was between its resolve and its mark");
        else
            snprintf(when, sizeof when, "before the replay passed its last submission (%llu, replayed %llu), its deferred binds "
                     "changed", (unsigned long long)queued, (unsigned long long)done);
        snprintf(why, cap, "nvn: recording %#llx submitted again %s: %s (%lld so far)", (unsigned long long)h, when, defer_copy_on ?
                 "this submission replays a copy" : "rewritten in place, HOS_NVN_DEFER_COPY=0: the earlier one replays these binds",
                 (long long)k);
    }
    if (!defer_copy_on) {   /* (no token: mark_held marks its flush when held) */
        resolve_deferred_c(p, 1);   /* (diagnostic old behavior: this recording can still have readers) */
        *made = 2;
        return h;
    }
    /* (the copy binds them too, and may outlive its recording: counted before the copy, from the recording's list while flatten
       reads the recording, so the count is never down at none between the recording's let-go and the copy's) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint8_t *copy;
    if (hos_nvn_submit_copy(pre, pool_off(), hos_xmalloc, progs_count, (volatile int64_t *)&copy_bytes, gw, &bad, &copy) < 0)
        die("corrupt recording at submit (op %u size %u)", bad.op, bad.size);
    if (!copy) die("invalid recording size");
#else
    progs_count(copy_progs(pre), pre->nprogs, 1);
    uint8_t *copy = flatten(p, (size_t)pre->bytes - sizeof *pre, copy_progs(pre), pre->nprogs);
    resolve_deferred_c(copy, 1);
#endif
    *made = 1;
    return (uint64_t)(uintptr_t)copy;
}
static uint64_t submit_handle(uint64_t h, uint64_t tok, int *made) {
    char why[320];
    why[0] = 0;
    uint64_t r, done = ~0ull;   /* (read outside the lock, and only when needed: rx_nvn_replayed may wait for a present's mutex) */
    for (;;) {
        AcquireSRWLockExclusive(&resolve_lock);
        r = submit_resolve(h, tok, made, done, why, sizeof why);
        ReleaseSRWLockExclusive(&resolve_lock);
        if (r) break;
        done = rx_nvn_replayed();
    }
    if (why[0]) hos_log("%s", why);   /* (stderr can block: not under the lock) */
    return r;
}
/* The copies submit_handle made for a submission, on the dead list with the released originals, let go once the replay passes
   after: at the next submission that makes one (those the replay passed: a game that resubmits with new arrays but records
   nothing new keeps no more than the replay is behind), and with the originals, at AddControlMemory or the sweep. Only the
   copies here: the originals go at those (their after and their own mark) */
static void copies_after(const uint64_t *h, copy_set made, int n, uint64_t after) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    (void)n;   /* mark_held only sets bits below n */
    if (!made) return;
#else
    int any = 0;
    for (int i = 0; i < n; i++) any |= made[i] == 1;
    if (!any) return;
#endif
    AcquireSRWLockExclusive(&copy_lock);
    free_dead_copies(1);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_releases out = release_batch(after);
    hos_nvn_add_copies(&out, h, made);
    finish_releases(&out, NULL);
#else
    for (int i = 0; i < n; i++)
        if (made[i] == 1) dead_copy_add((copy_prefix *)(uintptr_t)h[i] - 1, after, 1);
#endif
    copy_unlock_let_go();
}
/* The mark of each recording the submission tok holds (to: its push, or its flush's), so another submission sees whether the
   replay passed it. Not a copy's recording: it holds the binds of the last submission that replays it, and once the replay
   passed that one a submit resolves it in place again (marked by every submission, it would be copied at every submit while
   one waits). A HOS_NVN_DEFER_COPY=0 one, rewritten in place without the token: held, its flush is marked too (a release may
   read the pushes before that flush and the held count after it), never over a submission's token (that one marks it itself,
   later: the held marks are written under held_lock, in flush order); not held, it is pushed already */
static copy_set mark_held(const uint64_t *own, const int *made, int n, uint64_t tok, uint64_t to) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return n ? hos_nvn_publish_marks(own, made, (size_t)n, tok, to) : 0;
#else
    for (int i = 0; i < n; i++) {
        int first = 1;   /* (a recording twice here is marked at its first only: once marked, a release may let it go) */
        for (int j = 0; j < i; j++) first &= made[j] || own[j] != own[i];
        if (!first) continue;
        if (made[i] == 1) continue;   /* (a copy's: its recording is not read again after the push) */
        if (made[i] == 2 && !(to & HELD_MARK)) continue;
        volatile uint64_t *q = &((copy_prefix *)(uintptr_t)own[i] - 1)->queued;
        if (made[i]) {
            for (uint64_t o = __atomic_load_n(q, __ATOMIC_ACQUIRE); !(o & SUBMIT_MARK) && o != to;)
                if (__atomic_compare_exchange_n(q, &o, to, 0, __ATOMIC_RELEASE, __ATOMIC_ACQUIRE)) break;
            continue;
        }
        uint64_t o = tok;
        __atomic_compare_exchange_n(q, &o, to, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED);
    }
    return made;
#endif
}
/* After the push, inside the game's submit (its recordings are live until it returns): the marks, and the copies, let go once
   the replay passes after (rx_nvn_pushed() then) */
static void submitted(const uint64_t *own, const uint64_t *h, const int *made, int n, uint64_t tok, uint64_t after) {
    copy_set copies = mark_held(own, made, n, tok, after);
    copies_after(h, copies, n, after);
}
NV(nvnQueueSubmitCommands) {
    { void hos_renderer_wait(void); static volatile LONG up; if (!up) { hos_renderer_wait(); up = 1; } }   /* (display.c) */
    nvn_queue *q = queue_object(c);
    const int n = I(1);
#ifdef TRACY_ENABLE
    HT_ZONE(tz, "nvnQueueSubmitCommands");
    HT_ZONE_TEXTF(tz, "queue %p, %d handles, lr %#llx", (void *)q, n, (unsigned long long)c->x[30]);
#endif
    uint64_t h[64], own[64];
    int made[64];
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_submission batch;
    const int status = hos_nvn_submit_batch(h, U64(2), n, &q->submits, &submit_tokens, hos_guest_range, &batch);
    if (status == HOS_NVN_SUBMIT_COUNT) die("submit of %d handles", n);
    if (status == HOS_NVN_SUBMIT_NULL) die("null command handle array");
    if (status != HOS_NVN_SUBMIT_READY)
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)U64(2),
            8ull * (unsigned)n);
    const uint64_t submits = batch.submits, tok = SUBMIT_MARK | batch.sequence;
#else
    if (n < 0 || n > 64) die("submit of %d handles", n);
    const void *handles = PN(2, 8 * (size_t)n);
    if (n && !handles) die("null command handle array");
    const uint64_t tok = SUBMIT_MARK | (uint64_t)InterlockedIncrement64(&submit_tokens);
    if (n) memcpy(h, handles, 8 * (size_t)n);
    const uint64_t submits = __atomic_add_fetch(&q->submits, 1, __ATOMIC_RELAXED);
#endif
    {   /* (which queues submit, 60 lines then every 20000: the game's queues are replayed on one, in arrival order) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        const LONG i = (LONG)(uint32_t)batch.sequence;
#else
        static volatile LONG k;
        const LONG i = InterlockedIncrement(&k);
#endif
        if (i <= 60 || i % 20000 == 0)
            hos_log("nvn: QueueSubmitCommands #%ld: queue %p (its #%llu), %d handles (lr %#llx)", (long)i, (void *)q,
                    (unsigned long long)submits, n, (unsigned long long)c->x[30]);
    }
    for (int i = 0; i < n; i++) {
        check_handle(h[i]);
        own[i] = h[i];
        h[i] = submit_handle(h[i], tok, &made[i]);
    }
    if (!hold_on()) {
        /* (the replay runs here, on this thread, for ~9 ms a frame (vk_replay.cpp submit_q, RX_VK_ASYNC off): the virtual
           core is given up for it, as Present and AcquireTexture do, so the game's other threads run on it meanwhile.
           Nothing in the replay runs guest code or needs the core) */
        const int away = hos_vcore_away();
        rx_nvn_submit_q(h, n, (uint64_t)(uintptr_t)q);
        if (away) hos_vcore_back();
        submitted(own, h, made, n, tok, rx_nvn_pushed());
        return;
    }
    AcquireSRWLockExclusive(&held_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A full queue is untouched. The failed borrow ends before the flush
       empties it, advances held_gen and makes the retry fit under this lock. */
    while (!hos_nvn_hold(held, &nheld, __atomic_load_n(&held_gen, __ATOMIC_RELAXED), h, own, made, (size_t)n, tok))
        held_go();
#else
    if (__atomic_load_n(&nheld, __ATOMIC_RELAXED) == (LONG)(sizeof held / sizeof *held)) held_go();
    held_submit *e = &held[nheld];
    e->n = n;
    memcpy(e->h, h, 8 * (size_t)n);
    memcpy(e->made, made, sizeof *made * (size_t)n);
    mark_held(own, made, n, tok, HELD_MARK | held_gen);   /* (held: the flush pushes it; its copies go then, held_go) */
    __atomic_store_n(&nheld, nheld + 1, __ATOMIC_RELEASE);
#endif
    ReleaseSRWLockExclusive(&held_lock);
}

/* ---- window ---- */
#define WB(p) ((nvn_win_builder *)(p))
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_win_builder *window_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_win_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_win_builder)) die("invalid window builder");
    return p;
}
static nvn_win *window_object(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_win));
    if (!p || (uintptr_t)p % _Alignof(nvn_win)) die("invalid window");
    return p;
}
#endif
/* (longshot) a window texture: a guest address, checked at each use (the window object is guest memory) */
static const nvn_tex *win_tex(const nvn_win *o, int i) {
    if (i < 0 || i >= 4 || !o->tex[i]) die("window texture %d", i);
    return (const nvn_tex *)gw(o->tex[i], sizeof(nvn_tex));
}
void hos_vi_native_acquire(int active);
int hos_vi_present_trace_enabled(void);
void hos_vi_native_presented(const int64_t phases[4]);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnWindowBuilderSetDefaults) { hos_nvn_window_defaults(window_builder(c, 0)); }
NV(nvnWindowBuilderSetDevice) { hos_nvn_window_device(window_builder(c, 0), P(1)); }
NV(nvnWindowBuilderSetNativeWindow) { hos_nvn_window_native(window_builder(c, 0), U64(1)); }
NV(nvnWindowBuilderSetTextures) {
    nvn_win_builder *b = window_builder(c, 0);
    int n = I(1);
    if (n < 0 || n > 4 || (n && !U64(2))) die("invalid window texture array (%d)", n);
    hos_nvn_window_textures(b, (uint32_t)n, PN(2, 8 * (size_t)n));
}
NV(nvnWindowBuilderSetNumActiveTextures) {
    if (I(1) < 2 || I(1) > 4) die("%d active window textures", I(1));
    hos_nvn_window_builder_active(window_builder(c, 0), I(1));
}
NV(nvnWindowBuilderSetPresentInterval) { hos_nvn_window_builder_interval(window_builder(c, 0), I(1)); }
NV(nvnWindowBuilderGetNativeWindow) { RET(hos_nvn_window_get_native(window_builder(c, 0))); }
NV(nvnWindowBuilderGetPresentInterval) { RET((uint32_t)hos_nvn_window_get_builder_interval(window_builder(c, 0))); }
#else
NV(nvnWindowBuilderSetDefaults) {
    nvn_win_builder *b = WB(P(0));
    void *dev = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = dev;
    b->interval = 1;
}
NV(nvnWindowBuilderSetDevice) { WB(P(0))->dev = P(1); }
NV(nvnWindowBuilderSetNativeWindow) { WB(P(0))->native = U64(1); }
NV(nvnWindowBuilderSetTextures) {
    nvn_win_builder *b = WB(P(0));
    int n = I(1);
    if (n < 0 || n > 4) die("window with %d textures", n);
    b->ntex = n;
    memcpy(b->tex, PN(2, 8 * (size_t)n), 8 * (size_t)n);
}
NV(nvnWindowBuilderSetNumActiveTextures) { if (I(1) < 2 || I(1) > 4) die("%d active window textures", I(1)); WB(P(0))->active = I(1); }
NV(nvnWindowBuilderSetPresentInterval) { WB(P(0))->interval = I(1); }
NV(nvnWindowBuilderGetNativeWindow) { RET(WB(P(0))->native); }
NV(nvnWindowBuilderGetPresentInterval) { RET((uint32_t)WB(P(0))->interval); }
#endif
NV(nvnWindowInitialize) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_win_builder *b = window_builder(c, 1);
    nvn_win *o = window_object(c, 0);
    if (!hos_nvn_window_init(o, b)) { RET(0); return; }
#else
    const nvn_win_builder *b = WB(P(1));
    nvn_win *o = (nvn_win *)P(0);
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('W', 'I', 'N', 'D');
    o->ntex = b->ntex;
    o->interval = b->interval;
    o->active = b->active ? b->active : b->ntex;
    if (o->ntex < 2 || o->ntex > 4 || o->active < 2 || o->active > o->ntex) { RET(0); return; }
    for (int i = 0; i < o->ntex; i++) o->tex[i] = b->tex[i];
#endif
    const nvn_tex *t0 = win_tex(o, 0);
    hos_log("nvn: window of %d textures (%d active), %dx%d format %#x", o->ntex, o->active, (int)t0->d.width,
            (int)t0->d.height, t0->d.format);
    RET(1);
}
NV(nvnWindowFinalize) {}
NV(nvnWindowSetDebugLabel) {}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnWindowSetNumActiveTextures) {
    nvn_win *o = window_object(c, 0);
    if (!hos_nvn_window_set_active(&o->active, o->ntex, I(1))) die("%d active window textures", I(1));
}
NV(nvnWindowGetNumActiveTextures) {
    const nvn_win *o = window_object(c, 0);
    RET((uint32_t)hos_nvn_window_active(o->active, o->ntex));
}
NV(nvnWindowGetPresentInterval) { RET((uint32_t)hos_nvn_window_get_interval(window_object(c, 0))); }
#else
NV(nvnWindowSetNumActiveTextures) { nvn_win *o = (nvn_win *)P(0); if (I(1) < 2 || I(1) > o->ntex) die("%d active window textures", I(1)); o->active = I(1); }
NV(nvnWindowGetNumActiveTextures) { const nvn_win *o = (const nvn_win *)P(0); RET((uint32_t)(o->active ? o->active : o->ntex)); }
NV(nvnWindowGetPresentInterval) { RET((uint32_t)((const nvn_win *)P(0))->interval); }
#endif
/* the game picks its interval from its frame time; in real-time mode (nn_vi.c) frames are paced by our limiter */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static int window_apply_interval(void *ctx, int old, int requested, int log) {
    Ctx *c = ctx;
    if (log) {
        hos_log("nvn: the game sets present interval %d -> %d", old, requested);
        hos_backtrace();
    }
    extern volatile uint64_t hos_mkw_pacer;
    if (hos_game_is_mkw() && c->x[30] == 0x806bce28) hos_mkw_pacer = c->x[19];
    int hos_vi_native_interval(Ctx *c, int requested);
    return hos_vi_native_interval(c, requested);
}
NV(nvnWindowSetPresentInterval) {
    hos_nvn_window_interval(&window_object(c, 0)->interval, I(1), c, window_apply_interval);
}
#else
NV(nvnWindowSetPresentInterval) {
    nvn_win *o = (nvn_win *)P(0);
    {   /* (the game changes it several times a second: logged with a backtrace only the first times, it was a syscall-heavy cost) */
        static int told;
        if (o->interval != I(1) && told++ < 6) hos_log("nvn: the game sets present interval %d -> %d", o->interval, I(1)), hos_backtrace();
    }
    extern volatile uint64_t hos_mkw_pacer;   /* (nn_vi.c: its frame pacer, which calls this from 0x806bce24) */
    if (hos_game_is_mkw() && c->x[30] == 0x806bce28) hos_mkw_pacer = c->x[19];
    int hos_vi_native_interval(Ctx *c, int requested);
    o->interval = hos_vi_native_interval(c, I(1));
}
#endif
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void window_crop_log(const int *v) {
    hos_log("nvn: window crop %d,%d %dx%d", v[0], v[1], v[2], v[3]);
}
NV(nvnWindowSetCrop) {
    const int v[4] = {I(1), I(2), I(3), I(4)};
    hos_nvn_window_crop(window_object(c, 0), v, window_crop_log);
}
NV(nvnWindowGetCrop) {
    const nvn_win *o = window_object(c, 0);
    NVNrectangle *r = PN(1, sizeof *r);
    if (!r || (uintptr_t)r % _Alignof(NVNrectangle)) die("invalid window crop");
    if (!hos_nvn_window_get_crop(o, r)) {
        const nvn_tex *t0 = win_tex(o, 0);
        *r = (NVNrectangle){0, 0, (int)t0->d.width, (int)t0->d.height};
    }
}
#else
NV(nvnWindowSetCrop) {
    nvn_win *o = (nvn_win *)P(0);
    const int v[4] = {I(1), I(2), I(3), I(4)};
    if (memcmp(o->crop, v, sizeof v)) hos_log("nvn: window crop %d,%d %dx%d", v[0], v[1], v[2], v[3]);
    memcpy(o->crop, v, sizeof v);
}
NV(nvnWindowGetCrop) {
    const nvn_win *o = (const nvn_win *)P(0);
    NVNrectangle *r = (NVNrectangle *)P(1);
    if (!o->crop[2] && !o->crop[3] && o->ntex) {
        const nvn_tex *t0 = win_tex(o, 0);
        r->x = r->y = 0, r->width = (int)t0->d.width, r->height = (int)t0->d.height;
        return;
    }
    r->x = o->crop[0], r->y = o->crop[1], r->width = o->crop[2], r->height = o->crop[3];
}
#endif
/* frames are paced here (the console blocks here when every window texture waits for display), not in the present:
   the game presents with locks held */
NV(nvnWindowAcquireTexture) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_win *o = window_object(c, 0);
    nvn_sync *s = c->x[1] ? sync_object(c, 1) : NULL;
    int *out = PN(2, sizeof *out);
    if (!out || (uintptr_t)out % _Alignof(int)) die("invalid window index");
    *out = hos_nvn_window_next(&o->next, o->active);
#else
    nvn_win *o = (nvn_win *)P(0);
    nvn_sync *s = (nvn_sync *)P(1);
    *(int *)P(2) = o->active ? o->next++ % o->active : 0;
#endif
    {
#ifdef TRACY_ENABLE
        HT_WAIT(tz, "nvnWindowAcquireTexture");   /* (the frame's pacing: host/nn_vi.c) */
#endif
        const int away = hos_vcore_away();
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        hos_vi_native_acquire(hos_nvn_window_active(o->active, o->ntex));
#else
        hos_vi_native_acquire(o->active ? o->active : o->ntex);
#endif
        if (away) hos_vcore_back();
    }
    /* the acquire sync: this texture is no longer read by the display path (presents copy it in GPU order) */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (s) hos_nvn_sync_acquired(s);
#else
    if (s) s->fenced = 3, s->fence = 0;
#endif
    RET(NVN_WINDOW_ACQUIRE_TEXTURE_RESULT_SUCCESS);
}
/* An alternate native window and three output textures in the host-reserved guest range. */
typedef struct {
    nvn_pool pool;
    nvn_win window;
    nvn_tex textures[3];
    nvn_pool_builder pool_builder;
    nvn_tex_builder tex_builder;
    nvn_win_builder win_builder;
} detached_window;

_Static_assert(sizeof(detached_window) <= 4096, "NVN objects precede the page-aligned pool storage");

extern int hos_mem_mapped(uint64_t, uint64_t);
extern const char *const *hos_locations_resolved(const uint64_t **at);   /* (game_host.h: the named locations) */
static uint64_t detached_owner, detached_original;
static DWORD detached_boot_thread;
static uint64_t detached_boot_addr, detached_boot_bytes;
extern uint64_t hos_output_boot_reserve(int force_refusal, uint64_t *bytes);
extern int rx_output_preview_stage(const nvn_tex *textures);
extern int rx_output_preview_retired(uint64_t last_serial);
extern int rx_output_trial_phase(uint64_t serial, int cancel);
extern int rx_output_trial_publish(uint64_t serial, void (*apply)(void *, uint64_t), void *state);
extern void rx_nvn_present_trial(const nvn_tex *t, const int crop[4], uint64_t generation);
static uint64_t detached_published_generation;
enum { OUTPUT_UNAVAILABLE, OUTPUT_IDLE, OUTPUT_REQUESTED };
static int detached_ui_state;
static int detached_rebuild_pending;
static detached_window *detached_candidate, *detached_retired;
static uint64_t detached_retired_serial;
static uint64_t detached_old_window, detached_graphics;
static uint64_t detached_old_textures[3];
static int detached_published;
static int64_t detached_activate_until;
static int64_t detached_rollback_since;   /* (when a published preview first needed its way back; 0: none pending) */
static volatile LONG detached_capture_claim;

/* The presentation queue owns its length. The marker exists only until its receiver wakes and may dequeue. */
static SRWLOCK detached_idle_lock = SRWLOCK_INIT;
static const int *detached_idle_queue_length;
static SRWLOCK *detached_idle_queue_lock;
static const unsigned *detached_idle_queue_life;
static unsigned detached_idle_queue_instance;
static uint64_t detached_idle_window, detached_idle_generation;
static SRWLOCK *detached_trial_queue_lock;
static unsigned detached_trial_queue_instance;
static _Thread_local SRWLOCK *detached_received_queue, *detached_last_present_queue;
static _Thread_local unsigned detached_received_instance, detached_last_present_instance;
static _Thread_local uint64_t detached_last_present_window, detached_last_present_generation;
static int detached_idle_enabled;

/* present.queueWait (before f_834a3060's bl ReceiveLightMessageQueue): the presentation thread's wait on its queue is
   watched (its receive, which this thread makes next, takes the mark: nvn_detached_take_present_wait) */
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
static _Thread_local int detached_queue_wait_next;
#endif
int hos_site_present_queue_wait(Ctx *A64_NOESC c) {
    (void)c;
    HosThread *thread;
    int watch = __atomic_load_n(&detached_idle_enabled, __ATOMIC_ACQUIRE) && (thread = hos_self()) &&
                !strcmp(hos_thread_name(thread), "Presentation Thread");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_present_mark(watch);
#else
    detached_queue_wait_next = watch;
#endif
    return 0;
}
/* (nn_os_sync.c's ReceiveLightMessageQueue) whether this receive is the presentation thread's watched wait: the mark
   present.queueWait left for it, taken */
int nvn_detached_take_present_wait(void) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return hos_nvn_present_take();
#else
    const int watched = detached_queue_wait_next;
    detached_queue_wait_next = 0;
    return watched;
#endif
}

void nvn_detached_present_received(SRWLOCK *queue_lock, unsigned instance) {
    detached_received_queue = queue_lock;
    detached_received_instance = instance;
}

void nvn_detached_present_wait(const int *length, SRWLOCK *queue_lock, const unsigned *life) {
    AcquireSRWLockExclusive(&detached_idle_lock);
    detached_idle_queue_length = length;
    detached_idle_queue_lock = queue_lock;
    detached_idle_queue_life = life;
    detached_idle_queue_instance = life ? __atomic_load_n(life, __ATOMIC_RELAXED) : 0;
    const int same_source_queue = queue_lock && queue_lock == detached_last_present_queue &&
                                  detached_idle_queue_instance == detached_last_present_instance;
    detached_idle_window = same_source_queue ? detached_last_present_window : 0;
    detached_idle_generation = same_source_queue ? detached_last_present_generation : 0;
    ReleaseSRWLockExclusive(&detached_idle_lock);
}

/* Called while the native presentation thread is still inside its empty-queue wait. Both sets of
   descriptors remain allocated so already captured work can finish through the normal replay timeline. */
typedef struct {
    Ctx *context;
    const nvn_win *original;
    uint64_t graphics;
} DetachedPublication;

static void detached_publish(void *state, uint64_t generation) {
    const DetachedPublication *publication = state;
    Ctx *c = publication->context;
    const nvn_win *original = publication->original;
    detached_candidate->window.interval = original->interval;
    detached_candidate->window.next = original->next;
    recomp_store64(c, detached_owner + 0x70, h2g(&detached_candidate->window));
    for (int i = 0; i < 3; ++i) recomp_store64(c, detached_owner + 0x88 + i * 8, detached_candidate->window.tex[i]);
    recomp_store8(c, publication->graphics + 0x549, 1);
    detached_graphics = publication->graphics;
    detached_trial_queue_lock = detached_idle_queue_lock;
    detached_trial_queue_instance = detached_idle_queue_instance;
    detached_published = 1;
    detached_rollback_since = 0;
    __atomic_store_n(&detached_published_generation, generation, __ATOMIC_RELEASE);
}

int hos_defer_native_output_rebuild(Ctx *c) {
    if (!__atomic_load_n(&detached_published_generation, __ATOMIC_ACQUIRE) ||
        c->x[0] != detached_owner || !hos_mem_mapped(detached_owner, 0xc9) ||
        !recomp_load8(c, detached_owner + 0xc8)) return 0;
    __atomic_store_n(&detached_rebuild_pending, 1, __ATOMIC_RELEASE);
    return 1;
}

/* The game's framework object (its graphics at +0xd8), from its slot, the named location present.framework (0 in a build
   that names none, and the swap then does nothing) */
static uint64_t detached_framework(Ctx *c) {
    static uint64_t slot = 1;   /* (1: not looked up yet) */
    if (slot == 1) {
        const uint64_t *at = NULL;
        const char *const *names = hos_locations_resolved(&at);
        uint64_t found = 0;
        for (size_t i = 0; names && at && names[i]; ++i)
            if (!strcmp(names[i], "present.framework")) found = at[i];
        slot = found;
    }
    return slot && hos_mem_mapped(slot, 8) ? recomp_load64(c, slot) : 0;
}

static void detached_publish_at_acquire(Ctx *c, int may_restore) {
    const uint64_t candidate_window = h2g(&detached_candidate->window);
    const uint64_t serial = detached_candidate->textures[0].serial;
    const uint64_t current = recomp_load64(c, detached_owner + 0x70);
    const int native_rebuild = __atomic_load_n(&detached_rebuild_pending, __ATOMIC_ACQUIRE) ||
                               recomp_load8(c, detached_owner + 0xc8) || current != candidate_window;
    const int phase = rx_output_trial_phase(serial, detached_published && native_rebuild);
    if (detached_published) {
        if (phase != OUTPUT_TRIAL_EXPIRED) return;
        const int owns_window = current == candidate_window || current == detached_old_window;
        if (owns_window && !may_restore) return;
        for (int i = 0; i < 3; ++i) {
            const uint64_t alias = recomp_load64(c, detached_owner + 0x88 + i * 8);
            if (owns_window) {
                if (alias != detached_candidate->window.tex[i] && alias != detached_old_textures[i]) return;
            } else {
                for (int j = 0; j < 3; ++j)
                    if (alias == detached_candidate->window.tex[j]) return;
            }
        }
        if (owns_window) {
            recomp_store64(c, detached_owner + 0x70, detached_old_window);
            for (int i = 0; i < 3; ++i) recomp_store64(c, detached_owner + 0x88 + i * 8, detached_old_textures[i]);
            const uint64_t framework = detached_framework(c);
            if (framework && hos_mem_mapped(framework, 0xe0) && recomp_load64(c, framework + 0xd8) == detached_graphics &&
                hos_mem_mapped(detached_graphics, 0x54a) && recomp_load8(c, detached_graphics + 0x549) == 1)
                recomp_store8(c, detached_graphics + 0x549, 0);
        }
        __atomic_store_n(&detached_published_generation, 0, __ATOMIC_RELEASE);
        detached_published = 0;
        __atomic_store_n(&detached_rebuild_pending, 0, __ATOMIC_RELEASE);
        detached_retired = detached_candidate;
        detached_candidate = NULL;
        hos_log(owns_window ? "detached activation: restored 1280x720 at native acquisition" :
                              "detached activation: retired after the stock window was replaced");
        return;
    }
    if (phase == OUTPUT_TRIAL_EXPIRED || hos_now_ns() >= detached_activate_until) {
        detached_retired = detached_candidate;
        detached_candidate = NULL;
        hos_log("detached activation: refused before publication");
        return;
    }
    if (phase != OUTPUT_TRIAL_READY || current != detached_old_window ||
        recomp_load8(c, detached_owner + 0xc8) || recomp_load8(c, detached_owner + 0xaa) != 3) return;
    const nvn_win *original = hos_guest_range(current, sizeof *original);
    if (!original || !hos_mem_mapped(current, sizeof *original) || original->ntex != 3 || original->active != 3) return;
    for (int i = 0; i < 3; ++i) {
        detached_old_textures[i] = recomp_load64(c, detached_owner + 0x88 + i * 8);
        if (!detached_old_textures[i] || detached_old_textures[i] != original->tex[i]) return;
    }
    const uint64_t framework = detached_framework(c);
    if (!framework || !hos_mem_mapped(framework, 0xe0)) return;
    const uint64_t graphics = recomp_load64(c, framework + 0xd8);
    if (!graphics || !hos_mem_mapped(graphics, 0x54a) || recomp_load8(c, graphics + 0x549) != 0) return;
    DetachedPublication publication = {c, original, graphics};
    if (rx_output_trial_publish(serial, detached_publish, &publication))
        hos_log("detached activation: published 1024x576 at native acquisition");
}

/* A way back the native swap could not make within a second still ends the trial: its presents stop carrying the
   generation (the renderer drops a tagged present once its trial is gone) and the game's own rebuild is no longer held.
   The candidate stays allocated, and the rollback above keeps being tried without waiting, until the owner names none
   of its textures. */
static void detached_rollback_overdue(void) {
    if (!detached_published) {
        detached_rollback_since = 0;
        return;
    }
    const int64_t now = hos_now_ns();
    if (!detached_rollback_since) detached_rollback_since = now;
    if (now - detached_rollback_since < 1000000000LL || !__atomic_load_n(&detached_published_generation, __ATOMIC_ACQUIRE))
        return;
    rx_output_trial_phase(detached_candidate->textures[0].serial, 1);
    __atomic_store_n(&detached_published_generation, 0, __ATOMIC_RELEASE);
    __atomic_store_n(&detached_rebuild_pending, 0, __ATOMIC_RELEASE);
    hos_log("detached activation: native rollback did not land; presenting the preview window untagged");
}

/* present.preAcquire (before the instruction after f_81207a50's bl WaitEvent, x19 the receiver): the preview window is
   published at an idle acquisition, or swapped back (the rollback's guest writes above) */
void nvn_detached_pre_acquire(Ctx *c) {
    if (!__atomic_load_n(&detached_idle_enabled, __ATOMIC_ACQUIRE) || GetCurrentThreadId() != detached_boot_thread ||
        !detached_candidate) return;
    const uint64_t receiver = c->x[19];
    const int same_owner = receiver && hos_mem_mapped(receiver, 0x188) &&
                           recomp_load64(c, receiver + 0x180) == detached_owner;
    if (!same_owner && !detached_published) return;
    const int rollback = detached_published &&
        (__atomic_load_n(&detached_rebuild_pending, __ATOMIC_ACQUIRE) ||
         (hos_mem_mapped(detached_owner, 0xc9) &&
          recomp_load64(c, detached_owner + 0x70) != h2g(&detached_candidate->window)) ||
         rx_output_trial_phase(detached_candidate->textures[0].serial, 0) == OUTPUT_TRIAL_EXPIRED);
    if (detached_published && !rollback) return;
    const int64_t wait_until =
        rollback && __atomic_load_n(&detached_published_generation, __ATOMIC_ACQUIRE) ? hos_now_ns() + 50000000 : 0;
    for (;;) {
        AcquireSRWLockExclusive(&detached_idle_lock);
        if (detached_idle_queue_lock && TryAcquireSRWLockExclusive(detached_idle_queue_lock)) {
            const int same_life = __atomic_load_n(detached_idle_queue_life, __ATOMIC_ACQUIRE) == detached_idle_queue_instance;
            if (same_life && !*detached_idle_queue_length && hos_mem_mapped(detached_owner, 0xc9)) {
                const int same_queue = detached_idle_queue_lock == detached_trial_queue_lock &&
                                       detached_idle_queue_instance == detached_trial_queue_instance;
                const uint64_t generation = __atomic_load_n(&detached_published_generation, __ATOMIC_RELAXED);
                const int saw_candidate = generation && detached_idle_generation == generation &&
                                          detached_idle_window == h2g(&detached_candidate->window);
                if (detached_published) {
                    // The original queue incarnation can retire an already replaced window. A different
                    // receiver can restore the old owner only when this parked presenter just used its candidate.
                    if (same_queue || saw_candidate) detached_publish_at_acquire(c, same_owner || saw_candidate);
                } else if (same_owner && detached_idle_window == detached_original && !detached_idle_generation) {
                    detached_publish_at_acquire(c, 1);
                }
            }
            ReleaseSRWLockExclusive(detached_idle_queue_lock);
        }
        ReleaseSRWLockExclusive(&detached_idle_lock);
        if (!rollback || !detached_published || hos_now_ns() >= wait_until) break;
        // The main thread stops producing new work while the previous presentation finishes.
        const int away = hos_vcore_away();
        hos_sleep_ns(1000000);
        if (away) hos_vcore_back();
    }
    if (rollback) detached_rollback_overdue();
}

static void detached_probe_capture(Ctx *c, uint64_t owner, const nvn_win *win) {
    if (win->ntex != 3) return;
    const nvn_tex *t = win_tex(win, 0);
    if (!owner || !hos_mem_mapped(owner, 0xc9) || !t->pool || t->d.width != 1280 || t->d.height != 720 ||
        recomp_load64(c, owner + 0x70) != h2g(win) || recomp_load64(c, owner + 0xc0) != h2g(t->pool)) return;
    if (InterlockedCompareExchange(&detached_capture_claim, 1, 0)) return;
    detached_owner = owner;
    const char *test = getenv("RX_VK_OUTPUT_PREVIEW_TEST");
    detached_boot_addr = hos_output_boot_reserve(test && !strcmp(test, "reservation"), &detached_boot_bytes);
    if (!detached_boot_addr) {
        hos_log("detached window: boot reservation unavailable, continuing with stock output");
        return;
    }
    hos_log("detached window: boot reserved %llu guest bytes", (unsigned long long)detached_boot_bytes);
    detached_boot_thread = GetCurrentThreadId();
    detached_original = h2g(win);
    __atomic_store_n(&detached_idle_enabled, 1, __ATOMIC_RELEASE);
    __atomic_store_n(&detached_ui_state, OUTPUT_IDLE, __ATOMIC_RELEASE);
}

/* (longshot) present.preAcquire: the preview's publication and its way back, above */
int hos_site_present_pre_acquire(Ctx *A64_NOESC c) {
    nvn_detached_pre_acquire(c);
    return 0;
}

/* (longshot) present.windowMade (replace of f_8114e4f0's `blr x8` to nvnWindowInitialize, x0 the window, x19 its owner):
   the call made, then a window made of three 1280x720 textures records its owner, for the preview's swap */
int hos_site_present_window_made(Ctx *A64_NOESC c) {
    const uint64_t window = c->x[0], owner = c->x[19];
    hos_game_icall(c, c->x[8]);
    const nvn_win *win = window ? hos_guest_range(window, sizeof *win) : NULL;
    if ((uint32_t)c->x[0] == 1 && win && win->magic == NVN_MAGIC('W', 'I', 'N', 'D')) detached_probe_capture(c, owner, win);
    return 0;
}

static int detached_probe_stage(Ctx *c, const nvn_win *source) {
    if (source->ntex != 3 || source->active != 3) return 0;
    const nvn_pool *old_pool = win_tex(source, 0)->pool;
    if (!old_pool || old_pool->magic != NVN_MAGIC('P', 'O', 'O', 'L') || old_pool->mem != old_pool->gpu ||
        old_pool->flags != 0x21 || old_pool->size != 11796480) return 0;
    nvn_texdesc desc[3];
    uint64_t offsets[3], bytes = 0;
    for (int i = 0; i < 3; ++i) {
        const nvn_tex *t = win_tex(source, i);
        if (t->pool != old_pool || t->d.width != 1280 || t->d.height != 720 || t->d.format != NVN_FORMAT_RGBA8 ||
            t->d.target != NVN_TEXTURE_TARGET_2D || t->d.depth != 1 || t->d.levels != 1 || t->d.flags != 1 ||
            t->d.samples > 1 || t->d.pkg_block_h || !t->serial) return 0;
        desc[i] = t->d;
        desc[i].width = 1024;
        desc[i].height = 576;
        nvn_texlayout layout;
        nvn_tex_layout(&desc[i], &layout);
        bytes = (bytes + layout.align - 1) & ~((uint64_t)layout.align - 1);
        offsets[i] = bytes;
        bytes += layout.size;
    }
    bytes = (bytes + 4095) & ~4095ULL;
    const uint64_t addr = detached_boot_addr, total = bytes + 4096;
    if (total > detached_boot_bytes || !hos_mem_mapped(addr, total) ||
        (addr < old_pool->mem + old_pool->size && old_pool->mem < addr + total)) return 0;
    detached_window *trial = hos_guest_range(addr, total);
    if (!trial) return 0;

    const Ctx saved = *c;
    hos_guest_fill(addr, 0, sizeof *trial);
    trial->pool_builder.mem = addr + 4096;
    trial->pool_builder.size = bytes;
    trial->pool_builder.flags = old_pool->flags;
    c->x[0] = h2g(&trial->pool);
    c->x[1] = h2g(&trial->pool_builder);
    n_nvnMemoryPoolInitialize(c, &detached_descriptor_only);
    if (!c->x[0]) goto refused;
    for (int i = 0; i < 3; ++i) {
        trial->tex_builder.d = desc[i];
        trial->tex_builder.pool = &trial->pool;
        trial->tex_builder.off = offsets[i];
        trial->win_builder.tex[i] = h2g(&trial->textures[i]);
        c->x[0] = trial->win_builder.tex[i];
        c->x[1] = h2g(&trial->tex_builder);
        n_nvnTextureInitialize(c, &detached_descriptor_only);
        if (!c->x[0]) goto refused;
        trial->textures[i].output_preview = (uint8_t)(i + 1);
    }
    trial->win_builder.ntex = 3;
    trial->win_builder.interval = source->interval;
    c->x[0] = h2g(&trial->window);
    c->x[1] = h2g(&trial->win_builder);
    n_nvnWindowInitialize(c, NULL);
    if (!c->x[0]) goto refused;
    c->x[0] = h2g(&trial->window);
    c->x[1] = c->x[2] = 0;
    c->x[3] = 1024;
    c->x[4] = 576;
    n_nvnWindowSetCrop(c, NULL);
    if (!rx_output_preview_stage(trial->textures)) goto refused;

    hos_gpu_track(trial->pool.gpu, trial->pool.size, 1);
    for (int i = 0; i < 3; ++i) {
        live_put(&trial->textures[i]);
        rx_nvn_texture_created(&trial->textures[i]);
    }
    detached_old_window = h2g(source);
    detached_candidate = trial;
    detached_activate_until = hos_now_ns() + 2000000000LL;
    *c = saved;
    hos_log("detached activation: queued serial %llu", (unsigned long long)trial->textures[0].serial);
    return 1;

refused:
    *c = saved;
    return 0;  /* The reserved descriptors were never registered. */
}

int nvn_output_preview_request(uint32_t width, uint32_t height) {
    if (width != 1024 || height != 576) return 0;
    int idle = OUTPUT_IDLE;
    return __atomic_compare_exchange_n(&detached_ui_state, &idle, OUTPUT_REQUESTED, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED);
}

/* The guest's applet poll runs on the allocating thread even with a separate Presentation Thread. */
void nvn_output_preview_poll(Ctx *c) {
    if (!__atomic_load_n(&detached_idle_enabled, __ATOMIC_ACQUIRE) || GetCurrentThreadId() != detached_boot_thread) return;
    if (detached_candidate && !detached_published &&
        (hos_now_ns() >= detached_activate_until ||
         rx_output_trial_phase(detached_candidate->textures[0].serial, 0) == OUTPUT_TRIAL_EXPIRED)) {
        detached_retired = detached_candidate;
        detached_candidate = NULL;
        hos_log("detached activation: refused before publication");
    }
    if (detached_retired) {
        const Ctx saved = *c;
        if (!detached_retired_serial) {
            detached_retired_serial = detached_retired->textures[2].serial;
            for (int i = 0; i < 3; ++i) {
                c->x[0] = h2g(&detached_retired->textures[i]);
                n_nvnTextureFinalize(c, NULL);
            }
            *c = saved;
            return;
        }
        if (!rx_output_preview_retired(detached_retired_serial)) return;
        c->x[0] = h2g(&detached_retired->pool);
        n_nvnMemoryPoolFinalize(c, NULL);
        *c = saved;
        detached_retired = NULL;
        detached_retired_serial = 0;
        if (hos_mem_mapped(detached_owner, 0xc9) && recomp_load64(c, detached_owner + 0x70) == detached_original &&
            !recomp_load8(c, detached_owner + 0xc8))
            __atomic_store_n(&detached_ui_state, OUTPUT_IDLE, __ATOMIC_RELEASE);
        hos_log("detached activation: released trial storage");
    }
    int requested = OUTPUT_REQUESTED;
    if (!__atomic_compare_exchange_n(&detached_ui_state, &requested, OUTPUT_UNAVAILABLE, 0,
                                     __ATOMIC_ACQUIRE, __ATOMIC_RELAXED)) return;
    const nvn_win *win = hos_guest_range(detached_original, sizeof *win);
    if (!win || !hos_mem_mapped(detached_original, sizeof *win) || win->magic != NVN_MAGIC('W', 'I', 'N', 'D') ||
        !hos_mem_mapped(detached_owner, 0xc9) || recomp_load64(c, detached_owner + 0x70) != detached_original ||
        recomp_load8(c, detached_owner + 0xc8)) return;  /* The stock window was rebuilt. */
    if (!detached_probe_stage(c, win)) {
        __atomic_store_n(&detached_ui_state, OUTPUT_IDLE, __ATOMIC_RELEASE);
        hos_log("detached window: requested stage did not qualify");
    }
}

/* The preview's publication and per-thread queue identity stay with the host. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static const nvn_tex *present_texture(const nvn_win *o, const uint64_t *slot, uint64_t *preview) {
    if (__atomic_load_n(&detached_idle_enabled, __ATOMIC_ACQUIRE)) {
        uint64_t generation = __atomic_load_n(&detached_published_generation, __ATOMIC_ACQUIRE);
        if (o != &((const detached_window *)GP(detached_boot_addr))->window) generation = 0;
        detached_last_present_window = h2g(o);
        detached_last_present_generation = generation;
        detached_last_present_queue = detached_received_queue;
        detached_last_present_instance = detached_received_instance;
        *preview = generation;
    }
    /* A detached publication can change the slot. Load it after the acquire. */
    const uint64_t address = slot ? *slot : 0;
    const nvn_tex *texture = address ? hos_guest_range(address, sizeof *texture) : NULL;
    if (!texture) *preview = address;
    return texture;
}
static void present_completed(const int64_t *phases) {
    extern volatile LONG64 hos_present_count;
    InterlockedIncrement64(&hos_present_count);
    hos_vi_native_presented(phases);
}
static const hos_nvn_present_host present_host = {
    hos_now_ns, held_flush, hos_vcore_away, hos_vcore_back,
    present_texture, rx_nvn_present, rx_nvn_present_trial, present_completed,
};
#endif
NV(nvnQueuePresentTexture) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_win *o = window_object(c, 1);
#else
    nvn_win *o = (nvn_win *)P(1);
#endif
    const int i = I(2);
    if (i < 0 || i >= o->ntex) die("present of window texture %d", i);
    HOS_CHAIN(HOS_CHAIN_PRESENT, (uint64_t)i);
#ifdef TRACY_ENABLE
    HT_FRAME();   /* (LONGSHOT_TRACY: a frame ends where the game presents) */
    HT_ZONE(tz, "nvnQueuePresentTexture");
#endif
    const int trace = hos_vi_present_trace_enabled();
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    uint64_t bad_texture;
    if (!hos_nvn_present(o, i, trace, &present_host, &bad_texture)) {
        if (!bad_texture) die("window texture %d", i);
        else die("guest memory %#llx + %#llx is outside the guest window",
                 (unsigned long long)bad_texture, (unsigned long long)sizeof(nvn_tex));
    }
#else
    int64_t phases[4] = {0};
    if (trace) phases[0] = hos_now_ns();
    held_flush();   /* (a present flushes the queue) */
    {
        const int away = hos_vcore_away();
        if (trace) phases[1] = hos_now_ns();
        uint64_t preview = 0;
        if (__atomic_load_n(&detached_idle_enabled, __ATOMIC_ACQUIRE)) {
            preview = __atomic_load_n(&detached_published_generation, __ATOMIC_ACQUIRE);
            if (o != &((const detached_window *)GP(detached_boot_addr))->window) preview = 0;
            detached_last_present_window = h2g(o);
            detached_last_present_generation = preview;
            detached_last_present_queue = detached_received_queue;
            detached_last_present_instance = detached_received_instance;
        }
        if (preview)
            rx_nvn_present_trial(win_tex(o, i), o->crop, preview);
        else
            rx_nvn_present(win_tex(o, i), o->crop);
        if (trace) phases[2] = hos_now_ns();
        if (away) hos_vcore_back();
        if (trace) phases[3] = hos_now_ns();
    }
    o->presents++;
    extern volatile LONG64 hos_present_count;   /* display.c */
    InterlockedIncrement64(&hos_present_count);
    hos_vi_native_presented(phases);
#endif
}

/* ---- NVN2 (mkw-recomp): what the Switch 2's NVN adds, as MKW uses it ---- */

/* program builders: {device, stage count, NVNshaderData* (16-byte entries)}; the program takes the stages at
   InitializeFromBuilder */
static nvn_prog_builder *program_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_prog_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_prog_builder)) die("invalid program builder");
    return (nvn_prog_builder *)p;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnProgramBuilderSetDefaults) { hos_nvn_builder_init(program_builder(c, 0)); }
NV(nvnProgramBuilderSetDevice) { hos_nvn_builder_device(program_builder(c, 0), P(1)); }
NV(nvnProgramBuilderSetShaders) { hos_nvn_builder_shaders(program_builder(c, 0), I(1), U64(2)); }
#else
NV(nvnProgramBuilderSetDefaults) { memset(program_builder(c, 0), 0, sizeof(nvn_prog_builder)); }
NV(nvnProgramBuilderSetDevice) { program_builder(c, 0)->dev = P(1); }
NV(nvnProgramBuilderSetShaders) {
    nvn_prog_builder *b = program_builder(c, 0);
    b->n = I(1);
    b->data = U64(2);
}
#endif
NV(nvnProgramInitializeFromBuilder) {
    const nvn_prog_builder *b = program_builder(c, 1);
    nvn_prog *o = program_object(c);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET(set_shaders(o, 0, 0, 16, b));
#else
    init_program(o);
    RET(b->data ? set_shaders(o, b->n, b->data, 16, NULL) : 1);
#endif
}

/* command buffer modes the replay has no use for */
NV(nvnCommandBufferSetRecordingMode) {}
NV(nvnCommandBufferSetComputeOverlapMode) {}

/* Native images: the graphics system's display buffers (nn::gs), which the game's window textures are made from.
   The graphics system is not emulated (nn_gs.c: no handles), so a native image is a linear texture of the display's
   size in memory of its own, NVN_WINDOW_W x NVN_WINDOW_H; the replay presents it like any window texture. Builder:
   {device, format, permission, handle}. */
#define NVN_WINDOW_W 1920
#define NVN_WINDOW_H 1080
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static nvn_native_image_builder *image_builder(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_native_image_builder));
    if (!p || (uintptr_t)p % _Alignof(nvn_native_image_builder)) die("invalid native image builder");
    return p;
}
static nvn_native_image *image_object(Ctx *c, int i) {
    void *p = PN(i, sizeof(nvn_native_image));
    if (!p || (uintptr_t)p % _Alignof(nvn_native_image)) die("invalid native image");
    return p;
}
NV(nvnNativeImageBuilderSetDefaults) { hos_nvn_image_defaults(image_builder(c, 0)); }
NV(nvnNativeImageBuilderSetDevice) { hos_nvn_image_device(image_builder(c, 0), P(1)); }
NV(nvnNativeImageBuilderSetFormat) { hos_nvn_image_format(image_builder(c, 0), I(1)); }
NV(nvnNativeImageBuilderSetMemoryPermission) { hos_nvn_image_permission(image_builder(c, 0), I(1)); }
NV(nvnNativeImageBuilderSetNativeImageHandle) { hos_nvn_image_handle(image_builder(c, 0), U64(1)); }
NV(nvnNativeImageBuilderGetDevice) { RETP(hos_nvn_image_get_device(image_builder(c, 0))); }
NV(nvnNativeImageBuilderGetFormat) { RET((uint32_t)hos_nvn_image_get_format(image_builder(c, 0))); }
NV(nvnNativeImageBuilderGetMemoryPermission) { RET((uint32_t)hos_nvn_image_get_permission(image_builder(c, 0))); }
NV(nvnNativeImageBuilderGetNativeImageHandle) { RET(hos_nvn_image_get_handle(image_builder(c, 0))); }
NV(nvnNativeImageFinalize) { hos_nvn_image_finalize(image_object(c, 0)); }
#else
NV(nvnNativeImageBuilderSetDefaults) {
    nvn_native_image_builder *b = (nvn_native_image_builder *)P(0);
    void *dev = b->dev;
    memset(b, 0, sizeof *b);
    b->dev = dev;
    b->format = NVN_FORMAT_RGBA8;
}
NV(nvnNativeImageBuilderSetDevice) { ((nvn_native_image_builder *)P(0))->dev = P(1); }
NV(nvnNativeImageBuilderSetFormat) { ((nvn_native_image_builder *)P(0))->format = I(1); }
NV(nvnNativeImageBuilderSetMemoryPermission) { ((nvn_native_image_builder *)P(0))->permission = I(1); }
NV(nvnNativeImageBuilderSetNativeImageHandle) { ((nvn_native_image_builder *)P(0))->handle = U64(1); }
NV(nvnNativeImageBuilderGetDevice) { RETP(((const nvn_native_image_builder *)P(0))->dev); }
NV(nvnNativeImageBuilderGetFormat) { RET((uint32_t)((const nvn_native_image_builder *)P(0))->format); }
NV(nvnNativeImageBuilderGetMemoryPermission) { RET((uint32_t)((const nvn_native_image_builder *)P(0))->permission); }
NV(nvnNativeImageBuilderGetNativeImageHandle) { RET(((const nvn_native_image_builder *)P(0))->handle); }
NV(nvnNativeImageFinalize) { ((nvn_native_image *)P(0))->magic = 0; }
#endif
NV(nvnNativeImageInitialize) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_native_image_builder *b = image_builder(c, 1);
    nvn_native_image *o = image_object(c, 0);
    hos_nvn_image_init(o, b, hos_region_alloc, hos_gpu_track);
#else
    const nvn_native_image_builder *b = (const nvn_native_image_builder *)P(1);
    nvn_native_image *o = (nvn_native_image *)P(0);
    uint64_t hos_region_alloc(uint64_t size, uint64_t align);   /* hos_mem.c */
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('N', 'I', 'M', 'G');
    o->format = b->format, o->width = NVN_WINDOW_W, o->height = NVN_WINDOW_H;
    o->size = (uint64_t)NVN_WINDOW_W * NVN_WINDOW_H * 4;
    o->storage = hos_region_alloc(o->size, 0x10000);
    if (o->storage) hos_gpu_track(o->storage, o->size, 1);
#endif
    hos_log("nvn: native image %dx%d format %#x (handle %#llx) at %#llx", o->width, o->height, o->format,
            (unsigned long long)b->handle, (unsigned long long)o->storage);
    RET(o->storage != 0);
}
/* nvnTextureInitializeFromNativeImage(NVNtexture*, NVNnativeImage*): a pitch-linear 2D render target over it */
NV(nvnTextureInitializeFromNativeImage) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const nvn_native_image *img = image_object(c, 1);
    RET(hos_nvn_image_texture(texture_object(c, 0), img, &texture_host, NULL));
#else
    const nvn_native_image *img = (const nvn_native_image *)P(1);
    nvn_tex *o = TX(P(0));
    if (o->magic == NVN_MAGIC('T', 'E', 'X', 0) && o->serial) {
        live_del(o);
        rx_nvn_texture_released(o);
    }
    memset(o, 0, sizeof *o);
    o->magic = NVN_MAGIC('T', 'E', 'X', 0);
    o->d.target = NVN_TEXTURE_TARGET_2D;
    o->d.format = img->format;
    o->d.flags = NVN_TEXTURE_FLAGS_DISPLAY | NVN_TEXTURE_FLAGS_LINEAR_RENDER_TARGET;
    o->d.width = (uint32_t)img->width, o->d.height = (uint32_t)img->height, o->d.depth = o->d.levels = 1;
    o->d.stride = (uint32_t)img->width * 4;
    o->d.swizzle_r = 2, o->d.swizzle_g = 3, o->d.swizzle_b = 4, o->d.swizzle_a = 5;
    nvn_tex_layout(&o->d, &o->L);
    o->gpu = img->storage;
    o->serial = new_serial();
    live_put(o);
    rx_nvn_texture_created(o);
    RET(img->magic == NVN_MAGIC('N', 'I', 'M', 'G'));
#endif
}
/* nvnSyncInitializeFromNativeSyncHandle(NVNsync*, NVNdevice*, nn::gs::NativeSyncHandle): signaled */
NV(nvnSyncInitializeFromNativeSyncHandle) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_sync_init(sync_object(c, 0), 1);
#else
    nvn_sync *s = (nvn_sync *)P(0);
    s->magic = NVN_MAGIC('S', 'Y', 'N', 'C'), s->fenced = 3, s->fence = 0;
#endif
    RET(1);
}

/* nvnTextureGetSparseTileLayout(NVNtexture const*, NVNtextureSparseTileLayout* {int numTiledLevels, tileWidth,
   tileHeight, tileDepth, reserved[4]}): 64 KiB tiles, shaped by the format's bytes per block (128 x 128 texels at
   4 bytes); the levels at least one tile in size are tiled, the rest live in the mip tail. With nothing written the
   game sized its tile table 0 and read through a null table. */
NV(nvnTextureGetSparseTileLayout) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const hos_nvn_sparse layout = hos_nvn_sparse_layout(&texture_object(c, 0)->d);
    void *sparse_out = PN(1, sizeof layout);
    if (!sparse_out) die("missing sparse texture layout");
    memcpy(sparse_out, &layout, sizeof layout);
#else
    const nvn_tex *t = CTX(P(0));
    int bw = 1, bh = 1;
    const int bpb = nvn_fmt_bpb(t->d.format, &bw, &bh);
    int tw = 128, th = 128;   /* (in blocks: 64 KiB / bpb, as square as a power of two allows) */
    switch (bpb) {
    case 1: tw = 256, th = 256; break;
    case 2: tw = 256, th = 128; break;
    case 8: tw = 128, th = 64; break;
    case 16: tw = 64, th = 64; break;
    }
    tw *= bw, th *= bh;
    int levels = 0;
    for (uint32_t l = 0, w = t->d.width, h = t->d.height; l < t->d.levels; l++, w = w > 1 ? w / 2 : 1, h = h > 1 ? h / 2 : 1)
        if (w >= (uint32_t)tw && h >= (uint32_t)th) levels++;
    int32_t *out = (int32_t *)P(1);
    memset(out, 0, 32);
    out[0] = levels, out[1] = tw, out[2] = th, out[3] = 1;
#endif
}


/* queue and command buffer settings and debug annotations with no effect on the replay */
NV(nvnQueueBuilderSetPrimaryQueue) {}
NV(nvnQueueBuilderSetQueuePriority) {}
NV(nvnCommandBufferSetGraphicsWorkloadPriority) {}
NV(nvnCommandBufferSetComputeWorkloadPriority) {}
NV(nvnCommandBufferInsertDebugMarkerGraphics) {}
NV(nvnCommandBufferInsertDebugMarkerCompute) {}
NV(nvnCommandBufferPushDebugGroupGraphics) {}
NV(nvnCommandBufferPushDebugGroupCompute) {}
NV(nvnCommandBufferPopDebugGroupGraphics) {}
NV(nvnCommandBufferPopDebugGroupCompute) {}


NV(nvnTextureGetMemoryPool) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RETP(hos_nvn_texture_get_pool(texture_object(c, 0)));
#else
    RETP(CTX(P(0))->pool);
#endif
}
NV(nvnTextureBuilderGetMemoryPool) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RETP(hos_nvn_tb_get_pool(texture_builder(c, 0)));
#else
    RETP(CTB(P(0))->pool);
#endif
}
/* Buffer builder queries */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnBufferBuilderGetMemoryPool) { RETP(hos_nvn_bb_pool(buffer_builder(c, 0))); }
NV(nvnBufferBuilderGetMemoryOffset) { RET((uint64_t)hos_nvn_bb_offset(buffer_builder(c, 0))); }
NV(nvnBufferBuilderGetSize) { RET(hos_nvn_bb_size(buffer_builder(c, 0))); }
#else
NV(nvnBufferBuilderGetMemoryPool) { RETP(((const nvn_buffer_builder *)P(0))->pool); }
NV(nvnBufferBuilderGetMemoryOffset) { RET((uint64_t)((const nvn_buffer_builder *)P(0))->off); }
NV(nvnBufferBuilderGetSize) { RET(((const nvn_buffer_builder *)P(0))->size); }
#endif
/* Descriptor pool queries */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
NV(nvnTexturePoolGetMemoryPool) { RETP(hos_nvn_descriptor_memory(descriptor_pool(c))); }
NV(nvnTexturePoolGetMemoryOffset) { RET((uint64_t)hos_nvn_descriptor_offset(descriptor_pool(c))); }
NV(nvnTexturePoolGetSize) { RET((uint32_t)hos_nvn_descriptor_count(descriptor_pool(c))); }
NV(nvnSamplerPoolGetMemoryPool) { RETP(hos_nvn_descriptor_memory(descriptor_pool(c))); }
NV(nvnSamplerPoolGetMemoryOffset) { RET((uint64_t)hos_nvn_descriptor_offset(descriptor_pool(c))); }
NV(nvnSamplerPoolGetSize) { RET((uint32_t)hos_nvn_descriptor_count(descriptor_pool(c))); }
#else
NV(nvnTexturePoolGetMemoryPool) { RETP(((const nvn_dpool *)P(0))->pool); }
NV(nvnTexturePoolGetMemoryOffset) { RET((uint64_t)((const nvn_dpool *)P(0))->off); }
NV(nvnTexturePoolGetSize) { RET((uint32_t)((const nvn_dpool *)P(0))->n); }
NV(nvnSamplerPoolGetMemoryPool) { RETP(((const nvn_dpool *)P(0))->pool); }
NV(nvnSamplerPoolGetMemoryOffset) { RET((uint64_t)((const nvn_dpool *)P(0))->off); }
NV(nvnSamplerPoolGetSize) { RET((uint32_t)((const nvn_dpool *)P(0))->n); }
#endif
NV(nvnWindowGetNumTextures) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    RET((uint32_t)hos_nvn_window_count(window_object(c, 0)));
#else
    RET((uint32_t)((const nvn_win *)P(0))->ntex);
#endif
}


/* GPU-driven draws (NVN2): the arguments are read at replay, after the GPU's writes reached memory */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void draw_indirect(Ctx *c, int indexed, int multi) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_indirect(cmd_host(o), o, c->x, indexed, multi, cmd_grow_rec);
}
NV(nvnCommandBufferDrawArraysIndirect) { draw_indirect(c, 0, 0); }
NV(nvnCommandBufferDrawElementsIndirect) { draw_indirect(c, 1, 0); }
NV(nvnCommandBufferMultiDrawArraysIndirectCount) { draw_indirect(c, 0, 1); }
NV(nvnCommandBufferMultiDrawElementsIndirectCount) { draw_indirect(c, 1, 1); }
NV(nvnCommandBufferDispatchComputeIndirect) {
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_dispatch(cmd_host(o), o, c->x, 1, cmd_grow_rec);
}
#else
static void draw_indirect(Ctx *c, int indexed, int prim, int itype, uint64_t ibuf, uint64_t indirect, uint64_t count_addr,
                          int max, int stride) {
    nvn_p_draw_indirect *r = REC(cmd_object(c), NOP_DRAW_INDIRECT, nvn_p_draw_indirect);
    r->indexed = indexed, r->prim = prim, r->itype = itype, r->max = max, r->stride = stride;
    r->ibuf = ibuf, r->indirect = indirect, r->count_addr = count_addr;
}
/* DrawArraysIndirect(cmd, prim, indirect); DrawElementsIndirect(cmd, prim, index type, index buffer, indirect) */
NV(nvnCommandBufferDrawArraysIndirect) { draw_indirect(c, 0, I(1), 0, 0, U64(2), 0, 1, 16); }
NV(nvnCommandBufferDrawElementsIndirect) { draw_indirect(c, 1, I(1), I(2), U64(3), U64(4), 0, 1, 20); }
/* MultiDraw*IndirectCount(cmd, prim, [index type, index buffer,] indirect, count address, max draws, stride) */
NV(nvnCommandBufferMultiDrawArraysIndirectCount) { draw_indirect(c, 0, I(1), 0, 0, U64(2), U64(3), I(4), I(5)); }
NV(nvnCommandBufferMultiDrawElementsIndirectCount) { draw_indirect(c, 1, I(1), I(2), U64(3), U64(4), U64(5), I(6), I(7)); }
NV(nvnCommandBufferDispatchComputeIndirect) { REC(cmd_object(c), NOP_DISPATCH_INDIRECT, nvn_p_dispatch_indirect)->addr = U64(1); }
#endif
/* mesh shading: recorded for the Vulkan replay (VK_EXT_mesh_shader); the WebGPU one has none and leaves it out */
static void draw_mesh(Ctx *c, int kind) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    nvn_cmd *o = cmd_object(c);
    hos_nvn_record_mesh(cmd_host(o), o, c->x, kind, cmd_grow_rec);
#else
    nvn_p_draw_mesh *r = REC(cmd_object(c), NOP_DRAW_MESH, nvn_p_draw_mesh);
    memset(r, 0, sizeof *r);
    r->kind = kind;
    if (kind == 0) r->x = I(1), r->y = I(2), r->z = I(3);
    else if (kind == 1) r->indirect = U64(1), r->max = 1;
    else r->indirect = U64(1), r->count_addr = U64(2), r->max = I(3), r->stride = I(4);
#endif
    static volatile LONG64 n;
    const LONG64 k = InterlockedIncrement64(&n);
    if (k <= 3 || k % 20000 == 0)
        hos_log("nvn: DrawMeshTasks%s: %lld so far (x1 %#llx x2 %#llx x3 %#llx x4 %#llx)",
                kind == 0 ? "" : kind == 1 ? "Indirect" : " (multi, indirect count)", (long long)k,
                (unsigned long long)c->x[1], (unsigned long long)c->x[2], (unsigned long long)c->x[3],
                (unsigned long long)c->x[4]);
}
NV(nvnCommandBufferDrawMeshTasks) { draw_mesh(c, 0); }
NV(nvnCommandBufferDrawMeshTasksIndirect) { draw_mesh(c, 1); }
NV(nvnCommandBufferMultiDrawMeshTasksIndirectCount) { draw_mesh(c, 2); }
/* state the replay does without: variable rate shading, the geometry pipeline's mode, stencil culling */
NV(nvnCommandBufferBindShadingRateImage) {}
NV(nvnCommandBufferShadingRateImagePalette) {}
NV(nvnCommandBufferSetGeometryProcessingMode) {}
NV(nvnCommandBufferSetStencilCullCriteria) {}


/* images share the texture pool's ids: the replay finds an image's texture as it finds a texture's */
NV(nvnTexturePoolRegisterImage) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    register_texture_descriptor(c);
#else
    rx_nvn_register_texture(I(1), (const nvn_tex *)P(2), (const nvn_view *)P(3));
#endif
}

/* ---- the procs ---- */
typedef struct { const char *name; void (*fn)(Ctx *, void *); } nvn_impl;
/* Register-only handlers can be host-call targets themselves. Each name
   still gets its own guest address, even when the handler is shared. */
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
_Static_assert(offsetof(Ctx, x) == 0 && sizeof(((Ctx *)0)->x[0]) == 8 && _Alignof(Ctx) >= _Alignof(uint64_t),
               "NVN guest register prefix");
#define NVN_REGISTERS(name, handler) {#name, hos_nvn_guest_##handler}
#else
#define NVN_REGISTERS(name, handler) {#name, n_##name}
#endif
static const nvn_impl impls[] = {
/* One entry per NV() above, in the same order in both builds. */
    {"nvnDeviceBuilderSetDefaults", n_nvnDeviceBuilderSetDefaults},
    {"nvnDeviceBuilderSetFlags", n_nvnDeviceBuilderSetFlags},
    {"nvnDeviceInitialize", n_nvnDeviceInitialize},
    {"nvnDeviceFinalize", n_nvnDeviceFinalize},
    {"nvnDeviceGetProcAddress", n_nvnDeviceGetProcAddress},
    {"nvnDeviceGetInteger", n_nvnDeviceGetInteger},
    NVN_REGISTERS(nvnDeviceRegisterFastClearColor, zero),
    NVN_REGISTERS(nvnDeviceRegisterFastClearColori, zero),
    NVN_REGISTERS(nvnDeviceRegisterFastClearColorui, zero),
    NVN_REGISTERS(nvnDeviceRegisterFastClearDepth, zero),
    NVN_REGISTERS(nvnDeviceGetImageHandle, image_handle),
    NVN_REGISTERS(nvnDeviceGetTextureHandle, texture_handle),
    NVN_REGISTERS(nvnDeviceGetTexelFetchHandle, image_handle),
    NVN_REGISTERS(nvnDeviceGetSeparateTextureHandle, image_handle),
    NVN_REGISTERS(nvnDeviceGetSeparateSamplerHandle, sampler_handle),
    NVN_REGISTERS(nvnDeviceInstallDebugCallback, preserve),
    {"nvnDeviceSetWindowOriginMode", n_nvnDeviceSetWindowOriginMode},
    {"nvnDeviceSetDepthMode", n_nvnDeviceSetDepthMode},
    {"nvnDeviceGetWindowOriginMode", n_nvnDeviceGetWindowOriginMode},
    {"nvnDeviceGetDepthMode", n_nvnDeviceGetDepthMode},
    NVN_REGISTERS(nvnDeviceFinalizeCommandHandle, preserve),
    {"nvnDeviceGetCurrentTimestampInNanoseconds", n_nvnDeviceGetCurrentTimestampInNanoseconds},
    {"nvnDeviceGetTimestampInNanoseconds", n_nvnDeviceGetTimestampInNanoseconds},
    NVN_REGISTERS(nvnDeviceSetDebugLabel, preserve),
    NVN_REGISTERS(nvnDeviceIsExternalDebuggerAttached, zero),
    NVN_REGISTERS(nvnDeviceSetIntermediateShaderCache, preserve),
    {"nvnMemoryPoolBuilderSetDefaults", n_nvnMemoryPoolBuilderSetDefaults},
    {"nvnMemoryPoolBuilderSetDevice", n_nvnMemoryPoolBuilderSetDevice},
    {"nvnMemoryPoolBuilderSetStorage", n_nvnMemoryPoolBuilderSetStorage},
    {"nvnMemoryPoolBuilderSetFlags", n_nvnMemoryPoolBuilderSetFlags},
    {"nvnMemoryPoolInitialize", n_nvnMemoryPoolInitialize},
    {"nvnMemoryPoolFinalize", n_nvnMemoryPoolFinalize},
    {"nvnMemoryPoolGetFlags", n_nvnMemoryPoolGetFlags},
    {"nvnMemoryPoolGetSize", n_nvnMemoryPoolGetSize},
    {"nvnMemoryPoolMap", n_nvnMemoryPoolMap},
    {"nvnMemoryPoolGetBufferAddress", n_nvnMemoryPoolGetBufferAddress},
    NVN_REGISTERS(nvnMemoryPoolFlushMappedRange, preserve),
    {"nvnMemoryPoolInvalidateMappedRange", n_nvnMemoryPoolInvalidateMappedRange},
    NVN_REGISTERS(nvnMemoryPoolSetDebugLabel, preserve),
    {"nvnMemoryPoolMapVirtual", n_nvnMemoryPoolMapVirtual},
    {"nvnBufferBuilderSetDevice", n_nvnBufferBuilderSetDevice},
    {"nvnBufferBuilderSetDefaults", n_nvnBufferBuilderSetDefaults},
    {"nvnBufferBuilderSetStorage", n_nvnBufferBuilderSetStorage},
    {"nvnBufferInitialize", n_nvnBufferInitialize},
    {"nvnBufferFinalize", n_nvnBufferFinalize},
    {"nvnBufferMap", n_nvnBufferMap},
    {"nvnBufferGetAddress", n_nvnBufferGetAddress},
    {"nvnBufferGetMemoryPool", n_nvnBufferGetMemoryPool},
    {"nvnBufferGetMemoryOffset", n_nvnBufferGetMemoryOffset},
    {"nvnBufferGetSize", n_nvnBufferGetSize},
    NVN_REGISTERS(nvnBufferFlushMappedRange, preserve),
    {"nvnBufferInvalidateMappedRange", n_nvnBufferInvalidateMappedRange},
    NVN_REGISTERS(nvnBufferSetDebugLabel, preserve),
    {"nvnTexturePoolInitialize", n_nvnTexturePoolInitialize},
    NVN_REGISTERS(nvnTexturePoolFinalize, preserve),
    NVN_REGISTERS(nvnTexturePoolSetDebugLabel, preserve),
    {"nvnTexturePoolRegisterTexture", n_nvnTexturePoolRegisterTexture},
    {"nvnSamplerPoolInitialize", n_nvnSamplerPoolInitialize},
    NVN_REGISTERS(nvnSamplerPoolFinalize, preserve),
    NVN_REGISTERS(nvnSamplerPoolSetDebugLabel, preserve),
    {"nvnSamplerPoolRegisterSampler", n_nvnSamplerPoolRegisterSampler},
    {"nvnTextureBuilderSetDefaults", n_nvnTextureBuilderSetDefaults},
    {"nvnTextureBuilderSetDevice", n_nvnTextureBuilderSetDevice},
    {"nvnTextureBuilderSetFlags", n_nvnTextureBuilderSetFlags},
    {"nvnTextureBuilderSetTarget", n_nvnTextureBuilderSetTarget},
    {"nvnTextureBuilderSetWidth", n_nvnTextureBuilderSetWidth},
    {"nvnTextureBuilderSetHeight", n_nvnTextureBuilderSetHeight},
    {"nvnTextureBuilderSetDepth", n_nvnTextureBuilderSetDepth},
    {"nvnTextureBuilderSetSize1D", n_nvnTextureBuilderSetSize1D},
    {"nvnTextureBuilderSetSize2D", n_nvnTextureBuilderSetSize2D},
    {"nvnTextureBuilderSetSize3D", n_nvnTextureBuilderSetSize3D},
    {"nvnTextureBuilderSetLevels", n_nvnTextureBuilderSetLevels},
    {"nvnTextureBuilderSetFormat", n_nvnTextureBuilderSetFormat},
    {"nvnTextureBuilderSetDepthStencilMode", n_nvnTextureBuilderSetDepthStencilMode},
    {"nvnTextureBuilderSetSwizzle", n_nvnTextureBuilderSetSwizzle},
    {"nvnTextureBuilderSetSamples", n_nvnTextureBuilderSetSamples},
    {"nvnTextureBuilderSetStride", n_nvnTextureBuilderSetStride},
    {"nvnTextureBuilderSetStorage", n_nvnTextureBuilderSetStorage},
    {"nvnTextureBuilderSetPackagedTextureLayout", n_nvnTextureBuilderSetPackagedTextureLayout},
    {"nvnTextureBuilderSetPackagedTextureData", n_nvnTextureBuilderSetPackagedTextureData},
    {"nvnTextureBuilderGetPackagedTextureData", n_nvnTextureBuilderGetPackagedTextureData},
    {"nvnTextureBuilderGetStorageClass", n_nvnTextureBuilderGetStorageClass},
    {"nvnTextureBuilderGetFlags", n_nvnTextureBuilderGetFlags},
    {"nvnTextureBuilderGetStorageSize", n_nvnTextureBuilderGetStorageSize},
    {"nvnTextureBuilderGetStorageAlignment", n_nvnTextureBuilderGetStorageAlignment},
    NVN_REGISTERS(nvnTextureBuilderGetZCullStorageSize, zero),
    {"nvnTextureBuilderGetTarget", n_nvnTextureBuilderGetTarget},
    {"nvnTextureBuilderGetWidth", n_nvnTextureBuilderGetWidth},
    {"nvnTextureBuilderGetHeight", n_nvnTextureBuilderGetHeight},
    {"nvnTextureBuilderGetDepth", n_nvnTextureBuilderGetDepth},
    {"nvnTextureBuilderGetLevels", n_nvnTextureBuilderGetLevels},
    {"nvnTextureBuilderGetFormat", n_nvnTextureBuilderGetFormat},
    {"nvnTextureBuilderGetSamples", n_nvnTextureBuilderGetSamples},
    {"nvnTextureBuilderGetStride", n_nvnTextureBuilderGetStride},
    {"nvnTextureBuilderGetMemoryOffset", n_nvnTextureBuilderGetMemoryOffset},
    {"nvnTextureBuilderGetViewOffset", n_nvnTextureBuilderGetViewOffset},
    {"nvnTextureInitialize", n_nvnTextureInitialize},
    {"nvnTextureFinalize", n_nvnTextureFinalize},
    {"nvnTextureGetStorageClass", n_nvnTextureGetStorageClass},
    {"nvnTextureGetFlags", n_nvnTextureGetFlags},
    {"nvnTextureGetWidth", n_nvnTextureGetWidth},
    {"nvnTextureGetHeight", n_nvnTextureGetHeight},
    {"nvnTextureGetDepth", n_nvnTextureGetDepth},
    {"nvnTextureGetLevels", n_nvnTextureGetLevels},
    {"nvnTextureGetFormat", n_nvnTextureGetFormat},
    {"nvnTextureGetSamples", n_nvnTextureGetSamples},
    {"nvnTextureGetTarget", n_nvnTextureGetTarget},
    {"nvnTextureGetStride", n_nvnTextureGetStride},
    {"nvnTextureGetStorageSize", n_nvnTextureGetStorageSize},
    NVN_REGISTERS(nvnTextureGetZCullStorageSize, zero),
    {"nvnTextureGetTextureAddress", n_nvnTextureGetTextureAddress},
    {"nvnTextureGetMemoryOffset", n_nvnTextureGetMemoryOffset},
    {"nvnTextureGetDebugID", n_nvnTextureGetDebugID},
    NVN_REGISTERS(nvnTextureSetDebugLabel, preserve),
    {"nvnTextureGetSwizzle", n_nvnTextureGetSwizzle},
    {"nvnTextureCompare", n_nvnTextureCompare},
    NVN_REGISTERS(nvnTextureGetRawStorageClass, one),
    {"nvnTextureViewSetDefaults", n_nvnTextureViewSetDefaults},
    {"nvnTextureViewSetLevels", n_nvnTextureViewSetLevels},
    {"nvnTextureViewSetLayers", n_nvnTextureViewSetLayers},
    {"nvnTextureViewSetFormat", n_nvnTextureViewSetFormat},
    {"nvnTextureViewSetTarget", n_nvnTextureViewSetTarget},
    {"nvnTextureViewSetSwizzle", n_nvnTextureViewSetSwizzle},
    {"nvnTextureViewSetDepthStencilMode", n_nvnTextureViewSetDepthStencilMode},
    {"nvnTextureViewGetLevels", n_nvnTextureViewGetLevels},
    {"nvnTextureViewGetLayers", n_nvnTextureViewGetLayers},
    {"nvnTextureViewGetFormat", n_nvnTextureViewGetFormat},
    {"nvnTextureViewGetTarget", n_nvnTextureViewGetTarget},
    {"nvnTextureGetViewOffset", n_nvnTextureGetViewOffset},
    {"nvnTextureReadTexels", n_nvnTextureReadTexels},
    {"nvnTextureReadTexelsStrided", n_nvnTextureReadTexelsStrided},
    {"nvnTextureWriteTexels", n_nvnTextureWriteTexels},
    {"nvnTextureWriteTexelsStrided", n_nvnTextureWriteTexelsStrided},
    NVN_REGISTERS(nvnTextureFlushTexels, preserve),
    NVN_REGISTERS(nvnTextureInvalidateTexels, preserve),
    {"nvnSamplerBuilderSetDefaults", n_nvnSamplerBuilderSetDefaults},
    {"nvnSamplerBuilderSetDevice", n_nvnSamplerBuilderSetDevice},
    {"nvnSamplerBuilderSetMinMagFilter", n_nvnSamplerBuilderSetMinMagFilter},
    {"nvnSamplerBuilderSetWrapMode", n_nvnSamplerBuilderSetWrapMode},
    {"nvnSamplerBuilderSetLodClamp", n_nvnSamplerBuilderSetLodClamp},
    {"nvnSamplerBuilderSetLodBias", n_nvnSamplerBuilderSetLodBias},
    {"nvnSamplerBuilderSetCompare", n_nvnSamplerBuilderSetCompare},
    {"nvnSamplerBuilderSetBorderColor", n_nvnSamplerBuilderSetBorderColor},
    {"nvnSamplerBuilderSetBorderColori", n_nvnSamplerBuilderSetBorderColori},
    {"nvnSamplerBuilderSetBorderColorui", n_nvnSamplerBuilderSetBorderColorui},
    {"nvnSamplerBuilderSetMaxAnisotropy", n_nvnSamplerBuilderSetMaxAnisotropy},
    {"nvnSamplerBuilderSetLodSnap", n_nvnSamplerBuilderSetLodSnap},
    {"nvnSamplerBuilderSetReductionFilter", n_nvnSamplerBuilderSetReductionFilter},
    {"nvnSamplerBuilderGetMinMagFilter", n_nvnSamplerBuilderGetMinMagFilter},
    {"nvnSamplerBuilderGetWrapMode", n_nvnSamplerBuilderGetWrapMode},
    {"nvnSamplerBuilderGetReductionFilter", n_nvnSamplerBuilderGetReductionFilter},
    {"nvnSamplerInitialize", n_nvnSamplerInitialize},
    {"nvnSamplerFinalize", n_nvnSamplerFinalize},
    NVN_REGISTERS(nvnSamplerSetDebugLabel, preserve),
    {"nvnSamplerGetMinMagFilter", n_nvnSamplerGetMinMagFilter},
    {"nvnSamplerGetWrapMode", n_nvnSamplerGetWrapMode},
    {"nvnSamplerGetLodClamp", n_nvnSamplerGetLodClamp},
    {"nvnSamplerGetLodBias", n_nvnSamplerGetLodBias},
    {"nvnSamplerGetCompare", n_nvnSamplerGetCompare},
    {"nvnSamplerGetBorderColor", n_nvnSamplerGetBorderColor},
    {"nvnSamplerGetMaxAnisotropy", n_nvnSamplerGetMaxAnisotropy},
    {"nvnSamplerGetReductionFilter", n_nvnSamplerGetReductionFilter},
    NVN_REGISTERS(nvnSamplerGetDebugID, preserve),
    {"nvnProgramInitialize", n_nvnProgramInitialize},
    {"nvnProgramFinalize", n_nvnProgramFinalize},
    {"nvnProgramSetShaders", n_nvnProgramSetShaders},
    {"nvnProgramSetShadersExt", n_nvnProgramSetShadersExt},
    NVN_REGISTERS(nvnProgramSetDebugLabel, preserve),
    {"nvnSyncInitialize", n_nvnSyncInitialize},
    {"nvnSyncFinalize", n_nvnSyncFinalize},
    NVN_REGISTERS(nvnSyncSetDebugLabel, preserve),
    {"nvnQueueFenceSync", n_nvnQueueFenceSync},
    {"nvnSyncWait", n_nvnSyncWait},
    {"nvnEventBuilderSetDefaults", n_nvnEventBuilderSetDefaults},
    {"nvnEventBuilderSetStorage", n_nvnEventBuilderSetStorage},
    {"nvnEventInitialize", n_nvnEventInitialize},
    {"nvnEventFinalize", n_nvnEventFinalize},
    {"nvnEventGetValue", n_nvnEventGetValue},
    {"nvnEventSignal", n_nvnEventSignal},
    {"nvnQueueBuilderSetDefaults", n_nvnQueueBuilderSetDefaults},
    {"nvnQueueBuilderSetDevice", n_nvnQueueBuilderSetDevice},
    {"nvnQueueBuilderSetFlags", n_nvnQueueBuilderSetFlags},
    {"nvnQueueBuilderSetCommandMemorySize", n_nvnQueueBuilderSetCommandMemorySize},
    {"nvnQueueBuilderSetComputeMemorySize", n_nvnQueueBuilderSetComputeMemorySize},
    {"nvnQueueBuilderSetControlMemorySize", n_nvnQueueBuilderSetControlMemorySize},
    {"nvnQueueBuilderSetCommandFlushThreshold", n_nvnQueueBuilderSetCommandFlushThreshold},
    {"nvnQueueBuilderGetQueueMemorySize", n_nvnQueueBuilderGetQueueMemorySize},
    {"nvnQueueBuilderSetQueueMemory", n_nvnQueueBuilderSetQueueMemory},
    {"nvnQueueInitialize", n_nvnQueueInitialize},
    {"nvnQueueFinalize", n_nvnQueueFinalize},
    {"nvnQueueGetError", n_nvnQueueGetError},
    {"nvnQueueFlush", n_nvnQueueFlush},
    {"nvnQueueFinish", n_nvnQueueFinish},
    NVN_REGISTERS(nvnQueueSetDebugLabel, preserve),
    {"nvnCommandBufferInitialize", n_nvnCommandBufferInitialize},
    {"nvnCommandBufferFinalize", n_nvnCommandBufferFinalize},
    {"nvnCommandBufferSetMemoryCallback", n_nvnCommandBufferSetMemoryCallback},
    {"nvnCommandBufferSetMemoryCallbackData", n_nvnCommandBufferSetMemoryCallbackData},
    {"nvnCommandBufferGetMemoryCallback", n_nvnCommandBufferGetMemoryCallback},
    {"nvnCommandBufferGetMemoryCallbackData", n_nvnCommandBufferGetMemoryCallbackData},
    NVN_REGISTERS(nvnCommandBufferSetCommandMemoryCallbackEnabled, preserve),
    NVN_REGISTERS(nvnCommandBufferSetControlMemoryCallbackEnabled, preserve),
    NVN_REGISTERS(nvnCommandBufferSetDebugLabel, preserve),
    {"nvnCommandBufferAddCommandMemory", n_nvnCommandBufferAddCommandMemory},
    {"nvnCommandBufferAddControlMemory", n_nvnCommandBufferAddControlMemory},
    {"nvnCommandBufferGetControlMemorySize", n_nvnCommandBufferGetControlMemorySize},
    {"nvnCommandBufferGetControlMemoryUsed", n_nvnCommandBufferGetControlMemoryUsed},
    {"nvnCommandBufferGetControlMemoryFree", n_nvnCommandBufferGetControlMemoryFree},
    {"nvnCommandBufferGetCommandMemorySize", n_nvnCommandBufferGetCommandMemorySize},
    {"nvnCommandBufferGetCommandMemoryUsed", n_nvnCommandBufferGetCommandMemoryUsed},
    {"nvnCommandBufferGetCommandMemoryFree", n_nvnCommandBufferGetCommandMemoryFree},
    {"nvnCommandBufferBeginRecording", n_nvnCommandBufferBeginRecording},
    {"nvnCommandBufferEndRecording", n_nvnCommandBufferEndRecording},
    {"nvnCommandBufferIsRecording", n_nvnCommandBufferIsRecording},
    {"nvnCommandBufferCallCommands", n_nvnCommandBufferCallCommands},
    {"nvnCommandBufferCopyCommands", n_nvnCommandBufferCopyCommands},
    {"nvnCommandBufferSignalEvent", n_nvnCommandBufferSignalEvent},
    {"nvnCommandBufferWaitEvent", n_nvnCommandBufferWaitEvent},
    {"nvnCommandBufferWaitSync", n_nvnCommandBufferWaitSync},
    {"nvnQueueWaitSync", n_nvnQueueWaitSync},
    {"nvnCommandBufferPushComputeConstants", n_nvnCommandBufferPushComputeConstants},
    {"nvnCommandBufferResetCounter", n_nvnCommandBufferResetCounter},
    {"nvnCommandBufferReportCounter", n_nvnCommandBufferReportCounter},
    {"nvnCommandBufferCopyBufferToBuffer", n_nvnCommandBufferCopyBufferToBuffer},
    {"nvnCommandBufferClearBuffer", n_nvnCommandBufferClearBuffer},
    {"nvnCommandBufferUpdateUniformBuffer", n_nvnCommandBufferUpdateUniformBuffer},
    {"nvnCommandBufferSetRenderTargets", n_nvnCommandBufferSetRenderTargets},
    {"nvnCommandBufferClearColor", n_nvnCommandBufferClearColor},
    {"nvnCommandBufferClearDepthStencil", n_nvnCommandBufferClearDepthStencil},
    {"nvnCommandBufferSetViewports", n_nvnCommandBufferSetViewports},
    {"nvnCommandBufferSetViewport", n_nvnCommandBufferSetViewport},
    {"nvnCommandBufferSetScissor", n_nvnCommandBufferSetScissor},
    {"nvnCommandBufferSetScissors", n_nvnCommandBufferSetScissors},
    {"nvnCommandBufferSetDepthRange", n_nvnCommandBufferSetDepthRange},
    {"nvnCommandBufferSetDepthRanges", n_nvnCommandBufferSetDepthRanges},
    {"nvnCommandBufferSetDepthClamp", n_nvnCommandBufferSetDepthClamp},
    {"nvnCommandBufferSetRenderEnable", n_nvnCommandBufferSetRenderEnable},
    {"nvnCommandBufferSetRenderEnableConditional", n_nvnCommandBufferSetRenderEnableConditional},
    {"nvnCommandBufferSetRasterizerDiscard", n_nvnCommandBufferSetRasterizerDiscard},
    {"nvnCommandBufferBindProgram", n_nvnCommandBufferBindProgram},
    {"nvnCommandBufferBindBlendState", n_nvnCommandBufferBindBlendState},
    {"nvnCommandBufferBindColorState", n_nvnCommandBufferBindColorState},
    {"nvnCommandBufferBindChannelMaskState", n_nvnCommandBufferBindChannelMaskState},
    {"nvnCommandBufferBindMultisampleState", n_nvnCommandBufferBindMultisampleState},
    {"nvnCommandBufferBindPolygonState", n_nvnCommandBufferBindPolygonState},
    {"nvnCommandBufferBindDepthStencilState", n_nvnCommandBufferBindDepthStencilState},
    {"nvnCommandBufferBindVertexAttribState", n_nvnCommandBufferBindVertexAttribState},
    {"nvnCommandBufferBindVertexStreamState", n_nvnCommandBufferBindVertexStreamState},
    {"nvnCommandBufferBindVertexBuffers", n_nvnCommandBufferBindVertexBuffers},
    {"nvnCommandBufferBindVertexBuffer", n_nvnCommandBufferBindVertexBuffer},
    {"nvnCommandBufferBindUniformBuffer", n_nvnCommandBufferBindUniformBuffer},
    {"nvnCommandBufferBindStorageBuffer", n_nvnCommandBufferBindStorageBuffer},
    {"nvnCommandBufferBindUniformBuffers", n_nvnCommandBufferBindUniformBuffers},
    {"nvnCommandBufferBindStorageBuffers", n_nvnCommandBufferBindStorageBuffers},
    {"nvnCommandBufferBindUniformBuffersDeferred", n_nvnCommandBufferBindUniformBuffersDeferred},
    {"nvnCommandBufferBindStorageBuffersDeferred", n_nvnCommandBufferBindStorageBuffersDeferred},
    {"nvnCommandBufferBindTexture", n_nvnCommandBufferBindTexture},
    {"nvnCommandBufferBindTextures", n_nvnCommandBufferBindTextures},
    {"nvnCommandBufferBindImage", n_nvnCommandBufferBindImage},
    {"nvnCommandBufferBindImages", n_nvnCommandBufferBindImages},
    {"nvnCommandBufferBindSeparateTexture", n_nvnCommandBufferBindSeparateTexture},
    {"nvnCommandBufferBindSeparateTextures", n_nvnCommandBufferBindSeparateTextures},
    {"nvnCommandBufferBindSeparateSampler", n_nvnCommandBufferBindSeparateSampler},
    {"nvnCommandBufferBindSeparateSamplers", n_nvnCommandBufferBindSeparateSamplers},
    {"nvnCommandBufferBindTexturesDeferred", n_nvnCommandBufferBindTexturesDeferred},
    {"nvnCommandBufferBindImagesDeferred", n_nvnCommandBufferBindImagesDeferred},
    {"nvnCommandBufferBindSeparateTexturesDeferred", n_nvnCommandBufferBindSeparateTexturesDeferred},
    {"nvnCommandBufferBindSeparateSamplersDeferred", n_nvnCommandBufferBindSeparateSamplersDeferred},
    {"nvnCommandBufferSetStencilValueMask", n_nvnCommandBufferSetStencilValueMask},
    {"nvnCommandBufferSetStencilMask", n_nvnCommandBufferSetStencilMask},
    {"nvnCommandBufferSetStencilRef", n_nvnCommandBufferSetStencilRef},
    {"nvnCommandBufferSetPolygonOffsetClamp", n_nvnCommandBufferSetPolygonOffsetClamp},
    {"nvnCommandBufferSetPrimitiveRestart", n_nvnCommandBufferSetPrimitiveRestart},
    {"nvnCommandBufferDrawArrays", n_nvnCommandBufferDrawArrays},
    {"nvnCommandBufferDrawArraysInstanced", n_nvnCommandBufferDrawArraysInstanced},
    {"nvnCommandBufferDrawElements", n_nvnCommandBufferDrawElements},
    {"nvnCommandBufferDrawElementsBaseVertex", n_nvnCommandBufferDrawElementsBaseVertex},
    {"nvnCommandBufferDrawElementsInstanced", n_nvnCommandBufferDrawElementsInstanced},
    {"nvnCommandBufferDispatchCompute", n_nvnCommandBufferDispatchCompute},
    {"nvnCommandBufferBarrier", n_nvnCommandBufferBarrier},
    {"nvnCommandBufferSetTexturePool", n_nvnCommandBufferSetTexturePool},
    {"nvnCommandBufferSetSamplerPool", n_nvnCommandBufferSetSamplerPool},
    NVN_REGISTERS(nvnCommandBufferSetShaderScratchMemory, preserve),
    {"nvnCommandBufferCopyBufferToTexture", n_nvnCommandBufferCopyBufferToTexture},
    {"nvnCommandBufferCopyTextureToBuffer", n_nvnCommandBufferCopyTextureToBuffer},
    {"nvnCommandBufferCopyTextureToTexture", n_nvnCommandBufferCopyTextureToTexture},
    {"nvnCommandBufferClearTexture", n_nvnCommandBufferClearTexture},
    {"nvnCommandBufferClearTextureui", n_nvnCommandBufferClearTextureui},
    {"nvnCommandBufferSetCopyRowStride", n_nvnCommandBufferSetCopyRowStride},
    {"nvnCommandBufferSetCopyImageStride", n_nvnCommandBufferSetCopyImageStride},
    {"nvnCommandBufferSetBlendColor", n_nvnCommandBufferSetBlendColor},
    {"nvnCommandBufferSetLineWidth", n_nvnCommandBufferSetLineWidth},
    NVN_REGISTERS(nvnCommandBufferSetPointSize, preserve),
    {"nvnCommandBufferSetDepthBounds", n_nvnCommandBufferSetDepthBounds},
    NVN_REGISTERS(nvnCommandBufferSetTiledCacheAction, preserve),
    NVN_REGISTERS(nvnCommandBufferSetTiledCacheTileSize, preserve),
    NVN_REGISTERS(nvnCommandBufferSetSubpixelPrecisionBias, preserve),
    NVN_REGISTERS(nvnCommandBufferDiscardColor, preserve),
    NVN_REGISTERS(nvnCommandBufferDiscardDepthStencil, preserve),
    NVN_REGISTERS(nvnCommandBufferSaveZCullData, preserve),
    NVN_REGISTERS(nvnCommandBufferRestoreZCullData, preserve),
    NVN_REGISTERS(nvnCommandBufferSetAlphaRef, preserve),
    NVN_REGISTERS(nvnCommandBufferSetSampleMask, preserve),
    NVN_REGISTERS(nvnCommandBufferSetConservativeRasterEnable, preserve),
    NVN_REGISTERS(nvnCommandBufferSetConservativeRasterDilate, preserve),
    NVN_REGISTERS(nvnCommandBufferSetPatchSize, preserve),
    NVN_REGISTERS(nvnCommandBufferPushDebugGroupStatic, preserve),
    NVN_REGISTERS(nvnCommandBufferPushDebugGroupDynamic, preserve),
    NVN_REGISTERS(nvnCommandBufferPushDebugGroup, preserve),
    NVN_REGISTERS(nvnCommandBufferPopDebugGroup, preserve),
    NVN_REGISTERS(nvnCommandBufferPopDebugGroupId, preserve),
    NVN_REGISTERS(nvnCommandBufferInsertDebugMarkerStatic, preserve),
    NVN_REGISTERS(nvnCommandBufferInsertDebugMarkerDynamic, preserve),
    NVN_REGISTERS(nvnCommandBufferInsertDebugMarker, preserve),
    {"nvnBlendStateSetDefaults", n_nvnBlendStateSetDefaults},
    {"nvnBlendStateSetBlendTarget", n_nvnBlendStateSetBlendTarget},
    {"nvnBlendStateSetBlendFunc", n_nvnBlendStateSetBlendFunc},
    {"nvnBlendStateSetBlendEquation", n_nvnBlendStateSetBlendEquation},
    {"nvnBlendStateSetAdvancedMode", n_nvnBlendStateSetAdvancedMode},
    NVN_REGISTERS(nvnBlendStateSetAdvancedOverlap, preserve),
    NVN_REGISTERS(nvnBlendStateSetAdvancedPremultipliedSrc, preserve),
    NVN_REGISTERS(nvnBlendStateSetAdvancedNormalizedDst, preserve),
    {"nvnColorStateSetDefaults", n_nvnColorStateSetDefaults},
    {"nvnColorStateSetBlendEnable", n_nvnColorStateSetBlendEnable},
    {"nvnColorStateSetLogicOp", n_nvnColorStateSetLogicOp},
    {"nvnColorStateSetAlphaTest", n_nvnColorStateSetAlphaTest},
    {"nvnChannelMaskStateSetDefaults", n_nvnChannelMaskStateSetDefaults},
    {"nvnChannelMaskStateSetChannelMask", n_nvnChannelMaskStateSetChannelMask},
    {"nvnMultisampleStateSetDefaults", n_nvnMultisampleStateSetDefaults},
    {"nvnMultisampleStateSetMultisampleEnable", n_nvnMultisampleStateSetMultisampleEnable},
    {"nvnMultisampleStateSetSamples", n_nvnMultisampleStateSetSamples},
    {"nvnMultisampleStateSetAlphaToCoverageEnable", n_nvnMultisampleStateSetAlphaToCoverageEnable},
    {"nvnMultisampleStateSetAlphaToCoverageDither", n_nvnMultisampleStateSetAlphaToCoverageDither},
    {"nvnMultisampleStateSetRasterSamples", n_nvnMultisampleStateSetRasterSamples},
    {"nvnMultisampleStateSetSampleLocationsEnable", n_nvnMultisampleStateSetSampleLocationsEnable},
    NVN_REGISTERS(nvnMultisampleStateSetSampleLocations, preserve),
    {"nvnPolygonStateSetDefaults", n_nvnPolygonStateSetDefaults},
    {"nvnPolygonStateSetCullFace", n_nvnPolygonStateSetCullFace},
    {"nvnPolygonStateSetFrontFace", n_nvnPolygonStateSetFrontFace},
    {"nvnPolygonStateSetPolygonMode", n_nvnPolygonStateSetPolygonMode},
    {"nvnPolygonStateSetPolygonOffsetEnables", n_nvnPolygonStateSetPolygonOffsetEnables},
    {"nvnDepthStencilStateSetDefaults", n_nvnDepthStencilStateSetDefaults},
    {"nvnDepthStencilStateSetDepthTestEnable", n_nvnDepthStencilStateSetDepthTestEnable},
    {"nvnDepthStencilStateSetDepthWriteEnable", n_nvnDepthStencilStateSetDepthWriteEnable},
    {"nvnDepthStencilStateSetDepthFunc", n_nvnDepthStencilStateSetDepthFunc},
    {"nvnDepthStencilStateSetStencilTestEnable", n_nvnDepthStencilStateSetStencilTestEnable},
    {"nvnDepthStencilStateSetStencilFunc", n_nvnDepthStencilStateSetStencilFunc},
    {"nvnDepthStencilStateSetStencilOp", n_nvnDepthStencilStateSetStencilOp},
    {"nvnVertexAttribStateSetDefaults", n_nvnVertexAttribStateSetDefaults},
    {"nvnVertexAttribStateSetFormat", n_nvnVertexAttribStateSetFormat},
    {"nvnVertexAttribStateSetStreamIndex", n_nvnVertexAttribStateSetStreamIndex},
    {"nvnVertexStreamStateSetDefaults", n_nvnVertexStreamStateSetDefaults},
    {"nvnVertexStreamStateSetStride", n_nvnVertexStreamStateSetStride},
    {"nvnVertexStreamStateSetDivisor", n_nvnVertexStreamStateSetDivisor},
    {"nvnQueueSubmitCommands", n_nvnQueueSubmitCommands},
    {"nvnWindowBuilderSetDefaults", n_nvnWindowBuilderSetDefaults},
    {"nvnWindowBuilderSetDevice", n_nvnWindowBuilderSetDevice},
    {"nvnWindowBuilderSetNativeWindow", n_nvnWindowBuilderSetNativeWindow},
    {"nvnWindowBuilderSetTextures", n_nvnWindowBuilderSetTextures},
    {"nvnWindowBuilderSetNumActiveTextures", n_nvnWindowBuilderSetNumActiveTextures},
    {"nvnWindowBuilderSetPresentInterval", n_nvnWindowBuilderSetPresentInterval},
    {"nvnWindowBuilderGetNativeWindow", n_nvnWindowBuilderGetNativeWindow},
    {"nvnWindowBuilderGetPresentInterval", n_nvnWindowBuilderGetPresentInterval},
    {"nvnWindowInitialize", n_nvnWindowInitialize},
    NVN_REGISTERS(nvnWindowFinalize, preserve),
    NVN_REGISTERS(nvnWindowSetDebugLabel, preserve),
    {"nvnWindowSetNumActiveTextures", n_nvnWindowSetNumActiveTextures},
    {"nvnWindowGetNumActiveTextures", n_nvnWindowGetNumActiveTextures},
    {"nvnWindowGetPresentInterval", n_nvnWindowGetPresentInterval},
    {"nvnWindowSetPresentInterval", n_nvnWindowSetPresentInterval},
    {"nvnWindowSetCrop", n_nvnWindowSetCrop},
    {"nvnWindowGetCrop", n_nvnWindowGetCrop},
    {"nvnWindowAcquireTexture", n_nvnWindowAcquireTexture},
    {"nvnQueuePresentTexture", n_nvnQueuePresentTexture},
    {"nvnProgramBuilderSetDefaults", n_nvnProgramBuilderSetDefaults},
    {"nvnProgramBuilderSetDevice", n_nvnProgramBuilderSetDevice},
    {"nvnProgramBuilderSetShaders", n_nvnProgramBuilderSetShaders},
    {"nvnProgramInitializeFromBuilder", n_nvnProgramInitializeFromBuilder},
    NVN_REGISTERS(nvnCommandBufferSetRecordingMode, preserve),
    NVN_REGISTERS(nvnCommandBufferSetComputeOverlapMode, preserve),
    {"nvnNativeImageBuilderSetDefaults", n_nvnNativeImageBuilderSetDefaults},
    {"nvnNativeImageBuilderSetDevice", n_nvnNativeImageBuilderSetDevice},
    {"nvnNativeImageBuilderSetFormat", n_nvnNativeImageBuilderSetFormat},
    {"nvnNativeImageBuilderSetMemoryPermission", n_nvnNativeImageBuilderSetMemoryPermission},
    {"nvnNativeImageBuilderSetNativeImageHandle", n_nvnNativeImageBuilderSetNativeImageHandle},
    {"nvnNativeImageBuilderGetDevice", n_nvnNativeImageBuilderGetDevice},
    {"nvnNativeImageBuilderGetFormat", n_nvnNativeImageBuilderGetFormat},
    {"nvnNativeImageBuilderGetMemoryPermission", n_nvnNativeImageBuilderGetMemoryPermission},
    {"nvnNativeImageBuilderGetNativeImageHandle", n_nvnNativeImageBuilderGetNativeImageHandle},
    {"nvnNativeImageInitialize", n_nvnNativeImageInitialize},
    {"nvnNativeImageFinalize", n_nvnNativeImageFinalize},
    {"nvnTextureInitializeFromNativeImage", n_nvnTextureInitializeFromNativeImage},
    {"nvnSyncInitializeFromNativeSyncHandle", n_nvnSyncInitializeFromNativeSyncHandle},
    {"nvnTextureGetSparseTileLayout", n_nvnTextureGetSparseTileLayout},
    NVN_REGISTERS(nvnQueueBuilderSetPrimaryQueue, preserve),
    NVN_REGISTERS(nvnQueueBuilderSetQueuePriority, preserve),
    NVN_REGISTERS(nvnCommandBufferSetGraphicsWorkloadPriority, preserve),
    NVN_REGISTERS(nvnCommandBufferSetComputeWorkloadPriority, preserve),
    NVN_REGISTERS(nvnCommandBufferInsertDebugMarkerGraphics, preserve),
    NVN_REGISTERS(nvnCommandBufferInsertDebugMarkerCompute, preserve),
    NVN_REGISTERS(nvnCommandBufferPushDebugGroupGraphics, preserve),
    NVN_REGISTERS(nvnCommandBufferPushDebugGroupCompute, preserve),
    NVN_REGISTERS(nvnCommandBufferPopDebugGroupGraphics, preserve),
    NVN_REGISTERS(nvnCommandBufferPopDebugGroupCompute, preserve),
    {"nvnTextureGetMemoryPool", n_nvnTextureGetMemoryPool},
    {"nvnTextureBuilderGetMemoryPool", n_nvnTextureBuilderGetMemoryPool},
    {"nvnBufferBuilderGetMemoryPool", n_nvnBufferBuilderGetMemoryPool},
    {"nvnBufferBuilderGetMemoryOffset", n_nvnBufferBuilderGetMemoryOffset},
    {"nvnBufferBuilderGetSize", n_nvnBufferBuilderGetSize},
    {"nvnTexturePoolGetMemoryPool", n_nvnTexturePoolGetMemoryPool},
    {"nvnTexturePoolGetMemoryOffset", n_nvnTexturePoolGetMemoryOffset},
    {"nvnTexturePoolGetSize", n_nvnTexturePoolGetSize},
    {"nvnSamplerPoolGetMemoryPool", n_nvnSamplerPoolGetMemoryPool},
    {"nvnSamplerPoolGetMemoryOffset", n_nvnSamplerPoolGetMemoryOffset},
    {"nvnSamplerPoolGetSize", n_nvnSamplerPoolGetSize},
    {"nvnWindowGetNumTextures", n_nvnWindowGetNumTextures},
    {"nvnCommandBufferDrawArraysIndirect", n_nvnCommandBufferDrawArraysIndirect},
    {"nvnCommandBufferDrawElementsIndirect", n_nvnCommandBufferDrawElementsIndirect},
    {"nvnCommandBufferMultiDrawArraysIndirectCount", n_nvnCommandBufferMultiDrawArraysIndirectCount},
    {"nvnCommandBufferMultiDrawElementsIndirectCount", n_nvnCommandBufferMultiDrawElementsIndirectCount},
    {"nvnCommandBufferDispatchComputeIndirect", n_nvnCommandBufferDispatchComputeIndirect},
    {"nvnCommandBufferDrawMeshTasks", n_nvnCommandBufferDrawMeshTasks},
    {"nvnCommandBufferDrawMeshTasksIndirect", n_nvnCommandBufferDrawMeshTasksIndirect},
    {"nvnCommandBufferMultiDrawMeshTasksIndirectCount", n_nvnCommandBufferMultiDrawMeshTasksIndirectCount},
    NVN_REGISTERS(nvnCommandBufferBindShadingRateImage, preserve),
    NVN_REGISTERS(nvnCommandBufferShadingRateImagePalette, preserve),
    NVN_REGISTERS(nvnCommandBufferSetGeometryProcessingMode, preserve),
    NVN_REGISTERS(nvnCommandBufferSetStencilCullCriteria, preserve),
    {"nvnTexturePoolRegisterImage", n_nvnTexturePoolRegisterImage},
/* end of table */
};
#undef NVN_REGISTERS

/* (mkw-recomp) A proc not implemented here: logged at its first call and answered 0 (initializers: 1, success),
   so the game goes on and the log lists what is left. HOS_NVN_STRICT=1: it stops the game, as in TOTKPort. */
static void unimplemented(Ctx *c, void *name) {
    static int cached = -1;
    int strict = __atomic_load_n(&cached, __ATOMIC_RELAXED);
    if (strict < 0) __atomic_store_n(&cached, strict = env_on("HOS_NVN_STRICT"), __ATOMIC_RELAXED);
    if (strict)
        die("NVN %s is not implemented (x0 %#llx x1 %#llx x2 %#llx)", (const char *)name, (unsigned long long)c->x[0],
            (unsigned long long)c->x[1], (unsigned long long)c->x[2]);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const hos_nvn_answer answer = hos_nvn_unimplemented(name);
    if (answer.log)
        hos_log("nvn: %s is not implemented: answered %d (x0 %#llx x1 %#llx x2 %#llx, lr %#llx)", (const char *)name,
                answer.value, (unsigned long long)c->x[0], (unsigned long long)c->x[1], (unsigned long long)c->x[2],
                (unsigned long long)c->x[30]);
    RET(answer.value);
#else
    static struct { const char *name; } seen[512];
    static volatile LONG nseen;
    static SRWLOCK lock = SRWLOCK_INIT;
    AcquireSRWLockExclusive(&lock);
    LONG i;
    for (i = 0; i < nseen && seen[i].name != name; i++) {}
    if (i == nseen && nseen < 512) {
        seen[nseen++].name = (const char *)name;
        hos_log("nvn: %s is not implemented: answered %d (x0 %#llx x1 %#llx x2 %#llx, lr %#llx)", (const char *)name,
                strstr((const char *)name, "Initialize") ? 1 : 0, (unsigned long long)c->x[0],
                (unsigned long long)c->x[1], (unsigned long long)c->x[2], (unsigned long long)c->x[30]);
    }
    ReleaseSRWLockExclusive(&lock);
    RET(strstr((const char *)name, "Initialize") ? 1 : 0);
#endif
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
enum { NVN_PROC_COUNT = sizeof impls / sizeof *impls };
static const char *proc_name_at(size_t i) {
    if (!i) hos_log("nvn: native NVN layer: %d procs", NVN_PROC_COUNT);
    return impls[i].name;
}
static uint64_t register_proc(size_t i, const char *name) {
    if (i == NVN_PROC_COUNT) return hos_hostcall(name, unimplemented, (void *)name);
    return hos_hostcall(name, impls[i].fn, NULL);
}
uint64_t nvn_native_proc(const char *name) {
    return hos_nvn_proc(name, NVN_PROC_COUNT, proc_name_at, register_proc);
}
#else
static int cmp_impl(const void *a, const void *b) { return strcmp(((const nvn_impl *)a)->name, ((const nvn_impl *)b)->name); }
uint64_t nvn_native_proc(const char *name) {
    static nvn_impl *sorted;
    static uint64_t *addr;
    static SRWLOCK lock = SRWLOCK_INIT;
    enum { N = sizeof impls / sizeof *impls };
    AcquireSRWLockExclusive(&lock);
    if (!sorted) {
        sorted = (nvn_impl *)malloc(sizeof impls);
        memcpy(sorted, impls, sizeof impls);
        qsort(sorted, N, sizeof *sorted, cmp_impl);
        addr = (uint64_t *)calloc(N, sizeof *addr);
        hos_log("nvn: native NVN layer: %d procs", (int)N);
    }
    const nvn_impl key = {name, NULL};
    const nvn_impl *f = (const nvn_impl *)bsearch(&key, sorted, N, sizeof *sorted, cmp_impl);
    uint64_t a;
    if (f) {
        const size_t i = (size_t)(f - sorted);
        if (!addr[i]) addr[i] = hos_hostcall(f->name, f->fn, NULL);
        a = addr[i];
    } else {   /* asked for, maybe never called: it stops the game only when called */
        static struct { char *name; uint64_t a; } *un;
        static size_t nun;
        size_t k;
        for (k = 0; k < nun && strcmp(un[k].name, name); k++) {}
        if (k == nun) {
            un = realloc(un, (nun + 1) * sizeof *un);
            un[nun].name = _strdup(name);
            un[nun].a = hos_hostcall(un[nun].name, unimplemented, un[nun].name);
            nun++;
        }
        a = un[k].a;
    }
    ReleaseSRWLockExclusive(&lock);
    return a;
}
#endif
/* The native NVN layer is the default on PC since 2026-10-20 (faster than the emulated GPU: castle 70.6 vs 60.4 fps;
   checked on the title, loading screens, prologue, sky island cave, rain open world, castle) and on the web since
   2026-10-23 (castle, shown fps: 39.3/40.4 against the emulated GPU's ~33; threaded build 43.9/44.6; rain 52, sky island
   cave 59; it drew the castle black there until NVN programs shared samplers past the browser's 16 a stage).
   HOS_NVN_NATIVE=0: the lifted NVN driver over the emulated Maxwell GPU (hos/gpu.c). */
int nvn_native_on(void) { return 1; }   /* (mkw-recomp: there is no emulated GPU to fall back to) */

/* An NVN function the SDK exports, called directly (gen/nvn2_exports.c: lift.py --standalone hooks every one, so
   the console driver in the SDK never runs): the same function the proc table hands out */
static void nvn2_counted(Ctx *c, void *addr) {   /* (HOS_HLE_STATS: through a64_call_miss, which counts host calls) */
    int a64_call_miss(Ctx *c, uint64_t target);
    a64_call_miss(c, (uint64_t)(uintptr_t)addr);
}
static void *nvn2_lookup(const char *name, void **user) {
    uint64_t a = nvn_native_proc(name);
    uint64_t hos_hostcall_target(uint64_t addr, void (**fn)(Ctx *, void *), void **user);   /* hos_hostcall.c */
    void (*fn)(Ctx *, void *) = NULL;
    if (hos_hostcall_target(a, &fn, user) && hos_hle_stats) fn = nvn2_counted, *user = (void *)(uintptr_t)a;
    return (void *)fn;
}
/* Keep the register saves for resolution off the cached path. A handler can
   leave via a guest longjmp, so the final call must happen outside Rust. */
static __attribute__((noinline, cold)) void nvn2_first(Ctx *c, const char *name, void **cache) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    void *fn = hos_nvn_export(cache, name, nvn2_lookup);
#else
    void *user = NULL;
    void *fn = nvn2_lookup(name, &user);
    __atomic_store_n(&cache[1], user, __ATOMIC_RELAXED);
    __atomic_store_n(&cache[0], fn, __ATOMIC_RELEASE);
#endif
    if (!fn) hos_fatal(NULL, "NVN export has no host-call target");
    ((void (*)(Ctx *, void *))fn)(c, __atomic_load_n(&cache[1], __ATOMIC_RELAXED));
}
void nvn2_dispatch(Ctx *c, const char *name, void **cache) {
    void *fn = __atomic_load_n(&cache[0], __ATOMIC_ACQUIRE);
    if (!fn) { nvn2_first(c, name, cache); return; }
    ((void (*)(Ctx *, void *))fn)(c, __atomic_load_n(&cache[1], __ATOMIC_RELAXED));
}

/* nvnBootstrapLoader(char const* name) -> the proc */
HLE(nvnBootstrapLoader) {
    char name[256];
    RET(nvn_native_proc(guest_name(ARG(0), name, sizeof name)));
}
