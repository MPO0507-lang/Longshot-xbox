/* Compare the guest sync ABI with a scripted backend, including the order of callbacks. */
#include "../../nvn_records.h"
#include "../../scene_format.h"
#include "../../shadow_slot.h"
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* The target's A64_RUNTIME selects nvn_layout.c. Both editions of the
   native calls themselves are compiled below, with the C oracle first. */
#undef A64_RUNTIME

typedef struct { uint64_t x[32]; } Ctx;
typedef int32_t LONG;
typedef int64_t LONG64;
typedef struct { nvn_win window; } detached_window;
#define A64_NOESC
#define NVN_OBJ_MIN 1
#define RET(v) (c->x[0] = (uint64_t)(v))
#define RETP(p) RET(h2g(p))

typedef struct {
    nvn_sync sync;
    nvn_win window;
    nvn_win_builder win_builder;
    nvn_native_image_builder img_builder;
    nvn_native_image image;
    nvn_tex_builder builder_tex;
    NVNpackagedTextureLayout layout;
    uint32_t sparse[10]; /* guards around eight guest words */
    nvn_view view;
    int view_result[4];
    nvn_tex image_texture, released, created;
    uint64_t serial;
    NVNrectangle rect;
    unsigned texture_lookups;
    uint64_t generation, last_window, last_generation, last_queue, last_instance;
    int64_t phases[4];
    nvn_event_builder builder;
    nvn_event event;
    uint32_t memory, notified;
    int index;
    unsigned events, waits, held_reads, tail_reads, logs;
    uint64_t timeouts[2];
    char order[32];
} State;
static State state;
static detached_window preview_window;
static int tracing, detached_idle_enabled;
static uint64_t detached_published_generation, detached_boot_addr;
static const unsigned detached_received_queue = 18, detached_received_instance = 7;
#define detached_last_present_window state.last_window
#define detached_last_present_generation state.last_generation
#define detached_last_present_queue state.last_queue
#define detached_last_present_instance state.last_instance
#define GP(a) ((void *)(uintptr_t)(a))
#define HOS_CHAIN(kind, key) ((void)(key))
volatile LONG64 hos_present_count;
static LONG64 InterlockedIncrement64(volatile LONG64 *n) { return ++*n; }
static nvn_queue queue;
static nvn_pool pool = {.gpu = 8};
static _Alignas(nvn_pool) uint8_t pool_bytes[sizeof(nvn_pool) + 1];
static int in_guest_window(const void *p, size_t n) {
    if (n != sizeof(nvn_pool)) abort();
    return p == &pool || p == pool_bytes + 1;
}
static uint64_t allocation;
static uint64_t published_texture;
static uint64_t h2g(const void *p) {
    if (p == &pool) return 7;
    if (p == &preview_window.window) {
        /* Script a slot change during the preview metadata lookup. */
        if (published_texture) preview_window.window.tex[2] = published_texture;
        return 15;
    }
    if (p == &state.window) return 3;
    if (p == &queue) return 2;
    if (p) abort();
    return 0;
}
static nvn_tex tex;
static uint64_t textures[4] = {10, 11, 12, 13};
volatile uint64_t hos_mkw_pacer;
static int expected_active = 3;
static unsigned available, translations;
static int trace_value;
static void *logged;
#define POOL(p) ((p) == &pool ? &pool : (abort(), &pool))
static unsigned global_reads, view_reads, builder_reads;
static unsigned object_reads, self_reads_saved;
static uint64_t sparse_span;
static int block, poll, waited, core, tail[2], held[2];
static void note(char code) {
    if (state.events + 1 >= sizeof state.order) abort();
    state.order[state.events++] = code;
}
static void *gw(uint64_t a, uint64_t n) {
    if (a == 1 && n <= sizeof state.sync) return &state.sync;
    if (a == 2 && n <= sizeof queue) return &queue;
    if (a == 3 && n <= sizeof state.window) return &state.window;
    if (a == 4 && n <= sizeof state.index) return &state.index;
    if (a == 5 && n <= sizeof state.event) return &state.event;
    if (a == 6 && n <= sizeof state.builder) return &state.builder;
    if (a == 7 && n <= sizeof pool) return &pool;
    if (a == 8 && n <= sizeof state.win_builder) return &state.win_builder;
    if (a == 9 && n <= sizeof textures) return textures;
    if (a >= 10 && a <= 13 && n == sizeof tex) {
        ++state.texture_lookups;
        tex.d.width = (uint32_t)a * 100;
        tex.d.height = 720;
        return &tex;
    }
    if (a == 14 && n <= sizeof state.rect) return &state.rect;
    if (a == 15 && n <= sizeof preview_window.window) return &preview_window.window;
    if (a == 16 && n <= sizeof state.img_builder) return &state.img_builder;
    if (a == 17 && n <= sizeof state.image) return &state.image;
    if (a == 18 && n <= sizeof state.image_texture) { ++object_reads; return &state.image_texture; }
    if (a == 19 && n <= sizeof state.builder_tex) { ++builder_reads; return &state.builder_tex; }
    if (a == 21 && n <= sizeof state.view) { ++view_reads; return &state.view; }
    if (a >= 22 && a <= 23 && n <= sizeof(int)) return &state.view_result[a - 22];
    if (a == 24 && n <= sizeof state.layout) return &state.layout;
    if (a == 25 && n <= 32) { sparse_span = n; return state.sparse + 1; }
    if (a == 26 && n <= sizeof state.created) { ++object_reads; return &state.created; }
    if (a >= 27 && a <= 28 && n <= sizeof(int)) return &state.view_result[a - 25];
    if ((a == 20 || a == 29) && n == state.image_texture.L.size && n <= 65536) {
        static _Alignas(uint64_t) uint8_t package[65537];
        note('G');
        return package + (a & 1);
    }
    if (trace_value && a == 0x1234) { ++translations; return &queue; }
    abort();
}
static void *hos_guest_range(uint64_t a, uint64_t n) {
    if (a == UINT64_MAX && n == sizeof tex) return NULL;
    if (a == UINT64_MAX && n == state.image_texture.L.size) {
        note('G');
        return NULL;
    }
    return gw(a, n);
}
static int env_on(const char *k) {
    if (strcmp(k, "HOS_NVN_SYNC_BLOCK") && strcmp(k, "HOS_SIZE_TRACE")) abort();
    return block;
}
static jmp_buf rejected;
static const char *expect_error;
static int plane_rejected;
static int failed_write;
static void die(const char *message, ...) {
    if (!expect_error || strcmp(message, expect_error)) abort();
    if (strstr(message, "stencil-plane ") == message) {
        ++plane_rejected;
        return;  /* Do not longjmp across the Rust mode check. */
    }
    longjmp(rejected, 1);
}
static int sync_log(void) { return trace_value; }
static void hos_log(const char *fmt, ...) {
    if (trace_value) {
        va_list args;
        va_start(args, fmt);
        logged = va_arg(args, void *);
        va_end(args);
    }
    ++state.logs;
}
int nvn_gpu_read(uint64_t gpu, void *dst, uint64_t n) {
    if (gpu != state.event.gpu || n != 4) abort();
    note('R');
    memcpy(dst, &state.memory, available);
    return available == 4;
}
int nvn_gpu_write(uint64_t gpu, const void *src, uint64_t n) {
    if (state.builder_tex.pkg_data) {
        if (((uintptr_t)src & 1) != (state.builder_tex.pkg_data & 1)) abort();
        if (gpu != state.image_texture.gpu || !gpu || !src || n != state.image_texture.L.size ||
            state.image_texture.serial) abort();
        note('W');
        return !failed_write;
    }
    if (gpu != state.event.gpu || n != 4) abort();
    note('W');
    memcpy(&state.memory, src, available);
    return available == 4;
}
void rx_nvn_event_signal(uint64_t gpu, uint32_t v) {
    if (gpu != state.event.gpu) abort();
    note('S');
    state.notified = v;
}
static LONG InterlockedIncrement(volatile LONG *n) { return ++*n; }
static LONG InterlockedDecrement(volatile LONG *n) { return --*n; }
static uint64_t held_count(void) {
    if (state.held_reads >= 2) abort();
    return held[state.held_reads++];
}
static void held_flush(void) { note('F'); }
uint64_t rx_nvn_fence_q(uint64_t q) {
    if (q != (uintptr_t)&queue || state.sync.fenced != 1) abort();
    note('Q');
    return 17;
}
uint64_t rx_nvn_fence(void) { ++global_reads; return 20; }
uint64_t rx_nvn_replayed(void) { abort(); }
void rx_nvn_finish(void) { note('D'); }
int rx_nvn_wait(uint64_t fence, uint64_t timeout) {
    if (fence != state.sync.fence || state.waits >= 2 || (!state.waits && timeout)) abort();
    note('W');
    state.timeouts[state.waits++] = timeout;
    return state.waits == 1 ? poll : waited;
}
int rx_nvn_skip_tail_wait(uint64_t fence, uint64_t timeout) {
    if (fence != state.sync.fence || state.tail_reads >= 2 || (!state.tail_reads && timeout)) abort();
    note('T');
    state.timeouts[state.tail_reads] = timeout;
    return tail[state.tail_reads++];
}
static int hos_vcore_away(void) { note('A'); return core; }
static void hos_vcore_back(void) {
    if (published_texture == UINT64_MAX) preview_window.window.tex[2] = 12;
    note('B');
}
static int64_t hos_now_ns(void) { note('N'); return 10 * state.events; }
static void wait_note(int kind, int64_t t0) { if (t0 <= 0) abort(); note("STQ"[kind]); }
static void hos_game_icall(Ctx *c, uint64_t target) {
    if (target != 77) abort();
    note('G');
    c->x[0] = 100;
}
void hos_vi_native_acquire(int n) { if (n != expected_active || state.sync.fenced == 3) abort(); note('V'); }
int hos_vi_present_trace_enabled(void) { return tracing; }
uint64_t hos_region_alloc(uint64_t size, uint64_t align) {
    if (size != 1920 * 1080 * 4 || align != 0x10000 || state.image.size != size ||
        state.image.storage || state.image.magic != NVN_MAGIC('N', 'I', 'M', 'G')) abort();
    note('M');
    return allocation;
}
static void hos_gpu_track(uint64_t guest, uint64_t size, int on) {
    if (!guest || guest != allocation || guest != state.image.storage || size != state.image.size || !on) abort();
    note('T');
}
static void live_del(const nvn_tex *t) {
    if (t != &state.image_texture || !t->serial) abort();
    note('D');
}
void rx_nvn_texture_released(const nvn_tex *t) {
    memcpy(&state.released, t, sizeof *t);
    note('R');
}
static uint64_t new_serial(void) {
    if (state.image_texture.gpu != state.image.storage || state.image_texture.serial) abort();
    note('S');
    return ++state.serial;
}
static void live_put(const nvn_tex *t) {
    if (t != &state.image_texture || t->serial != state.serial) abort();
    note('P');
}
void rx_nvn_texture_created(const nvn_tex *t) {
    memcpy(&state.created, t, sizeof *t);
    note('C');
}
void rx_nvn_present(const nvn_tex *t, const int crop[4]) {
    if (t != &tex || t->d.width != 1200 || crop[2] != 800 || hos_present_count) abort();
    note('P');
}
void rx_nvn_present_trial(const nvn_tex *t, const int crop[4], uint64_t generation) {
    if (!generation) abort();
    state.generation = generation;
    rx_nvn_present(t, crop);
}
void hos_vi_native_presented(const int64_t phases[4]) {
    if (hos_present_count != 1 || (state.window.presents && preview_window.window.presents)) abort();
    memcpy(state.phases, phases, sizeof state.phases);
    note('D');
}
static int hos_game_is_mkw(void) { return 1; }
static void hos_backtrace(void) { note('B'); }
int hos_vi_native_interval(Ctx *c, int n) {
    if (c->x[19] != hos_mkw_pacer || n != (int)c->x[1]) abort();
    note('I');
    return n + 1;
}

static char detached_descriptor_only;
static void *u_;
static int env_on_or(const char *k, int fallback) { (void)k; return fallback; }
static volatile int hos_scene_rgba16f;
#define VBASE (1ull << 40)
#define OLOG(...) note('L')
static const char *watch_setting(const char *name) {
    if (strcmp(name, "RX_NVN_WATCH_TEX")) abort();
    return "4x4";
}
#define getenv watch_setting
void hos_watch_guest_writes(const uint8_t *data, uint64_t size) {
    if ((uintptr_t)data != state.image_texture.gpu || size != state.image_texture.L.size) abort();
    note('H');
}
static unsigned layout_calls;
static void counted_layout(const nvn_texdesc *d, nvn_texlayout *out) {
    ++layout_calls;
    nvn_tex_layout(d, out);
}
#define HOS_SETTING_START(field, fallback) (block ? 1025 : 0)
#define nvn_tex_layout counted_layout
#define no_builder ref_no_builder
#define storage_class ref_storage_class
#define shadow_step ref_shadow_step
#define shadow_slot_layout ref_shadow_slot_layout
#define tb_or_scratch ref_tb_or_scratch
#define desc_key ref_desc_key
#define made_desc ref_made_desc
#include "cut/scene_made_desc.inc"
#define win_tex ref_win_tex
#define NV(name) static void ref_##name(Ctx *c __attribute__((unused)))
#define hos_site_frame_limiter_wait ref_limiter
#include "cut/nvn_sync_calls.inc"
#undef hos_site_frame_limiter_wait
#undef NV
#undef win_tex
#undef tb_or_scratch
#undef no_builder
#undef storage_class
#undef shadow_step
#undef shadow_slot_layout
#undef desc_key
#undef made_desc
#if LS_MUTANT == 1
static uint64_t stale_count(void) { ++state.held_reads; return held[0]; }
#define held_count stale_count
#elif LS_MUTANT == 2
static void no_flush(void) {}
static int poll_without_flush(const nvn_sync *s, const hos_nvn_wait_host *host) {
    hos_nvn_wait_host broken = *host;
    broken.flush = no_flush;
    return hos_nvn_sync_poll(s, &broken);
}
#define hos_nvn_sync_poll poll_without_flush
#elif LS_MUTANT == 3
static int full_timeout(const nvn_sync *s, uint64_t *timeout, const hos_nvn_wait_host *host) {
    uint64_t copy = *timeout;
    return hos_nvn_limiter(s, &copy, host);
}
#define hos_nvn_limiter full_timeout
#elif LS_MUTANT == 4
static int64_t merged_stamp(void) {
    int64_t now = hos_now_ns();
    return state.events == 6 ? now - 20 : now;
}
static int merged_render_time(nvn_win *win, int i, int trace, const hos_nvn_present_host *host, uint64_t *bad) {
    hos_nvn_present_host broken = *host;
    broken.now = merged_stamp;
    return hos_nvn_present(win, i, trace, &broken, bad);
}
#define hos_nvn_present merged_render_time
#endif
#define A64_RUNTIME
#include "cut/scene_made_desc.inc"
#define NV(name) static void rust_##name(Ctx *c __attribute__((unused)))
#define hos_site_frame_limiter_wait rust_limiter
#include "cut/nvn_sync_calls.inc"

static void ref_frame(Ctx *c) { if (ref_limiter(c)) abort(); }
static void rust_frame(Ctx *c) { if (rust_limiter(c)) abort(); }

typedef void (*Call)(Ctx *);
static void expect_rejection(Call call, Ctx *c) {
    if (setjmp(rejected)) { note('E'); return; }
    plane_rejected = 0;
    call(c);
    if (plane_rejected != 1) abort();
    note('E');
}
static unsigned cases, zero_checks, clocks_saved, align_layouts, view_layouts, view_reads_saved;
static unsigned storage_reads_saved;
static void check(const char *name, Call ref, Call rust, uint64_t a, uint64_t b, uint64_t d) {
    State old, after;
    memcpy(&old, &state, sizeof old);
    Ctx c = {.x = {a, b, d, [8] = 77, [19] = 123, [30] = 0x806bce28}}, expected = c;
    if (rust == rust_nvnTextureGetSwizzle) {
        c.x[3] = expected.x[3] = 27;
        c.x[4] = expected.x[4] = 28;
    }
    if (rust == rust_nvnWindowSetCrop) {
        c.x[3] = expected.x[3] = 640;
        c.x[4] = expected.x[4] = 480;
    }
    if (rust == rust_nvnTextureBuilderSetSize3D) c.x[3] = expected.x[3] = 0xfeabcdef;
    if (rust == rust_nvnTextureViewSetSwizzle || rust == rust_nvnTextureBuilderSetSwizzle) {
        c.x[3] = expected.x[3] = 4;
        c.x[4] = expected.x[4] = expect_error ? 6 : 5;
    }
    hos_present_count = hos_mkw_pacer = 0;
    if (rust == rust_nvnQueuePresentTexture) preview_window.window = old.window;
    translations = global_reads = 0;
    object_reads = builder_reads = view_reads = layout_calls = 0;
    if (expect_error) expect_rejection(ref, &expected);
    else ref(&expected);
    if (rust == rust_nvnQueuePresentTexture && b == 15) state.window = preview_window.window;
    if (trace_value && (translations != 1 || logged != &queue)) abort();
    memcpy(&after, &state, sizeof after);
    unsigned reads = global_reads;
    if (rust == rust_nvnTextureBuilderGetStorageAlignment) align_layouts += layout_calls;
    int no_layer = rust == rust_nvnTextureBuilderGetViewOffset && (!old.view.set_layers || !old.view.min_layer);
    if (no_layer) view_layouts += layout_calls;
    unsigned ref_views = view_reads, ref_builders = builder_reads;
    unsigned ref_objects = object_reads;
    object_reads = builder_reads = view_reads = layout_calls = 0;
    memcpy(&state, &old, sizeof state);
    hos_present_count = hos_mkw_pacer = 0;
    if (rust == rust_nvnQueuePresentTexture) preview_window.window = old.window;
    logged = NULL;
    translations = global_reads = 0;
    sparse_span = 0;
    if (expect_error) expect_rejection(rust, &c);
    else rust(&c);
    if (rust == rust_nvnTextureCompare && a == b) {
        if (ref_objects != 2 || object_reads != 1) {
            fprintf(stderr, "%s self lookups C %u Rust %u\n", name, ref_objects, object_reads);
            exit(1);
        }
        ++self_reads_saved;
    }
    if (rust == rust_nvnTextureGetSparseTileLayout && sparse_span != 32) {
        fprintf(stderr, "%s checked %llu of 32 output bytes\n", name, (unsigned long long)sparse_span);
        exit(1);
    }
    if (rust == rust_nvnTextureViewSetFormat || rust == rust_nvnTextureViewSetTarget) {
        if (ref_views != 2 || view_reads != 1) {
            fprintf(stderr, "%s view translations C %u Rust %u\n", name, ref_views, view_reads);
            exit(1);
        }
        ++view_reads_saved;
    } else if (view_reads != ref_views) abort();
    if (rust == rust_nvnTextureBuilderSetStorage && a) {
        if (ref_builders != 2 || builder_reads != 1) {
            fprintf(stderr, "%s builder translations C %u Rust %u\n", name, ref_builders, builder_reads);
            exit(1);
        }
        ++storage_reads_saved;
    } else if (rust == rust_nvnTextureBuilderGetStorageSize && after.logs != old.logs && a) {
        /* The format for the diagnostic is already available in the made description. */
        if (ref_builders != 2 || builder_reads != 1) abort();
    } else if (builder_reads != ref_builders) {
        fprintf(stderr, "%s case %u: builder reads %u vs %u\n", name, cases, ref_builders, builder_reads);
        exit(1);
    }
    if ((rust == rust_nvnTextureBuilderGetStorageAlignment || rust == rust_nvnTextureInitialize ||
         rust == rust_nvnTextureInitializeFromNativeImage || no_layer) && layout_calls) {
        fprintf(stderr, "%s still called the host layout bridge %u times\n", name, layout_calls);
        exit(1);
    }
    if (rust == rust_nvnQueuePresentTexture && b == 15) state.window = preview_window.window;
    if (trace_value && (translations || logged != &state.event)) {
        fprintf(stderr, "EventGetValue retranslated the return value %u times\n", translations);
        exit(1);
    }
    if ((rust == rust_nvnSyncWait || rust == rust_frame) && old.sync.fenced == 1 && !old.sync.fence) {
        ++zero_checks;
        if (reads != 1 || global_reads) {
            fprintf(stderr, "zero fence queries: C %u Rust %u\n", reads, global_reads);
            exit(1);
        }
    } else if (global_reads != reads) abort();
    if (rust == rust_frame && after.tail_reads == 2 && tail[1] < 0) {
        uint64_t elapsed = core ? 30 : 20; /* two clock samples straddle the wait and any core reacquisition */
        uint64_t left = b == UINT64_MAX ? b : b > elapsed ? b - elapsed : 0;
        if (c.x[1] != left || c.x[0] != 100) {
            fprintf(stderr, "fallback deadline mismatch in case %u\n", cases);
            exit(1);
        }
        if (!b || b == UINT64_MAX) {
            if (after.events < 2 || strcmp(after.order + after.events - 2, "NG")) abort();
            after.order[after.events - 2] = 'G';
            after.order[--after.events] = 0;
            ++clocks_saved;
        }
    }
    for (unsigned i = 0; i < 4; ++i) {
        if (after.phases[i] != state.phases[i]) {
            fprintf(stderr, "%s case %u: phase %u expected %lld, saw %lld\n", name, cases, i,
                    (long long)after.phases[i], (long long)state.phases[i]);
            exit(1);
        }
    }
    if (after.image_texture.d.format != state.image_texture.d.format) {
        fprintf(stderr, "%s case %u: expected format %#x, saw %#x\n", name, cases,
                after.image_texture.d.format, state.image_texture.d.format);
        exit(1);
    }
    if (expected.x[0] != c.x[0]) {
        fprintf(stderr, "%s case %u: expected %#llx, saw %#llx\n", name, cases,
                (unsigned long long)expected.x[0], (unsigned long long)c.x[0]);
        exit(1);
    }
    if (memcmp(&expected, &c, sizeof c) || memcmp(&after, &state, sizeof state)) {
        fprintf(stderr, "%s case %u: expected %s at fence %llu, saw %s at fence %llu\n", name, cases,
                after.order, (unsigned long long)after.sync.fence, state.order, (unsigned long long)state.sync.fence);
        exit(1);
    }
    ++cases;
}
#define CHECK(name, a, b, d) check(#name, ref_##name, rust_##name, a, b, d)
static unsigned scene_checks;
static void check_scene_format(void) {
    nvn_tex_builder a = {0}, b = {0};
    for (unsigned flags = 0; flags < 1024; ++flags) {
        a.d = (nvn_texdesc){.target = flags & 1 ? 2 : 1, .format = flags & 2 ? 0x40 : 0x3f,
                              .flags = flags & 4 ? 0x18 : 8, .samples = flags & 8 ? 4 : 1,
                              .width = 1280 + flags, .height = 720, .depth = flags & 16 ? 2 : 1, .levels = flags & 32 ? 3 : 1};
        a.has_layout = !!(flags & 64);
        a.pkg_data = flags & 128 ? 20 : 0;
        a.scene_set = 0;
        b = a;
        for (int step = 0; step < 5; ++step) {
            hos_scene_rgba16f = !!(flags & 256) ^ (step & 1);
            if (step == 3) {
                /* Change just the last byte, including an otherwise ignored packed bit. */
                a.d.swizzle_pad ^= 0x800;
                b.d.swizzle_pad ^= 0x800;
            }
            if (step == 4) {
                a.scene_set = b.scene_set = 0;
                if (flags & 512) a.has_layout = b.has_layout = 1;
            }
            nvn_texdesc expected = ref_made_desc(&a), actual = made_desc(&b);
            if (memcmp(&a, &b, sizeof a) || memcmp(&expected, &actual, sizeof actual)) {
                fprintf(stderr, "scene format mismatch flags=%u step=%d\n", flags, step);
                exit(1);
            }
            ++scene_checks;
        }
    }
}

static void reset(uint32_t fenced, uint64_t fence) {
    memset(&state, 0, sizeof state);
    state.sync = (nvn_sync){0x12345678, fenced, fence};
}
static void check_present_failures(void) {
    detached_idle_enabled = 1;
    detached_published_generation = 45;
    for (unsigned flags = 0; flags < 16; ++flags) {
        reset(0, 0);
        hos_present_count = 0;
        core = flags & 1;
        tracing = flags & 2;
        int index = flags & 4 ? 4 : 2;
        published_texture = flags & 8 ? UINT64_MAX : 0;
        const uint64_t expected = index < 4 ? published_texture : 0;
        nvn_win *win = &preview_window.window;
        /* A corrupted count may pass the initial guest check but cannot
           make a fifth physical slot. The next field is the present count. */
        *win = (nvn_win){.ntex = 5, .presents = 12};
        uint64_t bad = 1;
        expect_error = NULL;
        if (hos_nvn_present(win, index, tracing, &present_host, &bad) || bad != expected ||
            win->presents != 12 || hos_present_count || state.texture_lookups || state.last_generation != 45)
            abort();
        if (core && published_texture && win->tex[2] != 12) abort();
        reset(0, 0);
        win->tex[2] = 0;
        expect_error = expected ? "guest memory %#llx + %#llx is outside the guest window" : "window texture %d";
        Ctx c = {.x = {2, 15, (uint64_t)index}};
        expect_rejection(rust_nvnQueuePresentTexture, &c);
        const char *order = tracing ? (core ? "NFANBE" : "NFANE") : (core ? "FABE" : "FAE");
        if (strcmp(state.order, order) || state.last_generation != 45 || win->presents != 12 ||
            hos_present_count || state.texture_lookups) abort();
    }
    published_texture = 0;
    detached_idle_enabled = tracing = core = 0;
    reset(0, 0);
    expect_error = "present of window texture %d";
    Ctx c = {.x = {2, 15, UINT64_MAX}};
    expect_rejection(rust_nvnQueuePresentTexture, &c);
    if (strcmp(state.order, "E")) abort();
    expect_error = NULL;
}
static void override_native_layout(nvn_tex *t) {
    if (t->gpu || t->serial || t->d.swizzle_r) abort();
    t->d.swizzle_r = 5;
    nvn_tex_layout(&t->d, &t->L);
    note('B');
}
static void check_native_layout(void) {
    reset(0, 0);
    nvn_tex *t = &state.image_texture;
    t->magic = NVN_MAGIC('T', 'E', 'X', 0);
    t->serial = 9;
    /* With identical guest addresses, the image sees target as format,
       format as width, flags as height and samples:width as storage.
       Only the Rust entry reads the overlapping spans. */
    state.image.storage = 1ull << 32;
    const nvn_native_image *same = (const nvn_native_image *)(const void *)t;
    if (hos_nvn_image_texture(t, same, &texture_host, NULL) || strcmp(state.order, "DRSPC") ||
        state.released.serial != 9 || t->gpu != state.image.storage || t->d.format != 1 || t->d.width != 1 ||
        t->d.height != 0x41 || t->d.stride != 4 || t->d.swizzle_r != 2 || t->d.swizzle_g != 3 ||
        t->d.swizzle_b != 4 || t->d.swizzle_a != 5 || memcmp((const uint8_t *)&t->L + 36, "\0\0\0\0", 4) ||
        memcmp(t, &state.created, sizeof *t)) abort();
    reset(0, 0);
    state.image = (nvn_native_image){.magic = NVN_MAGIC('N', 'I', 'M', 'G'), .format = NVN_FORMAT_RGBA8,
                                     .width = 4, .height = 8, .storage = 123};
    if (!hos_nvn_image_texture(t, &state.image, &texture_host, override_native_layout) ||
        strcmp(state.order, "BSPC") || state.created.d.swizzle_r != 5 || t->gpu != 123) abort();
}
static void check_texture_failures(void) {
    /* A rejected pool or package must return through Rust before the host
       diagnoses it. A zero GPU address rejects the package before translation. */
    const struct { const void *pool; int64_t off; int status; const char *error, *order; } failures[] = {
        {pool_bytes, 0, HOS_NVN_TEX_POOL_RANGE, "object pointer %p is outside the guest window", "DRE"},
        {pool_bytes + 1, 0, HOS_NVN_TEX_POOL_ALIGN, "invalid texture pool", "DRE"},
        {&pool, 0, HOS_NVN_TEX_DATA_RANGE, "guest memory %#llx + %#llx is outside the guest window", "DRGE"},
        {&pool, -(int64_t)pool.gpu, 0, "packaged texture data without storage", "DRE"},
    };
    for (size_t i = 0; i < sizeof failures / sizeof failures[0]; ++i) {
        reset(0, 0);
        nvn_tex_builder *b = &state.builder_tex;
        b->d = (nvn_texdesc){.target = 2, .format = 0x25, .flags = 0x200, .depth = 33, .pkg_block_h = -127};
        memcpy(&b->pool, &failures[i].pool, sizeof b->pool);
        b->off = failures[i].off;
        b->pkg_data = UINT64_MAX;
        state.image_texture.magic = NVN_MAGIC('T', 'E', 'X', 0);
        state.image_texture.serial = 9;
        State before;
        memcpy(&before, &state, sizeof before);
        expect_error = NULL;
        if (hos_nvn_texture_init(&state.image_texture, b, 0, &texture_host) != failures[i].status ||
            state.serial || state.image_texture.serial) abort();
        memcpy(&state, &before, sizeof state);
        expect_error = failures[i].error;
        Ctx c = {.x = {18, 19}};
        expect_rejection(rust_nvnTextureInitialize, &c);
        if (state.serial || state.image_texture.serial || state.image_texture.L.size != 32768 ||
            strcmp(state.order, failures[i].order)) abort();
    }
    expect_error = NULL;
}
static void check_storage(void) {
    reset(0, 0);
    for (int i = 0; i < 3; ++i) {
        CHECK(nvnTextureBuilderGetStorageSize, 0, 0, 0);
        CHECK(nvnTextureBuilderGetStorageAlignment, 0, 0, 0);
    }
    if (state.logs != 4) abort();
    nvn_texdesc *d = &state.builder_tex.d;
    for (unsigned w = 383; w <= 1921; ++w) {
        *d = (nvn_texdesc){.target = 1, .format = 0x34, .width = w, .height = w, .depth = 1, .levels = 1};
        CHECK(nvnTextureBuilderGetStorageSize, 19, 0, 0);
        CHECK(nvnTextureBuilderGetStorageAlignment, 19, 0, 0);
    }
    for (int format = -1; format <= 0x9d; ++format) {
        for (int mode = 0; mode < 4; ++mode) {
            *d = (nvn_texdesc){.target = mode ? 1 : 10, .format = format, .width = 500, .height = 500,
                               .levels = 1, .flags = mode == 2 ? 0x10 : mode == 3 ? 0x40 : 0,
                               .pkg_block_h = -127};
            CHECK(nvnTextureBuilderGetStorageAlignment, 19, 0, 0);
            hos_scene_rgba16f ^= 1;
            CHECK(nvnTextureBuilderGetStorageSize, 19, 0, 0);
        }
    }
    printf("alignment full layouts: C %u Rust 0\n", align_layouts);
}
static void check_view_offsets(void) {
    reset(0, 0);
    CHECK(nvnTextureBuilderGetViewOffset, 0, 21, 0);
    CHECK(nvnTextureBuilderGetViewOffset, 19, 0, 0);
    CHECK(nvnTextureGetViewOffset, 18, 0, 0);
    static const int formats[] = {0, 0x25, 0x3f, 0x41, 0x94};
    for (unsigned i = 0; i < 2048; ++i) {
        nvn_texdesc d = {.target = (int)(i % 11), .format = formats[i % 5], .width = 131, .height = 160, .depth = 36,
                         .levels = 9, .samples = i & 512 ? 4 : 1, .flags = i & 16 ? 0x10 : i & 32 ? 0x200 : 0,
                         .pkg_block_h = i & 64 ? -127 : 0};
        state.builder_tex.d = state.image_texture.d = d;
        /* A made texture uses the stored stride, even when it differs from a fresh layout. */
        state.image_texture.L.layer_size = i & 1024 ? UINT64_MAX - i : 0x457;
        state.view = (nvn_view){.set_levels = !!(i & 1), .set_layers = !!(i & 2),
                                .base_level = i & 4 ? 255 : (i >> 7) % 10, .min_layer = i & 8 ? 65535 : (i >> 7) % 4};
        CHECK(nvnTextureBuilderGetViewOffset, 19, 21, 0);
        CHECK(nvnTextureGetViewOffset, 18, 21, 0);
    }
    printf("explicit builder full layouts without layer displacement: C %u Rust 0\n", view_layouts);
}
static void check_views(void) {
    reset(0, 0);
    for (unsigned i = 0; i < 256; ++i) {
        memset(&state.view, (int)i, sizeof state.view);
        CHECK(nvnTextureViewGetLevels, 21, 22, 23);
        CHECK(nvnTextureViewGetLayers, 21, 22, 23);
        CHECK(nvnTextureViewGetFormat, 21, 22, 0);
        CHECK(nvnTextureViewGetTarget, 21, 22, 0);
        CHECK(nvnTextureViewSetLevels, 21, i, 255 - i);
        CHECK(nvnTextureViewSetLayers, 21, i * 257, 65535 - i);
        CHECK(nvnTextureViewSetFormat, 21, 0xabcd0000u | (i * 257), 0);
        CHECK(nvnTextureViewSetTarget, 21, 0xffffff00u | i, 0);
        CHECK(nvnTextureViewSetSwizzle, 21, i % 6, 3);
        CHECK(nvnTextureViewSetDepthStencilMode, 21, 0, 0);
        CHECK(nvnTextureViewGetLevels, 21, 22, 22);
        CHECK(nvnTextureViewGetLayers, 21, 22, 23);
        CHECK(nvnTextureViewGetFormat, 21, 22, 0);
        CHECK(nvnTextureViewGetTarget, 21, 23, 0);
        CHECK(nvnTextureViewSetDefaults, 21, 0, 0);
    }
    expect_error = "texture view levels %u/%u";
    CHECK(nvnTextureViewSetLevels, 21, 0, 256);
    expect_error = "texture view layers %u/%u";
    CHECK(nvnTextureViewSetLayers, 21, 65536, 0);
    expect_error = "texture view swizzle %u";
    CHECK(nvnTextureViewSetSwizzle, 21, 2, 3);
    expect_error = NULL;
    CHECK(nvnTextureViewSetDepthStencilMode, UINT64_MAX, 0xabcdef1200000000ull, 0);
    expect_error = "stencil-plane texture view sampling";
    CHECK(nvnTextureViewSetDepthStencilMode, 21, 1, 0);
    CHECK(nvnTextureViewSetDepthStencilMode, UINT64_MAX, 0xabcdef1280000000ull, 0);
    expect_error = NULL;
    printf("%u repeated view translations avoided\n", view_reads_saved);
}
static void check_builder(void) {
    reset(0, 0);
    static const unsigned widths[] = {1920, 2560, 2048, 1536, 3840, 4096};
    for (unsigned i = 0; i < 256; ++i) {
        memset(&state.builder_tex, (int)i, sizeof state.builder_tex);
        CHECK(nvnTextureBuilderSetDevice, 19, 7, 0);
        CHECK(nvnTextureBuilderSetDefaults, 19, 0, 0);
        if (state.builder_tex.dev != &pool) abort();
        state.builder_tex.scene_set = 1;
        state.builder_tex.scene_on = i & 1;
        state.builder_tex.scene_key = ~i;
        CHECK(nvnTextureBuilderSetFlags, 19, ~i, 0);
        CHECK(nvnTextureBuilderSetTarget, 19, i % 11, 0);
        CHECK(nvnTextureBuilderSetWidth, 19, i, 0);
        CHECK(nvnTextureBuilderSetHeight, 19, ~i, 0);
        CHECK(nvnTextureBuilderSetDepth, 19, i, 0);
        CHECK(nvnTextureBuilderSetSize1D, 19, i + 1, 0);
        CHECK(nvnTextureBuilderSetSize2D, 19, widths[i % 6], i + 2);
        CHECK(nvnTextureBuilderSetSize3D, 19, ~i, i * 7);
        CHECK(nvnTextureBuilderSetLevels, 19, i, 0);
        CHECK(nvnTextureBuilderSetFormat, 19, ~i, 0);
        CHECK(nvnTextureBuilderSetDepthStencilMode, 19, 0, 0);
        CHECK(nvnTextureBuilderSetSamples, 19, ~i, 0);
        CHECK(nvnTextureBuilderSetStride, 19, UINT64_MAX - i, 0);
        CHECK(nvnTextureBuilderSetStorage, 19, i & 1 ? 7 : 0, UINT64_MAX - i);
        state.builder_tex.d.swizzle_pad = 0xaaa;
        for (unsigned j = 0; j < 8; ++j) state.layout.layout[j] = (uint8_t)(i + 17 * j);
        CHECK(nvnTextureBuilderSetPackagedTextureLayout, 19, 24, 0);
        CHECK(nvnTextureBuilderSetSwizzle, 19, i % 6, 3);
        CHECK(nvnTextureBuilderSetPackagedTextureLayout, 19, 0, 0);
        CHECK(nvnTextureBuilderSetPackagedTextureData, 19, UINT64_MAX - i, 0);
        CHECK(nvnTextureBuilderGetPackagedTextureData, 19, 0, 0);
    }
    if (state.events != (block ? 24u : 0u)) abort();
    expect_error = "texture swizzle %u";
    CHECK(nvnTextureBuilderSetSwizzle, 19, 1, 3);
    expect_error = NULL;
    CHECK(nvnTextureBuilderSetDepthStencilMode, UINT64_MAX, 0xabcdef1200000000ull, 0);
    expect_error = "stencil-plane texture sampling";
    CHECK(nvnTextureBuilderSetDepthStencilMode, 19, 1, 0);
    CHECK(nvnTextureBuilderSetDepthStencilMode, UINT64_MAX, 0xabcdef1280000000ull, 0);
    expect_error = NULL;
    CHECK(nvnTextureBuilderSetStorage, 0, 7, 17);
    CHECK(nvnTextureBuilderSetSwizzle, 0, 1, 2);
    CHECK(nvnTextureBuilderGetPackagedTextureData, 0, 0, 0);
    printf("%u repeated storage translations avoided\n", storage_reads_saved);
}
static void check_sparse(void) {
    reset(0, 0);
    unsigned requested = 0, tiled = 0;
    for (int format = -1; format <= 0x9d; ++format) {
        nvn_texdesc *d = &state.image_texture.d;
        *d = (nvn_texdesc){.format = format};
        CHECK(nvnTextureGetSparseTileLayout, 18, 25, 0);
        uint32_t w = state.sparse[2], h = state.sparse[3];
        const uint32_t sizes[][3] = {
            {w - 1, h, 1}, {w, h - 1, 2}, {w, h, 1}, {2*w, 2*h, 1},
            {2*w, 2*h, 12}, {1920, 1080, 11}, {UINT32_MAX, UINT32_MAX, 255},
        };
        for (unsigned j = 0; j < sizeof sizes / sizeof *sizes; ++j) {
            d->width = sizes[j][0];
            d->height = sizes[j][1];
            d->levels = sizes[j][2];
            memset(state.sparse, 0xa5, sizeof state.sparse);
            CHECK(nvnTextureGetSparseTileLayout, 18, 25, 0);
            if (state.sparse[0] != 0xa5a5a5a5 || state.sparse[9] != 0xa5a5a5a5) abort();
            requested += d->levels;
            tiled += state.sparse[1];
        }
    }
    printf("sparse levels: %u requested, %u tiled\n", requested, tiled);
}
static void check_properties(void) {
    reset(0, 0);
    CHECK(nvnTextureSetDebugLabel, 18, 19, 0);
    nvn_tex *t = &state.image_texture;
    for (unsigned i = 0; i < 256; ++i) {
        t->d = (nvn_texdesc){.format = (int)~i, .flags = (int)~(i * 3), .samples = -(int)i, .target = i ? i % 11 : -1,
                             .width = i, .height = ~i, .depth = i * 5, .levels = i + 1, .stride = i * 257,
                             .swizzle_r = i, .swizzle_g = i >> 3, .swizzle_b = i >> 2, .swizzle_a = i >> 5};
        t->pool = state.builder_tex.pool = i & 1 ? &pool : NULL;
        t->off = state.builder_tex.off = -(int64_t)i;
        state.builder_tex.d = t->d;
        t->L.size = UINT64_MAX - i;
        t->gpu = UINT64_C(1) << (i % 64);
        t->serial = ~t->gpu;
#define PROPERTY(suffix) CHECK(nvnTextureBuilderGet##suffix, 19, 0, 0); CHECK(nvnTextureGet##suffix, 18, 0, 0)
        PROPERTY(StorageClass);
        PROPERTY(Flags);
        PROPERTY(Width);
        PROPERTY(Height);
        PROPERTY(Depth);
        PROPERTY(Levels);
        PROPERTY(Format);
        PROPERTY(Samples);
        PROPERTY(Target);
        PROPERTY(Stride);
        PROPERTY(MemoryOffset);
        PROPERTY(MemoryPool);
        PROPERTY(ZCullStorageSize);
#undef PROPERTY
        CHECK(nvnTextureGetStorageSize, 18, 0, 0);
        CHECK(nvnTextureGetTextureAddress, 18, 0, 0);
        CHECK(nvnTextureGetDebugID, 18, 0, 0);
        CHECK(nvnTextureGetRawStorageClass, 18, 0, 0);
        CHECK(nvnTextureGetSwizzle, 18, 22, 23);
        state.created = *t;
        ++state.created.serial;
        ++state.created.off;
        state.created.pool = NULL;
        CHECK(nvnTextureCompare, 18, 26, 0);
        state.created.gpu ^= 1;
        CHECK(nvnTextureCompare, 18, 26, 0);
        state.created.gpu = t->gpu;
        ((uint8_t *)&state.created.d)[i % sizeof t->d] ^= 0x80;
        CHECK(nvnTextureCompare, 18, 26, 0);
        CHECK(nvnTextureCompare, 18, 18, 0);
    }
    printf("%u repeated self lookups avoided\n", self_reads_saved);
}
int main(int argc, char **argv) {
    block = argc == 2 && !strcmp(argv[1], "block");
    reset(1, 21);
    CHECK(nvnSyncInitialize, 1, 0, 0);
    const unsigned before = state.logs;
    for (unsigned i = 1; i <= 9; ++i) {
        CHECK(nvnQueueWaitSync, 2, 0, 0);
        state.sync.fenced = 1;
        CHECK(nvnQueueWaitSync, 2, 1, 0);
        state.sync.fenced = 0;
        CHECK(nvnQueueWaitSync, 2, 1, 0);
        if (state.logs != before + (i < 8 ? i : 8)) return 1;
    }
    CHECK(nvnQueueFenceSync, 2, 1, 0);
    if (state.sync.fence != 17 || state.held_reads != 1) return 1;
    reset(0, 0);
    held[0] = 3;
    held[1] = 1;
    CHECK(nvnQueueFenceSync, 99, 1, 0); /* no queue lookup in the held branch */
    if (state.sync.fence != 21 || state.held_reads != 2) return 1;
    CHECK(nvnSyncFinalize, 1, 0, 0);
    CHECK(nvnSyncInitializeFromNativeSyncHandle, 1, 0, 0);
    for (core = 0; core <= 1; ++core) {
        reset(0, 12);
        state.window.active = 3;
        CHECK(nvnWindowAcquireTexture, 3, 1, 4);
        state.window.active = 0;
        state.window.ntex = 3;
        state.sync.fenced = 0;
        CHECK(nvnWindowAcquireTexture, 3, 0, 4);
        CHECK(nvnQueueFinish, 2, 0, 0);
        CHECK(frame, 0, 0, 0);
        for (unsigned i = 0; i < 6; ++i) {
            unsigned kind = (unsigned[]){0, 3, 1, 1, 1, 1}[i];
            uint64_t fence = (uint64_t[]){17, 0, 17, 20, 21, 0}[i];
            for (int j = 0; j < 12; ++j) {
                uint64_t timeout = (uint64_t[]){0, 10, 500, UINT64_MAX}[j % 4];
                poll = j >= 8;
                waited = j & 1;
                tail[0] = j == 6 ? -1 : j == 7;
                tail[1] = j < 4 ? -1 : j & 1;
                reset(kind, fence);
                CHECK(nvnSyncWait, 1, timeout, 0);
                if (state.waits == 2 && state.timeouts[1] != (block ? INT64_MAX : timeout)) return 1;
                reset(kind, fence);
                CHECK(frame, 1, timeout, 0);
            }
        }
    }
    reset(0, 0);
    memset(&state.event, 0xa5, sizeof state.event);
    memset(&state.builder, 0xa5, sizeof state.builder);
    CHECK(nvnEventBuilderSetDefaults, 6, 0, 0);
    CHECK(nvnEventInitialize, 99, 6, 0); /* no pool, no event lookup */
    CHECK(nvnEventBuilderSetStorage, 6, 7, -16);
    CHECK(nvnEventInitialize, 5, 6, 0);
    if (state.event.gpu != UINT64_MAX - 7) return 1;
    for (available = 0; available <= 4; ++available) {
        for (unsigned mode = 0; mode <= 2; ++mode) {
            memset(state.order, 0, sizeof state.order);
            state.events = 0;
            state.memory = UINT32_MAX;
            CHECK(nvnEventGetValue, 5, 0, 0);
            CHECK(nvnEventSignal, 5, mode, 42);
            if (strcmp(state.order, mode == 1 ? "RRWS" : "RWS")) return 1;
            if (available == 4 && state.notified != (mode == 1 ? 41u : 42u)) return 1;
        }
    }
    available = 4;
    state.memory = 0x1234;
    trace_value = 1;
    CHECK(nvnEventGetValue, 5, 0, 0);
    trace_value = 0;
    CHECK(nvnEventFinalize, 5, 0, 0);
    for (int n = 0; n <= 4; ++n) {
        for (int active = 0; active <= 4; ++active) {
            if (active == 1) continue;
            reset(0, 0);
            memset(&state.win_builder, 0xa5, sizeof state.win_builder);
            memset(&state.window, 0xa5, sizeof state.window);
            CHECK(nvnWindowBuilderSetDevice, 8, 2, 0);
            CHECK(nvnWindowBuilderSetDefaults, 8, 0, 0);
            CHECK(nvnWindowBuilderSetNativeWindow, 8, UINT64_MAX, 0);
            CHECK(nvnWindowBuilderGetNativeWindow, 8, 0, 0);
            CHECK(nvnWindowBuilderSetPresentInterval, 8, -2, 0);
            CHECK(nvnWindowBuilderGetPresentInterval, 8, 0, 0);
            CHECK(nvnWindowBuilderSetTextures, 8, 4, 9);
            CHECK(nvnWindowBuilderSetTextures, 8, n, 9);
            if (active) CHECK(nvnWindowBuilderSetNumActiveTextures, 8, active, 0);
            CHECK(nvnWindowInitialize, 3, 8, 0);
            if (n < 2 || active > n) {
                if (state.texture_lookups) return 1;
                continue;
            }
            CHECK(nvnWindowGetNumTextures, 3, 0, 0);
            CHECK(nvnWindowGetNumActiveTextures, 3, 0, 0);
            CHECK(nvnWindowGetPresentInterval, 3, 0, 0);
            CHECK(nvnWindowSetPresentInterval, 3, 2, 0);
            CHECK(nvnWindowSetPresentInterval, 3, 3, 0);
            CHECK(nvnWindowGetCrop, 3, 14, 0);
            if (state.rect.width != 1000) return 1;
            state.window.tex[0] = 11;
            CHECK(nvnWindowGetCrop, 3, 14, 0);
            if (state.rect.width != 1100 || state.texture_lookups != 3) return 1;
            CHECK(nvnWindowSetCrop, 3, -1, 7);
            unsigned logs = state.logs;
            CHECK(nvnWindowSetCrop, 3, -1, 7);
            CHECK(nvnWindowGetCrop, 3, 14, 0);
            if (state.rect.width != 640 || logs != state.logs || state.texture_lookups != 3) return 1;
            CHECK(nvnWindowSetNumActiveTextures, 3, n, 0);
            expected_active = n;
            for (int i = 0; i <= n; ++i) {
                state.sync.fenced = 0;
                CHECK(nvnWindowAcquireTexture, 3, 1, 4);
                if (state.index != i % n) return 1;
            }
            CHECK(nvnWindowFinalize, 3, 0, 0);
            CHECK(nvnWindowSetDebugLabel, 3, 0, 0);
        }
    }
    detached_boot_addr = (uintptr_t)&preview_window;
    for (unsigned flags = 0; flags < 32; ++flags) {
        reset(0, 0);
        tracing = flags & 1;
        core = flags & 2;
        detached_idle_enabled = flags & 4;
        detached_published_generation = flags & 8 ? UINT64_MAX : 0;
        unsigned window = flags & 16 ? 15 : 3;
        state.window.ntex = 3;
        state.window.presents = UINT64_MAX;
        published_texture = detached_idle_enabled && window == 15 ? 12 : 0;
        state.window.tex[2] = published_texture ? UINT64_MAX : 12;
        state.window.crop[2] = 800;
        CHECK(nvnQueuePresentTexture, 2, window, 2);
        const char *order = tracing ? (core ? "NFANPNBND" : "NFANPNND") : (core ? "FAPBD" : "FAPD");
        if (strcmp(state.order, order) || state.texture_lookups != 1 || state.window.presents) return 1;
        if (state.generation != (detached_idle_enabled && window == 15 ? detached_published_generation : 0)) return 1;
        if (state.last_generation != state.generation || state.last_window != (detached_idle_enabled ? window : 0) ||
            state.last_queue != (detached_idle_enabled ? 18u : 0) || state.last_instance != (detached_idle_enabled ? 7u : 0)) return 1;
    }
    check_present_failures();
    for (unsigned flags = 0; flags < 8; ++flags) {
        reset(0, 0);
        memset(&state.img_builder, 0xa5, sizeof state.img_builder);
        memset(&state.image, 0xa5, sizeof state.image);
        allocation = flags & 1 ? 0x123456780000ull : 0;
        CHECK(nvnNativeImageBuilderSetDevice, 16, flags & 2 ? 2 : 0, 0);
        CHECK(nvnNativeImageBuilderSetDefaults, 16, 0, 0);
        CHECK(nvnNativeImageBuilderGetDevice, 16, 0, 0);
        CHECK(nvnNativeImageBuilderGetFormat, 16, 0, 0);
        if (flags & 4) CHECK(nvnNativeImageBuilderSetFormat, 16, -1, 0);
        CHECK(nvnNativeImageBuilderSetMemoryPermission, 16, INT32_MIN, 0);
        CHECK(nvnNativeImageBuilderGetMemoryPermission, 16, 0, 0);
        CHECK(nvnNativeImageBuilderSetNativeImageHandle, 16, UINT64_MAX, 0);
        CHECK(nvnNativeImageBuilderGetNativeImageHandle, 16, 0, 0);
        CHECK(nvnNativeImageInitialize, 17, 16, 0);
        CHECK(nvnNativeImageFinalize, 17, 0, 0);
        if (state.image.magic || state.image.storage != allocation ||
            strcmp(state.order, allocation ? "MT" : "M")) return 1;
    }
    for (unsigned flags = 0; flags < 64; ++flags) {
        reset(0, 0);
        state.serial = UINT32_MAX;
        state.image.magic = flags & 1 ? NVN_MAGIC('N', 'I', 'M', 'G') : 0;
        state.image.width = flags & 2 ? -1 : 1920;
        state.image.height = flags & 2 ? 0 : 1080;
        state.image.storage = flags & 4 ? UINT64_MAX : 0;
        state.image.format = flags & 8 ? -1 : NVN_FORMAT_RGBA8;
        memset(&state.image_texture, 0xa5, sizeof state.image_texture);
        if (flags & 16) state.image_texture.magic = NVN_MAGIC('T', 'E', 'X', 0);
        if (flags & 32) state.image_texture.serial = 0;
        CHECK(nvnTextureInitializeFromNativeImage, 18, 17, 0);
        const char *first = (flags & 48) == 16 ? "DRSPC" : "SPC";
        if (strcmp(state.order, first) || memcmp(&state.created, &state.image_texture, sizeof state.created)) return 1;
        if (!(flags & 10) && (state.created.L.size != 1920 * 1080 * 4 || state.created.d.stride != 1920 * 4)) return 1;
        nvn_tex old;
        memcpy(&old, &state.created, sizeof old);
        state.image.storage = 0x12345678;
        CHECK(nvnTextureInitializeFromNativeImage, 18, 17, 0);
        if (memcmp(&old, &state.released, sizeof old) || strcmp(state.order + strlen(first), "DRSPC")) return 1;
    }
    for (unsigned flags = 0; flags < 128; ++flags) {
        reset(0, 0);
        nvn_tex_builder *b = &state.builder_tex;
        b->d = (nvn_texdesc){.target = 1, .format = 0x3f, .flags = 8, .width = 4, .height = 4, .levels = 1, .depth = 1};
        b->pool = flags & 1 ? &pool : NULL;
        b->off = flags & 2 ? -16 : 8;
        b->has_layout = !!(flags & 4);
        memset(b->layout, 0xa5, sizeof b->layout);
        b->pkg_data = flags & 8 ? (flags & 4 ? 29 : 20) : 0;
        u_ = flags & 16 ? &detached_descriptor_only : NULL;
        failed_write = !!(flags & 32);
        hos_scene_rgba16f = flags & 64 ? 1 : 0;
        int format = made_desc(b).format;
        hos_scene_rgba16f ^= 1;
        state.image.storage = b->pool ? pool.gpu + (uint64_t)b->off : 0;
        state.image_texture.magic = NVN_MAGIC('T', 'E', 'X', 0);
        state.image_texture.serial = 9;
        expect_error = b->pkg_data && (!b->pool || failed_write) ? "packaged texture data without storage" : NULL;
        CHECK(nvnTextureInitialize, 18, 19, 0);
        if (b->scene_set || state.image_texture.d.format != format || strncmp(state.order, "DR", 2)) return 1;
        if (expect_error) {
            if (state.serial || strcmp(state.order, b->pool ? "DRGWE" : "DRE")) return 1;
            continue;
        }
        if (state.serial != 1 || (b->pkg_data && strncmp(state.order, "DRGW", 4))) return 1;
        const char *publication = state.order + (b->pkg_data ? 4 : 2);
        if (strcmp(publication, u_ ? "S" : state.image.storage && state.image.storage < VBASE ? "SPCHL" : "SPCL")) return 1;
        CHECK(nvnTextureFinalize, 18, 0, 0);
        if (state.image_texture.magic || !state.released.magic) return 1;
    }
    expect_error = NULL;
    u_ = NULL;
    reset(0, 0);
    CHECK(nvnTextureInitialize, 18, 0, 0);
    check_native_layout();
    check_texture_failures();
    check_scene_format();
    check_storage();
    check_view_offsets();
    check_views();
    check_builder();
    check_sparse();
    check_properties();
    printf("%u sync comparisons, %u scene checks, %u zero-fence queries and %u clock reads avoided, block=%d\n",
           cases, scene_checks, zero_checks, clocks_saved, block);
    return 0;
}
