/* C entry points into hos-nvn. Pointers are borrowed unless noted. */
#pragma once
#include "../gpu/render/rx_nvn.h"

/* name_at returns a permanent table name. Registration retains the same
   name as user data for unknown names (index == count). */
typedef struct { int value, log; } hos_nvn_answer;
uint64_t hos_nvn_proc(const char *, size_t count, const char *(*name_at)(size_t),
                      uint64_t (*register_proc)(size_t, const char *));
hos_nvn_answer hos_nvn_unimplemented(const char *);
void hos_nvn_guest_name(const char *, size_t, char *);
void *hos_nvn_export(void **cache, const char *name, void *(*lookup)(const char *, void **));

_Static_assert(sizeof(nvn_dev_builder) == 4 && sizeof(nvn_dev) == 16 && offsetof(nvn_dev, depth_mode) == 12,
               "hos-nvn device");
_Static_assert(NVN_DEPTH_MODE_NEAR_IS_MINUS_W == 0 && sizeof(NVNcounterData) == 16 &&
               offsetof(NVNcounterData, timestamp) == 8, "hos-nvn depth and timestamp");
void hos_nvn_device_flags(nvn_dev_builder *, uint32_t);
uint32_t hos_nvn_device_init(nvn_dev *, const nvn_dev_builder *);
void hos_nvn_device_finalize(nvn_dev *);
void hos_nvn_device_set_origin(nvn_dev *, uint32_t);
uint32_t hos_nvn_device_origin(const nvn_dev *);
uint32_t hos_nvn_device_depth(const nvn_dev *);
int hos_nvn_device_set_depth(nvn_dev *, uint32_t);
int hos_nvn_depth_minus_w(void);
int hos_nvn_device_property(uint32_t);
/* Direct host-call targets. The context starts with the guest's integer
   registers. These borrow at most x0..x2 and only write x0. */
struct GuestContext;
void hos_nvn_guest_preserve(struct GuestContext *, void *);
void hos_nvn_guest_zero(struct GuestContext *, void *);
void hos_nvn_guest_one(struct GuestContext *, void *);
void hos_nvn_guest_image_handle(struct GuestContext *, void *);
void hos_nvn_guest_sampler_handle(struct GuestContext *, void *);
void hos_nvn_guest_texture_handle(struct GuestContext *, void *);
/* The diagnostic callback must return normally or terminate the process. */
void hos_nvn_default_mode(uint64_t x1, void (*reject)(int));
uint64_t hos_nvn_current_ns(uint64_t);
uint64_t hos_nvn_counter_ns(uint64_t);

_Static_assert(sizeof(nvn_dpool) == 24 && offsetof(nvn_dpool, off) == 8 && offsetof(nvn_dpool, n) == 16,
               "hos-nvn descriptor pool");
void hos_nvn_descriptor_init(nvn_dpool *, const nvn_pool *, int64_t, int32_t);
const nvn_pool *hos_nvn_descriptor_memory(const nvn_dpool *);
int64_t hos_nvn_descriptor_offset(const nvn_dpool *);
int32_t hos_nvn_descriptor_count(const nvn_dpool *);
/* Validated guest spans, borrowed until the synchronous callback returns.
   The optional view is 16 bytes and may begin at an odd guest address. */
_Static_assert(_Alignof(nvn_view) == 2 && sizeof(nvn_view) == 16, "NVN registration view");
void hos_nvn_register_texture(uint64_t id, const nvn_tex *, const void *view,
                              void (*)(int, const nvn_tex *, const nvn_view *));
void hos_nvn_register_sampler(uint64_t id, const nvn_samp *, void (*)(int, const nvn_samp_par *));

typedef struct { const nvn_pool *pool; int64_t off; uint64_t size; } hos_nvn_storage;
typedef struct { uint64_t address, size; } hos_nvn_range;
typedef struct { uint64_t pool; int64_t poff, voff; uint64_t size; } hos_nvn_request;
_Static_assert(sizeof(hos_nvn_request) == 32 && offsetof(hos_nvn_request, size) == 24, "hos-nvn request prefix");
int hos_nvn_map_request(const void *, uint64_t, hos_nvn_request *);
uint64_t hos_nvn_map_physical(const nvn_pool *, uint64_t, uint64_t);
void hos_nvn_remap(const uint64_t *, uint64_t, uint64_t, uint64_t, uint64_t);
int hos_nvn_mapped(const uint64_t *, uint64_t);
typedef struct { uint64_t gpu, size; const uint64_t *page; } hos_nvn_map_view;
/* One validated change at a time. Notify while the old mapping is visible,
   then remap and bump its generation together under the host's write lock. */
typedef struct { hos_nvn_request request; const nvn_pool *storage; uint64_t physical; } hos_nvn_map_change;
_Static_assert(sizeof(hos_nvn_map_change) == 48 && offsetof(hos_nvn_map_change, physical) == 40, "hos-nvn map change");
enum hos_nvn_map_result {
    HOS_NVN_MAP_READY, HOS_NVN_MAP_NOTIFY, HOS_NVN_MAP_INVALID_REQUEST,
    HOS_NVN_MAP_MISSING_POOL, HOS_NVN_MAP_UNALIGNED_POOL, HOS_NVN_MAP_INVALID_PHYSICAL
};
int hos_nvn_map_prepare(const hos_nvn_map_view *, const void *requests, unsigned index,
                         void *(*guest)(uint64_t, uint64_t), hos_nvn_map_change *);
uint64_t hos_nvn_map_create(uint64_t);
hos_nvn_map_view hos_nvn_map_find(uint64_t);
void hos_nvn_map_retire(uint64_t);
hos_nvn_range hos_nvn_virtual_span(uint64_t);
uint64_t hos_nvn_virtual_address(uint64_t);
typedef struct {
    uint8_t *base;
    uint64_t end;
    void (*written)(uint8_t *, size_t);
} hos_nvn_guest;
_Static_assert(sizeof(hos_nvn_map_view) == 24 && sizeof(hos_nvn_guest) == 24, "hos-nvn map and guest views");
uint64_t hos_nvn_gpu_span(const hos_nvn_guest *, uint64_t, uint64_t *);
int hos_nvn_gpu_read(const hos_nvn_guest *, uint64_t, void *, uint64_t);
int hos_nvn_gpu_write(const hos_nvn_guest *, uint64_t, const void *, uint64_t);
int hos_nvn_snapshot(uint64_t, void *, uint64_t, int (*)(uint64_t, void *, uint64_t));
typedef struct {
    void (*track)(uint64_t, uint64_t, int);
    void (*created)(uint64_t, uint64_t);
    void (*prompts)(uint64_t, uint64_t);
    void (*gone)(uint64_t);
} hos_nvn_pool_host;
_Static_assert(sizeof(nvn_pool_builder) == 32 && offsetof(nvn_pool_builder, mem) == 8 &&
               offsetof(nvn_pool_builder, flags) == 24 && sizeof(hos_nvn_range) == 16, "hos-nvn pool builder");
void hos_nvn_pool_defaults(nvn_pool_builder *);
void hos_nvn_pool_device(nvn_pool_builder *, void *);
void hos_nvn_pool_storage(nvn_pool_builder *, hos_nvn_range);
void hos_nvn_pool_flags(nvn_pool_builder *, uint32_t);
enum hos_nvn_pool_kind {
    HOS_NVN_POOL_PHYSICAL, HOS_NVN_POOL_VIRTUAL, HOS_NVN_POOL_MISSING_STORAGE,
    HOS_NVN_POOL_INVALID_VIRTUAL, HOS_NVN_POOL_TOO_LARGE, HOS_NVN_POOL_OUTSIDE_WINDOW
};
enum hos_nvn_pool_release {
    HOS_NVN_POOL_STALE, HOS_NVN_POOL_FINISHED, HOS_NVN_POOL_RETIRE, HOS_NVN_POOL_NOTIFY
};
/* Physical pools publish inside init. A null host suppresses registration for
   previews. Only RETIRE and NOTIFY return a view requiring host retirement. */
int hos_nvn_pool_init(nvn_pool *, const nvn_pool_builder *, const hos_nvn_pool_host *,
                      void *(*guest)(uint64_t, uint64_t), uint64_t *memory);
int hos_nvn_pool_cpu(const nvn_pool *, uint64_t *address);
hos_nvn_map_view hos_nvn_pool_view(const nvn_pool *);
int hos_nvn_pool_release(nvn_pool *, const hos_nvn_pool_host *, hos_nvn_map_view *);
uint64_t hos_nvn_pool_begin(nvn_pool *, const nvn_pool_builder *);
void hos_nvn_pool_publish(nvn_pool *, uint64_t, const hos_nvn_pool_host *);
int hos_nvn_pool_live(const nvn_pool *, int);
void hos_nvn_pool_end(nvn_pool *, const hos_nvn_pool_host *);
int hos_nvn_pool_warning(int);
uint32_t hos_nvn_pool_get_flags(const nvn_pool *);
uint64_t hos_nvn_pool_size(const nvn_pool *);
uint64_t hos_nvn_pool_gpu(const nvn_pool *);
_Static_assert(sizeof(nvn_pool) == 40 && offsetof(nvn_pool, gpu) == 24 &&
               NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS == 1 && NVN_MEMORY_POOL_FLAGS_VIRTUAL == 0x200, "hos-nvn memory pool");
_Static_assert(sizeof(nvn_buffer) == 32 && offsetof(nvn_buffer, pool) == 8 && offsetof(nvn_buffer, size) == 24 &&
               sizeof(nvn_buffer_builder) == 32 && offsetof(nvn_buffer_builder, pool) == 8 &&
               sizeof(hos_nvn_storage) == 24 && offsetof(hos_nvn_storage, size) == 16, "hos-nvn buffer");
void hos_nvn_buffer_device(nvn_buffer_builder *, void *);
void hos_nvn_buffer_defaults(nvn_buffer_builder *);
void hos_nvn_buffer_storage(nvn_buffer_builder *, hos_nvn_storage);
const nvn_pool *hos_nvn_bb_pool(const nvn_buffer_builder *);
int64_t hos_nvn_bb_offset(const nvn_buffer_builder *);
uint64_t hos_nvn_bb_size(const nvn_buffer_builder *);
int hos_nvn_buffer_valid(hos_nvn_storage);
void hos_nvn_buffer_init(nvn_buffer *, hos_nvn_storage);
void hos_nvn_buffer_finalize(nvn_buffer *);
const nvn_pool *hos_nvn_buffer_pool(const nvn_buffer *);
int64_t hos_nvn_buffer_offset(const nvn_buffer *);
uint64_t hos_nvn_buffer_size(const nvn_buffer *);
uint64_t hos_nvn_buffer_address(const nvn_pool *, int64_t, int);
/* Only an existing buffer with no pool may use the persistent scratch area.
   The host validates both guest pointers and reports diagnostics on return. */
enum hos_nvn_buffer_mapping {
    HOS_NVN_BUFFER_READY, HOS_NVN_BUFFER_MISSING, HOS_NVN_BUFFER_NO_STORAGE, HOS_NVN_BUFFER_ALLOC_FAILED
};
int hos_nvn_buffer_map(const nvn_buffer *, const nvn_pool *, uint64_t lr,
                       uint64_t (*allocate)(uint64_t, uint64_t), void (*note)(uint64_t, uint64_t), uint64_t *address);
void hos_nvn_invalidate(const nvn_pool *, int64_t, uint64_t, uint64_t, void (*)(uint64_t, uint64_t));
uint64_t hos_nvn_scratch_map(uint64_t, uint64_t, uint64_t (*)(uint64_t, uint64_t), void (*)(uint64_t, uint64_t));

typedef struct { uint8_t first, second; } hos_nvn_pair;
typedef struct { uint8_t s, t, r; } hos_nvn_wrap;
typedef struct { hos_nvn_pair filters; hos_nvn_wrap wrap; hos_nvn_pair compare; uint8_t reduction; } hos_nvn_modes;
typedef struct { float lo, hi; } hos_nvn_clamp;
_Static_assert(sizeof(nvn_samp_builder) == 56 && offsetof(nvn_samp_builder, p) == 8 &&
               sizeof(nvn_samp) == 48 && offsetof(nvn_samp, p) == 4 && sizeof(nvn_samp_par) == 44 &&
               sizeof(hos_nvn_modes) == 8 && offsetof(nvn_samp_par, cmp_mode) == 5 &&
               offsetof(nvn_samp_par, border) == 24, "hos-nvn sampler layout");
_Static_assert(NVN_MIN_FILTER_NEAREST_MIPMAP_LINEAR == 4 && NVN_MAG_FILTER_LINEAR == 1 &&
               NVN_WRAP_MODE_REPEAT == 1 && NVN_COMPARE_FUNC_LESS == 2, "hos-nvn sampler defaults");
void hos_nvn_sampler_defaults(nvn_samp_builder *);
void hos_nvn_sampler_device(nvn_samp_builder *, void *);
void hos_nvn_sampler_filters(nvn_samp_builder *, hos_nvn_pair);
void hos_nvn_sampler_wrap(nvn_samp_builder *, hos_nvn_wrap);
void hos_nvn_sampler_compare(nvn_samp_builder *, hos_nvn_pair);
void hos_nvn_sampler_reduction(nvn_samp_builder *, uint8_t);
void hos_nvn_sampler_clamp(nvn_samp_builder *, hos_nvn_clamp);
void hos_nvn_sampler_bias(nvn_samp_builder *, float);
void hos_nvn_sampler_anisotropy(nvn_samp_builder *, float);
void hos_nvn_sampler_snap(nvn_samp_builder *, float);
void hos_nvn_sampler_border(nvn_samp_builder *, const void *, uint32_t);
void hos_nvn_sampler_init(nvn_samp *, const nvn_samp_builder *);
void hos_nvn_sampler_finalize(nvn_samp *);
hos_nvn_modes hos_nvn_sampler_get_modes(const nvn_samp_par *);
hos_nvn_clamp hos_nvn_sampler_get_clamp(const nvn_samp_par *);
float hos_nvn_sampler_get_bias(const nvn_samp_par *);
float hos_nvn_sampler_get_anisotropy(const nvn_samp_par *);
void hos_nvn_sampler_get_border(const nvn_samp *, void *);

typedef struct { void *dev; int32_t n, pad; uint64_t data; } nvn_prog_builder;
typedef struct { void *dev; int32_t format, permission; uint64_t handle; } nvn_native_image_builder;
typedef struct { uint32_t magic; int32_t format, width, height; uint64_t storage, size; } nvn_native_image;
_Static_assert(sizeof(nvn_native_image_builder) == 24 && offsetof(nvn_native_image_builder, format) == 8 &&
               offsetof(nvn_native_image_builder, permission) == 12 && offsetof(nvn_native_image_builder, handle) == 16 &&
               NVN_FORMAT_RGBA8 == 0x25, "hos-nvn native image builder");
_Static_assert(sizeof(nvn_native_image) == 32 && offsetof(nvn_native_image, format) == 4 &&
               offsetof(nvn_native_image, width) == 8 && offsetof(nvn_native_image, height) == 12 &&
               offsetof(nvn_native_image, storage) == 16 && offsetof(nvn_native_image, size) == 24, "hos-nvn native image");
void hos_nvn_image_defaults(nvn_native_image_builder *builder);
void hos_nvn_image_device(nvn_native_image_builder *builder, void *device);
void hos_nvn_image_format(nvn_native_image_builder *builder, int format);
void hos_nvn_image_permission(nvn_native_image_builder *builder, int permission);
void hos_nvn_image_handle(nvn_native_image_builder *builder, uint64_t handle);
void *hos_nvn_image_get_device(const nvn_native_image_builder *builder);
int hos_nvn_image_get_format(const nvn_native_image_builder *builder);
int hos_nvn_image_get_permission(const nvn_native_image_builder *builder);
uint64_t hos_nvn_image_get_handle(const nvn_native_image_builder *builder);
void hos_nvn_image_init(nvn_native_image *dst, const nvn_native_image_builder *src,
                        uint64_t (*alloc)(uint64_t, uint64_t), void (*track)(uint64_t, uint64_t, int));
void hos_nvn_image_finalize(nvn_native_image *image);
_Static_assert(sizeof(nvn_queue_builder) == 64 && offsetof(nvn_queue_builder, flags) == 8 &&
               offsetof(nvn_queue_builder, cmd_sz) == 16 && offsetof(nvn_queue_builder, comp_sz) == 24 &&
               offsetof(nvn_queue_builder, ctl_sz) == 32 && offsetof(nvn_queue_builder, flush) == 40 &&
               offsetof(nvn_queue_builder, mem) == 48 && offsetof(nvn_queue_builder, mem_sz) == 56, "hos-nvn queue builder");
_Static_assert(sizeof(nvn_queue) == 16 && offsetof(nvn_queue, submits) == 8 && _Alignof(nvn_queue) == 8 &&
               sizeof(NVNqueueErrorInfo) == 1 && NVN_QUEUE_GET_ERROR_RESULT_GPU_NO_ERROR == 0, "hos-nvn queue");
_Static_assert(sizeof(nvn_prog_builder) == 24 && offsetof(nvn_prog_builder, n) == 8 &&
               offsetof(nvn_prog_builder, data) == 16 && offsetof(nvn_prog, sd) == 8 &&
               sizeof(nvn_stage_data) == 16, "hos-nvn program stages");
_Static_assert(sizeof(nvn_op_hdr) == 8 && offsetof(nvn_op_hdr, size) == 4 && NOP_END == 0 && NOP_COUNT_ == 51,
               "hos-nvn command header");
_Static_assert(NOP_BEGIN == 2 && sizeof(nvn_cmd) == 144 && offsetof(nvn_cmd, slot) == 8 && offsetof(nvn_cmd, cmd_used) == 96 &&
               offsetof(nvn_cmd, rec_start) == 112 && offsetof(nvn_cmd, hw_used) == 120 &&
               offsetof(nvn_cmd, last_rec) == 128 && offsetof(nvn_cmd, hw_start) == 136, "hos-nvn recording");
_Static_assert(offsetof(nvn_cmd, recording) == 4 && offsetof(nvn_cmd, cb) == 48 && offsetof(nvn_cmd, cb_data) == 56 &&
               offsetof(nvn_cmd, ctl) == 72 && offsetof(nvn_cmd, ctl_size) == 80 && offsetof(nvn_cmd, game_size) == 88 &&
               offsetof(nvn_cmd, ctl_used) == 104, "hos-nvn command object");
_Static_assert(NOP_BIND_PROGRAM == 14 && sizeof(nvn_p_bind_program) == 16 &&
               offsetof(nvn_p_bind_program, stages) == 8, "hos-nvn program bind");
_Static_assert(sizeof(nvn_prog) == 112 && offsetof(nvn_prog, nstage) == 4 && offsetof(nvn_prog, serial) == 104 &&
               sizeof(nvn_p_bind_program_at) == 128 && offsetof(nvn_p_bind_program_at, prog) == 16,
               "hos-nvn program snapshot");
_Static_assert(NOP_PUSH_CONST == 49 && sizeof(nvn_p_push_const) == 8 &&
               offsetof(nvn_p_push_const, size) == 4, "hos-nvn push constants");
_Static_assert(NOP_UPDATE_UB == 7 && sizeof(nvn_p_update_ub) == 16 &&
               offsetof(nvn_p_update_ub, size) == 8, "hos-nvn uniform update");
_Static_assert(NOP_BIND_VATTR == 16 && NOP_BIND_VSTREAM == 17 && NOP_BIND_VBUF == 18 && sizeof(nvn_vs_st) == 8 &&
               offsetof(nvn_p_bind_vattr, st) == 8 && offsetof(nvn_p_bind_vstream, st) == 8 &&
               offsetof(nvn_p_bind_vbuf, r) == 8, "hos-nvn vertex arrays");
_Static_assert(sizeof(NVNbufferRange) == 16 && offsetof(NVNbufferRange, size) == 8 &&
               sizeof(nvn_p_bind_buf) == 24 && offsetof(nvn_p_bind_buf, addr) == 8, "hos-nvn buffer ranges");
_Static_assert(NOP_BIND_UBO == 19 && NOP_BIND_SSBO == 20 && NOP_BIND_TEX == 21 &&
               NOP_BIND_SAMP == 22 && NOP_SET_TEX_POOL == 29 &&
               NOP_SET_SAMP_POOL == 30 && NOP_BIND_IMG == 35 && NOP_BIND_BUFS == 44,
               "hos-nvn array opcodes");
_Static_assert(offsetof(nvn_p_bind_handles, n) == 8 && offsetof(nvn_p_bind_handles, src) == 16 &&
               offsetof(nvn_p_bind_handles, h) == 24 && sizeof(nvn_p_bind_handles) == 280, "hos-nvn handles");
_Static_assert(offsetof(nvn_p_bind_bufs, n) == 12 && offsetof(nvn_p_bind_bufs, src) == 16 &&
               offsetof(nvn_p_bind_bufs, r) == 24 && sizeof(nvn_p_bind_bufs) == 280, "hos-nvn ranges");
_Static_assert(NOP_DRAW == 25 && NOP_DRAW_IDX == 26 && NOP_DISPATCH == 27 && NOP_DRAW_INDIRECT == 45 &&
               NOP_DISPATCH_INDIRECT == 46 && NOP_DRAW_MESH == 47, "hos-nvn draw opcodes");
_Static_assert(sizeof(nvn_p_draw) == 20 && sizeof(nvn_p_draw_idx) == 32 && offsetof(nvn_p_draw_idx, ibuf) == 24 &&
               sizeof(nvn_p_dispatch) == 16 && sizeof(nvn_p_dispatch_indirect) == 8, "hos-nvn draws and dispatches");
_Static_assert(sizeof(nvn_p_draw_indirect) == 48 && offsetof(nvn_p_draw_indirect, ibuf) == 24 &&
               sizeof(nvn_p_draw_mesh) == 40 && offsetof(nvn_p_draw_mesh, indirect) == 24, "hos-nvn indirect draws");
_Static_assert(NOP_CLEAR_COLOR == 9 && NOP_CLEAR_DS == 10 && NOP_VIEWPORTS == 11 && NOP_SCISSOR == 12 &&
               NOP_DEPTH_RANGE == 13 && NOP_BLEND_COLOR == 33 && NOP_DEPTH_CLAMP == 39 &&
               NOP_RENDER_ENABLE == 40 && NOP_RASTER_DISCARD == 41,
               "hos-nvn raster state opcodes");
_Static_assert(sizeof(nvn_p_clear_color) == 24 && offsetof(nvn_p_clear_color, rgba) == 8 &&
               sizeof(nvn_p_clear_ds) == 16 && sizeof(nvn_p_viewports) == 264 && offsetof(nvn_p_viewports, v) == 8 &&
               sizeof(nvn_p_scissor) == 16 && sizeof(nvn_p_blend_color) == 16 && sizeof(nvn_p_depth_range) == 8,
               "hos-nvn raster state");
_Static_assert(NOP_BIND_STATE == 15 && NOP_STENCIL == 23 && NOP_POLY_OFFSET == 24 &&
               NOP_BARRIER == 28 && NOP_PRIMITIVE_RESTART == 43, "hos-nvn pipeline opcodes");
_Static_assert(sizeof(nvn_p_bind_state) == 28 && offsetof(nvn_p_bind_state, bytes) == 4 &&
               sizeof(nvn_blend_st) == 8 && sizeof(nvn_color_st) == 4 && sizeof(nvn_chmask_st) == 4 &&
               sizeof(nvn_ms_st) == 10 && offsetof(nvn_ms_st, sl_en) == 8 && sizeof(nvn_poly_st) == 4 &&
               sizeof(nvn_ds_st) == 8 && sizeof(nvn_va_st) == 4, "hos-nvn packed state");
/* Checked guest bytes and borrowed registers, valid for one setter. */
void hos_nvn_state_blend_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_blend_target(void *, const uint64_t x[8]);
void hos_nvn_state_blend_func(void *, const uint64_t x[8]);
void hos_nvn_state_blend_equation(void *, const uint64_t x[8]);
void hos_nvn_state_color_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_color_blend(void *, const uint64_t x[8]);
void hos_nvn_state_color_logic(void *, const uint64_t x[8]);
void hos_nvn_state_color_alpha(void *, const uint64_t x[8]);
void hos_nvn_state_channel_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_channel_mask(void *, const uint64_t x[8]);
void hos_nvn_state_ms_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_ms_enable(void *, const uint64_t x[8]);
void hos_nvn_state_ms_samples(void *, const uint64_t x[8]);
void hos_nvn_state_ms_coverage(void *, const uint64_t x[8]);
void hos_nvn_state_ms_dither(void *, const uint64_t x[8]);
void hos_nvn_state_ms_raster(void *, const uint64_t x[8]);
void hos_nvn_state_ms_locations(void *, const uint64_t x[8]);
void hos_nvn_state_polygon_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_polygon_cull(void *, const uint64_t x[8]);
void hos_nvn_state_polygon_front(void *, const uint64_t x[8]);
void hos_nvn_state_polygon_mode(void *, const uint64_t x[8]);
void hos_nvn_state_polygon_offset(void *, const uint64_t x[8]);
void hos_nvn_state_ds_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_ds_test(void *, const uint64_t x[8]);
void hos_nvn_state_ds_write(void *, const uint64_t x[8]);
void hos_nvn_state_ds_depth(void *, const uint64_t x[8]);
void hos_nvn_state_ds_stencil(void *, const uint64_t x[8]);
void hos_nvn_state_stencil_func(void *, const uint64_t x[8]);
void hos_nvn_state_stencil_op(void *, const uint64_t x[8]);
void hos_nvn_state_attrib_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_attrib_format(void *, const uint64_t x[8]);
void hos_nvn_state_attrib_stream(void *, const uint64_t x[8]);
void hos_nvn_state_stream_defaults(void *, const uint64_t x[8]);
void hos_nvn_state_stream_stride(void *, const uint64_t x[8]);
void hos_nvn_state_stream_divisor(void *, const uint64_t x[8]);
_Static_assert(sizeof(nvn_p_flag) == 8 && sizeof(nvn_p_restart) == 8 && sizeof(nvn_p_set_pool) == 8 &&
               sizeof(nvn_p_stencil) == 20 && offsetof(nvn_p_stencil, which) == 16 &&
               sizeof(nvn_p_poly_offset) == 12, "hos-nvn pipeline state");
_Static_assert(NOP_WAIT_EVENT == 48 && NVN_COUNTER_TYPE_SAMPLES_PASSED == 1, "hos-nvn submission scan");
_Static_assert(NOP_REPORT_COUNTER == 5 && NOP_CLEAR_BUF == 50 && NOP_RENDER_COND == 42 &&
               NOP_RESET_COUNTER == 37 && NVN_COUNTER_WRITTEN == (1ull << 32), "hos-nvn counter and transfer opcodes");
_Static_assert(sizeof(nvn_p_signal) == 16 && sizeof(nvn_p_wait_event) == 16 && offsetof(nvn_p_signal, value) == 12 &&
               offsetof(nvn_p_wait_event, value) == 12 && sizeof(nvn_p_counter) == 16, "hos-nvn events and counters");
_Static_assert(sizeof(nvn_p_clear_buf) == 24 && offsetof(nvn_p_clear_buf, value) == 16 && sizeof(nvn_p_copy_bb) == 24 &&
               sizeof(nvn_p_render_cond) == 32 && offsetof(nvn_p_render_cond, addr) == 8, "hos-nvn transfers and conditions");
_Static_assert(sizeof(nvn_tex) == 128 && offsetof(nvn_tex, pool) == 104 && offsetof(nvn_tex, off) == 112 &&
               offsetof(nvn_tex, serial) == 120 && _Alignof(nvn_tex) == 8, "hos-nvn texture identity");
_Static_assert(offsetof(nvn_tex, d) == 4 && sizeof(nvn_texdesc) == 40 && offsetof(nvn_tex, L) == 56 &&
               offsetof(nvn_tex, gpu) == 96 && NVN_TEXTURE_TARGET_2D == 1 &&
               (NVN_TEXTURE_FLAGS_DISPLAY | NVN_TEXTURE_FLAGS_LINEAR_RENDER_TARGET) == 0x41, "hos-nvn image texture");
_Static_assert(sizeof(nvn_tex_builder) == 96 && offsetof(nvn_tex_builder, d) == 8 &&
               offsetof(nvn_tex_builder, pool) == 48 && offsetof(nvn_tex_builder, off) == 56 &&
               offsetof(nvn_tex_builder, has_layout) == 64 && offsetof(nvn_tex_builder, layout) == 65 &&
               offsetof(nvn_tex_builder, pkg_data) == 80 && offsetof(nvn_tex_builder, scene_set) == 92 &&
               offsetof(nvn_tex, layout) == 45 && offsetof(nvn_texlayout, size) == 0, "hos-nvn texture builder");
typedef struct {
    void (*remove)(const nvn_tex *);
    void (*released)(const nvn_tex *);
    uint64_t (*serial)(void);
    void (*insert)(const nvn_tex *);
    void (*created)(const nvn_tex *);
    int (*scene_on)(void);
    int (*pool_base)(const void *, uint64_t *);
    int (*write_package)(uint64_t, uint64_t, uint64_t);
} hos_nvn_texture_host;
_Static_assert(sizeof(hos_nvn_texture_host) == 64 && offsetof(hos_nvn_texture_host, pool_base) == 48,
               "hos-nvn texture callbacks");
/* Storage callbacks and texture_init return 1 for success, 0 for missing
   storage or a failed write, or the diagnostic to raise after returning. */
enum { HOS_NVN_TEX_POOL_RANGE = -1, HOS_NVN_TEX_POOL_ALIGN = -2, HOS_NVN_TEX_DATA_RANGE = -3 };
void hos_nvn_tb_defaults(nvn_tex_builder *b);
void hos_nvn_tb_device(nvn_tex_builder *b, void *device);
void hos_nvn_tb_flags(nvn_tex_builder *b, int flags);
void hos_nvn_tb_target(nvn_tex_builder *b, int target);
void hos_nvn_tb_width(nvn_tex_builder *b, uint32_t width);
void hos_nvn_tb_height(nvn_tex_builder *b, uint32_t height);
void hos_nvn_tb_depth(nvn_tex_builder *b, uint32_t depth);
void hos_nvn_tb_size(nvn_tex_builder *b, uint32_t w, uint32_t h, uint32_t d);
void hos_nvn_tb_levels(nvn_tex_builder *b, uint32_t levels);
void hos_nvn_tb_format(nvn_tex_builder *b, int format);
void hos_nvn_tb_samples(nvn_tex_builder *b, int samples);
void hos_nvn_tb_stride(nvn_tex_builder *b, uint32_t stride);
uint32_t hos_nvn_tb_swizzle(nvn_tex_builder *b, uint32_t r, uint32_t g, uint32_t blue, uint32_t a);
void hos_nvn_tb_storage(nvn_tex_builder *b, const nvn_pool *pool, int64_t offset);
void hos_nvn_tb_package(nvn_tex_builder *b, const NVNpackagedTextureLayout *layout);
void hos_nvn_tb_data(nvn_tex_builder *b, uint64_t address);
uint64_t hos_nvn_tb_get_data(const nvn_tex_builder *b);
int64_t hos_nvn_tb_get_offset(const nvn_tex_builder *b);
const nvn_pool *hos_nvn_tb_get_pool(const nvn_tex_builder *b);
int64_t hos_nvn_texture_get_offset(const nvn_tex *t);
const nvn_pool *hos_nvn_texture_get_pool(const nvn_tex *t);
uint64_t hos_nvn_texture_get_address(const nvn_tex *t);
uint64_t hos_nvn_texture_get_id(const nvn_tex *t);
uint64_t hos_nvn_texture_get_size(const nvn_texlayout *layout);
int32_t hos_nvn_desc_flags(const nvn_texdesc *d);
uint32_t hos_nvn_desc_width(const nvn_texdesc *d);
uint32_t hos_nvn_desc_height(const nvn_texdesc *d);
uint32_t hos_nvn_desc_depth(const nvn_texdesc *d);
uint32_t hos_nvn_desc_levels(const nvn_texdesc *d);
int32_t hos_nvn_desc_format(const nvn_texdesc *d);
int32_t hos_nvn_desc_samples(const nvn_texdesc *d);
int32_t hos_nvn_desc_target(const nvn_texdesc *d);
uint32_t hos_nvn_desc_stride(const nvn_texdesc *d);
uint32_t hos_nvn_desc_class(const nvn_texdesc *d);
typedef struct { uint8_t channels[4]; } hos_nvn_swizzle;
hos_nvn_swizzle hos_nvn_desc_swizzle(const nvn_texdesc *d);
int hos_nvn_texture_equal(const nvn_tex *a, const nvn_tex *b);
nvn_texdesc hos_nvn_made_desc(nvn_tex_builder *builder, int (*scene_on)(void));
uint32_t hos_nvn_storage_alignment(const nvn_texdesc *d);
uint64_t hos_nvn_storage_size(const nvn_texdesc *d, int package, uint32_t step);
/* NVNtextureSparseTileLayout in the API header is an opaque placeholder. */
typedef struct { uint32_t levels, width, height, depth, reserved[4]; } hos_nvn_sparse;
_Static_assert(sizeof(hos_nvn_sparse) == 32, "hos-nvn sparse texture layout");
hos_nvn_sparse hos_nvn_sparse_layout(const nvn_texdesc *d);
typedef struct {
    uint64_t width_bytes, rows, row, image, extent;
    uint32_t level, layer;
    int32_t changes_format;
} hos_nvn_texel_span;
_Static_assert(sizeof(hos_nvn_texel_span) == 56 && offsetof(hos_nvn_texel_span, level) == 40 &&
               offsetof(NVNcopyRegion, width) == 12, "hos-nvn CPU texel transfer");
hos_nvn_texel_span hos_nvn_texels(int format, const nvn_view *view, const NVNcopyRegion *region, uint64_t row, uint64_t image);
int hos_nvn_keep_early(const void *call, const uint8_t *src, size_t size);
int hos_nvn_keep_descriptor(int kind, int id, const nvn_tex *, const nvn_view *, const nvn_samp_par *);
void hos_nvn_flush_early(void (*forward)(void *, uint8_t *), void (*publish)(size_t, size_t));
void rx_nvn_write_texels_checked(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *region,
                                 const uint8_t *src, size_t row, size_t image, size_t size);
_Static_assert(offsetof(nvn_view, base_level) == 1 && offsetof(nvn_view, min_layer) == 4 &&
               offsetof(nvn_view, format) == 8 && offsetof(nvn_view, swz) == 10, "hos-nvn view fields");
uint64_t hos_nvn_view_offset(const nvn_texdesc *d, int package, const nvn_view *view, const uint64_t *layer_size);
typedef struct { uint16_t first, count; uint32_t set; } hos_nvn_selection;
void hos_nvn_view_defaults(nvn_view *v);
void hos_nvn_view_levels(nvn_view *v, uint8_t first, uint8_t count);
void hos_nvn_view_layers(nvn_view *v, uint16_t first, uint16_t count);
void hos_nvn_view_format(nvn_view *v, uint32_t format);
void hos_nvn_view_target(nvn_view *v, uint32_t target);
uint32_t hos_nvn_view_swizzle(nvn_view *v, uint32_t r, uint32_t g, uint32_t b, uint32_t a);
hos_nvn_selection hos_nvn_view_get_levels(const nvn_view *v);
hos_nvn_selection hos_nvn_view_get_layers(const nvn_view *v);
hos_nvn_selection hos_nvn_view_get_format(const nvn_view *v);
hos_nvn_selection hos_nvn_view_get_target(const nvn_view *v);
int hos_nvn_texture_init(nvn_tex *dst, nvn_tex_builder *src, int preview, const hos_nvn_texture_host *host);
void hos_nvn_texture_finalize(nvn_tex *dst, const hos_nvn_texture_host *host);
/* Pass NULL for the normal NVN2 display layout. A non-null layout callback
   supplies the packed swizzle and layout before storage and publication. */
int hos_nvn_image_texture(nvn_tex *dst, const nvn_native_image *image, const hos_nvn_texture_host *host,
                          void (*layout)(nvn_tex *));
void hos_nvn_live_put(uint64_t gpu, const nvn_tex *texture);
void hos_nvn_live_del(uint64_t gpu, uint64_t serial);
int hos_nvn_live_at(uint64_t gpu, nvn_tex *out);
_Static_assert(NOP_SET_RT == 8 && NOP_COPY_B2T == 31 && NOP_COPY_STRIDE == 32 && NOP_COPY_T2B == 34 &&
               NOP_COPY_T2T == 36 && NOP_CLEAR_TEX == 38,
               "hos-nvn texture opcodes");
_Static_assert(sizeof(nvn_view) == 16 && sizeof(NVNcopyRegion) == 24 && sizeof(nvn_p_set_rt) == 240 &&
               offsetof(nvn_p_set_rt, depth) == 208 && sizeof(nvn_p_copy_stride) == 8, "hos-nvn targets");
_Static_assert(sizeof(nvn_p_copy_bt) == 64 && offsetof(nvn_p_copy_bt, r) == 36 && sizeof(nvn_p_copy_tt) == 104 &&
               offsetof(nvn_p_copy_tt, sr) == 52 && sizeof(nvn_p_clear_tex) == 72 &&
               offsetof(nvn_p_clear_tex, c) == 56, "hos-nvn texture transfers");

size_t hos_nvn_segment_capacity(size_t used, size_t need);
/* The recorder owns the slot. Zero capacity leaves it unchanged. Only discard goes back to the heap. */
typedef struct { size_t previous, capacity; uint8_t *discard; } nvn_segment_growth;
nvn_segment_growth hos_nvn_segment_grow(void *slot, size_t need, int pool_off, void *(*allocate)(size_t, const char *));
/* The recorder owns the slot. Pass NULL for cmd when the writer supplies the charge. */
uint8_t *hos_nvn_cmd_space(void *slot, size_t size, nvn_cmd *cmd, void (*grow)(void *, size_t));
void hos_nvn_queue_defaults(nvn_queue_builder *builder);
void hos_nvn_queue_device(nvn_queue_builder *builder, void *device);
void hos_nvn_queue_flags(nvn_queue_builder *builder, uint32_t flags);
void hos_nvn_queue_command_size(nvn_queue_builder *builder, uint64_t bytes);
void hos_nvn_queue_compute_size(nvn_queue_builder *builder, uint64_t bytes);
void hos_nvn_queue_control_size(nvn_queue_builder *builder, uint64_t bytes);
void hos_nvn_queue_threshold(nvn_queue_builder *builder, uint64_t bytes);
void hos_nvn_queue_memory(nvn_queue_builder *builder, uint64_t address, uint64_t bytes);
uint64_t hos_nvn_queue_memory_size(const nvn_queue_builder *builder);
void hos_nvn_queue_init(nvn_queue *queue);
void hos_nvn_queue_finalize(nvn_queue *queue);
uint64_t hos_nvn_queue_error(NVNqueueErrorInfo *info);
typedef struct { uint64_t submits, sequence; } nvn_submission;
nvn_submission hos_nvn_submit_start(uint64_t *dst, const void *src, size_t count,
                                    uint64_t *submits, volatile int64_t *tokens);
/* Translator returns NULL on failure. Only READY publishes the snapshot
   and advances the counters, including for a valid empty submission. */
enum hos_nvn_admission {
    HOS_NVN_SUBMIT_READY, HOS_NVN_SUBMIT_COUNT, HOS_NVN_SUBMIT_NULL, HOS_NVN_SUBMIT_RANGE
};
int hos_nvn_submit_batch(uint64_t dst[64], uint64_t address, int count,
                         uint64_t *submits, volatile int64_t *tokens,
                         void *(*guest)(uint64_t, uint64_t), nvn_submission *batch);
_Static_assert(sizeof(nvn_event_builder) == 16 && offsetof(nvn_event_builder, off) == 8 &&
               sizeof(nvn_event) == 16 && offsetof(nvn_event, gpu) == 8 &&
               NVN_EVENT_SIGNAL_MODE_ADD == 1, "hos-nvn events");
void hos_nvn_event_storage(nvn_event_builder *dst, const nvn_pool *pool, int64_t offset);
void hos_nvn_event_init(nvn_event *dst, uint64_t base, int64_t offset);
void hos_nvn_event_finalize(nvn_event *dst);
int hos_nvn_present_nowait(int env, int option);
int hos_nvn_present_poll(int (*query)(void));
void hos_nvn_present_mark(int watch);
int hos_nvn_present_take(void);
_Static_assert(sizeof(nvn_win_builder) == 64 && offsetof(nvn_win_builder, native) == 8 &&
               offsetof(nvn_win_builder, ntex) == 16 && offsetof(nvn_win_builder, interval) == 20 &&
               offsetof(nvn_win_builder, active) == 24 && offsetof(nvn_win_builder, tex) == 32, "hos-nvn window builder");
_Static_assert(sizeof(nvn_win) == 80 && offsetof(nvn_win, ntex) == 4 && offsetof(nvn_win, interval) == 8 &&
               offsetof(nvn_win, next) == 12 && offsetof(nvn_win, active) == 16 && offsetof(nvn_win, crop) == 20 &&
               offsetof(nvn_win, tex) == 40 && offsetof(nvn_win, presents) == 72, "hos-nvn window");
_Static_assert(sizeof(NVNrectangle) == 16 && offsetof(NVNrectangle, y) == 4 && offsetof(NVNrectangle, width) == 8 &&
               offsetof(NVNrectangle, height) == 12, "hos-nvn window crop");
void hos_nvn_window_defaults(nvn_win_builder *builder);
void hos_nvn_window_device(nvn_win_builder *builder, void *device);
void hos_nvn_window_native(nvn_win_builder *builder, uint64_t native);
void hos_nvn_window_builder_active(nvn_win_builder *builder, int active);
void hos_nvn_window_builder_interval(nvn_win_builder *builder, int interval);
void hos_nvn_window_textures(nvn_win_builder *builder, uint32_t n, const void *src);
int hos_nvn_window_init(nvn_win *dst, const nvn_win_builder *src);
uint64_t hos_nvn_window_get_native(const nvn_win_builder *builder);
int hos_nvn_window_get_builder_interval(const nvn_win_builder *builder);
int hos_nvn_window_get_interval(const nvn_win *win);
int hos_nvn_window_count(const nvn_win *win);
int hos_nvn_window_set_active(int *dst, int count, int active);
int hos_nvn_window_active(int active, int count);
void hos_nvn_window_interval(int *dst, int requested, void *ctx, int (*apply)(void *, int, int, int));
int hos_nvn_window_next(int *counter, int active);
void hos_nvn_window_crop(nvn_win *win, const int crop[4], void (*log)(const int *));
int hos_nvn_window_get_crop(const nvn_win *win, NVNrectangle *out);
typedef struct {
    int64_t (*now)(void);
    void (*flush)(void);
    int (*away)(void);
    void (*back)(void);
    /* A null slot means a bad physical index. The checked slot is borrowed
       only for this call. Store the generation on success or, for a null
       result, the rejected address (zero for a missing slot). */
    const nvn_tex *(*texture)(const nvn_win *, const uint64_t *, uint64_t *);
    void (*present)(const nvn_tex *, const int *);
    void (*trial)(const nvn_tex *, const int *, uint64_t);
    void (*completed)(const int64_t *);
} hos_nvn_present_host;
int hos_nvn_present(nvn_win *win, int index, int trace, const hos_nvn_present_host *host, uint64_t *rejected);
uint32_t hos_nvn_event_value(uint64_t gpu, int (*read)(uint64_t, void *, uint64_t));
void hos_nvn_event_signal(const nvn_event *event, uint32_t mode, uint32_t value,
                          int (*read)(uint64_t, void *, uint64_t), int (*write)(uint64_t, const void *, uint64_t),
                          void (*notify)(uint64_t, uint32_t));
_Static_assert(sizeof(nvn_sync) == 16 && offsetof(nvn_sync, fenced) == 4 && offsetof(nvn_sync, fence) == 8 &&
               NVN_SYNC_WAIT_RESULT_ALREADY_SIGNALED == 0 && NVN_SYNC_WAIT_RESULT_CONDITION_SATISFIED == 1 &&
               NVN_SYNC_WAIT_RESULT_TIMEOUT_EXPIRED == 2, "hos-nvn sync");
int hos_nvn_wait_sync_log(int32_t *serial);
int hos_nvn_queue_wait_warning(uint32_t fenced);
void hos_nvn_sync_init(nvn_sync *sync, int native);
void hos_nvn_sync_finalize(nvn_sync *sync);
void hos_nvn_sync_acquired(nvn_sync *sync);
void hos_nvn_sync_fence(nvn_sync *sync, uint64_t queue, uint64_t (*held)(void), uint64_t (*latest)(void),
                        uint64_t (*queue_fence)(uint64_t));
/* The timed path may release a virtual core, but never enters guest code. */
typedef struct {
    uint64_t (*latest)(void);
    void (*flush)(void);
    int (*wait)(uint64_t, uint64_t);
    int (*tail)(uint64_t, uint64_t);
    void (*finish)(void);
    int (*away)(void);
    void (*back)(void);
    int64_t (*now)(void);
    void (*note)(int, int64_t);
} hos_nvn_wait_host;
int hos_nvn_sync_poll(const nvn_sync *sync, const hos_nvn_wait_host *host);
int hos_nvn_sync_timed(const nvn_sync *sync, uint64_t timeout, int block, const hos_nvn_wait_host *host);
int hos_nvn_limiter(const nvn_sync *sync, uint64_t *timeout, const hos_nvn_wait_host *host);
void hos_nvn_queue_finish(const hos_nvn_wait_host *host);
unsigned hos_nvn_pool_class(size_t size);
/* take transfers a cached block to the host, or returns NULL. put takes ownership only on success. */
void *hos_nvn_pool_take(size_t size, unsigned *cls);
int hos_nvn_pool_put(void *block, unsigned cls);
/* Handle tables stay allocated after growth. Only the copy_lock owner mutates them. */
void hos_nvn_handles_rehash(const uint64_t *old, size_t old_cap, uint64_t *slots);
int hos_nvn_handles_add(uint64_t *slots, size_t cap, uint64_t handle);
int hos_nvn_handles_has(const uint64_t *slots, size_t cap, uint64_t handle);
/* Retry a miss under the shared lock. Neither failed probe dereferences the handle. */
int hos_nvn_check_handle(const uint64_t *slots, size_t cap, uint64_t handle, int (*retry)(uint64_t));
int hos_nvn_handles_remove(uint64_t *slots, size_t cap, uint64_t handle);
uint64_t hos_nvn_mark_position(uint64_t mark, const volatile uint64_t *generation, const volatile uint64_t *flushes);
enum hos_nvn_claim_result {
    HOS_NVN_CORRUPT = -1, HOS_NVN_PROGRESS, HOS_NVN_ORIGINAL, HOS_NVN_REPEATED, HOS_NVN_OTHER_SUBMIT, HOS_NVN_BEHIND
};
int hos_nvn_claim(void *prefix, uint64_t token, uint64_t done, const volatile uint64_t *generation,
                  const volatile uint64_t *flushes, void *(*guest)(uint64_t, uint64_t), nvn_op_hdr *bad, uint64_t *queued);
/* At most 64 handles. Publish each claim once and return the mask of owned copies. */
uint64_t hos_nvn_publish_marks(const uint64_t *own, const int *made, size_t count, uint64_t token, uint64_t to);
/* Under held_lock. Return zero on a full queue without claiming any mark.
   Flush and retry under that lock. Success publishes the count last. */
int hos_nvn_hold(void *batches, volatile int32_t *pending, uint64_t generation, const uint64_t *handles,
                 const uint64_t *own, const int *made, size_t count, uint64_t token);
/* held_lock excludes changes to the batches until the last callback returns. */
void hos_nvn_flush(const void *batches, volatile int32_t *count, volatile uint64_t *generation, volatile uint64_t *flushes,
                   void (*push)(const uint64_t *, int), uint64_t (*pushed)(void),
                   void (*retire)(const uint64_t *, uint64_t, int, uint64_t));
/* Under copy_lock. Keep serials in swap-removal order for the post-unlock
   countdown. The host drains the eligible suffix from the end. */
typedef struct {
    uint64_t *serials;
    size_t len, capacity;
    uint64_t bytes;
    void *(*grow)(void *, size_t, const char *);
} nvn_retirement;
_Static_assert(sizeof(nvn_retirement) == 40 && offsetof(nvn_retirement, grow) == 32, "hos-nvn retirement");
size_t hos_nvn_retire(void *dead, size_t n, uint64_t done, int own_only, const volatile uint64_t *generation,
                      const volatile uint64_t *flushes, uint64_t *first, uint64_t *first_owned, nvn_retirement *out);
/* Nonempty list under copy_lock. settle unlocks then consumes its private span.
   The caller frees the returned allocation, if any. */
uint64_t *hos_nvn_drain_retired(uint64_t **serials, size_t *len, size_t *capacity,
                                void (*settle)(const uint64_t *, size_t));
/* Pass only the eligible suffix from hos_nvn_retire. If the result is k,
   free the last k pointers in reverse order. The pool owns all others. */
size_t hos_nvn_recycle_copies(void *eligible, size_t count);
/* The host owns the prog_ref allocation and holds prog_lock across each batch, including any growth. */
size_t hos_nvn_prog_find(const void *table, size_t cap, uint64_t serial);
/* Atomically read the transfer counter and history. live releases its native locks before returning. */
int hos_nvn_program_bound(uint64_t serial, const int64_t *moves, const uint64_t history[65536],
                          int (*live)(uint64_t serial));
void hos_nvn_prog_rehash(const void *old, size_t old_cap, void *table);
size_t hos_nvn_prog_adjust(void *table, size_t cap, size_t *used, const uint64_t *serials, size_t n, int32_t delta);
int hos_nvn_prog_listed(const uint64_t *serials, uint32_t count, uint64_t serial);
/* Shared cmd_lock pins the chunks. listed rechecks a candidate under its native list lock. */
int hos_nvn_cmd_pending(const void *chunks, size_t stride, uint32_t next, uint64_t serial,
                        int (*listed)(void *slot, uint64_t serial));
/* Only the writer clears the filter, while the list still has a nonzero count. */
void hos_nvn_prog_clear(const void *slot);
/* Single recording writer. Publish a new list only on growth. Zero leaves the old list intact. */
int hos_nvn_prog_record(void *slot, uint64_t serial, uint64_t *seen,
                        void *(*allocate)(void *, size_t, const char *), void (*publish)(void *, uint64_t *, uint32_t));
void hos_nvn_program_init(nvn_prog *program);
/* Probe the reported bytes before interpreting the result. A builder
   initializes the program before either field is read. */
typedef struct { uint64_t address; uint32_t bytes, count; } hos_nvn_stage_span;
_Static_assert(sizeof(hos_nvn_stage_span) == 16, "hos-nvn program stage span");
enum hos_nvn_stage_action {
    HOS_NVN_STAGE_APPLY, HOS_NVN_STAGE_INITIALIZED, HOS_NVN_STAGE_INVALID_COUNT, HOS_NVN_STAGE_MISSING
};
int hos_nvn_program_request(nvn_prog *program, const nvn_prog_builder *builder,
                            int count, uint64_t address, unsigned stride, hos_nvn_stage_span *span);
void hos_nvn_program_finalize(nvn_prog *program);
void hos_nvn_program_stages(nvn_prog *program, const uint8_t *src, unsigned count, unsigned stride,
                            void (*dump)(uint64_t, uint64_t), void (*reserved)(int, uint64_t));
void hos_nvn_builder_init(nvn_prog_builder *builder);
void hos_nvn_builder_device(nvn_prog_builder *builder, void *device);
void hos_nvn_builder_shaders(nvn_prog_builder *builder, int count, uint64_t data);
/* The host owns permanent chunks and native locks. No recovery on release. */
typedef struct { void *chunks; size_t stride; } nvn_cmd_slots;
void *hos_nvn_cmd_lookup(const nvn_cmd_slots *slots, nvn_cmd *cmd, uint64_t owner, void *(*recover)(nvn_cmd *));
/* Under exclusive cmd_lock. NULL leaves the index and table untouched. */
void *hos_nvn_cmd_claim(const nvn_cmd_slots *slots, uint32_t *next, uint32_t *available, uint64_t owner,
                        void *(*allocate)(size_t, size_t, const char *), uint32_t *index);
/* Free only the two returned pointers. The slot is then ready for recycle under cmd_lock. */
typedef struct { uint64_t *programs; uint8_t *discard; size_t capacity; } nvn_cmd_retired;
nvn_cmd_retired hos_nvn_cmd_retire(void *slot, int pool_off, void (*unpublish)(void *));
void hos_nvn_cmd_recycle(void *slot, uint32_t index, uint32_t *available);
void hos_nvn_cmd_initialize(nvn_cmd *cmd);
void hos_nvn_cmd_finalize(nvn_cmd *cmd);
void hos_nvn_cmd_callback(nvn_cmd *cmd, uint64_t value, int data);
uint64_t hos_nvn_cmd_get_callback(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_get_data(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_is_recording(const nvn_cmd *cmd);
void hos_nvn_cmd_memory(nvn_cmd *cmd, uint64_t size);
void hos_nvn_cmd_control(nvn_cmd *cmd, uint64_t address, uint64_t size);
uint64_t hos_nvn_cmd_control_size(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_control_used(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_control_free(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_memory_size(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_memory_used(const nvn_cmd *cmd);
uint64_t hos_nvn_cmd_memory_free(const nvn_cmd *cmd);
/* Begin abandons a pending list. End leaves it visible until the copy takes its counts. */
void hos_nvn_cmd_begin(void *slot, nvn_cmd *cmd, void (*grow)(void *, size_t), void (*unpublish)(void *));
void hos_nvn_cmd_end(void *slot, nvn_cmd *cmd, void (*grow)(void *, size_t));
unsigned hos_nvn_watch_calls(const uint64_t *handles, unsigned count, uint64_t handle);
void hos_nvn_flatten(uint8_t *dst, const uint8_t *src, size_t n, const uint64_t *progs, uint32_t count, unsigned cls);
uint8_t *hos_nvn_copy_recording(const uint8_t *src, size_t n, const uint64_t *progs, size_t count,
                                int pool_off, void *(*allocate)(size_t, const char *));
/* Finish before copy_lock. A failed copy leaves the list published. A failed
   node leaves the caller owning the copy. A NULL guest range leaves both
   private, with node->marked == HOS_NVN_MARK_RANGE. Never publish that node. */
enum { HOS_NVN_MARK_RANGE = -1 };
typedef struct {
    void (*grow)(void *, size_t);
    void *(*allocate)(size_t, const char *);
    void (*adjust)(const uint64_t *, size_t, int32_t);
    void (*unpublish)(void *);
    void *(*guest)(uint64_t, uint64_t);
} nvn_end_host;
typedef struct { uint8_t *copy; struct rec_node *node; } nvn_finished;
_Static_assert(sizeof(nvn_end_host) == 40 && offsetof(nvn_end_host, guest) == 32 && sizeof(nvn_finished) == 16,
               "hos-nvn recording completion");
nvn_finished hos_nvn_end_recording(void *slot, nvn_cmd *cmd, int pool_off, const nvn_end_host *host,
                                    volatile int64_t *copy_bytes);
/* Under resolve_lock. Negative for a corrupt stream. The caller owns any non-null copy. */
int hos_nvn_submit_copy(const void *prefix, int pool_off, void *(*allocate)(size_t, const char *),
                        void (*adjust)(const uint64_t *, size_t, int32_t), volatile int64_t *copy_bytes,
                        void *(*guest)(uint64_t, uint64_t), nvn_op_hdr *bad, uint8_t **copy);
struct rec_node *hos_nvn_record_node(nvn_cmd *cmd, uint8_t *copy, void *(*allocate)(size_t, const char *));
/* Under exclusive copy_lock. Link the node, then publish the handle. Returns one for a new handle. */
int hos_nvn_publish_recording(struct rec_node **buckets, unsigned shift, struct rec_node *node,
                              uint64_t *slots, size_t cap);
/* Sweep under the publication lock. Defer reporting until after unlock. */
typedef struct { uint64_t number; int32_t inserted; uint16_t sweep, report; } nvn_publication;
_Static_assert(sizeof(nvn_publication) == 16 && offsetof(nvn_publication, sweep) == 12, "hos-nvn publication");
nvn_publication hos_nvn_publish_command(struct rec_node **buckets, unsigned shift, struct rec_node *node,
                                        uint64_t *slots, size_t cap, uint64_t previous);
/* Under exclusive copy_lock. Append in traversal order. Growth can replace
   entries, so publish the returned pointer and capacity before unlocking.
   SIZE_MAX len is fatal. Only standalone nodes return for free(). */
typedef struct {
    void *entries;
    size_t len, capacity;
    uint64_t after;
    void *(*grow)(void *, size_t, const char *);
    size_t originals;
    uint64_t first, first_owned;
} nvn_releases;
_Static_assert(sizeof(nvn_releases) == 64 && offsetof(nvn_releases, grow) == 32 &&
               offsetof(nvn_releases, originals) == 40 && offsetof(nvn_releases, first_owned) == 56,
               "hos-nvn release list");
void hos_nvn_add_copies(nvn_releases *out, const uint64_t *handles, uint64_t copies);
struct rec_node *hos_nvn_release_range(struct rec_node **buckets, unsigned shift, uint64_t lo, uint64_t hi,
                                       uint64_t *slots, size_t cap, size_t *live, nvn_releases *out);
struct rec_node *hos_nvn_sweep(struct rec_node **buckets, unsigned from, const uint8_t *base, uint64_t end,
                               uint64_t *slots, size_t cap, size_t *live, nvn_releases *out);
/* Pushes with zero bytes are skipped. Uniform updates accept zero, -1 means
   oversized and -2 means missing storage. Only submit accepted plans. */
typedef struct { uint64_t target; int32_t bytes; uint32_t op; } hos_nvn_payload;
_Static_assert(sizeof(hos_nvn_payload) == 16 && offsetof(hos_nvn_payload, bytes) == 8, "hos-nvn payload");
hos_nvn_payload hos_nvn_push_payload(const uint64_t x[4]);
hos_nvn_payload hos_nvn_update_payload(const uint64_t x[6]);
int hos_nvn_record_payload(void *slot, nvn_cmd *cmd, const hos_nvn_payload *payload, uint64_t address,
                           void *(*guest)(uint64_t, uint64_t), void (*grow)(void *, size_t));
void hos_nvn_push_const(uint8_t *dst, const void *src, uint32_t n, uint32_t offset);
void hos_nvn_update_ub(uint8_t *dst, const void *src, uint32_t n, uint64_t address);
nvn_p_update_ub hos_nvn_replay_update(const uint8_t *payload, uint32_t bytes);
void hos_nvn_emit_program(uint8_t *dst, nvn_cmd *cmd, const void *program, int stages, int snapshot);
/* The serial belongs to this copy, even if charging changed the guest program. */
uint64_t hos_nvn_emit_program_snapshot(uint8_t *dst, nvn_cmd *cmd, const void *program, int stages);
/* Live program validation precedes slot adoption. Snapshots reserve first,
   then validate. Only on success does the returned serial belong to the caller. */
void hos_nvn_record_live_program(void *slot, nvn_cmd *cmd, const void *live, int stages, void (*grow)(void *, size_t));
int hos_nvn_record_program_snapshot(void *slot, nvn_cmd *cmd, const uint64_t x[3], void *(*guest)(uint64_t, uint64_t),
                                    void (*grow)(void *, size_t), uint64_t *serial);
void hos_nvn_emit_vertices(uint8_t *dst, nvn_cmd *cmd, const void *src, uint32_t op, int first, int n);
void hos_nvn_bind_ranges(uint8_t *dst, nvn_cmd *cmd, const void *src, const uint64_t x[3], uint32_t op, unsigned n,
                         const NVNbufferRange *first_if_overlapping);
void hos_nvn_emit_array(uint8_t *dst, nvn_cmd *cmd, const void *src, uint32_t op, int stage, int first, int n,
                        uint64_t guest, int ssbo_or_separate);
/* Validate before guest reads. Record into an owned slot only after mapping the full span.
   Immediate ranges have no slot limit. If capture reports overlap, pass its first range
   to record_ranges after cmd_host has had the opportunity to adopt a slot. */
int hos_nvn_array_count(uint32_t op, int first, int n);
void hos_nvn_record_vertex_buffer(void *slot, nvn_cmd *cmd, const uint64_t x[4], void (*grow)(void *, size_t));
void hos_nvn_record_buffer(void *slot, nvn_cmd *cmd, const uint64_t x[5], uint32_t op, void (*grow)(void *, size_t));
void hos_nvn_record_handle(void *slot, nvn_cmd *cmd, const uint64_t x[4], uint32_t op, int separate,
                           void (*grow)(void *, size_t));
void hos_nvn_record_vertices(void *slot, nvn_cmd *cmd, const void *src, uint32_t op, int first, int n,
                             void (*grow)(void *, size_t));
void hos_nvn_record_array(void *slot, nvn_cmd *cmd, const void *src, uint32_t op, int stage, int first, int n,
                          uint64_t guest, int ssbo_or_separate, void (*grow)(void *, size_t));
int hos_nvn_capture_ranges(const nvn_cmd *cmd, const void *src, unsigned n, NVNbufferRange *first);
void hos_nvn_record_ranges(void *slot, nvn_cmd *cmd, const void *src, const uint64_t x[3], uint32_t op, unsigned n,
                           const NVNbufferRange *first_if_overlapping, void (*grow)(void *, size_t));
/* Draw writers take the first eight initialized registers and an aligned, disjoint reservation. */
void hos_nvn_draw(uint8_t *dst, const uint64_t x[8], int instanced);
/* Record from an owned slot in one call. The host checks skipped instances
   before touching the command and runs the indexed draw watch first. */
void hos_nvn_record_draw(void *slot, nvn_cmd *cmd, const uint64_t x[8], int instanced, void (*grow)(void *, size_t));
void hos_nvn_record_indexed(void *slot, nvn_cmd *cmd, const uint64_t x[8], unsigned argc, void (*grow)(void *, size_t));
void hos_nvn_record_dispatch(void *slot, nvn_cmd *cmd, const uint64_t x[8], int indirect, void (*grow)(void *, size_t));
void hos_nvn_record_indirect(void *slot, nvn_cmd *cmd, const uint64_t x[8], int indexed, int multi,
                             void (*grow)(void *, size_t));
void hos_nvn_record_mesh(void *slot, nvn_cmd *cmd, const uint64_t x[8], int kind, void (*grow)(void *, size_t));
/* These writers account for a fresh cmd_space reservation and the driver's command size. */
void hos_nvn_draw_indexed(uint8_t *dst, nvn_cmd *cmd, const uint64_t x[8], unsigned argc);
void hos_nvn_bind_buffer(uint8_t *dst, nvn_cmd *cmd, const uint64_t x[5], uint32_t op);
void hos_nvn_bind_vertex_buffer(uint8_t *dst, nvn_cmd *cmd, const uint64_t x[4]);
void hos_nvn_bind_combined(uint8_t *dst, nvn_cmd *cmd, const uint64_t x[4]);
void hos_nvn_bind_separate(uint8_t *dst, nvn_cmd *cmd, const uint64_t x[4], uint32_t op);
void hos_nvn_draw_indirect(uint8_t *dst, const uint64_t x[8], int indexed, int multi);
void hos_nvn_draw_mesh(uint8_t *dst, const uint64_t x[8], int kind);
void hos_nvn_dispatch(uint8_t *dst, const uint64_t x[8]);
void hos_nvn_dispatch_indirect(uint8_t *dst, uint64_t addr);
void hos_nvn_clear_color(uint8_t *dst, const void *rgba, int index, int mask);
void hos_nvn_clear_ds(uint8_t *dst, const uint64_t x[8], uint32_t depth);
/* Color bytes can alias the command. Validate the span before acquiring
   the slot and leave the actual read to the recording writer. */
void hos_nvn_record_color(void *slot, nvn_cmd *cmd, uint32_t op, const void *color, const uint64_t x[8],
                          void (*grow)(void *, size_t));
void hos_nvn_record_vector(void *slot, nvn_cmd *cmd, uint32_t op, const uint64_t x[8], const uint64_t v[3][2],
                           void (*grow)(void *, size_t));
void hos_nvn_record_rectangle(void *slot, nvn_cmd *cmd, uint32_t op, const uint64_t x[5], void (*grow)(void *, size_t));
/* Negative read rejects a viewport range. Non-emitting scissor arrays can
   still require a full read for the diagnostic before looking up a slot. */
typedef struct { int32_t read, emit; } hos_nvn_raster;
_Static_assert(sizeof(hos_nvn_raster) == 8, "hos-nvn raster array");
hos_nvn_raster hos_nvn_raster_array(uint32_t op, int first, int count);
void hos_nvn_record_raster(void *slot, nvn_cmd *cmd, const void *src, uint32_t op, int first, int count,
                           void (*grow)(void *, size_t));
void hos_nvn_viewport(uint8_t *dst, const uint64_t x[5]);
void hos_nvn_scissor(uint8_t *dst, const uint64_t x[5]);
void hos_nvn_viewports(uint8_t *dst, const void *src, int first, int count);
void hos_nvn_state4(uint8_t *dst, uint32_t op, const void *src);
int hos_nvn_line_warning(float width);
int hos_nvn_bounds_warning(float low, float high);
int hos_nvn_stride_warning(uint64_t stride);
int hos_nvn_scissor_warning(const uint8_t *src, int count);
void hos_nvn_depth_range(uint8_t *dst, const void *src);
void hos_nvn_bind_state(uint8_t *dst, const void *src, int kind, size_t len);
/* The validated packed state can overlap cmd. Copy only after charging it. */
void hos_nvn_record_bind_state(void *slot, nvn_cmd *cmd, const void *src, int kind, size_t len,
                               void (*grow)(void *, size_t));
void hos_nvn_record_flags(void *slot, nvn_cmd *cmd, uint32_t op, const uint64_t x[8], void (*grow)(void *, size_t));
void hos_nvn_record_stencil(void *slot, nvn_cmd *cmd, const uint64_t x[8], int which, void (*grow)(void *, size_t));
void hos_nvn_replay_inputs(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
void hos_nvn_replay_raster(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
nvn_program_update hos_nvn_replay_program(nvn_prog *dst, uint64_t *generation, uint32_t was_bound,
                                          const uint8_t *payload, uint32_t bytes);
int32_t hos_nvn_replay_buffers(void *dst, uint64_t *generation, uint64_t *storage_gen, uint32_t op,
                               const uint8_t *payload, uint32_t bytes);
int32_t hos_nvn_replay_handles(void *dst, uint64_t *generation, uint64_t *stages, uint32_t op,
                               const uint8_t *payload, uint32_t bytes);
uint32_t hos_nvn_replay_push(uint8_t *dst, uint32_t *used, const uint8_t *payload, uint32_t bytes);
void hos_nvn_flags(uint8_t *dst, uint32_t op, const uint64_t x[8]);
void hos_nvn_stencil(uint8_t *dst, const uint64_t x[8], int which);
void hos_nvn_polygon_offset(uint8_t *dst, const uint64_t v[3][2]);
void hos_nvn_set_pool(uint8_t *dst, uint32_t op, const void *pool);
void hos_nvn_event(uint8_t *dst, uint32_t op, uint64_t gpu, uint32_t mode, uint32_t value);
_Static_assert(NOP_SIGNAL_EVENT == 4 && NOP_WAIT_EVENT == 48, "hos-nvn event opcodes");
void hos_nvn_record_event(void *slot, nvn_cmd *cmd, uint32_t op, const void *event,
                          const uint64_t x[6], void (*grow)(void *, size_t));
uint32_t hos_nvn_replay_signal(const nvn_p_signal *cmd, uint32_t *queued, uint32_t first,
                               int (*read)(uint64_t, void *, uint64_t));
int hos_nvn_capture_submit(const uint64_t *handles, int n, void *list, nvn_append_reports append);
int hos_nvn_capture_signal(uint64_t gpu, uint32_t value);
int hos_nvn_capture_pending(void);
size_t hos_nvn_report_first(const uint64_t *words, size_t count, uint64_t cb, uint64_t offset);
void hos_nvn_query_copy(uint64_t *pairs, const volatile uint64_t *ring, uint64_t first, size_t count);
void hos_nvn_query_clear(volatile uint64_t *pairs, size_t count);
_Static_assert(sizeof(nvn_report_slot) == 16 && offsetof(nvn_report_slot, seq) == 8, "report slot");
uint64_t hos_nvn_report_next(nvn_report_slot *slots, uint64_t *seq, uint64_t addr);
int hos_nvn_query_begin(void *state, uint64_t bounds[2], uint64_t next, uint64_t oldest_open, uint64_t (*oldest_queued)(void));
void hos_nvn_query_reset(void *state, int begin);
int hos_nvn_query_take(void *state, int color, int (*count_color)(void));
size_t hos_nvn_plan_counters(void *state, uint64_t *samples, const uint8_t *p, size_t limit);
nvn_reset_counter_fn hos_nvn_reset_counter;
nvn_wait_fn hos_nvn_replay_wait;
nvn_clear_buffer_fn hos_nvn_replay_clear_buffer;
nvn_copy_cpu_fn hos_nvn_replay_copy_cpu;
nvn_fill_cpu_fn hos_nvn_replay_fill_cpu;
_Static_assert(sizeof(nvn_copy_dims) == 40 && offsetof(nvn_copy_dims, bpb) == 32 &&
               sizeof(nvn_copy_layout) == 16 && offsetof(nvn_copy_layout, row_length) == 8, "hos-nvn copy layout");
nvn_copy_layout_fn hos_nvn_replay_copy_layout;
_Static_assert(sizeof(nvn_copy_image) == 32 && sizeof(nvn_copy_box) == 40 &&
               offsetof(nvn_copy_box, x) == 12 && offsetof(nvn_copy_box, down) == 36, "hos-nvn copy region");
nvn_copy_region_fn hos_nvn_replay_copy_region;
_Static_assert(sizeof(nvn_clear_area) == 48 && offsetof(nvn_clear_area, view) == 32, "hos-nvn texture clear");
nvn_clear_area_fn hos_nvn_replay_clear_area;
_Static_assert(sizeof(nvn_copy_side) == 24 && offsetof(nvn_copy_side, down) == 20 && sizeof(nvn_blit_caps) == 4 &&
               NVN_COPY_FLAGS_LINEAR_FILTER_BIT == 1, "hos-nvn texture copy policy");
nvn_copy_action_fn hos_nvn_replay_copy_action;
_Static_assert(sizeof(nvn_bc_plan) == 4 && offsetof(nvn_bc_plan, action) == 2, "hos-nvn BC copy");
nvn_bc_copy_fn hos_nvn_replay_bc_copy;
nvn_texels_fn hos_nvn_replay_texels;
nvn_vk_format_fn hos_nvn_replay_format;
nvn_swizzle_fn hos_nvn_replay_swizzle;
nvn_view_range_fn hos_nvn_replay_view_range;
nvn_texture_key_fn hos_nvn_replay_texture_key;
nvn_view_format_fn hos_nvn_replay_view_format;
nvn_buffer_view_fn hos_nvn_replay_buffer_view;
nvn_sampler_fn hos_nvn_replay_sampler;
nvn_handle_bank_fn hos_nvn_replay_handle_bank;
nvn_constant_bank_fn hos_nvn_replay_constant_bank;
nvn_pointer_table_fn hos_nvn_replay_pointer_table;
nvn_control_layout_fn hos_nvn_replay_control_layout;
nvn_bank_word_fn hos_nvn_replay_bank_word;
nvn_sampler_store_fn hos_nvn_replay_sampler_store;
nvn_texture_store_fn hos_nvn_replay_texture_store;
nvn_registry *hos_nvn_registry_create(void);
void hos_nvn_registry_destroy(nvn_registry *);
nvn_texture_slot *hos_nvn_registry_texture(nvn_registry *, int, const uint64_t *);
nvn_sampler_slot *hos_nvn_registry_sampler(nvn_registry *, int, int);
int hos_nvn_registry_release(nvn_registry *, uint64_t, void (*)(int));
nvn_lifecycle *hos_nvn_lifecycle_create(void);
void hos_nvn_lifecycle_destroy(nvn_lifecycle *);
void hos_nvn_lifecycle_select(nvn_lifecycle *, uint64_t *, uint64_t *, uint64_t [8], uint64_t [8], uint64_t [8]);
void hos_nvn_lifecycle_release(nvn_lifecycle *, uint64_t);
int hos_nvn_lifecycle_contains(const nvn_lifecycle *, uint64_t);
nvn_ub_append_fn hos_nvn_lifecycle_ub_append;
nvn_ub_trim_fn hos_nvn_lifecycle_ub_trim;
nvn_ub_entry_fn hos_nvn_lifecycle_ub_entry;
nvn_ub_search_fn hos_nvn_lifecycle_ub_search;
nvn_ub_apply_fn hos_nvn_lifecycle_ub_apply;
nvn_fence_create_fn hos_nvn_fence_create;
nvn_fence_destroy_fn hos_nvn_fence_destroy;
nvn_fence_submit_fn hos_nvn_fence_submit;
nvn_fence_lookup_fn hos_nvn_fence_lookup;
nvn_signals_create_fn hos_nvn_signals_create;
nvn_signals_destroy_fn hos_nvn_signals_destroy;
nvn_signals_enqueue_fn hos_nvn_signals_enqueue;
nvn_signals_pending_fn hos_nvn_signals_pending;
nvn_signals_ack_fn hos_nvn_signals_ack;
nvn_signals_uncaptured_fn hos_nvn_signals_uncaptured;
nvn_events_create_fn hos_nvn_events_create;
nvn_events_destroy_fn hos_nvn_events_destroy;
nvn_events_apply_fn hos_nvn_events_apply;
nvn_events_status_fn hos_nvn_events_status;
nvn_events_signal_fn hos_nvn_events_signal;
nvn_texture_answer_fn hos_nvn_replay_texture_answer;
extern const nvn_dispatch_masks hos_nvn_dispatch_v1;
extern const nvn_memo_maps hos_nvn_memo_maps;
extern const nvn_view_defaults hos_nvn_replay_view_defaults;
nvn_counter_report_fn hos_nvn_counter_report;
nvn_wait_command_fn hos_nvn_wait_command;
extern const nvn_answer_maps hos_nvn_answer_maps;
nvn_desc_plan_fn hos_nvn_desc_plan;
nvn_desc_stages_fn hos_nvn_desc_stages;
nvn_image_shape_fn hos_nvn_image_shape;
nvn_image_storage_fn hos_nvn_image_storage;
nvn_report_walk_fn hos_nvn_report_walk;
nvn_mesh_registers_fn hos_nvn_mesh_registers;
nvn_portable_answers_fn hos_nvn_portable_answers;
nvn_handle_table_fn hos_nvn_replay_handle_table;
nvn_bank_range_fn hos_nvn_replay_bank_range;
nvn_pick_key_fn hos_nvn_replay_pick_key;
_Static_assert(sizeof(nvn_pick_inputs) == 256 && offsetof(nvn_pick_inputs, vattr) == 112 &&
               offsetof(nvn_pick_inputs, ct) == 176 && offsetof(nvn_pick_inputs, tex_gen) == 184 &&
               offsetof(nvn_pick_inputs, amask) == 248 && offsetof(nvn_pick_inputs, nvattr) == 252, "recent NVN pick");
nvn_match_pick_fn hos_nvn_replay_match_pick;
nvn_stage_end_fn hos_nvn_replay_stage_end;
nvn_code_key_fn hos_nvn_replay_code_key;
nvn_stage_info_fn hos_nvn_replay_stage_info;
nvn_handle_pair_fn hos_nvn_replay_handle_pair;
nvn_inline_range_fn hos_nvn_replay_inline_range;
nvn_user_words_fn hos_nvn_replay_user_words;
nvn_ub_gap_fn hos_nvn_replay_ub_gap;
nvn_ub_word_fn hos_nvn_replay_ub_word;
nvn_ub_slot_fn hos_nvn_replay_ub_slot;
nvn_game_barrier_fn hos_nvn_replay_game_barrier;
nvn_mesh_scan_fn hos_nvn_replay_mesh_scan;
nvn_mesh_copies_fn hos_nvn_replay_mesh_copies;
nvn_mesh_direct_fn hos_nvn_replay_mesh_direct;
nvn_fragment_mask_fn hos_nvn_replay_fragment_mask;
nvn_vertex_formats_fn hos_nvn_replay_vertex_formats;
nvn_quad_indices_fn hos_nvn_replay_quad_indices;
nvn_u8_extent_fn hos_nvn_replay_u8_extent;
nvn_u8_widen_fn hos_nvn_replay_u8_widen;
extern const nvn_draw_maps hos_nvn_replay_draw_maps_v2;
extern const int8_t hos_nvn_replay_topology[16];
nvn_buffer_run_fn hos_nvn_replay_buffer_run;
nvn_handle_run_fn hos_nvn_replay_handle_run;
nvn_descriptor_run_fn hos_nvn_replay_descriptor_run;
nvn_dynamic_fn hos_nvn_replay_dynamic;
nvn_raster_values_fn hos_nvn_replay_raster_values;
nvn_clear_rect_fn hos_nvn_replay_clear_rect;
nvn_state_run_fn hos_nvn_replay_state_run;
nvn_report_visible_fn hos_nvn_report_visible;
_Static_assert(sizeof(nvn_query_report) == 64 && offsetof(nvn_query_report, seq) == 56, "query report");
_Static_assert(sizeof(nvn_query_stats) == 80 && offsetof(nvn_query_stats, fell_back) == 72, "query stats");
_Static_assert(sizeof(nvn_query_result) == 16 && offsetof(nvn_query_result, latest) == 8, "query result");
nvn_query_publish_fn hos_nvn_query_publish;
size_t hos_nvn_query_span(const nvn_query_report *reports, size_t count, size_t known);
void hos_nvn_replay_draw(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
uint64_t hos_nvn_replay_dispatch(uint32_t groups[3], uint32_t op, const uint8_t *payload, uint32_t bytes);
int hos_nvn_replay_clear(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
_Static_assert(sizeof(nvn_counter_clock) == 32 && offsetof(nvn_counter_clock, global) == 24, "counter clock");
nvn_counter_fn hos_nvn_replay_counter;
void hos_nvn_transfer(uint8_t *dst, uint32_t op, const uint64_t x[8]);
void hos_nvn_record_transfer(void *slot, nvn_cmd *cmd, uint32_t op, const uint64_t x[8], void (*grow)(void *, size_t));
void hos_nvn_condition(uint8_t *dst, const uint64_t x[8], int timeline, int (*read_word)(uint64_t, void *, uint64_t));
void hos_nvn_counter(uint8_t *dst, uint32_t op, const uint64_t x[8], int timeline,
                     int (*write_word)(uint64_t, const void *, uint64_t));
size_t hos_nvn_inline(uint8_t *dst, const uint8_t *src, size_t len);
/* Borrowed for one verified copy. History and moves are shared atomically. */
typedef struct {
    uint64_t *history;
    int64_t *moves;
    void *(*allocate)(void *, size_t, const char *);
    void (*publish)(void *, uint64_t *, uint32_t);
    void (*grow)(void *, size_t);
} hos_nvn_inline_host;
_Static_assert(sizeof(hos_nvn_inline_host) == 40 && offsetof(hos_nvn_inline_host, grow) == 32, "hos-nvn inline host");
/* Negative for an impossible size, zero on list overflow, one on success. */
int hos_nvn_inline_copy(nvn_cmd *cmd, void *slot, const void *prefix, const hos_nvn_inline_host *host);
/* Reserve len bytes of complete records excluding BEGIN and END.
   Both calls advance the cursor and charge the command only on success. */
void hos_nvn_inline_recording(nvn_cmd *cmd, void *slot, const uint8_t *src, size_t len, void (*grow)(void *, size_t));
/* The same source followed by an 8-byte END and count > 0 serials. Zero on list overflow. */
int hos_nvn_inline_programs(nvn_cmd *cmd, void *slot, const uint8_t *src, size_t len, uint32_t count,
                           uint64_t seen[65536], int64_t *moves, void *(*allocate)(void *, size_t, const char *),
                           void (*publish)(void *, uint64_t *, uint32_t), void (*grow)(void *, size_t));
int hos_nvn_resolve_deferred(uint8_t *p, size_t len, int write, void *(*guest)(uint64_t, uint64_t), nvn_op_hdr *bad);
/* The returned copy is immutable and lives until process exit. count is also read atomically by the recording log. */
const nvn_tex *hos_nvn_pin_texture(const nvn_tex *source, size_t *count);

/* A null view is distinct from a present, all-zero view. Only texture pointers survive the call. */
typedef struct { nvn_attachment attachment; const void *region; } nvn_record_image;
/* The slot owns dst, consumed immediately by the optional copy diagnostic.
   If bad.size is nonzero with address zero, a required span was null. */
typedef struct { uint8_t *dst; hos_nvn_range bad; } hos_nvn_recorded_image;
_Static_assert(sizeof(hos_nvn_recorded_image) == 24, "hos-nvn recorded image");
hos_nvn_recorded_image hos_nvn_record_image(void *slot, nvn_cmd *cmd, uint32_t op, const uint64_t x[8],
                                            int is_uint, size_t *pins, void *(*guest)(uint64_t, uint64_t),
                                            void (*grow)(void *, size_t));
/* Validate both optional arrays before the watch. A negative span rejects
   the count. The range callback returns NULL on failure. A nonzero result
   address names the failed range, or an uninitialized texture for size zero. */
int hos_nvn_target_span(int count);
hos_nvn_range hos_nvn_record_targets(void *slot, nvn_cmd *cmd, int count, const void *colors, const void *views,
                                     const uint64_t depth[2], size_t *pins, void *(*guest)(uint64_t, uint64_t),
                                     void (*grow)(void *, size_t));
void hos_nvn_targets(uint8_t *dst, int count, const nvn_attachment slots[9]);
void hos_nvn_replay_targets(nvn_p_set_rt *dst, uint64_t *serial, const uint8_t *payload, uint32_t bytes);
uint32_t hos_nvn_replay_condition(nvn_p_render_cond *out, const uint8_t *payload, uint32_t bytes,
                                  const void *context, nvn_condition_read read);
void hos_nvn_copy_buffer_image(uint8_t *dst, uint32_t op, const nvn_record_image *image, uint64_t buffer, int flags);
void hos_nvn_copy_image(uint8_t *dst, const nvn_record_image *src, const nvn_record_image *to, int flags);
void hos_nvn_clear_image(uint8_t *dst, const nvn_record_image *image, const void *color, int mask, int is_uint);
void hos_nvn_copy_stride(uint8_t *dst, int64_t stride);
void hos_nvn_record_stride(void *slot, nvn_cmd *cmd, int64_t stride, void (*grow)(void *, size_t));
