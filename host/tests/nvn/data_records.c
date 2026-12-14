/* Record-time copies and the guest's memory budget, including the bytes after an odd-sized payload. */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t x[32], vreg[3][2]; } Ctx;
#define RET(v) (c->x[0] = (uint64_t)(v))
typedef int SRWLOCK;
#include "cut/bs_types.inc"
static nvn_cmd cmd;
static nvn_prog shader;
static nvn_prog_builder builder;
static struct {
    nvn_queue_builder builder;
    nvn_queue object;
    uint8_t error[8];
} queue_state;
static unsigned queue_lookups;
static struct {
    nvn_samp_builder builder;
    nvn_samp object;
    uint32_t color[4];
    union { int i; float f; } out[3];
} sampler;
static unsigned sampler_lookups;
static _Alignas(8) uint8_t packed[32];
static unsigned packed_lookups;
static nvn_dpool descriptor;
static unsigned descriptor_reads;
static const void *odd_view;
static int aligned_view;
static struct {
    int calls, kind, id;
    const void *value, *view;
} registration;
#define RETP(p) RET((p) ? 2 : 0)
void rx_nvn_set_texture_pool_size(int count) {
    if (descriptor.n != count) abort();
    ++registration.calls;
    registration.kind = 1;
    registration.id = count;
}
void rx_nvn_register_texture(int id, const nvn_tex *t, const nvn_view *v) {
    ++registration.calls;
    registration.kind = 2;
    registration.id = id;
    registration.value = t;
    if (odd_view) {
        if (!v || memcmp(v, odd_view, sizeof *v)) abort();
        aligned_view = (uintptr_t)v % _Alignof(nvn_view) == 0;
    } else registration.view = v;
}
void rx_nvn_register_sampler(int id, const nvn_samp_par *p) {
    ++registration.calls;
    registration.kind = 3;
    registration.id = id;
    registration.value = p;
}
static nvn_event event = {.gpu = 0x1234567887654321ull};
static nvn_tex texture;
static nvn_pool pools[2];
static nvn_view views[2];
static NVNcopyRegion regions[2] = {{1, -2, 3, 960, 128, 4}, {8, 9, 10, 11, 12, 13}};
static uint64_t targets[8] = {5, 6, 0, 5, 0, 6, 0, 5}, view_ids[8] = {0, 7, 8, 7, 0, 0, 8, 7};
static int reservations, owner_lookups, separate_draw_writes, separate_bind_writes;
static int scalar_writes;
static _Alignas(8) uint8_t guest[0x10000], bytes[0x10000 + 24 + OP_RESERVE], expected[sizeof bytes];
static cmd_rec recording = {.seg = bytes, .cur = bytes, .end = bytes + sizeof bytes};
static jmp_buf failed;
static int blend_error, blend_rejected;
static uint64_t bad_address, bad_size;
static void die(const char *fmt, ...) {
    if (!strcmp(fmt, "bind of %d array elements at guest address 0")) bad_address = bad_size = 0;
    if (!strcmp(fmt, "guest memory %#llx + %#llx is outside the guest window") ||
        !strcmp(fmt, "recording refers to an uninitialized texture object %#llx")) {
        va_list args;
        va_start(args, fmt);
        bad_address = va_arg(args, unsigned long long);
        bad_size = *fmt == 'g' ? va_arg(args, unsigned long long) : 0;
        va_end(args);
    }
    if (!strcmp(fmt, "advanced blend mode %d")) {
        va_list args;
        va_start(args, fmt);
        blend_error = va_arg(args, int);
        va_end(args);
        ++blend_rejected;
        return;  /* Do not longjmp across the Rust mode check. */
    }
    longjmp(failed, 1);
}
#define NVN_OBJ_MIN 1u
/* Guest translation from Rust returns null on failure. Only host code may
   unwind to the test's error handler. */
static void *hos_guest_range(uint64_t a, uint64_t size) {
    static nvn_tex empty;
    if (size == sizeof(nvn_prog)) {
        if (a == 15) return guest + 1;
        if (a == 29) {
            if (owner_lookups != 1 || reservations != 1 || cmd.cmd_used || recording.cur != bytes + 136) abort();
            return (uint8_t *)&cmd + 24;
        }
    }
    if (a == 2 && size <= sizeof guest) return guest;
    if (a == 3 && size <= 8) return guest;
    if (a == 28 && size <= sizeof cmd - offsetof(nvn_cmd, cmd_used)) {
        if (!reservations || !cmd.cmd_used) abort();
        return (uint8_t *)&cmd + offsetof(nvn_cmd, cmd_used);
    }
    if ((a == 5 || a == sizeof(nvn_p_set_rt) + 8) && size == sizeof texture) return &texture;
    if (a == 6 && size == sizeof texture) return guest + 1;
    if ((a == 7 || a == 8) && size == sizeof *views) return &views[a - 7];
    if ((a == 9 || a == 10) && size == sizeof *regions) return &regions[a - 9];
    if (a == 32 && size == sizeof *views) return guest + 321;
    if (a == 33 && size == sizeof texture) return &empty;
    if (a == 35 && size == sizeof *regions) return guest + 353;
    if (a == 36 && size == 16) return guest + 385;
    return NULL;
}
static void *gw(uint64_t a, uint64_t size) {
    if (a == 39 || a == 40)
        die("guest memory %#llx + %#llx is outside the guest window", (unsigned long long)a, (unsigned long long)size);
    if (a == 34) die("unmapped first byte");
    if (a == 5 || a == 7 || a == 8 || a == 20) ++descriptor_reads;
    if (a == 1) return &cmd;
    if (a == 4 && size <= sizeof event) return &event;
    if (a == 37 && size == sizeof event) return guest + 419;
    if (a == 38 && size == sizeof event)
        return (uint8_t *)&cmd + offsetof(nvn_cmd, cmd_used) - offsetof(nvn_event, gpu);
    if (a == 5 && size <= sizeof texture) return &texture;
    if (a == 6 && size <= sizeof texture) return guest + 1;
    if ((a == 7 || a == 8) && size <= sizeof *views) return &views[a - 7];
    if ((a == 9 || a == 10) && size <= sizeof *regions) return &regions[a - 9];
    if (a == 11 && size <= sizeof targets) return targets;
    if (a == 12 && size <= sizeof view_ids) return view_ids;
    if (a == 13 && size <= sizeof shader) return &shader;
    if (a == 14 && size <= sizeof builder) return &builder;
    if (a == 15 && size < sizeof guest) return guest + 1;
    if (a == 16 && size <= sizeof queue_state.builder) { ++queue_lookups; return &queue_state.builder; }
    if (a == 17 && size <= sizeof queue_state.object) { ++queue_lookups; return &queue_state.object; }
    if (a == 18 && size <= sizeof queue_state.error) { ++queue_lookups; return queue_state.error; }
    if (a == 19 && size <= sizeof sampler.builder) { ++sampler_lookups; return &sampler.builder; }
    if (a == 20 && size <= sizeof sampler.object) { ++sampler_lookups; return &sampler.object; }
    if (a == 21 && size <= sizeof sampler.color) return sampler.color;
    if (a >= 22 && a <= 24 && size <= sizeof *sampler.out) return &sampler.out[a - 22];
    if (a == 25 && size <= sizeof descriptor) return &descriptor;
    if (a == 26 && size <= sizeof packed) { ++packed_lookups; return packed; }
    if (a == 27 && size <= sizeof cmd - 97) return (uint8_t *)&cmd + 97;
    if (a == 28 && size <= sizeof cmd - offsetof(nvn_cmd, cmd_used))
        return (uint8_t *)&cmd + offsetof(nvn_cmd, cmd_used);
    if (a == 29 && size <= sizeof cmd - 24) return (uint8_t *)&cmd + 24;
    if (a == 30 && size <= sizeof targets) return guest + 161;
    if (a == 31 && size <= sizeof view_ids) return guest + 241;
    if (a == 32 || a == 35 || a == 36 || a == sizeof(nvn_p_set_rt) + 8) return hos_guest_range(a, size);
    if (a == 3) {
        if (size > 8) die("short guest span");
        return guest;  /* Only the first eight bytes are in the simulated window. */
    }
    if (a != 2 || size > sizeof guest) abort();
    return guest;
}
static int adopt_on_reserve;
static cmd_rec *cmd_host(nvn_cmd *o) {
    if (o != &cmd) abort();
    ++owner_lookups;
    if (adopt_on_reserve && !o->slot) o->slot = 37;
    return &recording;
}
static unsigned released, adopted;
static uint64_t lo, hi;
static void cmd_release(nvn_cmd *o) { released = o->slot; o->slot = 0; }
static void cmd_adopt(nvn_cmd *o) {
    if (o->slot || o->magic != NVN_MAGIC('C', 'M', 'D', 'B') || o->inline_cur != UINT64_MAX) abort();
    o->slot = ++adopted;
}
static void release_copies(uint64_t start, uint64_t end) { lo = start; hi = end; }
static void cmd_reserve_rec(cmd_rec *r, size_t n) {
    ++reservations;
    if (n > sizeof bytes - OP_RESERVE - (size_t)(r->cur - bytes)) abort();
}
static void cmd_grow_rec(void *slot, size_t size) { (void)slot; (void)size; abort(); }
static unsigned texture_watches;
static uint64_t watched_texture;
static void watch_tex(Ctx *c, const void *h, int n) {
    (void)c;
    if (reservations) abort();
    ++texture_watches;
    if (n == 1) memcpy(&watched_texture, h, sizeof watched_texture);
}
static int watched, mesh_calls, logs;
static void watch_draw(Ctx *c, int n) { if (n != (int)c->x[3] || reservations) abort(); ++watched; }
typedef int64_t LONG64;
typedef int32_t LONG;
static LONG InterlockedIncrement(volatile LONG *p) { return ++*p; }
static LONG InterlockedExchange(volatile LONG *p, LONG next) { LONG old = *p; *p = next; return old; }
static LONG64 InterlockedIncrement64(volatile LONG64 *p) { ++mesh_calls; return ++*p; }
static long wait_serial;
static void hos_log(const char *fmt, ...) {
    if (strstr(fmt, "CommandBufferWaitSync")) {
        va_list args;
        va_start(args, fmt);
        wait_serial = va_arg(args, long);
        va_end(args);
    }
    ++logs;
}
static int timeline, partial;
static uint64_t words[2];
static int cond_on_cpu_timeline(void) { return timeline; }
/* Event logging reads before reserving. Diagnostic conditions and reports use the reservation first. */
typedef struct { uint64_t addr[2], n[2]; unsigned reads, writes; } Access;
static Access access_log;
int nvn_gpu_read(uint64_t a, void *p, uint64_t n) {
    unsigned i = access_log.reads++;
    if (i >= 2 || (n != 4 && n != 8) || reservations != (n == 8)) abort();
    access_log.addr[i] = a;
    access_log.n[i] = n;
    memcpy(p, &words[i], partial ? 2 : (size_t)n);
    return !partial;
}
int nvn_gpu_write(uint64_t a, const void *p, uint64_t n) {
    const uint64_t zero = 0;
    if (access_log.writes++ || reservations != 1 || n != 8 || memcmp(p, &zero, 8)) abort();
    access_log.addr[0] = a;
    access_log.n[0] = n;
    return !partial;
}
/* The C texture oracle is single-threaded. Rust also exercises concurrent inserts in its unit tests. */
#define SRWLOCK_INIT 0
static void AcquireSRWLockExclusive(int *lock) { if ((*lock)++) abort(); }
static void ReleaseSRWLockExclusive(int *lock) { if (--*lock) abort(); }
static void *hos_xcalloc(size_t n, size_t size, const char *what) {
    (void)what;
    void *p = calloc(n, size);
    if (!p) abort();
    return p;
}
static size_t npins, ref_npins;
static uint64_t retained;
static int env_on_or(const char *s, int fallback) { (void)s; return fallback; }
static void rec_prog(cmd_rec *r, uint64_t serial) {
    if (r != &recording || retained || !serial || cmd.last_rec != 24 || cmd.hw_used != 24ull * reservations) abort();
    retained = serial;
}
typedef struct {
    nvn_prog before, after;
    unsigned released, created, stages, serials;
} ProgramTrace;
static ProgramTrace trace;
static int dumping;
void rx_nvn_program_released(const nvn_prog *p) {
    if (p != &shader || trace.released++ || trace.stages || trace.serials) abort();
    trace.before = *p;
}
void rx_nvn_program_created(const nvn_prog *p) {
    if (p != &shader || trace.created++ || !trace.serials || p->serial != 0x1234567887654321ull) abort();
    trace.after = *p;
}
static uint64_t new_serial(void) {
    if (!trace.released || trace.serials++ || trace.stages != (dumping ? shader.nstage : 0)) abort();
    return 0x1234567887654321ull;
}
static void dump_stage(uint64_t code, uint64_t ctl) {
    if (!dumping) return;
    unsigned i = trace.stages++;
    if (!trace.released || trace.serials || i >= shader.nstage || shader.sd[i].data != code ||
        shader.sd[i].control != ctl) abort();
}
static const char *stage_dump_dir(void) { return dumping ? "fixture" : NULL; }
static int env_on(const char *s) { (void)s; return 1; }
static void guest_chain(Ctx *c, char *out, size_t n) { (void)c; if (n) *out = 0; }
uint64_t nvn_gpu_guest(uint64_t gpu) { return gpu; }
#define watch_rt watch_rt_impl
#define getenv(name) "4d2"
#include "cut/nvn_data_host.inc"
#undef getenv
#undef watch_rt
#define init_program ref_init_program
#define set_shaders ref_set_shaders
#define npins ref_npins
#define tex_copy ref_tex_copy
#define bind_state ref_bind_state
#define stencil(...) ref_stencil(__VA_ARGS__)
#define draw_idx ref_draw_idx
#define draw_indirect ref_draw_indirect
#define draw_mesh ref_draw_mesh
#define vbufs_check ref_vbufs_check
#define bind_array ref_bind_array
#define bind_vbufs ref_bind_vbufs
#define bind_buf ref_bind_buf
#define bind_bufs ref_bind_bufs
#define bind_bufs_deferred ref_bind_bufs_deferred
#define bind_handles ref_bind_handles
#define NV(name) static void ref_##name(Ctx *c __attribute__((unused)))
#include "cut/nvn_data_calls.inc"
#undef init_program
#undef set_shaders
#undef NV
#undef vbufs_check
#undef bind_array
#undef bind_vbufs
#undef bind_buf
#undef bind_bufs
#undef bind_bufs_deferred
#undef bind_handles
#undef draw_idx
#undef draw_indirect
#undef draw_mesh
#undef npins
#undef tex_copy
#undef bind_state
#undef stencil
#define A64_RUNTIME
#define cmd_space_rec runtime_cmd_space_rec
#define cmd_alloc runtime_cmd_alloc
#define hos_nvn_cmd_space(...) (++reservations, hos_nvn_cmd_space(__VA_ARGS__))
#define hos_nvn_record_vertices(...) (++reservations, hos_nvn_record_vertices(__VA_ARGS__))
#define hos_nvn_record_vertex_buffer(...) (++reservations, hos_nvn_record_vertex_buffer(__VA_ARGS__))
#define hos_nvn_record_buffer(...) (++reservations, hos_nvn_record_buffer(__VA_ARGS__))
#define hos_nvn_record_handle(...) (++reservations, hos_nvn_record_handle(__VA_ARGS__))
#define hos_nvn_record_bind_state(...) (++reservations, hos_nvn_record_bind_state(__VA_ARGS__))
#define hos_nvn_record_flags(...) (++reservations, hos_nvn_record_flags(__VA_ARGS__))
#define hos_nvn_record_stencil(...) (++reservations, hos_nvn_record_stencil(__VA_ARGS__))
#define hos_nvn_bind_buffer(...) (++separate_bind_writes, hos_nvn_bind_buffer(__VA_ARGS__))
#define hos_nvn_bind_combined(...) (++separate_bind_writes, hos_nvn_bind_combined(__VA_ARGS__))
#define hos_nvn_bind_separate(...) (++separate_bind_writes, hos_nvn_bind_separate(__VA_ARGS__))
#define hos_nvn_bind_state(...) (++separate_bind_writes, hos_nvn_bind_state(__VA_ARGS__))
#define hos_nvn_flags(...) (++separate_bind_writes, hos_nvn_flags(__VA_ARGS__))
#define hos_nvn_stencil(...) (++separate_bind_writes, hos_nvn_stencil(__VA_ARGS__))
#define hos_nvn_record_ranges(...) (++reservations, hos_nvn_record_ranges(__VA_ARGS__))
#define hos_nvn_record_array(...) (++reservations, hos_nvn_record_array(__VA_ARGS__))
#define hos_nvn_record_payload(...) (++reservations, hos_nvn_record_payload(__VA_ARGS__))
#define hos_nvn_record_live_program(...) (++reservations, hos_nvn_record_live_program(__VA_ARGS__))
#define hos_nvn_record_program_snapshot(...) (++reservations, hos_nvn_record_program_snapshot(__VA_ARGS__))
#define hos_nvn_record_raster(...) (++reservations, hos_nvn_record_raster(__VA_ARGS__))
#define hos_nvn_record_vector(...) (++reservations, ++scalar_writes, hos_nvn_record_vector(__VA_ARGS__))
#define hos_nvn_record_rectangle(...) (++reservations, ++scalar_writes, hos_nvn_record_rectangle(__VA_ARGS__))
#define hos_nvn_record_color(...) (++reservations, ++scalar_writes, hos_nvn_record_color(__VA_ARGS__))
#define hos_nvn_record_transfer(...) (++reservations, ++scalar_writes, hos_nvn_record_transfer(__VA_ARGS__))
#define hos_nvn_record_stride(...) (++reservations, ++scalar_writes, hos_nvn_record_stride(__VA_ARGS__))
#define hos_nvn_record_image(...) (++reservations, hos_nvn_record_image(__VA_ARGS__))
#define hos_nvn_record_targets(...) (++reservations, hos_nvn_record_targets(__VA_ARGS__))
#define hos_nvn_record_event(...) (++reservations, hos_nvn_record_event(__VA_ARGS__))
#define hos_nvn_record_draw(...) (++reservations, hos_nvn_record_draw(__VA_ARGS__))
#define hos_nvn_record_indexed(...) (++reservations, hos_nvn_record_indexed(__VA_ARGS__))
#define hos_nvn_record_dispatch(...) (++reservations, hos_nvn_record_dispatch(__VA_ARGS__))
#define hos_nvn_record_indirect(...) (++reservations, hos_nvn_record_indirect(__VA_ARGS__))
#define hos_nvn_record_mesh(...) (++reservations, hos_nvn_record_mesh(__VA_ARGS__))
#define hos_nvn_draw(...) (++separate_draw_writes, hos_nvn_draw(__VA_ARGS__))
#define hos_nvn_draw_indexed(...) (++separate_draw_writes, hos_nvn_draw_indexed(__VA_ARGS__))
#define hos_nvn_dispatch(...) (++separate_draw_writes, hos_nvn_dispatch(__VA_ARGS__))
#define hos_nvn_dispatch_indirect(...) (++separate_draw_writes, hos_nvn_dispatch_indirect(__VA_ARGS__))
#define hos_nvn_draw_indirect(...) (++separate_draw_writes, hos_nvn_draw_indirect(__VA_ARGS__))
#define hos_nvn_draw_mesh(...) (++separate_draw_writes, hos_nvn_draw_mesh(__VA_ARGS__))
#define NV(name) static void runtime_##name(Ctx *c __attribute__((unused)))
#include "cut/nvn_data_calls.inc"

/* Both writers resolve through the same stable texture identities, compared separately below. */
static void watch_rt(Ctx *c, const void *ct, const void *cv, int n) {
    (void)c; (void)ct; (void)cv; (void)n;
    if (reservations) abort();
    ++watched;
}
#include "cut/nvn_texture_calls.inc"
#undef hos_nvn_cmd_space
#undef hos_nvn_record_vertices
#undef hos_nvn_record_vertex_buffer
#undef hos_nvn_record_buffer
#undef hos_nvn_record_handle
#undef hos_nvn_record_bind_state
#undef hos_nvn_record_flags
#undef hos_nvn_record_stencil
#undef hos_nvn_bind_buffer
#undef hos_nvn_bind_combined
#undef hos_nvn_bind_separate
#undef hos_nvn_bind_state
#undef hos_nvn_flags
#undef hos_nvn_stencil
#undef hos_nvn_record_ranges
#undef hos_nvn_record_array
#undef hos_nvn_record_payload
#undef hos_nvn_record_live_program
#undef hos_nvn_record_program_snapshot
#undef hos_nvn_record_raster
#undef hos_nvn_record_vector
#undef hos_nvn_record_rectangle
#undef hos_nvn_record_color
#undef hos_nvn_record_transfer
#undef hos_nvn_record_stride
#undef hos_nvn_record_image
#undef hos_nvn_record_targets
#undef hos_nvn_record_event
#undef hos_nvn_record_draw
#undef hos_nvn_record_indexed
#undef hos_nvn_record_dispatch
#undef hos_nvn_record_indirect
#undef hos_nvn_record_mesh
#undef hos_nvn_draw
#undef hos_nvn_draw_indexed
#undef hos_nvn_dispatch
#undef hos_nvn_dispatch_indirect
#undef hos_nvn_draw_indirect
#undef hos_nvn_draw_mesh
#undef cmd_alloc
#undef cmd_space_rec
#undef A64_RUNTIME
#undef NV
#define NV(name) static void ref_##name(Ctx *c)
#define clear_tex ref_clear_tex
#include "cut/nvn_texture_calls.inc"
#undef clear_tex
#undef NV

static int record(Ctx *c, void (*call)(Ctx *)) {
    memset(bytes, 0x5a, sizeof bytes);
    memset(&cmd, 0, sizeof cmd);
    recording.cur = bytes;
    retained = 0;
    owner_lookups = reservations = separate_draw_writes = watched = mesh_calls = logs = 0;
    separate_bind_writes = scalar_writes = 0;
    memset(&access_log, 0, sizeof access_log);
    if (setjmp(failed)) return -1;
    call(c);
    size_t used = (size_t)(recording.cur - bytes);
    if (cmd.cmd_used != used) {
        fprintf(stderr, "recorded %zu bytes but charged %llu\n", used, (unsigned long long)cmd.cmd_used);
        exit(1);
    }
    return (int)used;
}

typedef void (*Call)(Ctx *);
static int compare(Ctx c, Call ref_call, Call runtime_call) {
    int ref = record(&c, ref_call);
    uint64_t hw = cmd.hw_used, last = cmd.last_rec, serial = retained;
    int watch = watched, mesh = mesh_calls, logged = logs;
    Access access = access_log;
    memcpy(expected, bytes, sizeof bytes);
#if LS_MUTANT == 2
    if (runtime_call == runtime_nvnCommandBufferMultiDrawElementsIndirectCount) c.x[7] = 0;
#elif LS_MUTANT == 3
    if (runtime_call == runtime_nvnCommandBufferBarrier) c.x[1] &= 0xff;
#endif
    int got = record(&c, runtime_call);
    return ref != got || hw != cmd.hw_used || last != cmd.last_rec || watch != watched || mesh != mesh_calls ||
           logged != logs || serial != retained || reservations > 1 || memcmp(&access, &access_log, sizeof access) ||
           separate_bind_writes || memcmp(expected, bytes, sizeof bytes);
}

static int compare_object(Ctx args, Call ref_call, Call runtime_call) {
    const nvn_cmd before = cmd;
    const unsigned slots = adopted;
    Ctx ref = args;
    released = 0;
    lo = hi = 0;
    ref_call(&ref);
    const nvn_cmd after = cmd;
    const unsigned old = released, next = adopted;
    const uint64_t start = lo, end = hi;
    cmd = before;
    adopted = slots;
    released = 0;
    lo = hi = 0;
    runtime_call(&args);
    return memcmp(&after, &cmd, sizeof cmd) || ref.x[0] != args.x[0] || start != lo || end != hi ||
           next != adopted || old != released;
}

static int command_object(void) {
    const uint64_t sizes[] = {0, 1, 64, UINT64_MAX};
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        for (size_t j = 0; j < sizeof sizes / sizeof *sizes; ++j) {
            memset(&cmd, 0x5a, sizeof cmd);
            const uint64_t size = sizes[i], used = sizes[j];
#define CHECK(name, ...) if (compare_object((Ctx){.x = {1, __VA_ARGS__}}, ref_nvnCommandBuffer##name, \
                                            runtime_nvnCommandBuffer##name)) { \
                fprintf(stderr, "command mismatch: " #name "\n"); return 1; \
            }
            CHECK(Initialize);
            CHECK(SetMemoryCallback, used);
            CHECK(SetMemoryCallbackData, ~used);
            CHECK(GetMemoryCallback);
            CHECK(GetMemoryCallbackData);
            cmd.cmd_used = cmd.hw_used = cmd.ctl_used = UINT64_MAX;
            CHECK(AddCommandMemory, 9, 8, size);
            CHECK(AddControlMemory, UINT64_MAX - 63, size);
            cmd.ctl_used = cmd.hw_used = used;
            cmd.cmd_used = ~used;
            cmd.recording = (uint32_t)used;
            CHECK(IsRecording);
            CHECK(GetControlMemorySize);
            CHECK(GetControlMemoryUsed);
            CHECK(GetControlMemoryFree);
            CHECK(GetCommandMemorySize);
            CHECK(GetCommandMemoryUsed);
            CHECK(GetCommandMemoryFree);
            CHECK(Initialize);
            CHECK(Finalize);
#undef CHECK
        }
    }
    Ctx short_object = {.x = {3}};
    if (record(&short_object, runtime_nvnCommandBufferGetCommandMemoryFree) != -1) {
        fprintf(stderr, "read beyond short command object\n");
        return 1;
    }
    return 0;
}

static int compare_queue(Ctx c, Call ref_call, Call runtime_call) {
    uint8_t old[sizeof queue_state], after[sizeof queue_state];
    memcpy(old, &queue_state, sizeof old);
    Ctx ref = c;
    queue_lookups = 0;
    ref_call(&ref);
    unsigned before = queue_lookups;
    memcpy(after, &queue_state, sizeof after);
    memcpy(&queue_state, old, sizeof old);
    queue_lookups = 0;
    runtime_call(&c);
    if (before > 1) printf("queue guest lookups: C %u, Rust %u\n", before, queue_lookups);
    return queue_lookups > 1 || memcmp(after, &queue_state, sizeof after) || memcmp(&ref, &c, sizeof c);
}
static int queues(void) {
    memset(&queue_state, 0x5a, sizeof queue_state);
#define QUEUE(name, ...) if (compare_queue((Ctx){.x = {__VA_ARGS__}}, ref_nvnQueue##name, runtime_nvnQueue##name)) { \
        fprintf(stderr, "queue mismatch: " #name "\n"); return 1; \
    }
    QUEUE(BuilderSetDevice, 16, 2);
    QUEUE(BuilderSetDefaults, 16);
    QUEUE(BuilderGetQueueMemorySize, 16);
    QUEUE(BuilderSetFlags, 16, UINT64_MAX);
    QUEUE(BuilderSetQueueMemory, 16, UINT64_MAX, 0x9000);
    QUEUE(BuilderSetCommandFlushThreshold, 16, UINT64_MAX - 2);
    const uint64_t sizes[] = {0, 1, 4095, 4096, UINT64_MAX - 4095, UINT64_MAX};
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        QUEUE(BuilderSetCommandMemorySize, 16, sizes[i]);
        QUEUE(BuilderSetComputeMemorySize, 16, i);
        QUEUE(BuilderSetControlMemorySize, 16, 0);
        QUEUE(BuilderGetQueueMemorySize, 16);
    }
    QUEUE(BuilderSetDevice, 16, 0);
    QUEUE(BuilderSetDefaults, 16);
    QUEUE(Initialize, 17, 16);
    QUEUE(GetError, 17, 0);
    QUEUE(GetError, 17, 18);
    queue_state.object.submits = UINT64_MAX;
    QUEUE(Finalize, 17);
#undef QUEUE
    for (unsigned i = 0; i < 3; ++i) {
        Ctx invalid = {.x = {(uint64_t[]){0, 3, 15}[i]}};
        if (record(&invalid, runtime_nvnQueueInitialize) != -1 ||
            record(&invalid, runtime_nvnQueueBuilderSetDefaults) != -1) return 1;
    }
    return 0;
}

static int descriptors(void) {
    descriptor_reads = 0;
    const uint32_t ids[] = {0, 1, 4095, 4096, (1 << 20) - 1, 1 << 20, UINT32_MAX};
    for (unsigned i = 0; i < sizeof ids / sizeof *ids; ++i) {
        memset(&descriptor, 0x5a, sizeof descriptor);
#define POOL_CALL(name, ...) do { \
        Ctx c = {.x = {25, __VA_ARGS__}}, ref = c; \
        unsigned char old[sizeof descriptor], expected[sizeof descriptor]; \
        memcpy(old, &descriptor, sizeof old); \
        memset(&registration, 0, sizeof registration); logs = 0; \
        ref_nvn##name(&ref); int reported = logs; \
        __typeof__(registration) calls = registration; \
        memcpy(expected, &descriptor, sizeof descriptor); memcpy(&descriptor, old, sizeof old); \
        memset(&registration, 0, sizeof registration); logs = 0; \
        runtime_nvn##name(&c); \
        if (memcmp(expected, &descriptor, sizeof descriptor) || memcmp(&ref, &c, sizeof c) || \
            memcmp(&calls, &registration, sizeof calls) || reported != logs) { \
            fprintf(stderr, "descriptor mismatch: " #name " case %u\n", i); return 1; \
        } \
    } while (0)
        POOL_CALL(TexturePoolInitialize, i % 2 ? 2 : 0, UINT64_MAX - i, ids[i]);
        POOL_CALL(TexturePoolGetMemoryPool, 0);
        POOL_CALL(TexturePoolGetMemoryOffset, 0);
        POOL_CALL(TexturePoolGetSize, 0);
        POOL_CALL(TexturePoolRegisterTexture, ids[i], 5, i % 2 ? 7 : 0);
        POOL_CALL(TexturePoolRegisterImage, ids[i], 5, i % 2 ? 0 : 8);
        POOL_CALL(TexturePoolSetDebugLabel, 2);
        POOL_CALL(TexturePoolFinalize, 0);
        POOL_CALL(SamplerPoolInitialize, i % 2 ? 0 : 2, i, ~ids[i]);
        POOL_CALL(SamplerPoolGetMemoryPool, 0);
        POOL_CALL(SamplerPoolGetMemoryOffset, 0);
        POOL_CALL(SamplerPoolGetSize, 0);
        POOL_CALL(SamplerPoolRegisterSampler, ids[i], 20);
        POOL_CALL(SamplerPoolSetDebugLabel, 2);
        POOL_CALL(SamplerPoolFinalize, 0);
#undef POOL_CALL
    }
    if (descriptor_reads != 56) return 1;  /* 7 cases x 2 paths x (2 textures, 1 view, 1 sampler). */
    printf("paired descriptor translations: %u\n", descriptor_reads);
    Ctx odd = {.x = {UINT64_MAX, 0xabcdef1200000007ull, 5, 15}};
    for (unsigned i = 0; i < sizeof(nvn_view); ++i) guest[i + 1] = (uint8_t)(i * 13);
    odd_view = guest + 1;
    registration.calls = 0;
    runtime_nvnTexturePoolRegisterImage(&odd);
    odd_view = NULL;
    if (!aligned_view || registration.calls != 1 || registration.id != 7 || registration.value != &texture) return 1;
    Ctx none = {.x = {UINT64_MAX, UINT64_MAX, 0, 0}};
    runtime_nvnTexturePoolRegisterTexture(&none);
    if (registration.calls != 2 || registration.id != -1 || registration.value || registration.view) return 1;
    registration.calls = 0;
    Ctx bad = {.x = {3, 0, 3}}, short_view = {.x = {0, 0, 5, 3}}, unaligned = {.x = {0, 0, 6}};
    return record(&bad, runtime_nvnTexturePoolInitialize) != -1 ||
           record(&bad, runtime_nvnSamplerPoolInitialize) != -1 ||
           record(&bad, runtime_nvnTexturePoolRegisterTexture) != -1 ||
           record(&bad, runtime_nvnSamplerPoolRegisterSampler) != -1 ||
           record(&short_view, runtime_nvnTexturePoolRegisterImage) != -1 ||
           record(&unaligned, runtime_nvnTexturePoolRegisterTexture) != -1 ||
           record(&none, runtime_nvnSamplerPoolRegisterSampler) != -1 ||
           record(&unaligned, runtime_nvnSamplerPoolRegisterSampler) != -1 || registration.calls;
}

static int samplers(void) {
    unsigned before = 0, after = 0;
    for (unsigned i = 0; i < 256; ++i) {
        memset(&sampler, 0x5a, sizeof sampler);
        const uint32_t color[] = {0x80000000u + i, UINT32_MAX - i, 0x7fc12345u + i, 0x01000001u + i};
        memcpy(sampler.color, color, sizeof color);
#define SAMPLE(name, ...) do { \
        Ctx c = {.x = {__VA_ARGS__}, .vreg = {{UINT64_MAX, 42}, {color[0], 43}}}, ref = c; \
        unsigned char old[sizeof sampler], expected[sizeof sampler]; \
        memcpy(old, &sampler, sizeof old); \
        sampler_lookups = 0; ref_nvnSampler##name(&ref); before += sampler_lookups; \
        memcpy(expected, &sampler, sizeof sampler); memcpy(&sampler, old, sizeof old); \
        sampler_lookups = 0; runtime_nvnSampler##name(&c); after += sampler_lookups; \
        if (memcmp(expected, &sampler, sizeof sampler) || memcmp(&ref, &c, sizeof c)) { \
            fprintf(stderr, "sampler mismatch: " #name " case %u\n", i); return 1; \
        } \
    } while (0)
        SAMPLE(BuilderSetDevice, 19, 2);
        SAMPLE(BuilderSetDefaults, 19);
        SAMPLE(BuilderSetMinMagFilter, 19, 0x100 + i, ~i);
        SAMPLE(BuilderSetWrapMode, 19, i, i + 1, i + 2);
        SAMPLE(BuilderSetLodClamp, 19);
        SAMPLE(BuilderSetLodBias, 19);
        SAMPLE(BuilderSetCompare, 19, i, ~i);
        SAMPLE(BuilderSetBorderColori, 19, 21);
        SAMPLE(BuilderSetBorderColorui, 19, 21);
        SAMPLE(BuilderSetBorderColor, 19, 21);
        SAMPLE(BuilderSetMaxAnisotropy, 19);
        SAMPLE(BuilderSetLodSnap, 19);
        SAMPLE(BuilderSetReductionFilter, 19, i % 3);
        SAMPLE(BuilderGetMinMagFilter, 19, 22, 23);
        SAMPLE(BuilderGetWrapMode, 19, 22, 23, 24);
        SAMPLE(BuilderGetReductionFilter, 19);
        SAMPLE(Initialize, 20, 19);
        memset(&sampler.builder, 0, sizeof sampler.builder);
        memset(sampler.color, 0, sizeof sampler.color);
        memset(sampler.out, 0, sizeof sampler.out);
        SAMPLE(GetMinMagFilter, 20, 22, 23);
        SAMPLE(GetWrapMode, 20, 22, 23, 24);
        SAMPLE(GetLodClamp, 20, 22, 23);
        SAMPLE(GetLodBias, 20);
        SAMPLE(GetCompare, 20, 22, 23);
        SAMPLE(GetBorderColor, 20, 21);
        SAMPLE(GetMaxAnisotropy, 20);
        SAMPLE(GetReductionFilter, 20);
        SAMPLE(GetDebugID, 20);
        SAMPLE(SetDebugLabel, 20, 2);
        SAMPLE(Finalize, 20);
#undef SAMPLE
    }
    printf("sampler lookups: C %u, Rust %u\n", before, after);
    Ctx invalid = {.x = {19, 3}};
    return record(&invalid, runtime_nvnSamplerBuilderSetBorderColori) != -1 ||
           record(&invalid, runtime_nvnSamplerBuilderSetBorderColorui) != -1 ||
           record(&invalid, runtime_nvnSamplerBuilderSetReductionFilter) != -1 ||
           record(&invalid, ref_nvnSamplerBuilderSetReductionFilter) != -1 || after >= before;
}

static int compare_program(Ctx c, Call ref_call, Call runtime_call) {
    Ctx ref = c;
    const nvn_prog old = shader;
    const nvn_prog_builder original = builder;
    logs = 0;
    memset(&trace, 0, sizeof trace);
    ref_call(&ref);
    const ProgramTrace callbacks = trace;
    const nvn_prog expected_shader = shader;
    int logged = logs;
    const nvn_prog_builder after = builder;
    shader = old;
    builder = original;
    logs = 0;
    memset(&trace, 0, sizeof trace);
    runtime_call(&c);
    return memcmp(&expected_shader, &shader, sizeof shader) || memcmp(&after, &builder, sizeof after) ||
           memcmp(&trace, &callbacks, sizeof trace) || ref.x[0] != c.x[0] || logs != logged;
}
static int programs(void) {
    for (int n = -1; n <= 7; ++n) {
        memset(&shader, 0x5a, sizeof shader);
        memset(&builder, 0x5a, sizeof builder);
#define PROGRAM(name, ...) if (compare_program((Ctx){.x = {__VA_ARGS__}}, ref_nvnProgram##name, \
                                               runtime_nvnProgram##name)) { \
            fprintf(stderr, "program mismatch: " #name " n=%d\n", n); return 1; \
        }
        dumping = 1;
        PROGRAM(SetShaders, 13, (uint64_t)n, 15);
        PROGRAM(SetShadersExt, 13, (uint64_t)n, 15);
        dumping = 0;
        PROGRAM(SetShadersExt, 13, (uint64_t)n, 15);
        PROGRAM(Finalize, 13);
        PROGRAM(Initialize, 13);
        PROGRAM(BuilderSetDefaults, 14);
        PROGRAM(BuilderSetDevice, 14, 2);
        PROGRAM(InitializeFromBuilder, 13, 14);
        PROGRAM(BuilderSetShaders, 14, (uint64_t)n, 15);
        PROGRAM(InitializeFromBuilder, 13, 14);
        PROGRAM(BuilderSetShaders, 14, (uint64_t)n, 0);
        PROGRAM(InitializeFromBuilder, 13, 14);
        if (!n) { PROGRAM(SetShaders, 13, 0, 0); }
#undef PROGRAM
    }
    /* Each stage reads the bytes just written by the preceding field. A
       whole-array snapshot would instead preserve the old control words. */
    memset(&shader, 0x5a, sizeof shader);
    dumping = 1;
    if (compare_program((Ctx){.x = {13, 6, 13}}, ref_nvnProgramSetShaders, runtime_nvnProgramSetShaders)) return 1;
    uint64_t header;
    memcpy(&header, &shader, sizeof header);
    for (unsigned i = 0; i < 6; ++i)
        if (shader.sd[i].data != header || shader.sd[i].control != header) return 1;
    /* InitializeFromBuilder clears the destination before consuming the
       builder. At the same address this clears its count and data pointer. */
    memset(&trace, 0, sizeof trace);
    memset(&shader, 0x5a, sizeof shader);
    Ctx alias = {.x = {13, 13}};
    if (record(&alias, runtime_nvnProgramInitializeFromBuilder) != 0 || alias.x[0] != 1 || trace.released ||
        trace.created || shader.magic != NVN_MAGIC('P','R','O','G') || shader.nstage || shader.serial) return 1;
    dumping = 0;
    Ctx short_array = {.x = {13, 1, 3}};
    memset(&trace, 0, sizeof trace);
    if (record(&short_array, runtime_nvnProgramSetShaders) != -1 ||
        record(&short_array, runtime_nvnProgramSetShadersExt) != -1 || trace.released) {
        fprintf(stderr, "short input reached program release\n");
        return 1;
    }
    short_array.x[2] = 0;
    if (record(&short_array, runtime_nvnProgramSetShaders) != -1 || trace.released) return 1;
    /* A rejected count still probes one byte if the address is nonzero.
       Builders must initialize first, even when that probe fails. */
    Ctx rejected = {.x = {13, UINT64_MAX, 34}};
    if (record(&rejected, runtime_nvnProgramSetShadersExt) != -1 || trace.released) return 1;
    memset(&shader, 0x5a, sizeof shader);
    builder.n = 7;
    builder.data = 34;
    Ctx from_builder = {.x = {13, 14}};
    if (record(&from_builder, runtime_nvnProgramInitializeFromBuilder) != -1 ||
        shader.magic != NVN_MAGIC('P','R','O','G') || shader.nstage || shader.serial ||
        trace.released || trace.created) return 1;
    return 0;
}

static int bindings(void) {
    /* Vertex and deferred arrays copy after reservation, before hw_fix. At submit
       the deferred array is read again, including any intervening changes. */
    const struct { Call ref, runtime; Ctx args; int prefix, charge; } arrays[] = {
        {ref_nvnCommandBufferBindVertexAttribState, runtime_nvnCommandBufferBindVertexAttribState, {.x = {1, 12, 28}}, 16, 68},
        {ref_nvnCommandBufferBindVertexStreamState, runtime_nvnCommandBufferBindVertexStreamState, {.x = {1, 6, 28}}, 16, 88},
        {ref_nvnCommandBufferBindVertexBuffers, runtime_nvnCommandBufferBindVertexBuffers, {.x = {1, 0, 3, 28}}, 16, 72},
        {ref_nvnCommandBufferBindTexturesDeferred, runtime_nvnCommandBufferBindTexturesDeferred, {.x = {1, 3, 0, 6, 28}}, 32, 40},
        {ref_nvnCommandBufferBindStorageBuffersDeferred, runtime_nvnCommandBufferBindStorageBuffersDeferred,
         {.x = {1, 3, 0, 3, 28}}, 32, 64},
    };
    for (unsigned i = 0; i < sizeof arrays / sizeof *arrays; ++i) {
        if (compare(arrays[i].args, arrays[i].ref, arrays[i].runtime) || reservations != 1 || owner_lookups != 1)
            return 1;
        uint64_t snapshot[6];
        const unsigned size = arrays[i].prefix + sizeof snapshot;
        memcpy(snapshot, bytes + arrays[i].prefix, sizeof snapshot);
        if (snapshot[0] != size || snapshot[3] != size || snapshot[4] != size ||
            cmd.hw_used != (uint64_t)arrays[i].charge || cmd.last_rec != cmd.hw_used) return 1;
        if (arrays[i].prefix == 16) continue;
        nvn_op_hdr end = {NOP_END, 8}, bad;
        memcpy(bytes + size, &end, sizeof end);
        cmd.hw_used = 123;
        if (hos_nvn_resolve_deferred(bytes, size + 8, 0, gw, &bad) != 1 ||
            memcmp(snapshot, bytes + 32, sizeof snapshot) ||
            hos_nvn_resolve_deferred(bytes, size + 8, 1, gw, &bad) != 1 ||
            memcmp(bytes + 32, gw(28, sizeof snapshot), sizeof snapshot) ||
            hos_nvn_resolve_deferred(bytes, size + 8, 0, gw, &bad)) return 1;
    }
    /* A checked array can be the command object itself. On 547c7f25d each range is
       an argument to bind_buf, read before reservation, including first slot adoption. */
    Ctx overlap = {.x = {1, 3, 0x7ffffffc, sizeof cmd / sizeof(NVNbufferRange), 1}};
    adopt_on_reserve = 1;
    if (compare(overlap, ref_nvnCommandBufferBindUniformBuffers, runtime_nvnCommandBufferBindUniformBuffers) ||
        compare(overlap, ref_nvnCommandBufferBindStorageBuffers, runtime_nvnCommandBufferBindStorageBuffers) ||
        reservations != 1 || owner_lookups != 1) {
        fprintf(stderr, "bind array did not see per-record command counters\n");
        return 1;
    }
    uint64_t observed[2];
    memcpy(observed, bytes + 16, sizeof observed);
    if (observed[1] || cmd.slot != 37) return 1;
    memcpy(observed, bytes + 6 * 32 + 16, sizeof observed);
    if (observed[0] != 192 || observed[1]) return 1;
    memcpy(observed, bytes + 7 * 32 + 16, sizeof observed);
    if (observed[0] || observed[1] != 140) return 1;
    memcpy(observed, bytes + 8 * 32 + 16, sizeof observed);
    if (observed[0] != 20 || observed[1] || cmd.cmd_used != 288 || cmd.hw_used != 180 || cmd.last_rec != 20) return 1;
    adopt_on_reserve = 0;
    overlap.x[3] = 2;
    overlap.x[4] = 27; /* Unaligned range that includes the first byte of last_rec. */
    if (compare(overlap, ref_nvnCommandBufferBindStorageBuffers, runtime_nvnCommandBufferBindStorageBuffers)) return 1;
    Ctx program = {.x = {1, 0, 0x80000013}};
    if (compare(program, ref_nvnCommandBufferBindProgram, runtime_nvnCommandBufferBindProgram) ||
        cmd.cmd_used != 24 || retained || owner_lookups != 1 || reservations != 1) return 1;
    program.x[1] = 2;
    for (int live = 0; live <= 1; ++live) {
        uint64_t serial = live ? UINT64_MAX : 0;
        memcpy(guest + offsetof(nvn_prog, serial), &serial, sizeof serial);
        if (compare(program, ref_nvnCommandBufferBindProgram, runtime_nvnCommandBufferBindProgram) ||
            cmd.cmd_used != 136 || cmd.hw_used != 24 || retained != serial) return 1;
    }
    program.x[1] = 3;
    bad_address = bad_size = UINT64_MAX;
    if (record(&program, runtime_nvnCommandBufferBindProgram) != -1 || owner_lookups != 1 || reservations != 1 ||
        bad_address != 3 || bad_size != sizeof(nvn_prog) || retained || cmd.cmd_used || cmd.hw_used || cmd.last_rec ||
        recording.cur != bytes + 136) return 1;
    /* Program serial aliases last_rec. Retain the physical size from the snapshot,
       after restoring the driver's charge and without resolving the slot twice. */
    program.x[1] = 29;
    if (compare(program, ref_nvnCommandBufferBindProgram, runtime_nvnCommandBufferBindProgram) ||
        retained != 136 || cmd.cmd_used != 136 || cmd.hw_used != 24 || cmd.last_rec != 24 || owner_lookups != 1) {
        fprintf(stderr, "program snapshot retained %llu with %d owner lookups\n", (unsigned long long)retained, owner_lookups);
        return 1;
    }
    /* A reused guest object, including an odd address, must leave two different
       snapshots and serials. Neither recording follows a later guest write. */
    const nvn_prog versions[] = {{.magic = 0x1234, .serial = 71}, {.magic = 0x5678, .serial = 72}};
    uint8_t saved_program[sizeof(nvn_prog)];
    memcpy(saved_program, guest + 1, sizeof saved_program);
    program.x[1] = 15;
    memcpy(guest + 1, &versions[0], sizeof(nvn_prog));
    if (record(&program, runtime_nvnCommandBufferBindProgram) != 136 || retained != versions[0].serial) return 1;
    retained = 0;
    memcpy(guest + 1, &versions[1], sizeof(nvn_prog));
    runtime_nvnCommandBufferBindProgram(&program);
    memcpy(guest + 1, saved_program, sizeof saved_program);
    if (retained != versions[1].serial || reservations != 2 || owner_lookups != 2 ||
        cmd.cmd_used != 272 || cmd.hw_used != 48 || recording.cur != bytes + 272 ||
        memcmp(bytes + 24, &versions[0], sizeof(nvn_prog)) ||
        memcmp(bytes + 136 + 24, &versions[1], sizeof(nvn_prog))) {
        fprintf(stderr, "program snapshot followed a reused guest address\n");
        return 1;
    }
    /* No range, or a range that only fits one handle. Check the full span before reserving. */
    for (unsigned addr = 0; addr <= 3; addr += 3) {
        Ctx c = {.x = {1, 0, 0, 2, addr}};
        if (record(&c, runtime_nvnCommandBufferBindTexturesDeferred) != -1 || reservations ||
            record(&c, runtime_nvnCommandBufferBindUniformBuffers) != -1 || reservations ||
            record(&c, runtime_nvnCommandBufferBindStorageBuffersDeferred) != -1 || reservations) return 1;
        c.x[3] = 0;
        if (record(&c, runtime_nvnCommandBufferBindTexturesDeferred) != 32 ||
            record(&c, runtime_nvnCommandBufferBindUniformBuffers) != 0 ||
            record(&c, runtime_nvnCommandBufferBindStorageBuffersDeferred) != 32) return 1;
    }
    /* A rejected count must stop before any array lookup, slot adoption or watch. */
    for (unsigned i = 0; i < 2; ++i) {
        const uint64_t bad = i ? INT32_MAX : (uint32_t)INT32_MIN;
        Ctx invalid = {.x = {1, bad, bad, bad, UINT64_MAX}};
        texture_watches = 0;
        if (record(&invalid, runtime_nvnCommandBufferBindVertexBuffers) != -1 || owner_lookups || reservations ||
            record(&invalid, runtime_nvnCommandBufferBindTexturesDeferred) != -1 || owner_lookups || reservations ||
            record(&invalid, runtime_nvnCommandBufferBindStorageBuffersDeferred) != -1 || owner_lookups || reservations ||
            texture_watches) return 1;
    }
    const int counts[] = {-1, 0, 1, 2, 15, 16, 17, 31, 32, 33};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i) {
        const uint64_t n = (uint64_t)counts[i];
#define BIND(name, ...) { #name, ref_nvnCommandBufferBind##name, runtime_nvnCommandBufferBind##name, {.x = {1, __VA_ARGS__}} }
        struct { const char *name; Call ref, runtime; Ctx c; } cases[] = {
            BIND(VertexAttribState, n, 2), BIND(VertexStreamState, n, 2),
            BIND(VertexBuffer, n, 0x1234, 0x5678), BIND(VertexBuffers, 0, n, 2), BIND(VertexBuffers, 15, n, 2),
            BIND(VertexBuffers, 0, n, 15), BIND(VertexAttribState, n, 15), BIND(VertexStreamState, n, 15),
            BIND(UniformBuffer, 3, 5, n, 9), BIND(StorageBuffer, 5, 3, 9, n),
            BIND(UniformBuffers, 3, 5, n, 2), BIND(StorageBuffers, 5, 3, n, 2),
            BIND(UniformBuffers, 3, 5, n, 15), BIND(StorageBuffersDeferred, 5, 3, n, 15),
            BIND(UniformBuffersDeferred, 3, 5, n, 2), BIND(StorageBuffersDeferred, 5, 3, n, 2),
            BIND(Texture, 3, 5, n), BIND(Image, 3, 5, n), BIND(SeparateSampler, 3, 5, n), BIND(SeparateTexture, 3, 5, n),
            BIND(Textures, 3, 5, n, 2), BIND(Images, 3, 5, n, 2),
            BIND(Textures, 3, 5, n, 15), BIND(TexturesDeferred, 3, 5, n, 15),   /* odd guest pointer */
            BIND(SeparateSamplers, 3, 5, n, 2), BIND(SeparateTextures, 3, 5, n, 2),
            BIND(TexturesDeferred, 3, 5, n, 2), BIND(ImagesDeferred, 3, 5, n, 2),
            BIND(SeparateSamplersDeferred, 3, 5, n, 2), BIND(SeparateTexturesDeferred, 3, 5, n, 2),
        };
#undef BIND
        for (size_t j = 0; j < sizeof cases / sizeof *cases; ++j) {
            if (compare(cases[j].c, cases[j].ref, cases[j].runtime)) {
                fprintf(stderr, "bind mismatch: %s count=%d reservations=%d\n", cases[j].name, counts[i], reservations);
                return 1;
            }
        }
    }
    return 0;
}

static int draws(void) {
#define CALL(name) { #name, ref_nvnCommandBuffer##name, runtime_nvnCommandBuffer##name }
    const struct { const char *name; Call ref, runtime; } cases[] = {
        CALL(DrawArrays), CALL(DrawArraysInstanced), CALL(DrawElements), CALL(DrawElementsBaseVertex),
        CALL(DrawElementsInstanced), CALL(DispatchCompute), CALL(DrawArraysIndirect), CALL(DrawElementsIndirect),
        CALL(MultiDrawArraysIndirectCount), CALL(MultiDrawElementsIndirectCount), CALL(DispatchComputeIndirect),
        CALL(DrawMeshTasks), CALL(DrawMeshTasksIndirect), CALL(MultiDrawMeshTasksIndirectCount),
    };
#undef CALL
    const uint64_t counts[] = {0, 1, 0x7fffffff, 0x80000000, UINT64_MAX, 0x1234567800000003};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i) {
        for (size_t j = 0; j < sizeof cases / sizeof *cases; ++j) {
            Ctx c = {.x = {1, 0x987654321ull, 0xaaaa5555fffffff1ull, 0x100000005ull, 0x567890abcdefull,
                      counts[i], 0x3333333380000011ull, counts[(i + 1) % 6]}};
            const int skip = (cases[j].runtime == runtime_nvnCommandBufferDrawArraysInstanced && (int32_t)c.x[5] <= 0) ||
                             (cases[j].runtime == runtime_nvnCommandBufferDrawElementsInstanced && (int32_t)c.x[7] <= 0);
            if (skip) c.x[0] = 34; /* an ignored draw must not touch the command */
            if (compare(c, cases[j].ref, cases[j].runtime) || reservations != !skip || owner_lookups != !skip ||
                separate_draw_writes) {
                fprintf(stderr, "draw mismatch: %s case=%zu owners=%d transitions=%d\n",
                        cases[j].name, i, owner_lookups, reservations + separate_draw_writes);
                return 1;
            }
        }
    }
    /* A recording can mix physical sizes with the driver's charges. Both totals wrap independently. */
    Ctx c = {.x = {1, 3, 5, 6, UINT64_MAX, 9, 0, 1}};
    if (setjmp(failed)) return 1;
    cmd = (nvn_cmd){.cmd_used = UINT64_MAX - 31, .hw_used = UINT64_MAX - 47, .last_rec = 93};
    recording.cur = bytes;
    reservations = separate_bind_writes = 0;
    runtime_nvnCommandBufferDrawElements(&c);
    if (cmd.cmd_used != 8 || cmd.hw_used || cmd.last_rec != 48) return 1;
    runtime_nvnCommandBufferBindUniformBuffer(&c);
    runtime_nvnCommandBufferBindStorageBuffer(&c);
    if (cmd.cmd_used != 72 || cmd.hw_used != 40 || cmd.last_rec != 20 || reservations != 3) return 1;
    reservations = 0; /* The draw watch checks that it precedes its own reservation. */
    runtime_nvnCommandBufferDrawElementsInstanced(&c);
    if (cmd.cmd_used != 112 || cmd.hw_used != 84 || cmd.last_rec != 44 || recording.cur != bytes + 144) return 1;
    reservations = texture_watches = 0;
    c.x[3] = UINT64_C(0x1234567887654321);
    runtime_nvnCommandBufferBindTexture(&c);
    if (texture_watches != 1 || watched_texture != c.x[3] || cmd.last_rec != 20) return 1;
    runtime_nvnCommandBufferBindSeparateTexture(&c);
    if (cmd.last_rec != 24 || memcmp(bytes + 144, bytes + 184, 40)) return 1;
    runtime_nvnCommandBufferBindImage(&c);
    runtime_nvnCommandBufferBindSeparateSampler(&c);
    runtime_nvnCommandBufferBindVertexBuffer(&c);
    if (cmd.cmd_used != 304 || cmd.hw_used != 200 || cmd.last_rec != 24 ||
        recording.cur != bytes + 336 || reservations != 5 || texture_watches != 1 || separate_bind_writes) return 1;
    return 0;
}

static void set_packed(Call call, Ctx *c) {
    call(c);
#if LS_MUTANT == 4
    if (call == runtime_nvnMultisampleStateSetDefaults)
        memset(packed + sizeof(nvn_ms_st), 0, sizeof(NVNmultisampleState) - sizeof(nvn_ms_st));
#endif
}

static int packed_state(void) {
    unsigned before = 0, after = 0;
    for (unsigned i = 0; i < 256; ++i) {
        const uint64_t x = UINT64_C(0xa50101ff00000000) | i, y = ~x;
        const int index = (int)(i % 10) - 1;
        memset(packed, i, sizeof packed);
#define SET(type, name, ...) do { \
        Ctx c = {.x = {26, __VA_ARGS__}}, ref = c; \
        uint8_t old[sizeof packed], want[sizeof packed]; \
        memcpy(old, packed, sizeof old); \
        logs = packed_lookups = 0; ref_nvn##type##StateSet##name(&ref); before += packed_lookups; \
        const int logged = logs; \
        memcpy(want, packed, sizeof want); memcpy(packed, old, sizeof old); \
        logs = packed_lookups = 0; set_packed(runtime_nvn##type##StateSet##name, &c); after += packed_lookups; \
        if (logged != logs || memcmp(want, packed, sizeof want) || memcmp(&ref, &c, sizeof c)) { \
            fprintf(stderr, "packed state mismatch: " #type " " #name " case %u\n", i); return 1; \
        } \
    } while (0)
#define BIND(type, ...) do { \
        if (i < 16 && compare((Ctx){.x = {1, __VA_ARGS__}}, ref_nvnCommandBufferBind##type##State, \
                              runtime_nvnCommandBufferBind##type##State)) return 1; \
    } while (0)
        /* Update arbitrary existing bytes too, including otherwise unused field bits. */
        SET(Blend, BlendFunc, x, y, ~x, ~y);
        SET(DepthStencil, StencilOp, x, y, ~x, ~y);
        SET(Blend, Defaults, 0);
        SET(Blend, BlendTarget, x);
        SET(Blend, BlendFunc, x, y, ~x, ~y);
        SET(Blend, BlendEquation, x, y);
        SET(Blend, AdvancedMode, 0);
        SET(Blend, AdvancedOverlap, x);
        SET(Blend, AdvancedPremultipliedSrc, x);
        SET(Blend, AdvancedNormalizedDst, x);
        BIND(Blend, 26);
        SET(Color, Defaults, 0);
        SET(Color, BlendEnable, index, x);
        SET(Color, LogicOp, x);
        SET(Color, AlphaTest, y);
        BIND(Color, 26);
        SET(ChannelMask, Defaults, 0);
        SET(ChannelMask, ChannelMask, index, x & ~14ull, x & ~13ull, x & ~11ull, x & ~7ull);
        BIND(ChannelMask, 26);
        SET(Multisample, Defaults, 0);
        SET(Multisample, MultisampleEnable, x);
        SET(Multisample, Samples, x);
        SET(Multisample, AlphaToCoverageEnable, y);
        SET(Multisample, AlphaToCoverageDither, x);
        SET(Multisample, RasterSamples, y);
        SET(Multisample, SampleLocationsEnable, x);
        SET(Multisample, SampleLocations, x);
        BIND(Multisample, 26);
        SET(Polygon, Defaults, 0);
        SET(Polygon, CullFace, x);
        SET(Polygon, FrontFace, y);
        SET(Polygon, PolygonMode, x);
        SET(Polygon, PolygonOffsetEnables, y);
        BIND(Polygon, 26);
        SET(DepthStencil, Defaults, 0);
        SET(DepthStencil, DepthTestEnable, x);
        SET(DepthStencil, DepthWriteEnable, y);
        SET(DepthStencil, DepthFunc, x);
        SET(DepthStencil, StencilTestEnable, y);
        SET(DepthStencil, StencilFunc, x, y);
        SET(DepthStencil, StencilOp, x, y, ~x, ~y);
        BIND(DepthStencil, 26);
        SET(VertexAttrib, Defaults, 0);
        SET(VertexAttrib, Format, x, i == 0 ? 0x7ffff : i == 1 ? 0x80000 : y);
        SET(VertexAttrib, StreamIndex, x);
        BIND(VertexAttrib, 1, 26);
        SET(VertexStream, Defaults, 0);
        SET(VertexStream, Stride, x);
        SET(VertexStream, Divisor, y);
        BIND(VertexStream, 1, 26);
#undef BIND
#undef SET
    }
    printf("packed state lookups: C %u, Rust %u\n", before, after);
    void (*guards[])(Ctx *) = {ref_nvnBlendStateSetAdvancedMode, runtime_nvnBlendStateSetAdvancedMode};
    for (unsigned i = 0; i < 2; ++i) {
        const int modes[] = {0, 1, INT32_MIN};
        for (unsigned j = 0; j < 3; ++j) {
            Ctx mode = {.x = {UINT64_MAX, 0xabcdef1200000000ull | (uint32_t)modes[j], 42}}, saved = mode;
            blend_rejected = blend_error = 0;
            if (record(&mode, guards[i]) || memcmp(&mode, &saved, sizeof mode) ||
                blend_rejected != (modes[j] != 0) || blend_error != modes[j]) return 1;
        }
    }
    Ctx short_span = {.x = {3}}, ignored = {.x = {0, 8}};
    return before - after != 3 * 256 || record(&short_span, runtime_nvnMultisampleStateSetDefaults) != -1 ||
           record(&ignored, runtime_nvnChannelMaskStateSetChannelMask) != 0;
}

static int state(void) {
    if (packed_state()) return 1;
    const uint32_t one = 0x3f800000, nan = 0x7fc01234;
    Ctx line = {.x = {1}, .vreg = {{one}}};
    Ctx depth = {.x = {1, 0x100}, .vreg = {{one}, {0}}};
    Ctx scissors = {.x = {1, 0, 3, 15}};
    memset(guest + 1, 0, 48);
    for (int i = 0; i < 4; ++i) {
        if (compare(line, ref_nvnCommandBufferSetLineWidth, runtime_nvnCommandBufferSetLineWidth) ||
            logs != (i == 1) || reservations) return 1;
        if (compare(depth, ref_nvnCommandBufferSetDepthBounds, runtime_nvnCommandBufferSetDepthBounds) ||
            logs != (i == 2) || reservations) return 1;
        if (compare(scissors, ref_nvnCommandBufferSetScissors, runtime_nvnCommandBufferSetScissors) ||
            logs != (i == 1) || cmd.cmd_used != 24) return 1;
        line.vreg[0][0] = nan;
        depth.x[1] = 0x101;
        depth.vreg[0][0] = nan;
        depth.vreg[1][0] = i == 0 ? nan : 0;
        guest[48] = 1;
    }
    Ctx short_span = {.x = {1, 0, 2, 3}};
    if (record(&short_span, runtime_nvnCommandBufferSetScissors) != -1 || reservations) {
        fprintf(stderr, "scissors used a short span\n");
        return 1;
    }
    /* A nonzero scissor index still checks the full diagnostic span. The
       same depth request ignores it. Neither may acquire a command slot. */
    short_span.x[1] = 1;
    if (record(&short_span, runtime_nvnCommandBufferSetScissors) != -1 || owner_lookups ||
        record(&short_span, runtime_nvnCommandBufferSetDepthRanges) || owner_lookups) return 1;
    short_span.x[3] = 34;
    if (record(&short_span, runtime_nvnCommandBufferSetDepthRanges) != -1 || owner_lookups) return 1;
    /* Input aliases cmd_used. The diagnostic precedes the charge, while
       the copied element sees the charge and retains the original bits. */
    const struct { Call ref, runtime; unsigned prefix, size; } arrays[] = {
        {ref_nvnCommandBufferSetViewports, runtime_nvnCommandBufferSetViewports, 16, 272},
        {ref_nvnCommandBufferSetScissors, runtime_nvnCommandBufferSetScissors, 8, 24},
        {ref_nvnCommandBufferSetDepthRanges, runtime_nvnCommandBufferSetDepthRanges, 8, 16},
    };
    for (unsigned i = 0; i < sizeof arrays / sizeof *arrays; ++i) {
        const Ctx alias = {.x = {1, 0, 2, 28}};
        if (compare(alias, arrays[i].ref, arrays[i].runtime) || reservations != 1 || owner_lookups != 1) return 1;
        uint64_t copied;
        memcpy(&copied, bytes + arrays[i].prefix, sizeof copied);
        if (copied != arrays[i].size || cmd.cmd_used != copied) return 1;
    }
    /* A packed state can start at an odd address or alias cmd_used. The
       span check precedes adoption but the bytes are read after charging. */
    Ctx state = {.x = {1, 34}};
    if (record(&state, runtime_nvnCommandBufferBindBlendState) != -1 || owner_lookups || reservations) return 1;
    state.x[1] = 15;
    if (compare(state, ref_nvnCommandBufferBindBlendState, runtime_nvnCommandBufferBindBlendState) ||
        reservations != 1 || owner_lookups != 1) return 1;
    state.x[1] = 28;
    if (compare(state, ref_nvnCommandBufferBindBlendState, runtime_nvnCommandBufferBindBlendState) ||
        reservations != 1 || owner_lookups != 1 || bytes[12] != 40) return 1;
    /* Each scalar command takes one slot, charges exactly once and stays
       clear of the report/condition callbacks, even for a counter reset. */
#define SCALAR(name) {ref_nvnCommandBuffer##name, runtime_nvnCommandBuffer##name}
    const struct { Call ref, runtime; } scalars[] = {
        SCALAR(ClearColor), SCALAR(SetBlendColor), SCALAR(ClearDepthStencil), SCALAR(SetDepthRange),
        SCALAR(SetPolygonOffsetClamp), SCALAR(SetViewport), SCALAR(SetScissor), SCALAR(SetCopyRowStride),
        SCALAR(ResetCounter), SCALAR(ClearBuffer), SCALAR(CopyBufferToBuffer),
    };
#undef SCALAR
    for (unsigned i = 0; i < sizeof scalars / sizeof *scalars; ++i) {
        Ctx c = {.x = {1, 28, 28, UINT64_MAX, 17}, .vreg = {{0xff00ff0080000000ull}, {0x7fc0abcd}, {0x80000000}}};
        if (compare(c, scalars[i].ref, scalars[i].runtime) || reservations != 1 || owner_lookups != 1 ||
            scalar_writes != 1 || access_log.reads || access_log.writes) return 1;
        if (i == 0 && bytes[16] != 32) return 1;   /* ClearColor source aliases cmd_used. */
        if (i == 1 && bytes[8] != 24) return 1;    /* SetBlendColor, same alias. */
        if (i < 2) {
            c.x[1] = c.x[2] = 15;   /* Odd color span. */
            if (compare(c, scalars[i].ref, scalars[i].runtime) || scalar_writes != 1) return 1;
            c.x[1] = c.x[2] = 3;    /* Only eight bytes available. */
            if (record(&c, scalars[i].runtime) != -1 || reservations || owner_lookups) return 1;
        }
    }
    const uint32_t bits[] = {0, 1, 0x80000000, 0x7fc01234, 0xffffffff, 0x3f800000};
    for (size_t i = 0; i < sizeof bits / sizeof *bits; ++i) {
#define STATE(name, ...) { #name, ref_nvnCommandBuffer##name, runtime_nvnCommandBuffer##name, \
                           {.x = {1, __VA_ARGS__}, .vreg = {{bits[i]}, {bits[5 - i]}, {0x3f000000}}} }
        const uint64_t v = bits[i];
        const struct { const char *name; Call ref, runtime; Ctx c; } cases[] = {
            STATE(ClearColor, v, 2, 15), STATE(ClearDepthStencil, v, 0x12345678, v), STATE(SetBlendColor, 2),
            STATE(SetViewport, v, 17, 0x80000001, 0x7fffffff), STATE(SetScissor, 2, v, 19, 20),
            STATE(SetViewports, 0, 16, 2), STATE(SetViewports, 15, 1, 2), STATE(SetViewports, 16, 0, 0),
            STATE(SetViewports, 15, 2, 2), STATE(SetViewports, 1, 0x7fffffff, 2),
            STATE(SetViewports, 0x80000000, 0x7fffffff, 2), STATE(SetViewports, 0, 16, 15),
            STATE(SetScissors, 1, 1, 3), STATE(SetDepthRanges, 0, 0x7fffffff, 3),
            STATE(SetScissors, 0, 0, 0), STATE(SetScissors, 0, 2, 2), STATE(SetScissors, 2, 3, 2),
            STATE(SetDepthRange, 0), STATE(SetDepthRanges, 0, 2, 2), STATE(SetDepthRanges, 1, 2, 2),
            STATE(SetDepthClamp, v), STATE(SetRenderEnable, v), STATE(SetRasterizerDiscard, v),
            STATE(SetPrimitiveRestart, v, 0xabcdef98), STATE(SetPolygonOffsetClamp, 0), STATE(Barrier, v),
            STATE(SetTexturePool, 0), STATE(SetTexturePool, 2), STATE(SetSamplerPool, 0), STATE(SetSamplerPool, 2),
            STATE(SetStencilValueMask, 1, v), STATE(SetStencilMask, 2, v), STATE(SetStencilRef, 3, v),
            STATE(BindBlendState, 2), STATE(BindColorState, 2), STATE(BindChannelMaskState, 2),
            STATE(BindMultisampleState, 2), STATE(BindPolygonState, 2), STATE(BindDepthStencilState, 2),
        };
#undef STATE
        for (size_t j = 0; j < sizeof cases / sizeof *cases; ++j) {
            if (compare(cases[j].c, cases[j].ref, cases[j].runtime)) {
                fprintf(stderr, "state mismatch: %s case=%zu\n", cases[j].name, i);
                return 1;
            }
        }
    }
    return 0;
}

static int effects(void) {
#define EFFECT(name, ...) do { \
    Ctx c = {.x = {1, __VA_ARGS__}}; \
    if (compare(c, ref_nvnCommandBuffer##name, runtime_nvnCommandBuffer##name)) { \
        fprintf(stderr, "effect mismatch: %s timeline=%d partial=%d\n", #name, timeline, partial); \
        return 1; \
    } \
} while (0)
    /* A copied event can be byte-aligned or name the recorder's own
       counter. The diagnostic reads before charging and the record after. */
    memcpy(guest + 419, &event, sizeof event);
    for (int i = 0; i < 42; ++i) {
        const uint64_t address = i == 0 ? 37 : i == 1 ? 38 : 4;
        EFFECT(SignalEvent, address, i, 7, 9, UINT64_MAX - i);
        nvn_p_signal signal;
        memcpy(&signal, bytes + 8, sizeof signal);
        if (reservations != 1 || owner_lookups != 1 || signal.gpu != (i == 1 ? 24 : event.gpu) ||
            signal.value != UINT32_MAX - (unsigned)i) return 1;
        EFFECT(WaitEvent, i < 2 || i % 2 ? address : 0, i, 0xdeadbeef, 9, 50);
        if (i < 2) {
            nvn_p_wait_event wait;
            memcpy(&wait, bytes + 8, sizeof wait);
            if (reservations != 1 || owner_lookups != 1 || access_log.reads != 1 ||
                access_log.addr[0] != (i ? 0 : event.gpu) || wait.gpu != (i ? 24 : event.gpu) ||
                wait.value != 0xdeadbeef) return 1;
        }
        EFFECT(WaitSync, 4);
        if (logs != (i < 40) || (logs && wait_serial != i + 1)) return 1;
    }
    /* Check the next sample without copying the entire recording buffer 5,000 times. */
    Ctx wait = {.x = {1, 4}};
    for (long i = 43; i <= 5001; ++i) {
        const int report = i == 5000;
        logs = wait_serial = 0;
        ref_nvnCommandBufferWaitSync(&wait);
        if (logs != report || (report && wait_serial != i)) return 1;
        logs = wait_serial = 0;
        runtime_nvnCommandBufferWaitSync(&wait);
        if (logs != report || (report && wait_serial != i)) return 1;
    }
    EFFECT(ClearBuffer, UINT64_MAX, 0x100000001ull, 0x1122334455667788ull);
    EFFECT(CopyBufferToBuffer, 0xabc00000001ull, UINT64_MAX, 0x100000003ull);
    EFFECT(ResetCounter, UINT64_MAX);
    for (timeline = 0; timeline <= 4; ++timeline) {
        for (partial = 0; partial <= 1; ++partial) {
            const uint64_t a = 0x100000000ull + 64 * (2 * timeline + partial);
            words[0] = 1;
            words[1] = 0;
            EFFECT(SetRenderEnableConditional, 0, a);
            if (access_log.reads != (timeline ? 2u : 0u) ||
                (timeline && (access_log.addr[0] != a || access_log.addr[1] != a + 16))) return 1;
            EFFECT(ReportCounter, 9, a);
            if (access_log.writes != (unsigned)(timeline != 0 && timeline != 2)) return 1;
            words[0] = UINT64_MAX;
            words[1] = 7;
            EFFECT(SetRenderEnableConditional, 1, a);
            EFFECT(SetRenderEnableConditional, 0, a + 0x10000);
            EFFECT(ReportCounter, 0x100000001ull, a + 0x10000);
            EFFECT(ReportCounter, 0xffffffff, a);
            EFFECT(SetRenderEnableConditional, 1, UINT64_MAX - 7);
            EFFECT(SetRenderEnableConditional, 2, a);
        }
    }
#undef EFFECT
    Ctx short_event = {.x = {1, 3}};
    Ctx missing = {.x = {1, 0}};
    if (record(&short_event, runtime_nvnCommandBufferSignalEvent) != -1 || owner_lookups || reservations ||
        record(&missing, runtime_nvnCommandBufferSignalEvent) != -1 || owner_lookups || reservations ||
        record(&missing, runtime_nvnCommandBufferWaitEvent) || owner_lookups || reservations) return 1;
    if (record(&short_event, runtime_nvnCommandBufferWaitEvent) != -1 || reservations) {
        fprintf(stderr, "wait read a truncated event\n");
        return 1;
    }
    return 0;
}

static int textures(void) {
    const nvn_tex *a, *b;
    tex_copy(&b, 0);
    if (b) return 1;
    if (!setjmp(failed)) {
        tex_copy(&b, 5);
        return 1; /* No serial yet. */
    }
    texture.serial = 1;
    texture.pool = &pools[0];
    texture.gpu = 1234;
    ref_tex_copy(&a, 5);
    tex_copy(&b, 5);
    if (a == &texture || b == &texture || memcmp(a, b, sizeof *a)) return 1;
    for (int i = 0; i < 1024; ++i) {
        const nvn_tex *ref, *got;
        texture.serial++;
        texture.pool = &pools[i & 1];
        texture.off = i / 2;
        ref_tex_copy(&ref, 5);
        tex_copy(&got, 5);
        if ((ref == a) != (got == b) || memcmp(ref, got, sizeof *got)) return 1;
    }
    texture.pool = &pools[0];
    texture.off = 0;
    const nvn_tex *again;
    memcpy(guest + 1, &texture, sizeof texture);
    tex_copy(&again, 6);
    if (b != again || b->serial != 1 || b->pool != &pools[0] || b->off || ref_npins != 1024 || npins != ref_npins) {
        fprintf(stderr, "texture pins: C=%zu runtime=%zu\n", ref_npins, npins);
        return 1;
    }
    return 0;
}

static int texture_commands(void) {
    memset(views, 0x9a, sizeof *views);
    memset(views + 1, 0x47, sizeof *views);
    texture.off = 1; /* Guest address 6 still holds the old, unaligned copy. */
#define TEX(name, ...) do { \
    Ctx c = {.x = {1, __VA_ARGS__}}; \
    if (compare(c, ref_nvnCommandBuffer##name, runtime_nvnCommandBuffer##name)) { \
        fprintf(stderr, "texture record mismatch: %s\n", #name); \
        return 1; \
    } \
} while (0)
    for (int i = 0; i < 4; ++i) {
        const uint64_t sv = i & 1 ? 7 : 0, dv = i & 2 ? 8 : 0;
        TEX(CopyBufferToTexture, UINT64_MAX - i, 5, sv, 9, 0x12345678);
        TEX(CopyTextureToBuffer, 6, sv, 10, UINT64_MAX, 0xffffffff);
        TEX(CopyTextureToTexture, 5, sv, 9, 6, dv, 10, 0xff00ff00);
        TEX(ClearTexture, 5, sv, 9, 2, 0x80000000);
        TEX(ClearTextureui, 6, dv, 10, 2, 0xf);
        TEX(SetRenderTargets, 8, sv ? 11 : 0, dv ? 12 : 0, sv ? 5 : 0, dv);
        TEX(SetRenderTargets, i, 11, 12, 6, 7);
        TEX(SetCopyRowStride, UINT64_MAX - i);
        TEX(SetCopyImageStride, i);
        if (logs != (i == 1) || reservations) return 1;
    }
    TEX(SetRenderTargets, 9, 11, 12, 5, 7);
    TEX(SetRenderTargets, UINT64_MAX, 11, 12, 5, 7);
    TEX(SetRenderTargets, 2, 3, 12, 5, 7);
    /* A rejected count precedes both optional spans. A zero-sized span
       still checks a non-null address. No failure may reach the watch. */
    const struct { uint64_t count, colors, views, address, size; } target_errors[] = {
        {9, 39, 40, UINT64_MAX, UINT64_MAX}, {UINT32_MAX, 39, 40, UINT64_MAX, UINT64_MAX},
        {0, 39, 40, 39, 0}, {8, 39, 40, 39, 64}, {2, 11, 40, 40, 16}, {1, 0, 40, 40, 8},
    };
    for (unsigned i = 0; i < sizeof target_errors / sizeof *target_errors; ++i) {
        Ctx invalid = {.x = {1, target_errors[i].count, target_errors[i].colors, target_errors[i].views}};
        const Call check[] = {ref_nvnCommandBufferSetRenderTargets, runtime_nvnCommandBufferSetRenderTargets};
        for (unsigned j = 0; j < 2; ++j) {
            bad_address = bad_size = UINT64_MAX;
            if (record(&invalid, check[j]) != -1 || bad_address != target_errors[i].address ||
                bad_size != target_errors[i].size || owner_lookups || reservations || watched || cmd.cmd_used) return 1;
        }
    }
    /* Two odd arrays, an unaligned texture and an odd view. The watcher
       inspects the same bytes and only reports a given chain once. */
    memcpy(guest + 161, targets, sizeof targets);
    memcpy(guest + 241, view_ids, sizeof view_ids);
    memcpy(guest + 161, &(uint64_t){6}, 8);
    memcpy(guest + 241, &(uint64_t){32}, 8);
    memcpy(guest + 321, views, sizeof *views);
    TEX(SetRenderTargets, 8, 30, 31, 6, 32);
    Ctx watch = {0};
    watch_rt_impl(&watch, guest + 161, guest + 241, 8);
    watch_rt_impl(&watch, guest + 161, guest + 241, 8);
    if (logs != 1) return 1;
    /* Address 28 aliases cmd_used. It changes from 0 to the target record's
       byte size during allocation, before either implementation reads it. */
    TEX(SetRenderTargets, 1, 28, 12, 0, 0);
    /* Odd view, region and clear-color inputs. The destination region
       aliases command counters and must see the full copy charge. */
    memcpy(guest + 353, &regions[1], sizeof *regions);
    memset(guest + 385, 0xc3, 16);
    TEX(ClearTextureui, 6, 32, 35, 36, 0xf);
    TEX(CopyBufferToTexture, 1, 0, 0, 35, 0);
    TEX(CopyTextureToTexture, 6, 32, 35, 5, 7, 28, 0xff00ff00);
    if (reservations != 1 || owner_lookups != 1) return 1;
    const int64_t recorded_offset = texture.off++;
    memset(guest + 321, 0, sizeof *views);
    memset(guest + 353, 0, sizeof *regions);
    nvn_p_copy_tt saved;
    memcpy(&saved, bytes + 8, sizeof saved);
    uint64_t charged;
    memcpy(&charged, &saved.dr, sizeof charged);
    if (!saved.dst || saved.dst->off != recorded_offset || charged != sizeof saved + 8 ||
        memcmp(&saved.sv, views, sizeof *views) || memcmp(&saved.sr, &regions[1], sizeof *regions)) return 1;
    texture.off = recorded_offset;
    /* Validate and pin each side in order. Never probe a bad destination
       before a bad source region, or clear color before the image. */
    const struct { Call call; Ctx args; uint64_t address, size, charge; } invalid_images[] = {
        {runtime_nvnCommandBufferCopyTextureToTexture, {.x = {1, 5, 7, 3, 33, 4, 0}}, 3, sizeof *regions, 112},
        {runtime_nvnCommandBufferCopyTextureToTexture, {.x = {1, 5, 7, 9, 33, 4, 0}}, 33, 0, 112},
        {runtime_nvnCommandBufferCopyTextureToTexture, {.x = {1, 5, 7, 9, 6, 4, 0}}, 4, sizeof *views, 112},
        {runtime_nvnCommandBufferCopyBufferToTexture, {.x = {1, 1, 5, 7, 0}}, 0, 0, 72},
        {runtime_nvnCommandBufferClearTexture, {.x = {1, 5, 0, 9, 3}}, 3, 16, 80},
        {runtime_nvnCommandBufferClearTextureui, {.x = {1, 5, 0, 9, 0}}, 0, 0, 80},
    };
    for (unsigned i = 0; i < sizeof invalid_images / sizeof *invalid_images; ++i) {
        Ctx invalid = invalid_images[i].args;
        bad_address = bad_size = UINT64_MAX;
        if (record(&invalid, invalid_images[i].call) != -1 || bad_address != invalid_images[i].address ||
            bad_size != invalid_images[i].size || cmd.cmd_used != invalid_images[i].charge ||
            reservations != 1 || owner_lookups != 1) return 1;
    }
    const uint64_t errors[][4] = {{3, 4, 3, sizeof texture}, {33, 4, 33, 0}, {5, 4, 4, sizeof *views}};
    for (unsigned i = 0; i < sizeof errors / sizeof *errors; ++i) {
        Ctx invalid = {.x = {1, 0, 0, 0, errors[i][0], errors[i][1]}};
        bad_address = bad_size = UINT64_MAX;
        if (record(&invalid, runtime_nvnCommandBufferSetRenderTargets) != -1 ||
            bad_address != errors[i][2] || bad_size != errors[i][3] || cmd.cmd_used != sizeof(nvn_p_set_rt) + 8) return 1;
    }
    memset(views, 0, sizeof *views);
    TEX(SetRenderTargets, 1, 11, 0, 5, 7);
    TEX(CopyBufferToTexture, UINT64_MAX, 5, 7, 9, 0);
    if (logs) return 1; /* The same source was already logged. */
    for (int i = 0; i < 13; ++i) {
        TEX(CopyBufferToTexture, 100 + i, 5, 7, 9, 0);
        if (logs != (i < 12)) return 1; /* Only sixteen distinct sources, including four above. */
    }
#undef TEX
    Ctx c = {.x = {1, 5, 7, 3, 1, 0}};
    if (record(&c, runtime_nvnCommandBufferCopyTextureToBuffer) != -1) {
        fprintf(stderr, "copy read a short region\n");
        return 1;
    }
    return 0;
}

int main(void) {
    for (int push = 0; push <= 1; ++push) {
        Call runtime = push ? runtime_nvnCommandBufferPushComputeConstants : runtime_nvnCommandBufferUpdateUniformBuffer;
        Call ref = push ? ref_nvnCommandBufferPushComputeConstants : ref_nvnCommandBufferUpdateUniformBuffer;
        /* The low word of the push size is 41. The same bytes include all
           three charged counters for either payload before padding. */
        Ctx c = {.x = {1, UINT64_MAX - 4, 1024, push ? 0x100000029ull : 8, push ? 28 : 41, 28}};
        if (compare(c, ref, runtime) || reservations != 1 || owner_lookups != 1) return 1;
        const uint64_t size = push ? 64 : 72;
        uint64_t snapshot[5];
        memcpy(snapshot, bytes + (push ? 16 : 24), sizeof snapshot);
        if (snapshot[0] != size || snapshot[3] != size || snapshot[4] != size) return 1;
        /* The first byte exists. Only the complete post-charge read fails. */
        c.x[push ? 4 : 5] = 3;
        bad_address = bad_size = 0;
        if (record(&c, runtime) != -1 || reservations != 1 || cmd.cmd_used != size || cmd.hw_used != size ||
            bad_address != 3 || bad_size != 41) return 1;
    }
    Ctx ignored = {.x = {1, 0, 0, 0, 34}};
    if (record(&ignored, runtime_nvnCommandBufferPushComputeConstants) != -1 || reservations || owner_lookups) return 1;
    Ctx empty = {.x = {1}};
    if (record(&empty, runtime_nvnCommandBufferUpdateUniformBuffer) != 24 ||
        record(&empty, ref_nvnCommandBufferUpdateUniformBuffer) != 24) return 1;
    empty.x[3] = 1;
    if (record(&empty, runtime_nvnCommandBufferPushComputeConstants) ||
        record(&empty, ref_nvnCommandBufferPushComputeConstants)) return 1;
    empty.x[4] = 1;
    if (record(&empty, runtime_nvnCommandBufferUpdateUniformBuffer) != -1 ||
        record(&empty, ref_nvnCommandBufferUpdateUniformBuffer) != -1) return 1;

    const uint64_t sizes[] = {0, 1, 7, 8, 9, 1023, 1024, 1025, 65535, 65536, 65537, UINT64_MAX};
    for (size_t i = 0; i < sizeof guest; ++i) guest[i] = (uint8_t)(i * 37 + 11);
    for (int push = 0; push <= 1; ++push) {
        for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
            for (unsigned off = 1023; off <= 1025; ++off) {
                Ctx c = {.x = {1, UINT64_MAX - 4, off, push ? sizes[i] : off, push ? 2 : sizes[i], 2}};
                int ref = record(&c, push ? ref_nvnCommandBufferPushComputeConstants : ref_nvnCommandBufferUpdateUniformBuffer);
                if (ref >= 0 && (cmd.hw_used != (uint64_t)ref || cmd.last_rec != (uint64_t)ref)) abort();
                memcpy(expected, bytes, sizeof bytes);
#if LS_MUTANT == 1
                guest[0] ^= 1;
#endif
                int got = record(&c, push ? runtime_nvnCommandBufferPushComputeConstants : runtime_nvnCommandBufferUpdateUniformBuffer);
                guest[0] ^= 1;
                if (got != ref || memcmp(expected, bytes, sizeof bytes) ||
                    (got >= 0 && (cmd.hw_used != (uint64_t)got || cmd.last_rec != (uint64_t)got))) {
                    fprintf(stderr, "data record mismatch: push=%d case=%zu offset=%u\n", push, i, off);
                    return 1;
                }
            }
        }
    }
    return command_object() || queues() || samplers() || descriptors() || programs() || bindings() || draws() || state() || effects() || textures() || texture_commands();
}
