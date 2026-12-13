/* Compare the runtime entry points to the stand-alone C implementation, including C bitfields. */
#include "gpu/render/rx_nvn.h"
#include <stdio.h>
#include <limits.h>

#define LS_NVN_C
#define nvn_fmt_bpb ref_format
#define nvn_tex_layout ref_layout
#define nvn_tex_linear_stride ref_stride
#define nvn_tex_level_offset ref_offset
#define nvn_tex_level_tiles ref_tiles
uint32_t ref_stride(const nvn_texdesc *d);
#include "../../nvn_layout.c"
#undef nvn_fmt_bpb
#undef nvn_tex_layout
#undef nvn_tex_linear_stride
#undef nvn_tex_level_offset
#undef nvn_tex_level_tiles

static int compare(nvn_texdesc d, unsigned level) {
    nvn_texlayout a, b;
    unsigned ah, ad, bh, bd;
    memset(&a, 0x5a, sizeof a);
    memset(&b, 0x5a, sizeof b);
    ref_layout(&d, &a);
    ref_tiles(&d, level, &ah, &ad);
    uint64_t off = ref_offset(&d, level);
#if LS_MUTANT == 1
    d.pkg_block_h = 0;
#endif
    nvn_tex_layout(&d, &b);
    nvn_tex_level_tiles(&d, level, &bh, &bd);
    if (memcmp(&a, &b, offsetof(nvn_texlayout, tileD) + sizeof a.tileD) || ref_stride(&d) != nvn_tex_linear_stride(&d) ||
        off != nvn_tex_level_offset(&d, level) || ah != bh || ad != bd) {
        fprintf(stderr, "layout mismatch: fmt=%d target=%d %ux%ux%u flags=%x samples=%d pkg=%d levels=%u level=%u stride=%u\n",
                d.format, d.target, d.width, d.height, d.depth, d.flags, d.samples, d.pkg_block_h, d.levels, level, d.stride);
        return 1;
    }
    return 0;
}

static uint32_t next(void) {
    static uint32_t state = 0x8c17;
    state = state * 1664525u + 1013904223u;
    return state ^ (state >> 16);
}

int main(void) {
    for (int id = -1; id <= 0x9d; ++id) {
        int aw, ah, bw, bh;
        int bytes = ref_format(id, &aw, &ah);
        if (nvn_fmt_bpb(id, &bw, &bh) != bytes || aw != bw || ah != bh ||
            nvn_fmt_bpb(id, NULL, NULL) != bytes) return 1;
    }
    const int flags[] = {0, 0x200, 0x10, 0x40, 0x50, 0x240};
    const int samples[] = {0, 1, 2, 4, 8, 16};
    const unsigned edge[] = {0, 1, 7, 8, 9, 31, 32, 33, 63, 64, 65, 160, 257, 0x40000001, UINT_MAX};
    for (int target = -1; target <= 11; ++target) {
        for (int pkg = -128; pkg < 128; ++pkg) {
            nvn_texdesc d = {.target = target, .format = 0x41, .width = 131, .height = 160, .depth = 36,
                             .levels = 9, .pkg_block_h = pkg, .swizzle_a = 7};
            if (compare(d, 1)) return 1;
        }
    }
    for (int i = 0; i < 32768; ++i) {
        nvn_texdesc d = {0};
        d.target = (int)(next() % 13) - 1;
        d.format = (int)(next() % 160) - 1;
        d.flags = flags[next() % 6];
        d.samples = samples[next() % 6];
        d.width = i % 3 ? edge[next() % 15] : next();
        d.height = edge[next() % 15];
        d.depth = i % 7 ? edge[next() % 15] : next();
        d.levels = edge[next() % 15];
        d.stride = i % 5 ? 0 : next();
        d.pkg_block_h = i % 2 ? (int)(next() % 256) - 128 : 0;
        d.swizzle_r = 5;
        if (compare(d, edge[next() % 15])) return 1;
    }
    return 0;
}
