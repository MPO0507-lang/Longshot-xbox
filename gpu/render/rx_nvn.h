/* The native NVN layer: TOTK's graphics API implemented directly (HOS_NVN_NATIVE=1), with no Switch GPU in between.
   hos/nvn_native.c is the API: objects live in place in the memory the game gives NVN objects, state-only and GPU work
   is recorded as commands in host memory, and a submit hands the recordings to gpu/render/rx_nvn.cpp, which replays
   them with WebGPU. This header is shared by both (C and C++).

   Design and TOTK specifics follow the MIT-licensed NVN layer of d2r-mobile / MacNativeGames (jhaizhou), which runs
   TOTK v1.0.0 on Metal: object layouts, command records, deferred texture binds, recording copies, the driver constant
   buffers' layout.

   Addresses: a GPU address is a guest address for ordinary memory pools (identity map). A virtual pool (NVN sparse
   memory) gets GPU addresses above 4 GB, which no guest pointer can reach, and a page table (64 KiB pages) to the
   physical pools' guest addresses; nvn_gpu_* resolve both. Host pointers in the objects below are only read by us. */
#pragma once
#include <stddef.h>
#include <stdint.h>
#include "nvn_api.h"

#ifdef __cplusplus
extern "C" {
#endif

#define NVN_MAGIC(a, b, c, d) ((uint32_t)(a) | (uint32_t)(b) << 8 | (uint32_t)(c) << 16 | (uint32_t)(d) << 24)

/* ---- texture storage layout (Tegra X1 block linear; hos/nvn_layout.c, from deko3d) ---- */
typedef struct {
    int target, format, flags, samples;   /* NVNtextureTarget / NVNformat / NVNtextureFlags / samples (0 or 1: one) */
    uint32_t width, height, depth, levels, stride;
    signed int pkg_block_h : 8;           /* packaged layout byte 0 (log2 block height) + 1; 0: the automatic choice */
    unsigned int swizzle_r : 3, swizzle_g : 3, swizzle_b : 3, swizzle_a : 3, swizzle_pad : 12;
} nvn_texdesc;
typedef struct {
    uint64_t size, layer_size;            /* storage bytes, bytes per layer */
    uint32_t align, layers, bpb;          /* alignment, layers, bytes per block */
    unsigned tileH, tileD;                /* block height / depth (log2 GOBs) */
} nvn_texlayout;
void nvn_tex_layout(const nvn_texdesc *d, nvn_texlayout *o);
uint64_t nvn_tex_level_offset(const nvn_texdesc *d, unsigned level);
int nvn_fmt_bpb(int format, int *bw, int *bh);   /* bytes per block (0: unknown format), block width / height */
void nvn_tex_level_tiles(const nvn_texdesc *d, unsigned level, unsigned *tileH, unsigned *tileD);
/* LINEAR_RENDER_TARGET (0x40) is pitch storage even without LINEAR (0x10) */
static inline int nvn_tex_is_linear(const nvn_texdesc *d) { return (d->flags & 0x50) != 0; }
uint32_t nvn_tex_linear_stride(const nvn_texdesc *d);

/* (C11's _Static_assert in C, static_assert in C++: g++ has no _Static_assert, and this header is both) */
#ifdef __cplusplus
#define NVN_STATIC_ASSERT static_assert
#else
#define NVN_STATIC_ASSERT _Static_assert
#endif

/* ---- objects (in place in the game's NVN object memory; each fits the reserved size of its type) ---- */
#define NVN_FITS(T, H) NVN_STATIC_ASSERT(sizeof(T) <= sizeof(H), #T " is larger than " #H)

typedef struct { uint32_t flags; } nvn_dev_builder;
typedef struct { uint32_t magic, flags, origin, depth_mode; } nvn_dev;
typedef struct { void *dev; uint32_t flags; uint64_t cmd_sz, comp_sz, ctl_sz, flush; uint64_t mem, mem_sz; } nvn_queue_builder;
typedef struct { uint32_t magic; uint64_t submits; } nvn_queue;

/* a memory pool: mem = guest address of its storage (0: a virtual pool), gpu = its GPU address. (longshot) The object
   is guest memory, so it holds no host pointers: a virtual pool's page table is found by its GPU address. */
typedef struct { void *dev; uint64_t mem; uint64_t size; uint32_t flags; } nvn_pool_builder;   /* mem: guest address */
typedef struct {
    uint32_t magic, flags;
    uint64_t mem;                         /* guest address of the storage (0 for a virtual pool) */
    uint64_t size, gpu;                   /* GPU address: the guest address, or a virtual pool's range above 4 GB */
    uint64_t reserved;
} nvn_pool;
typedef struct { const nvn_pool *pool; int64_t off; int32_t n; } nvn_dpool;   /* texture / sampler descriptor pool */

typedef struct { void *dev; nvn_pool *pool; int64_t off; uint64_t size; } nvn_buffer_builder;
typedef struct { uint32_t magic; nvn_pool *pool; int64_t off; uint64_t size; } nvn_buffer;

typedef struct {
    void *dev; nvn_texdesc d; nvn_pool *pool; int64_t off;
    uint8_t has_layout, layout[8];
    uint64_t pkg_data;                    /* SetPackagedTextureData (guest address): copied into the storage at Initialize */
    /* (longshot) the scene format's answer for this description (host/scene_format.h): what the size and alignment were
       answered with is what the texture is made in, though the tone mapper changes between (nvn_native.c made_desc) */
    uint32_t scene_key;                   /* the description's hash it was answered for */
    uint8_t scene_set, scene_on;          /* answered; RGBX16F */
} nvn_tex_builder;
NVN_FITS(nvn_tex_builder, NVNtextureBuilder);
typedef struct {
    uint32_t magic; nvn_texdesc d; uint8_t has_layout, layout[8];
    uint8_t output_preview;               /* 1–3 for preview slots, 0 for regular textures */
    nvn_texlayout L;
    uint64_t gpu;                         /* GPU address of the storage (pool gpu + offset) */
    const nvn_pool *pool; int64_t off;
    uint64_t serial;                      /* one per initialization: the game copies texture objects by value */
} nvn_tex;
/* TOTK reserves 16 bytes for a view on its stack (main+0x823398): packed */
typedef struct {
    uint8_t set_levels : 1, set_layers : 1, set_format : 1, set_target : 1, set_swizzle : 1, pad0 : 3;
    uint8_t base_level, nlevels, target; uint16_t min_layer, nlayers; uint16_t format; uint8_t swz[4]; uint8_t pad1[2];
} nvn_view;
NVN_STATIC_ASSERT(sizeof(nvn_view) == 16, "NVNtextureView is 16 bytes in TOTK's NVN");

typedef struct {
    uint8_t minf, magf, ws, wt, wr, cmp_mode, cmp_func, reduction;
    float lod_min, lod_max, lod_bias, aniso, border[4], lod_snap;
} nvn_samp_par;
typedef struct { void *dev; nvn_samp_par p; } nvn_samp_builder;
typedef struct { uint32_t magic; nvn_samp_par p; } nvn_samp;

/* a program: up to 6 stages, each the shader's code address (GPU) and its control section (guest address) */
typedef struct { uint64_t data, control; } nvn_stage_data;
typedef struct { uint32_t magic, nstage; nvn_stage_data sd[6]; uint64_t serial; } nvn_prog;

typedef struct { uint32_t magic, fenced; uint64_t fence; } nvn_sync;
typedef struct { const nvn_pool *pool; int64_t off; } nvn_event_builder;
typedef struct { uint32_t magic; uint64_t gpu; } nvn_event;   /* gpu: the 32-bit value's address */

typedef struct { void *dev; uint64_t native; int32_t ntex, interval, active; uint64_t tex[4]; } nvn_win_builder;   /* tex: guest addresses */
typedef struct {
    uint32_t magic; int32_t ntex, interval, next, active, crop[4];
    uint64_t tex[4];                      /* (longshot) guest addresses, checked at each use */
    uint64_t presents;
} nvn_win;

/* a command buffer: records go to a growable host buffer (never into the game's command memory) */
/* (longshot) The object is guest memory: the recording buffer's pointers (seg, cur, end) are kept in a host table
   (host/nvn_native.c cmd_rec), and the object holds only its slot there, which names the object it belongs to. */
typedef struct {
    uint32_t magic, recording;
    uint32_t slot, slot_pad;              /* the host table's slot (0: none yet) */
    uint64_t guest_flags;                 /* +0x10: NVN 55 inline code writes a dirty flag here */
    uint64_t reserved_18;
    /* NVN 55 headers inline fast paths that read the write pointer at +0x20 and its end at +0x28 (main+0x70644c) and
       emit raw GPU methods when 0x30 bytes fit: ~0 / 0 never fits, so every call takes the API (*Deferred) path */
    uint64_t inline_cur, inline_end;
    uint64_t cb, cb_data;                 /* the memory callback (guest), never called: records live in host memory */
    uint64_t reserved_40;
    uint64_t ctl, ctl_size;               /* control memory the game gave (guest): a handle lives as long as it */
    uint64_t game_size;                   /* command memory the game gave (accounting only) */
    uint64_t cmd_used, ctl_used, rec_start;
    uint64_t hw_used, last_rec, hw_start; /* what the real driver would have used (the game sizes heaps from it) */
} nvn_cmd;
NVN_STATIC_ASSERT(offsetof(nvn_cmd, guest_flags) == 0x10, "NVN inline dirty flag");
NVN_STATIC_ASSERT(offsetof(nvn_cmd, inline_cur) == 0x20 && offsetof(nvn_cmd, inline_end) == 0x28, "NVN inline fast path");

/* state objects (the game copies them by value): packed in place */
typedef struct { uint32_t blend_en : 8, logic_op : 4, alpha_func : 4; } nvn_color_st;
typedef struct { uint32_t mask; } nvn_chmask_st;   /* 4 bits a target: r 1 g 2 b 4 a 8 (set: written) */
typedef struct { uint64_t target : 3, src_rgb : 7, dst_rgb : 7, src_a : 7, dst_a : 7, eq_rgb : 3, eq_a : 3; } nvn_blend_st;
typedef struct { uint8_t enable, samples, a2c, a2c_dither, raster_samples, cov_mod, cov2color_en, cov2color_out, sl_en, sl_grid; } nvn_ms_st;
typedef struct { uint32_t cull : 2, front : 1, mode : 2, offset_en : 3; } nvn_poly_st;
typedef struct {
    uint64_t dt : 1, dw : 1, df : 4, st : 1, sf_f : 4, sf_b : 4,
             fail_f : 4, zfail_f : 4, zpass_f : 4, fail_b : 4, zfail_b : 4, zpass_b : 4;
} nvn_ds_st;
typedef struct { uint32_t fmt : 8, offset : 19, stream : 5; } nvn_va_st;
typedef struct { uint32_t stride, divisor; } nvn_vs_st;

/* ---- command records: {op, size (header included, 8-aligned)} + payload ---- */
typedef struct { uint32_t op, size; } nvn_op_hdr;
enum {
    NOP_END, NOP_JUMP, NOP_BEGIN, NOP_CALL,
    NOP_SIGNAL_EVENT, NOP_REPORT_COUNTER, NOP_COPY_B2B, NOP_UPDATE_UB,   /* CPU-visible side effects */
    NOP_SET_RT, NOP_CLEAR_COLOR, NOP_CLEAR_DS, NOP_VIEWPORTS, NOP_SCISSOR, NOP_DEPTH_RANGE,
    NOP_BIND_PROGRAM, NOP_BIND_STATE, NOP_BIND_VATTR, NOP_BIND_VSTREAM, NOP_BIND_VBUF,
    NOP_BIND_UBO, NOP_BIND_SSBO, NOP_BIND_TEX, NOP_BIND_SAMP,
    NOP_STENCIL, NOP_POLY_OFFSET, NOP_DRAW, NOP_DRAW_IDX, NOP_DISPATCH, NOP_BARRIER,
    NOP_SET_TEX_POOL, NOP_SET_SAMP_POOL, NOP_COPY_B2T, NOP_COPY_STRIDE, NOP_BLEND_COLOR, NOP_COPY_T2B, NOP_BIND_IMG,
    NOP_COPY_T2T, NOP_RESET_COUNTER, NOP_CLEAR_TEX, NOP_DEPTH_CLAMP, NOP_RENDER_ENABLE, NOP_RASTER_DISCARD,
    NOP_RENDER_COND, NOP_PRIMITIVE_RESTART, NOP_BIND_BUFS,
    NOP_DRAW_INDIRECT, NOP_DISPATCH_INDIRECT,   /* (mkw-recomp: NVN2's GPU-driven draws) */
    NOP_DRAW_MESH,                              /* (mkw-recomp: NVN2 mesh shading; the WebGPU replay leaves it out) */
    NOP_WAIT_EVENT,                             /* (mkw-recomp: a wait for an event another queue's work signals) */
    NOP_PUSH_CONST,                             /* (longshot: nvnCommandBufferPushComputeConstants) */
    NOP_CLEAR_BUF,                              /* (longshot: nvnCommandBufferClearBuffer) */
    NOP_COUNT_
};
typedef struct { const nvn_tex *texture; const void *view; } nvn_attachment;
typedef struct { int32_t n; const nvn_tex *color[8]; nvn_view cview[8]; uint8_t has_cview[8]; const nvn_tex *depth; nvn_view dview; uint8_t has_dview; } nvn_p_set_rt;
typedef struct { int32_t index, mask; float rgba[4]; } nvn_p_clear_color;
typedef struct { float depth; int32_t depth_mask, stencil, stencil_mask; } nvn_p_clear_ds;
typedef struct { int32_t first, n; float v[16][4]; } nvn_p_viewports;
typedef struct { int32_t x, y, w, h; } nvn_p_scissor;
typedef struct { int32_t value; int32_t index; } nvn_p_flag;
typedef struct { int32_t mode; int32_t snapped; uint64_t addr, x, y; } nvn_p_render_cond;   /* render when the counters at addr, addr + 16 are equal (0) / differ (1) */
typedef struct { float n, f; } nvn_p_depth_range;
typedef struct { const nvn_prog *prog; int32_t stages; } nvn_p_bind_program;
/* (longshot) a bind with the program as it was at the bind: a NOP_BIND_PROGRAM record this long carries it (nvn_native.c) */
typedef struct { nvn_p_bind_program b; nvn_prog prog; } nvn_p_bind_program_at;
typedef struct { int32_t kind; uint8_t bytes[0x18]; } nvn_p_bind_state;   /* kind: 0 blend 1 color 2 channel mask 3 multisample 4 polygon 5 depth-stencil */
typedef struct { int32_t first, n; uint32_t st[16]; } nvn_p_bind_vattr;
typedef struct { int32_t first, n; nvn_vs_st st[16]; } nvn_p_bind_vstream;
typedef struct { uint32_t bound, snapshot; } nvn_program_update;
typedef struct { uint64_t dst, size; /* data follows */ } nvn_p_update_ub;
typedef struct { uint64_t gpu; uint32_t mode, value; } nvn_p_signal;   /* event: its 32-bit value's GPU address */
typedef struct { uint64_t gpu; uint32_t mode, value; } nvn_p_wait_event;   /* (the same, and the wait's condition) */
/* A null output is a plan-only check. A mirrored clear fills up to 64 words
   for the immediate CPU write. The GPU fill still follows in command order. */
typedef struct { uint64_t dst, size; uint32_t value, pad; } nvn_p_clear_buf;
enum { NVN_CLEAR_EMPTY, NVN_CLEAR_GPU, NVN_CLEAR_MIRROR };
typedef uint32_t nvn_clear_buffer_fn(const uint8_t *payload, uint32_t bytes, nvn_p_clear_buf *out,
                                     uint32_t words[64], uint64_t cpu_max);
/* Only for copies outside imported pools. Stop at the first failed chunk. */
typedef void nvn_copy_cpu_fn(uint64_t src, uint64_t dst, uint64_t size, int (*read)(uint64_t, void *, uint64_t),
                             int (*write)(uint64_t, const void *, uint64_t));
/* The byte phase of an unbound piece is relative to the original clear. */
typedef void nvn_fill_cpu_fn(uint64_t dst, uint64_t size, uint32_t value, uint32_t phase,
                             int (*write)(uint64_t, const void *, uint64_t));
/* The bound span excludes trailing padding after the last block row. */
typedef struct {
    int64_t stride;
    uint32_t w, h, d, layers, bw, bh, bpb, pad;
} nvn_copy_dims;
typedef struct { uint64_t size; uint32_t row_length, image_height; } nvn_copy_layout;
enum { NVN_COPY_OK, NVN_COPY_STRIDE_INVALID, NVN_COPY_OVERFLOW };
typedef int nvn_copy_layout_fn(const nvn_copy_dims *dims, nvn_copy_layout *out);
/* Resolve a guest level, layer and region against the retained image. No image
   handles cross this boundary. Only a successful result initializes the box. */
typedef struct {
    uint32_t width, height, depth, layers, levels, skip, volume, can_scale;
} nvn_copy_image;
typedef struct {
    uint32_t level, layer, layers;
    int32_t x, y, z;
    uint32_t w, h, d, down;
} nvn_copy_box;
enum { NVN_REGION_OK, NVN_REGION_TOP_OMITTED, NVN_REGION_TAIL_OMITTED };
typedef int nvn_copy_region_fn(const nvn_copy_image *image, const nvn_view *view, const NVNcopyRegion *region,
                               nvn_copy_box *out);
/* Whole-level clears return 1. Otherwise one attachment rectangle and a
   single-layer view template serve all slices of the resolved box. */
typedef struct {
    uint32_t aw, ah;
    int32_t x, y;
    uint32_t w, h, first, slices;
    nvn_view view;
} nvn_clear_area;
typedef int nvn_clear_area_fn(const nvn_copy_box *box, const nvn_view *view, uint32_t width, uint32_t height,
                              uint32_t skip, int volume, int raw, nvn_clear_area *out);
/* Ordinary copies after any BC conversion. Device features belong to the
   active renderer. kind is 0 for float/normalized, 1 unsigned, 2 signed. */
typedef struct { uint32_t format, samples, bpb, bw, bh, down; } nvn_copy_side;
typedef struct { uint8_t src, dst, linear, kind; } nvn_blit_caps;
enum { NVN_XFER_SKIP, NVN_XFER_COPY, NVN_XFER_RESOLVE, NVN_XFER_NEAREST, NVN_XFER_LINEAR };
typedef int nvn_copy_action_fn(const nvn_copy_side *src, const nvn_copy_side *dst, int same_size, int color,
                               uint32_t flags, nvn_blit_caps (*features)(uint32_t format));
/* Prepare the destination before the source. Preparation may replace either
   image, so query the live format only after both operations have finished. */
enum { NVN_BC_ORDINARY, NVN_BC_ENCODE, NVN_BC_DECOMPRESS, NVN_BC_RESIZED, NVN_BC_SKIP };
typedef struct { uint8_t prepare_dst, prepare_src, action, pad; } nvn_bc_plan;
typedef nvn_bc_plan nvn_bc_copy_fn(int src_bc, int dst_bc, int src_empty, int src_bc5, int resized, int same_size);
/* Synchronous guest transfer. The host checks the CPU buffer before dispatch.
   ASTC uploads supply the mapped byte count instead. No pointer is retained. */
typedef struct {
    uint64_t gpu, layer_size, row, image, available;
    uint32_t level, layer;
    int32_t package, write;
} nvn_texel_access;
NVN_STATIC_ASSERT(sizeof(nvn_texel_access) == 56 && offsetof(nvn_texel_access, level) == 40, "texel access layout");
enum { NVN_TEXELS_SHORT, NVN_TEXELS_SKIP, NVN_TEXELS_DONE };
typedef int nvn_texels_fn(const nvn_texdesc *d, const NVNcopyRegion *r, const nvn_texel_access *access, uint8_t *data,
                          int (*read)(uint64_t, void *, uint64_t), int (*write)(uint64_t, const void *, uint64_t));
/* Renderer image format. Width and height describe ASTC source blocks only. */
typedef struct { uint32_t vk; uint8_t decode, width, height, pad; } nvn_vk_format;
NVN_STATIC_ASSERT(sizeof(nvn_vk_format) == 8, "NVN Vulkan format layout");
typedef nvn_vk_format nvn_vk_format_fn(int id, int maintenance5, int (*astc_native)(void), int (*r5g5b5a1_sampled)(void));
/* C unpacks the descriptor bitfields. Pack images use the channels before
   BC5 and device-specific corrections. Both sets use NVN swizzle codes. */
typedef struct { uint8_t channels[4], bc5, maintenance5, swap_9e5, pad; } nvn_swizzle_source;
typedef struct { uint8_t sample[4], pack[4]; } nvn_swizzle;
NVN_STATIC_ASSERT(sizeof(nvn_swizzle_source) == 8 && sizeof(nvn_swizzle) == 8, "NVN swizzle layout");
typedef nvn_swizzle nvn_swizzle_fn(int format, const nvn_view *view, nvn_swizzle_source src);
/* Only numeric image and view types cross this boundary. The renderer owns
   the image, its usage and the view cache. Only OK initializes the range. */
typedef struct {
    uint32_t image_type, view_type, levels, skip, layers, depth;
    uint8_t attachment, storage, cube, sample_2d_of_3d;
} nvn_view_image;
typedef struct { uint32_t type, level, levels, layer, layers; } nvn_view_range;
NVN_STATIC_ASSERT(sizeof(nvn_view_image) == 28 && sizeof(nvn_view_range) == 20, "NVN view range layout");
enum { NVN_VIEW_OK, NVN_VIEW_INVALID, NVN_VIEW_NO_CUBE };
typedef int nvn_view_range_fn(const nvn_view_image *image, const nvn_view *view, nvn_view_range *out);
/* Full image cache lookup after the raw descriptor memo misses. These are
   the original storage tiles, including any packaged layout override. */
typedef struct {
    uint64_t gpu;
    uint32_t tile_h, tile_d;
    int (*astc_native)(void);
    int (*r5g5b5a1_sampled)(void);
} nvn_storage_input;
typedef struct {
    uint64_t gpu;
    uint32_t target, width, height, depth, levels, samples, layout, cls;
} nvn_storage_key;
typedef struct { uint32_t vk; uint8_t decode, bw, bh, bpb; } nvn_storage_format;
NVN_STATIC_ASSERT(sizeof(nvn_storage_key) == 40 && offsetof(nvn_storage_key, cls) == 36 &&
                  offsetof(nvn_storage_input, astc_native) == 16 && sizeof(nvn_storage_format) == 8, "texture key layout");
/* A zero format rejects the lookup and leaves the key untouched. */
typedef nvn_storage_format nvn_texture_key_fn(const nvn_texdesc *desc, const nvn_storage_input *src,
                                              int maintenance5, nvn_storage_key *out);
/* Pipeline preparation starts with a texture's NVN format. Live views start
   with an existing Vulkan image. Capability probes are synchronous and lazy. */
typedef struct {
    int (*astc_native)(void);
    int (*r5g5b5a1_sampled)(void);
    uint32_t image;
    int32_t texture;
    uint8_t decoded, bc, attachment, storage, pipeline;
} nvn_view_source;
typedef struct { uint32_t vk, widened_from; } nvn_view_choice;
NVN_STATIC_ASSERT(sizeof(nvn_view_source) == 32 && offsetof(nvn_view_source, pipeline) == 28 &&
                  sizeof(nvn_view_choice) == 8, "NVN view format layout");
typedef nvn_view_choice nvn_view_format_fn(const nvn_view_source *src, int view, int maintenance5);
/* Resolve and stamp the full span even when the device limits the view. */
typedef struct { uint64_t size, range; uint32_t vk; } nvn_buffer_view;
NVN_STATIC_ASSERT(sizeof(nvn_buffer_view) == 24 && offsetof(nvn_buffer_view, vk) == 16, "NVN texel buffer layout");
typedef nvn_buffer_view nvn_buffer_view_fn(int format, uint32_t width, uint32_t limit, int maintenance5,
                                           int (*astc_native)(void), int (*r5g5b5a1_sampled)(void));
/* Pure sampler decisions. The renderer owns the device, handles and pNext chain. */
typedef struct {
    float bias_limit, aniso_limit, up_bias;
    uint32_t row_aniso;
    uint8_t compare, force_linear, anisotropy, custom_border;
} nvn_sampler_caps;
typedef struct {
    float bias, aniso, min_lod, max_lod;
    uint32_t border;
    uint8_t mag_filter, min_filter, mip, u, v, w, aniso_on, op, reduction, nearest, pad[2];
} nvn_sampler_choice;
NVN_STATIC_ASSERT(sizeof(nvn_samp_par) == 44 && offsetof(nvn_samp_par, border) == 24 &&
                  sizeof(nvn_sampler_caps) == 20 && offsetof(nvn_sampler_caps, compare) == 16 &&
                  sizeof(nvn_sampler_choice) == 32 && offsetof(nvn_sampler_choice, nearest) == 29, "NVN sampler layout");
typedef nvn_sampler_choice nvn_sampler_fn(const nvn_samp_par *p, const nvn_sampler_caps *caps);
typedef struct { nvn_samp_par p; uint32_t ok; } nvn_sampler_slot;
NVN_STATIC_ASSERT(sizeof(nvn_sampler_slot) == 48 && offsetof(nvn_sampler_slot, ok) == 44, "NVN sampler slot layout");
/* Under the renderer's registration lock. Source and slot are disjoint.
   Return one on first assignment or a bitwise change, zero on a repeat. */
typedef int nvn_sampler_store_fn(nvn_sampler_slot *slot, const nvn_samp_par *src);
typedef struct { nvn_tex t; nvn_view v; uint8_t has_view, ok, released; } nvn_texture_slot;
NVN_STATIC_ASSERT(sizeof(nvn_texture_slot) == 152 && offsetof(nvn_texture_slot, v) == 128 &&
                  offsetof(nvn_texture_slot, has_view) == 144 && offsetof(nvn_tex, serial) == 120, "NVN texture slot layout");
/* Under the renderer's registration lock. Copy the disjoint texture and optional view.
   Return one if this id needs moving to the end of the new serial's slot list. */
typedef int nvn_texture_store_fn(nvn_texture_slot *slot, const nvn_tex *src, const nvn_view *view, int at_tail);
/* Optional mkwvk_nvn_registry_v1, separate from the immutable replay v2 ABI.
   The renderer owns one registry until shutdown. All accesses hold reg_mu.
   A non-null serial reserves the texture's place in release order. The caller
   must fill a reserved slot before the next operation. Reads never grow storage.
   A returned pointer is borrowed only until the next registry operation. */
typedef struct nvn_registry nvn_registry;
typedef struct {
    nvn_registry *(*create)(void);
    void (*destroy)(nvn_registry *);
    nvn_texture_slot *(*texture)(nvn_registry *, int id, const uint64_t *serial);
    nvn_sampler_slot *(*sampler)(nvn_registry *, int id, int reserve);
    int (*release)(nvn_registry *, uint64_t serial, void (*publish)(int id));
} nvn_registry_ops;
typedef int (*nvn_install_registry_fn)(const nvn_registry_ops *, size_t);
/* Optional mkwvk_nvn_lifecycle_v1. Pick the replay owner before the first
 * queue switch, program release or uniform write. Fence history is separate
 * under sync_order_mu. The renderer destroys each owner under its own rules. */
typedef struct nvn_lifecycle nvn_lifecycle;
/* Uniform history is serialized by replay_mu. Append copies nonempty data or
 * returns zero without publication. Entry data expires on the next mutation. */
enum { NVN_UB_PRUNE = 0, NVN_UB_REWIND = 1 };
typedef struct { size_t count; uint64_t oldest, lo, hi; } nvn_ub_extent;
typedef struct { uint64_t dst; const uint8_t *data; size_t size; } nvn_ub_entry;
typedef struct { uint64_t lo, hi; size_t index; } nvn_ub_search;
typedef int nvn_ub_append_fn(nvn_lifecycle *, uint64_t value, uint64_t dst, const uint8_t *data, uint32_t size);
/* Prune a completed prefix or rewind to a count. Empty has oldest = lo = UINT64_MAX, hi = 0. */
typedef nvn_ub_extent nvn_ub_trim_fn(nvn_lifecycle *, uint32_t mode, uint64_t arg);
typedef nvn_ub_entry nvn_ub_entry_fn(const nvn_lifecycle *, size_t index);
/* For [first, lim), index is the first overlap, lim for a gap or SIZE_MAX on error. */
typedef nvn_ub_search nvn_ub_search_fn(const nvn_lifecycle *, size_t first, size_t lim, uint64_t addr, uint64_t n);
/* Overlay in stream order into a disjoint n-byte buffer, without retaining it. */
typedef void nvn_ub_apply_fn(const nvn_lifecycle *, size_t begin, size_t lim, uint64_t addr, uint8_t *dst, uint64_t n);
/* Keep the last value per queue and owners of the 8192 largest distinct
 * values. Failed submit leaves both indices intact. Lookup by_queue=1 for
 * queue -> last, 0 for value -> queue. A miss returns zero without writing. */
typedef struct nvn_fence_history nvn_fence_history;
typedef nvn_fence_history *nvn_fence_create_fn(void);
typedef void nvn_fence_destroy_fn(nvn_fence_history *);
typedef int nvn_fence_submit_fn(nvn_fence_history *, uint64_t queue, uint64_t value);
typedef int nvn_fence_lookup_fn(const nvn_fence_history *, uint64_t key, uint32_t by_queue, uint64_t *out);
/* Synchronous CPU signals belong to ev_cpu_mu. Sample the epoch after
 * staging. The callback only reads an atomic and must not unwind or reenter.
 * The borrowed pending records expire on mutation. Ack after full delivery. */
typedef struct nvn_cpu_signals nvn_cpu_signals;
typedef struct { uint64_t gpu; uint32_t value, reserved; } nvn_cpu_signal;
typedef nvn_cpu_signals *nvn_signals_create_fn(void);
typedef void nvn_signals_destroy_fn(nvn_cpu_signals *);
typedef int nvn_signals_enqueue_fn(nvn_cpu_signals *, uint64_t gpu, uint32_t value, uint64_t (*capture_epoch)(void));
typedef const nvn_cpu_signal *nvn_signals_pending_fn(const nvn_cpu_signals *, size_t *count);
typedef void nvn_signals_ack_fn(nvn_cpu_signals *);
typedef int nvn_signals_uncaptured_fn(const nvn_cpu_signals *, uint64_t gpu, uint64_t begun);
/* Replay order owns the current event values and CPU membership. These
 * outlive delivery of a CPU batch. Keep that batch pending on failure. */
typedef struct nvn_replay_events nvn_replay_events;
typedef struct { uint32_t value, flags; } nvn_event_status;
enum { NVN_EVENT_CPU_KNOWN = 1, NVN_EVENT_HAS_VALUE = 2 };
typedef nvn_replay_events *nvn_events_create_fn(void);
typedef void nvn_events_destroy_fn(nvn_replay_events *);
typedef int nvn_events_apply_fn(nvn_replay_events *, const nvn_cpu_signal *, size_t count, uint32_t flags);
typedef nvn_event_status nvn_events_status_fn(const nvn_replay_events *, uint64_t gpu);
typedef int nvn_events_signal_fn(nvn_replay_events *, const uint8_t *payload, uint32_t bytes,
                                 int (*read)(uint64_t, void *, uint64_t), nvn_cpu_signal *out);
typedef struct {
    nvn_lifecycle *(*create)(void);
    void (*destroy)(nvn_lifecycle *);
    void (*select)(nvn_lifecycle *, uint64_t *bind, uint64_t *targets,
                   uint64_t textures[8], uint64_t storage[8], uint64_t uniforms[8]);
    void (*release)(nvn_lifecycle *, uint64_t serial);
    int (*contains)(const nvn_lifecycle *, uint64_t serial);
    nvn_ub_append_fn *ub_append;
    nvn_ub_trim_fn *ub_trim;
    nvn_ub_entry_fn *ub_entry;
    nvn_ub_search_fn *ub_search;
    nvn_ub_apply_fn *ub_apply;
    nvn_fence_create_fn *fence_create;
    nvn_fence_destroy_fn *fence_destroy;
    nvn_fence_submit_fn *fence_submit;
    nvn_fence_lookup_fn *fence_lookup;
    nvn_signals_create_fn *signals_create;
    nvn_signals_destroy_fn *signals_destroy;
    nvn_signals_enqueue_fn *signals_enqueue;
    nvn_signals_pending_fn *signals_pending;
    nvn_signals_ack_fn *signals_ack;
    nvn_signals_uncaptured_fn *signals_uncaptured;
    nvn_events_create_fn *events_create;
    nvn_events_destroy_fn *events_destroy;
    nvn_events_apply_fn *events_apply;
    nvn_events_status_fn *events_status;
    nvn_events_signal_fn *events_signal;
} nvn_lifecycle_ops;
NVN_STATIC_ASSERT(sizeof(nvn_ub_extent) == 32 && offsetof(nvn_ub_extent, hi) == 24 &&
                  sizeof(nvn_ub_entry) == 24 && offsetof(nvn_ub_entry, size) == 16 &&
                  sizeof(nvn_ub_search) == 24 && offsetof(nvn_ub_search, index) == 16 &&
                  sizeof(nvn_cpu_signal) == 16 && offsetof(nvn_cpu_signal, value) == 8 &&
                  sizeof(nvn_event_status) == 8 && offsetof(nvn_event_status, flags) == 4 &&
                  sizeof(nvn_lifecycle_ops) == 25 * sizeof(void *), "NVN lifecycle v1 layout");
typedef int (*nvn_install_lifecycle_fn)(const nvn_lifecycle_ops *, size_t);
/* Eight stamps per array. The current UBO stamps may be unavailable.
   0 rebuild, 1 refresh uniforms, 2 all active stages match. */
typedef uint32_t nvn_desc_stages_fn(uint32_t stage_mask,
                                    const uint64_t *old_tex, const uint64_t *old_ssbo, const uint64_t *old_ubo,
                                    const uint64_t *tex, const uint64_t *ssbo, const uint64_t *ubo);
typedef struct { uint32_t type, width, height, depth, layers, levels; } nvn_image_shape;
typedef nvn_image_shape nvn_image_shape_fn(const nvn_texdesc *d);
/* Resolved device format. widened_from is the original RGB byte width, or zero. */
typedef struct { uint32_t vk, widened_from, alpha; } nvn_image_storage;
typedef nvn_image_storage nvn_image_storage_fn(uint32_t vk, int decoded_astc);
/* Three output words. Zero task inputs for a mesh without a task shader. */
typedef void nvn_mesh_registers_fn(uint32_t *out, uint32_t topology, uint32_t max_vertices, uint32_t max_primitives,
                                   uint32_t mesh_threads, uint32_t task_threads, uint32_t payload_bytes);
/* Borrow count six-byte Program::Answer records. SIZE_MAX means no generated
 * vertex stage. When non-null, packed receives one state-list word per answer. */
typedef uint64_t nvn_portable_answers_fn(const void *answers, size_t count, size_t generated_stage, uint32_t *packed);
/* Borrowed recorded commands. The visitor is synchronous and must not unwind. */
typedef void nvn_report_walk_fn(const uint64_t *handles, int n, int cb, const uint8_t *p, void *ctx,
                                void (*report)(void *, uint64_t));
/* Optional mkwvk_nvn_dispatch_v1. Immutable host data, installed after replay v2. */
typedef struct { uint64_t fallback_state, work; } nvn_dispatch_masks;
/* One C0 storage base per stage and one entry per aligned C2 word.
 * Zero is unbound. High byte 1/2/3 selects texture/image/sampler, low byte the slot. */
typedef struct { uint32_t ssbo_base[8]; uint16_t handles[320]; } nvn_memo_maps;
/* Unsupported linear storage format -> same-class view. Packed image
 * component by channel count and NVN ZERO, ONE, R, G, B or A. */
typedef struct { uint8_t storage[256], pack[5][6]; } nvn_view_defaults;
typedef struct { uint64_t first, n; uint8_t counted, color; } nvn_query_run;
typedef struct {
    double scale;
    int64_t fixed;
    uint64_t base;
    uint8_t global;
} nvn_counter_clock;
typedef struct {
    uint64_t addr, write_addr, words[2];
    nvn_query_run run;
    uint32_t log_type, timestamp_only;
} nvn_counter_update;
/* Close the run before sampling ticks. Replay writes the selected words
 * to guest memory before assigning a sequence number to the report. */
typedef void nvn_counter_report_fn(void *state, const uint8_t *payload, uint32_t bytes, uint64_t samples,
                                  nvn_counter_clock *clock, uint64_t anchor, uint64_t (*ticks)(void),
                                  nvn_counter_update *out);
/* One status read. The caller tests late capture after releasing the read lock. */
typedef struct { nvn_p_wait_event event; uint32_t have, action; } nvn_wait_command;
typedef nvn_wait_command nvn_wait_command_fn(const uint8_t *payload, uint32_t bytes, uint32_t suspendable,
                                            uint32_t resumed, uint32_t (*read)(uint64_t));
/* Program answers by texture dimension, depth/integer and integer/image format. */
typedef struct { uint8_t dim[128], channels[2][2], force_uint[2][8], view_type[9], image_format[8]; } nvn_answer_maps;
/* One census of the translator's typed lists on a program cache miss.
 * The top bit of a cached count word permits uniform-only refreshes.
 * UINT64_MAX never enters the cache, even when all three counts fit. */
typedef struct {
    uint64_t buffers, images, views, stages;
    uint32_t stage_mask, max_bank;
    uint8_t global_bounds, writes, miss_log, sim_turf, computed_handle, storage_image;
} nvn_desc_facts;
typedef uint32_t nvn_desc_plan_fn(const nvn_desc_facts *, uint64_t *packed);
typedef struct {
    const nvn_dispatch_masks *masks;
    nvn_desc_stages_fn *desc_stages;
    nvn_image_shape_fn *image_shape;
    nvn_report_walk_fn *report_walk;
    nvn_mesh_registers_fn *mesh_registers;
    nvn_portable_answers_fn *portable_answers;
    nvn_image_storage_fn *image_storage;
    const nvn_memo_maps *memo_maps;
    const nvn_view_defaults *view_defaults;
    nvn_counter_report_fn *counter_report;
    nvn_wait_command_fn *wait_command;
    const nvn_answer_maps *answer_maps;
    nvn_desc_plan_fn *desc_plan;
} nvn_dispatch_ops;
NVN_STATIC_ASSERT(sizeof(nvn_image_shape) == 24 && offsetof(nvn_image_shape, levels) == 20 &&
                  sizeof(nvn_image_storage) == 12 && offsetof(nvn_image_storage, alpha) == 8 &&
                  sizeof(nvn_dispatch_masks) == 16 && offsetof(nvn_dispatch_masks, work) == 8 &&
                  sizeof(nvn_memo_maps) == 672 && offsetof(nvn_memo_maps, handles) == 32 &&
                  sizeof(nvn_view_defaults) == 286 && offsetof(nvn_view_defaults, pack) == 256 &&
                  sizeof(nvn_counter_update) == 64 && offsetof(nvn_counter_update, run) == 32 &&
                  offsetof(nvn_counter_update, log_type) == 56 &&
                  sizeof(nvn_wait_command) == 24 && offsetof(nvn_wait_command, action) == 20 &&
                  sizeof(nvn_answer_maps) == 165 && offsetof(nvn_answer_maps, channels) == 128 &&
                  offsetof(nvn_answer_maps, force_uint) == 132 && offsetof(nvn_answer_maps, view_type) == 148 &&
                  offsetof(nvn_answer_maps, image_format) == 157 &&
                  sizeof(nvn_desc_facts) == 48 && offsetof(nvn_desc_facts, stage_mask) == 32 &&
                  offsetof(nvn_desc_facts, storage_image) == 45 &&
                  sizeof(nvn_dispatch_ops) == 13 * sizeof(void *), "NVN dispatch v1 layout");
typedef int (*nvn_install_dispatch_fn)(const nvn_dispatch_ops *, size_t);
/* One shader variant answer. Low seven bits hold the texture type, bit 7 the integer flag. */
typedef uint8_t nvn_texture_answer_fn(int target, uint32_t vk_format);
/* Only after a successful submitted header read. Unrecognized layouts keep all elements. */
typedef uint32_t nvn_handle_table_fn(uint32_t count, uint32_t first, uint32_t second, uint64_t bytes,
                                     uint32_t active, uint32_t capacity);
/* Fill one stage's c2 prefix. dst owns n bytes, disjoint from all three arrays. */
typedef void nvn_handle_bank_fn(uint8_t *dst, uint32_t n, const uint64_t textures[128],
                                const uint64_t images[32], const uint64_t samplers[128]);
/* Compose two c2 words from the same borrowed stage, with the descriptor's shifts. */
typedef uint32_t nvn_handle_pair_fn(const uint64_t textures[128], const uint64_t images[32], const uint64_t samplers[128],
                                    uint32_t first, uint32_t second, uint32_t left, uint32_t right);
typedef struct { int32_t stage, index; uint64_t addr, size; } nvn_p_bind_buf;   /* uniform / storage buffer */
/* An immediate start consumes immediate buffer binds only. An array start also
   admits submitted arrays. Keep per-op diagnostics scalar. SIZE_MAX selects
   a retained recording with an END sentinel. Returns bytes consumed. */
typedef size_t nvn_buffer_run_fn(void *dst, uint64_t *generation, uint64_t *storage_gen, uint64_t *uniform_gen,
                                 const uint8_t *p, size_t limit);
/* A bind start stops before pool changes. Only a pool start, after flushing
   pending mesh draws, also consumes pool changes. Same limit and END rule. */
typedef size_t nvn_handle_run_fn(void *dst, uint64_t *generation, uint64_t *stages, const uint8_t *p, size_t limit);
/* A submitted buffer array can lead into more arrays, immediate binds or
   handles. The six borrowed regions are exclusive. Stop before either pool,
   any diagnostic or live read. Same limit and END rule as buffer_run. */
typedef size_t nvn_descriptor_run_fn(void *buffers, void *handles, uint64_t *generation, uint64_t *storage_gen,
                                    uint64_t *uniform_gen, uint64_t *tex_gen, const uint8_t *p, size_t limit);
/* Disjoint input and raster state windows. Same byte limit and END rule as the bind runs. */
typedef size_t nvn_state_run_fn(void *inputs, void *raster, const uint8_t *p, size_t limit);
typedef struct { uint64_t addr, size; } nvn_bank_range;
typedef struct { uint32_t ubo, ssbo, tex, img, push; } nvn_cs_layout;
/* Half-open byte ranges of the c0 buffer slots the renderer can bind. */
typedef struct { uint32_t ubo_begin, ubo_end, ssbo_begin, ssbo_end; } nvn_cs_pointers;
NVN_STATIC_ASSERT(sizeof(nvn_cs_pointers) == 16, "NVN compute pointer ranges");
/* Borrow control[0x58..0xb8). Only seed translation asks for the two pointer ranges. */
typedef nvn_cs_layout nvn_control_layout_fn(const uint8_t control[0x60], nvn_cs_pointers *pointers);
/* One stage, borrowed until return. The three pointer regions are present only
   for task, mesh and compute uploads which reach a free table at 0x880. */
typedef struct {
    const nvn_p_bind_buf *uniform, *storage;  /* 16 each */
    const uint64_t *textures, *images;       /* 128 and 32 */
    const uint32_t *grid;                    /* 3 */
    const uint8_t *push;                     /* 1024 */
    const nvn_bank_range *pointers;           /* 3 or NULL */
    uint32_t push_n;
    nvn_cs_layout layout;
} nvn_bank_source;
NVN_STATIC_ASSERT(sizeof(nvn_bank_source) == 80 && offsetof(nvn_bank_source, layout) == 60 &&
                  sizeof(nvn_p_bind_buf) == 24 && offsetof(nvn_p_bind_buf, addr) == 8 &&
                  sizeof(nvn_bank_range) == 16 && sizeof(nvn_cs_layout) == 20, "NVN c0 bank layout");
typedef void nvn_constant_bank_fn(uint8_t *dst, uint32_t n, int stage, const nvn_bank_source *src);
/* Scalar shader lookup. The stage and 128 sampler handles are borrowed for one word. */
typedef uint32_t nvn_bank_word_fn(int bank, int stage, uint32_t offset, const nvn_bank_source *src,
                                  const uint64_t samplers[128]);
/* One aligned c0 descriptor. Borrow the same stage for both address words and the low size word. */
typedef nvn_bank_range nvn_bank_range_fn(int stage, uint32_t offset, const nvn_bank_source *src);
/* Inline c1 lends size bytes (empty is allowed). User buffers instead return
   the readable word mask (low address, high address, size) for submitted reads. */
typedef nvn_bank_range nvn_inline_range_fn(const uint8_t *c1, uint64_t size, uint32_t offset);
typedef uint32_t nvn_user_words_fn(uint64_t address, uint64_t size, uint32_t offset);
/* Per recording thread. A cache entry describes a gap in updates [first, lim).
   Borrow the cache exclusively for one lookup (capacity 0) or insertion after
   a miss (fixed capacity 1 or 8). One epoch covers every live entry. */
typedef struct { uint64_t lo, hi, first, lim; } nvn_ub_gap;
typedef struct {
    uint64_t epoch;
    uint32_t count, next;
    nvn_ub_gap entries[8];
} nvn_ub_gaps;
NVN_STATIC_ASSERT(sizeof(nvn_ub_gap) == 32 && sizeof(nvn_ub_gaps) == 272 &&
                  offsetof(nvn_ub_gaps, entries) == 16, "NVN uniform gap cache");
typedef uint32_t nvn_ub_gap_fn(nvn_ub_gaps *cache, uint64_t epoch, nvn_ub_gap range, uint32_t capacity);
/* Borrow the recording thread's caches for one submitted word. A gap without
   a hit permits caching only after the submitted read and a stable page stamp. */
typedef struct { uint64_t addr, rec, page; uint32_t v, on; } nvn_ub_word;
typedef struct { uint32_t v; uint16_t slot; uint8_t gap, hit; } nvn_ub_probe;
NVN_STATIC_ASSERT(sizeof(nvn_ub_word) == 32 && offsetof(nvn_ub_word, v) == 24 &&
                  sizeof(nvn_ub_probe) == 8 && offsetof(nvn_ub_probe, hit) == 7, "NVN submitted word");
typedef nvn_ub_probe nvn_ub_word_fn(const nvn_ub_gaps *gaps, const nvn_ub_word words[128], uint64_t epoch,
                                    uint64_t lim, uint64_t addr, uint64_t rec, uint64_t page);
/* Borrow count disjoint destination ranges sorted by buffer offset. Return
   the insertion index, or SIZE_MAX if the batch must be emitted first. */
typedef size_t nvn_ub_slot_fn(const nvn_bank_range *held, size_t count, uint64_t at, uint64_t size);
/* NVN command barrier. The recording thread retains all handles and epochs.
   A repeat is valid only for the same fragment barrier command and work epoch. */
enum { NVN_BARRIER_FULL, NVN_BARRIER_FRAGMENTS, NVN_BARRIER_REPEAT };
typedef int nvn_game_barrier_fn(int32_t bits, int enabled, int same_full_cmd, int other_work,
                                int unchanged_since_full, int repeat_fragment);
/* One mesh argument scan. SIZE_MAX selects a retained END-terminated stream.
   The command addresses identify draws in that recording. The output holds
   up to 256 items and is borrowed only until return. */
typedef struct { const void *op; uint64_t indirect; int32_t max, stride; } nvn_mesh_item;
typedef struct { const uint8_t *at; uint32_t stop_op; uint16_t count; uint8_t why, pad; } nvn_mesh_scan;
NVN_STATIC_ASSERT(sizeof(nvn_mesh_item) == 24 && offsetof(nvn_mesh_item, indirect) == 8 &&
                  sizeof(nvn_mesh_scan) == 16 && offsetof(nvn_mesh_scan, why) == 14, "NVN mesh scan");
typedef nvn_mesh_scan nvn_mesh_scan_fn(const uint8_t *stream, size_t limit, const uint8_t kinds[256],
                                       nvn_mesh_item items[256], uint64_t most_bytes);
/* Exclusive output for count triples of u64 {source offset, destination offset, size}.
   One triple per mesh draw record, copying the selected count word only. */
typedef void nvn_mesh_copies_fn(void *out, uint32_t count, uint64_t src, uint64_t dst, uint32_t stride, uint32_t word);
/* Only draws with both address fields zero can join a compute fallback batch. */
typedef int nvn_mesh_direct_fn(const uint8_t *payload, uint32_t bytes);
/* Borrow the last fragment stage's eight output flags and component masks.
   The dynamic-state signature has six bits per target. */
typedef uint64_t nvn_fragment_mask_fn(const uint8_t stores[8], const uint8_t components[8]);
/* Immutable host data indexed by the low byte of nvn_va_st. Borrow for one
   batch of attributes. vk holds VkFormat and kind holds Shader::AttributeType. */
typedef struct { uint8_t vk[256], kind[256]; } nvn_vertex_formats;
NVN_STATIC_ASSERT(sizeof(nvn_vertex_formats) == 512 && offsetof(nvn_vertex_formats, kind) == 256, "NVN vertex formats");
typedef const nvn_vertex_formats *nvn_vertex_formats_fn(void);
/* Six exclusive aligned u32 outputs per complete quad, at most 2^22 quads.
   Borrow four submitted indices per quad (unit 1, 2 or 4), or NULL for first + i. */
typedef void nvn_quad_indices_fn(uint32_t *out, const uint8_t *raw, uint32_t quads, uint32_t unit, uint32_t first);
/* Indirect snapshot of (records - 1) * stride + 20 bytes, at most 16 MiB.
   Return the required index count, or zero to skip an empty or oversized draw. */
typedef uint32_t nvn_u8_extent_fn(const uint8_t *src, uint32_t records, uint32_t stride);
/* Borrow count submitted bytes and a separate write-only stream reservation
   for count aligned u16 indices, at most 2^24. */
typedef void nvn_u8_widen_fn(uint16_t *out, const uint8_t *src, uint32_t count, uint32_t restart);
/* Complete packed domains of nvn_blend_st, nvn_ds_st and nvn_poly_st.
   The renderer reads the bit fields. Restart uses Vulkan topology 0..10. */
typedef struct {
    uint8_t factor[128], op[8], compare[16], stencil[16];
    uint8_t cull[4], front[2], polygon[4], restart[11];
} nvn_draw_maps;
NVN_STATIC_ASSERT(sizeof(nvn_draw_maps) == 189 && offsetof(nvn_draw_maps, compare) == 136 &&
                  offsetof(nvn_draw_maps, cull) == 168 && offsetof(nvn_draw_maps, restart) == 178, "NVN draw maps");
/* Program pick after the two recent programs missed. Borrow 16 attributes and 8 colour types (NULL for compute). */
typedef uint64_t nvn_pick_key_fn(uint64_t serial, int count, const uint32_t attributes[16], const uint8_t *colors);
/* One recent draw. The renderer owns the program and checks readiness, kind,
   serial, vertex count and epochs. Pass texture generations only after a rebind
   whose answers all use direct graphics slots. Nothing is retained. */
typedef struct {
    nvn_prog prog;
    uint32_t vattr[16];
    uint8_t ct[8];
    uint64_t tex_gen[8];
    uint32_t amask;
    int32_t nvattr;
} nvn_pick_inputs;
typedef int32_t nvn_match_pick_fn(const nvn_pick_inputs *saved, const nvn_prog *prog, const uint32_t attributes[16],
                                  const uint8_t colors[8], const uint64_t *textures);
/* Numeric inputs to dynamic state. Only the renderer reads C bit fields.
   The raster window is the same one as nvn_state_run_fn. Formats are eight
   native 32-bit words. A hit returns 1 without writing next. On a miss
   (including a NULL previous key) fill next and return 0. No retained pointers. */
typedef struct { float fp[13]; uint32_t up[35]; } nvn_dynamic_key;
typedef struct { uint32_t target[9], polygon[5]; } nvn_dynamic_args;
NVN_STATIC_ASSERT(sizeof(nvn_dynamic_key) == 192 && offsetof(nvn_dynamic_key, up) == 52 &&
                  sizeof(nvn_dynamic_args) == 56 && offsetof(nvn_dynamic_args, polygon) == 36, "NVN dynamic inputs");
typedef int32_t nvn_dynamic_fn(nvn_dynamic_key *next, const nvn_dynamic_key *previous, const void *raster,
                               const nvn_dynamic_args *args, const void *formats);
/* Only on a dynamic miss. Write the 96-byte DynState prefix from the completed
   numeric key, before mod and device overrides. Clear rectangles clip both
   ends and write one 16-byte VkRect2D. No pointers survive either call. */
typedef void nvn_raster_values_fn(void *dst, const nvn_dynamic_key *key);
typedef void nvn_clear_rect_fn(void *dst, const int32_t scissor[4], uint32_t width, uint32_t height);
/* NVN2 stage package. A zero end rejects the control before any area read.
   The key borrows the entire control and exactly end initialized area bytes. */
typedef uint32_t nvn_stage_end_fn(const uint8_t control[0xd8]);
typedef uint64_t nvn_code_key_fn(const uint8_t control[0xd8], const uint8_t *area, uint32_t end);
/* Parsed fields after control_end and a complete area read. The renderer copies
   the primitive header before releasing the area. UINT32_MAX means absent. */
typedef struct {
    uint32_t length, c1, local[3], shared_memory, local_memory, rejected_local, prim_at;
    uint16_t stage, mesh_threads, payload_bytes, max_primitives, max_vertices;
    uint8_t topology, early;
} nvn_stage_info;
NVN_STATIC_ASSERT(sizeof(nvn_stage_info) == 48 && offsetof(nvn_stage_info, stage) == 36 &&
                  offsetof(nvn_stage_info, early) == 47, "NVN stage metadata layout");
typedef nvn_stage_info nvn_stage_info_fn(const uint8_t control[0xd8], const uint8_t *area, uint32_t end);
typedef struct { uint64_t lo, hi; } nvn_pool_bounds;
typedef struct { nvn_bank_range entries[3]; } nvn_pointer_table;
NVN_STATIC_ASSERT(sizeof(nvn_pool_bounds) == 16 && sizeof(nvn_pointer_table) == 48, "NVN pointer table layout");
/* Borrow 16 storage bindings for one stage. read fills at most 256 bytes synchronously.
   pool returns the exclusive end together with the start, or two zeros on a miss. */
typedef nvn_pointer_table nvn_pointer_table_fn(const nvn_p_bind_buf storage[16], int stage, uint32_t limit,
                                               int (*read)(uint64_t, void *, uint64_t), uint64_t (*guest)(uint64_t),
                                               nvn_pool_bounds (*pool)(uint64_t));
enum { NVN_WAIT_UNMET, NVN_WAIT_READY, NVN_WAIT_RECAPTURE, NVN_WAIT_SKIP, NVN_WAIT_CHECK_CAPTURE };
typedef struct { uint32_t have, action; } nvn_wait_result;
/* Read once per attempt. Only a met, suspendable wait may need a fresh capture. */
typedef nvn_wait_result nvn_wait_fn(const uint8_t *payload, uint32_t bytes, uint32_t (*read)(uint64_t),
                                    int (*recapture)(uint64_t));
typedef void (*nvn_condition_read)(const void *context, uint64_t first, uint64_t second, nvn_p_render_cond *words);
/* Each report is three words (buffer index, byte offset, address), borrowed only during append. */
typedef int (*nvn_append_reports)(void *list, const uint64_t *words, size_t count);
typedef struct { uint64_t addr, seq; } nvn_report_slot;
/* Make reports at or after (cb, offset) visible in order, preserving guest write bookkeeping. */
typedef uint64_t nvn_report_visible_fn(nvn_report_slot *slots, uint64_t *seq, const uint64_t *words, size_t count,
                                       uint64_t cb, uint64_t offset, uint64_t visible, int (*read)(uint64_t, void *, uint64_t),
                                       int (*write)(uint64_t, const void *, uint64_t));
/* Close the run before sampling the clock. Guest writes stay with replay. */
typedef nvn_query_run nvn_counter_fn(void *state, uint64_t type, uint64_t samples, nvn_counter_clock *clock,
                                     uint64_t anchor, uint64_t (*ticks)(void), uint64_t words[2]);
typedef void nvn_reset_counter_fn(void *state, uint64_t *samples, const uint8_t *payload, uint32_t bytes, uint64_t value,
                                  void (*retire)(uint64_t first, uint64_t count, uint64_t value));
/* One pending run. An address of zero retires the queries without publishing. */
typedef struct {
    uint64_t addr, ts, first, n;
    uint64_t value, part;   /* submission timeline and recording number */
    uint64_t color, seq;
} nvn_query_report;
typedef struct {
    uint64_t real, zero, unknown, stale, lag, sum, small, creal, czero, fell_back;
} nvn_query_stats;
typedef struct { size_t ready; uint64_t latest; } nvn_query_result;
/* Retry missing mapped copies only after their submission completes. */
typedef void (*nvn_query_retry)(uint64_t first, size_t n, uint64_t *pairs);
/* The collector lends contiguous reports and their private scratch pairs.
   A null retry means a direct pool read. A null writer selects RX_VK_OCC_DRY. */
typedef nvn_query_result nvn_query_publish_fn(const nvn_query_report *reports, size_t count, uint64_t *pairs,
                                             size_t queries, uint64_t done, uint64_t part, const nvn_report_slot *slots,
                                             nvn_query_stats *stats, int (*read)(uint64_t, void *, uint64_t),
                                             int (*write)(uint64_t, const void *, uint64_t), nvn_query_retry retry);
/* Optional mkwvk_nvn_replay_v2. v1 used different callback signatures.
   The host owns this immutable table for the process. Each call borrows
   disjoint state and command bytes for its duration. */
typedef struct {
    /* NvnState.blend through vbuf, 552 bytes. */
    void (*inputs)(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
    /* cs_push[1024] and cs_push_n. Returns bytes written, zero for no change. */
    uint32_t (*push)(uint8_t *dst, uint32_t *used, const uint8_t *payload, uint32_t bytes);
    /* NvnState.viewport through copy_stride, 352 bytes. */
    void (*raster)(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
    /* NvnState.tex through img, bind_gen and tex_gen. Returns stage for logging, -1 for a pool. */
    int32_t (*handles)(void *dst, uint64_t *generation, uint64_t *stages, uint32_t op,
                       const uint8_t *payload, uint32_t bytes);
    /* NvnState.ubo and ssbo, bind_gen and ssbo_gen. Returns a changed UBO stage or -1. */
    int32_t (*buffers)(void *dst, uint64_t *generation, uint64_t *storage_gen, uint32_t op,
                       const uint8_t *payload, uint32_t bytes);
    /* A snapshot must be noted on real replay even on a descriptor cache hit. */
    nvn_program_update (*program)(nvn_prog *dst, uint64_t *generation, uint32_t was_bound,
                                  const uint8_t *payload, uint32_t bytes);
    void (*targets)(nvn_p_set_rt *dst, uint64_t *serial, const uint8_t *payload, uint32_t bytes);
    /* A live condition borrows the caller's reader once for both words.
       Only real replay requests the resolved operands for its diagnostic ring. */
    uint32_t (*condition)(nvn_p_render_cond *out, const uint8_t *payload, uint32_t bytes,
                          const void *context, nvn_condition_read read);
    nvn_p_update_ub (*update)(const uint8_t *payload, uint32_t bytes);
    uint32_t (*signal)(const nvn_p_signal *cmd, uint32_t *queued, uint32_t first,
                       int (*read)(uint64_t, void *, uint64_t));
    /* Called in submission order, only on the threaded renderer path. */
    int (*capture_submit)(const uint64_t *handles, int n, void *list, nvn_append_reports append);
    int (*capture_signal)(uint64_t gpu, uint32_t value);
    int (*capture_pending)(void);
    /* Return a word offset into count sorted (buffer, offset, address) triples. */
    size_t (*report_first)(const uint64_t *words, size_t count, uint64_t cb, uint64_t offset);
    /* Copy modulo the ring size. Clear only a completed, contiguous range. */
    void (*query_copy)(uint64_t *pairs, const volatile uint64_t *ring, uint64_t first, size_t count);
    void (*query_clear)(volatile uint64_t *pairs, size_t count);
    /* Replay owns 2^14 slots. Reports sharing a slot evict one another. */
    uint64_t (*report_next)(nvn_report_slot *slots, uint64_t *seq, uint64_t addr);
    /* Exclusive NvnState tail at occ_next. Replay owns the pool and pending queue. */
    int (*query_begin)(void *state, uint64_t bounds[2], uint64_t next, uint64_t oldest_open, uint64_t (*oldest_queued)(void));
    void (*query_reset)(void *state, int begin);
    int (*query_take)(void *state, int color, int (*count_color)(void));
    /* Bytes consumed by the planner. SIZE_MAX denotes an END-terminated handle. */
    size_t (*plan_counters)(void *state, uint64_t *samples, const uint8_t *p, size_t limit);
    nvn_report_visible_fn *report_visible;
    nvn_query_publish_fn *query_publish;
    size_t (*query_span)(const nvn_query_report *reports, size_t count, size_t known);
    /* A fresh DrawArgs through first_task. The query and op stay in C++. */
    void (*draw_args)(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
    /* Return the indirect address, or zero for a direct dispatch. */
    uint64_t (*dispatch_args)(uint32_t groups[3], uint32_t op, const uint8_t *payload, uint32_t bytes);
    /* A null destination tests the clear masks for the part planner. */
    int (*clear)(void *dst, uint32_t op, const uint8_t *payload, uint32_t bytes);
    nvn_counter_fn *counter;
    nvn_reset_counter_fn *reset_counter;
    nvn_wait_fn *wait;
    nvn_clear_buffer_fn *clear_buffer;
    nvn_copy_cpu_fn *copy_cpu;
    nvn_fill_cpu_fn *fill_cpu;
    nvn_copy_layout_fn *copy_layout;
    nvn_copy_region_fn *copy_region;
    nvn_clear_area_fn *clear_area;
    nvn_copy_action_fn *copy_action;
    nvn_bc_copy_fn *bc_copy;
    nvn_texels_fn *texels;
    nvn_vk_format_fn *format;
    nvn_swizzle_fn *swizzle;
    nvn_view_range_fn *view_range;
    nvn_texture_key_fn *texture_key;
    nvn_view_format_fn *view_format;
    nvn_buffer_view_fn *buffer_view;
    nvn_sampler_fn *sampler;
    nvn_handle_bank_fn *handle_bank;
    nvn_constant_bank_fn *constant_bank;
    nvn_pointer_table_fn *pointer_table;
    nvn_control_layout_fn *control_layout;
    nvn_bank_word_fn *bank_word;
    nvn_sampler_store_fn *sampler_store;
    nvn_texture_store_fn *texture_store;
    nvn_texture_answer_fn *texture_answer;
    nvn_handle_table_fn *handle_table;
    nvn_bank_range_fn *bank_range;
    nvn_pick_key_fn *pick_key;
    nvn_stage_end_fn *stage_end;
    nvn_code_key_fn *code_key;
    nvn_stage_info_fn *stage_info;
    nvn_handle_pair_fn *handle_pair;
    nvn_inline_range_fn *inline_range;
    nvn_user_words_fn *user_words;
    nvn_ub_gap_fn *ub_gap;
    nvn_ub_word_fn *ub_word;
    nvn_ub_slot_fn *ub_slot;
    nvn_game_barrier_fn *game_barrier;
    nvn_mesh_scan_fn *mesh_scan;
    nvn_mesh_copies_fn *mesh_copies;
    nvn_mesh_direct_fn *mesh_direct;
    nvn_fragment_mask_fn *fragment_mask;
    nvn_vertex_formats_fn *vertex_formats;
    nvn_quad_indices_fn *quad_indices;
    const nvn_draw_maps *draw_maps;
    /* Vulkan topology for NVN primitives 0..14. Entry 15 rejects out-of-range values. */
    const int8_t *topology;
    nvn_buffer_run_fn *buffer_run;
    nvn_handle_run_fn *handle_run;
    nvn_state_run_fn *state_run;
    nvn_match_pick_fn *match_pick;
    nvn_descriptor_run_fn *descriptor_run;
    nvn_dynamic_fn *dynamic;
    nvn_raster_values_fn *raster_values;
    nvn_clear_rect_fn *clear_rect;
    size_t draw_maps_bytes;   /* Reject a host with only the old blend/depth tables. */
    nvn_u8_extent_fn *u8_extent;
    nvn_u8_widen_fn *u8_widen;
} nvn_replay_ops;
/* Standalone replay test extracts have no renderer logger. */
#define NVN_ROUTE(member, ops) (ops)
typedef void (*nvn_install_replay_fn)(const nvn_replay_ops *, size_t);
typedef struct { int32_t first, n; NVNbufferRange r[16]; } nvn_p_bind_vbuf;
/* src: deferred binds keep the game's handle array (guest address) and read it at submit; 0: immediate */
typedef struct { int32_t stage, first, n, pad_; uint64_t src; uint64_t h[32]; } nvn_p_bind_handles;
/* deferred uniform / storage buffer ranges: read from the game's array (src, guest address) at submit */
typedef struct { int32_t ssbo, stage, first, n; uint64_t src; NVNbufferRange r[16]; } nvn_p_bind_bufs;
typedef struct { int32_t face, value_mask, mask, ref, which; } nvn_p_stencil;   /* which: 0 value mask 1 write mask 2 reference */
typedef struct { float factor, units, clamp; } nvn_p_poly_offset;
typedef struct { int32_t prim, first, count, base_instance, instances; } nvn_p_draw;
typedef struct { int32_t prim, itype, count, base_vertex, base_instance, instances; uint64_t ibuf; } nvn_p_draw_idx;
typedef struct { int32_t x, y, z, pad; } nvn_p_dispatch;
typedef struct { const nvn_dpool *pool; } nvn_p_set_pool;
typedef struct { uint64_t buf; const nvn_tex *tex; nvn_view view; uint8_t has_view; NVNcopyRegion r; int32_t flags; } nvn_p_copy_bt;   /* buffer <-> texture */
typedef struct { const nvn_tex *src, *dst; nvn_view sv, dv; uint8_t has_sv, has_dv; NVNcopyRegion sr, dr; int32_t flags; } nvn_p_copy_tt;
typedef struct { const nvn_tex *tex; nvn_view view; uint8_t has_view, is_uint; NVNcopyRegion r; int32_t mask; union { float f[4]; uint32_t u[4]; } c; } nvn_p_clear_tex;
typedef struct { int64_t stride; } nvn_p_copy_stride;
typedef struct { float rgba[4]; } nvn_p_blend_color;
typedef struct { uint64_t type, addr; } nvn_p_counter;
#define NVN_COUNTER_WRITTEN (1ull << 32)   /* (type: the report's counter word is in memory already: a clear flag, host/nvn_native.c) */
typedef struct { uint64_t src, dst, size; } nvn_p_copy_bb;
/* (longshot) compute push constants: the bytes at offset in the compute driver bank's push area */
typedef struct { uint32_t offset, size; /* data follows */ } nvn_p_push_const;
typedef struct { int32_t enable, index; } nvn_p_restart;
/* (mkw-recomp) indirect draws: up to max draws of `stride`-byte arguments at `indirect` (indexed: count, instances,
   first index, base vertex, base instance; arrays: count, instances, first, base instance), as many as the 32-bit
   value at count_addr says when there is one; read at replay, after the GPU's writes there reached guest memory */
typedef struct { int32_t indexed, prim, itype, max, stride, pad; uint64_t ibuf, indirect, count_addr; } nvn_p_draw_indirect;
typedef struct { uint64_t addr; } nvn_p_dispatch_indirect;   /* three 32-bit group counts */
/* DrawMeshTasks (x, y, z: the call's arguments as they are), DrawMeshTasksIndirect (indirect, max 1),
   MultiDrawMeshTasksIndirectCount (indirect, count_addr, max, stride) */
typedef struct { int32_t x, y, z, max, stride, kind; uint64_t indirect, count_addr; } nvn_p_draw_mesh;

/* ---- the API layer's services the replay uses (hos/nvn_native.c) ---- */
/* host pointer of a GPU address (virtual pools resolved through their page table); null when not mapped */
uint8_t *nvn_gpu_host(uint64_t gpu);
/* how many bytes from gpu on are contiguous in host memory (at most n) */
uint64_t nvn_gpu_contiguous(uint64_t gpu, uint64_t n);
/* the guest address of a GPU address (0: not mapped) */
uint64_t nvn_gpu_guest(uint64_t gpu);
/* copies n bytes at a GPU address (page by page for virtual pools); 0 when part of it is not mapped */
int nvn_gpu_read(uint64_t gpu, void *dst, uint64_t n);
int nvn_gpu_write(uint64_t gpu, const void *src, uint64_t n);
/* the texture currently living at a storage address (the game re-initialises transient targets every frame at the
   same memory without registering them again): 1 and *out when there is one */
int nvn_tex_live_at(uint64_t gpu, nvn_tex *out);
/* NVN_DEPTH_MODE_NEAR_IS_MINUS_W (GL clip z) was selected */
int nvn_depth_minus_w(void);

/* ---- the replay (gpu/render/rx_nvn.cpp) ---- */
/* the recordings of a submit, in order (handles: host pointers of NOP_BEGIN records), replayed now */
void rx_nvn_submit(const uint64_t *handles, int n);
/* (the same with the queue it came from: the game's queues have their own state and order each other with events) */
void rx_nvn_submit_q(const uint64_t *handles, int n, uint64_t queue);
/* fence value of everything submitted so far; waits until the GPU reached a fence (1: reached, 0: timed out) */
uint64_t rx_nvn_fence(void);
uint64_t rx_nvn_fence_q(uint64_t queue);   /* (longshot) a fence of one queue */
/* submits and presents queued so far / replayed so far (recordings released after a submit stay until it replayed) */
uint64_t rx_nvn_pushed(void);
uint64_t rx_nvn_replayed(void);
int rx_nvn_wait(uint64_t fence, uint64_t timeout_ns);
int rx_nvn_skip_tail_wait(uint64_t fence, uint64_t timeout_ns);   /* (HOS_FRAME_SKIP_TAIL: -1 without the Vulkan renderer) */
/* (the threaded web build) waits while a render target writeback not in guest memory yet will write [p, p + n): the
   game's memcpy reads the targets it copies with the CPU through this, so fences need not wait for them */
void rx_wait_writebacks_reading(const void *p, uint64_t n);
void rx_nvn_finish(void);
/* a window texture to the screen (crop: x, y, w, h; w = 0 whole) */
void rx_nvn_present(const nvn_tex *t, const int crop[4]);
/* texture / sampler descriptor registrations (copies are taken) */
void rx_nvn_register_texture(int id, const nvn_tex *t, const nvn_view *v);
void rx_nvn_register_sampler(int id, const nvn_samp_par *p);
void rx_nvn_set_texture_pool_size(int n);
/* objects that went away: what the replay made for them can go */
void rx_nvn_texture_released(const nvn_tex *t);
void rx_nvn_texture_created(const nvn_tex *t);
void rx_nvn_program_released(const nvn_prog *p);
/* (longshot) a program was given its shaders (the Vulkan back end loads what it kept for it; WebGPU: nothing) */
void rx_nvn_program_created(const nvn_prog *p);
/* CPU reads / writes of a texture (ReadTexels / WriteTexels) */
void rx_nvn_read_texels(const nvn_tex *t, unsigned level, unsigned layer0, const NVNcopyRegion *r, uint8_t *dst,
                        size_t row, size_t img);
void rx_nvn_write_texels(const nvn_tex *t, unsigned level, unsigned layer0, const NVNcopyRegion *r, const uint8_t *src,
                         size_t row, size_t img);
/* the CPU is about to read memory the GPU may have written: GPU results there go to guest memory now */
void rx_nvn_invalidate(uint64_t gpu, uint64_t size);
void rx_nvn_pool_created(uint64_t gpu, uint64_t size);   /* (the Vulkan back end imports it early; WebGPU: nothing) */
/* virtual pages [gpu, gpu + size) mapped now are about to be unmapped or remapped: what the GPU drew into textures
   there goes into their memory first (the Vulkan back end; WebGPU: nothing) */
void rx_nvn_vmap_changing(uint64_t gpu, uint64_t size);
/* the CPU set an event's value (nvnEventSignal): in order with the submits, for the GPU's waits on it */
void rx_nvn_event_signal(uint64_t gpu, uint32_t value);

#ifdef __cplusplus
}
#endif
