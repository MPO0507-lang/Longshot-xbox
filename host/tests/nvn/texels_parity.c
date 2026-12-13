/* CPU texel transfers. Compare checked spans and callback order, with no renderer. */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t x[32]; } Ctx;
typedef struct {
    uint64_t pad;
    nvn_tex tex;
    nvn_view view;
    NVNcopyRegion region;
    uint8_t bytes[8192];
} Guest;
typedef struct {
    uint64_t span, row, image, watched, marked;
    unsigned level, layer, n;
    char order[8], message[192];
} Result;
static Guest g;
static Result result;
static unsigned mappings;
static jmp_buf rejected;
#define ADDR(field) offsetof(Guest, field)
#define GP(a) ((uint8_t *)&g + (a))
#define G64(a) ((uint64_t)0)
#define CTX(p) ((const nvn_tex *)(p))
#define CVW(p) ((const nvn_view *)(p))
#define NVN_OBJ_MIN 1
static void note(char c) {
    if (result.n >= sizeof result.order - 1) abort();
    result.order[result.n++] = c;
}
static void *gw(uint64_t a, uint64_t size) {
    if (a == ADDR(bytes)) {
        if (!mappings++) result.span = size;
        if (size > sizeof g.bytes) { note('X'); longjmp(rejected, 1); }
    } else if (!((a == ADDR(tex) && size == sizeof g.tex) ||
                 (a == ADDR(region) && size == sizeof g.region) ||
                 (a == ADDR(view) && size == sizeof g.view))) abort();
    return GP(a);
}
static int env_on(const char *k) {
    if (strcmp(k, "RX_NVN_TEXELS_LOG")) abort();
    return 1;
}
static void die(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    vsnprintf(result.message, sizeof result.message, fmt, args);
    va_end(args);
    note('E');
    longjmp(rejected, 1);
}
static void hos_log(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    vsnprintf(result.message, sizeof result.message, fmt, args);
    va_end(args);
    note('L');
}
static void transfer(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *r, const uint8_t *data,
                     size_t row, size_t img) {
    if (t != &g.tex || r != &g.region || data != g.bytes) abort();
    result.level = level;
    result.layer = layer;
    result.row = row;
    result.image = img;
}
void rx_nvn_read_texels(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *r, uint8_t *data,
                        size_t row, size_t img) {
    transfer(t, level, layer, r, data, row, img);
    note('R');
}
void rx_nvn_write_texels(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *r, const uint8_t *data,
                         size_t row, size_t img) {
    transfer(t, level, layer, r, data, row, img);
    note('W');
}
static void watch_texels_source(const nvn_tex *t, const uint8_t *data, uint64_t n) {
    if (t != &g.tex || data != g.bytes) abort();
    result.watched = n;
    note('S');
}
void rx_nvn_write_texels_checked(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *r,
                                 const uint8_t *src, size_t row, size_t img, size_t size) {
    if (size != (r->width > 0 && r->height > 0 && t->d.format ? result.span : 0)) abort();
    rx_nvn_write_texels(t, level, layer, r, src, row, img);
}
static void mark(const uint8_t *data, size_t n) {
    if (data != g.bytes) abort();
    result.marked = n;
    note('M');
}

#define HOS_WRITTEN mark
#define NV(name) static void ref_##name(Ctx *c __attribute__((unused)))
#define texels ref_texels
#define texels_extent ref_texels_extent
#include "cut/nvn_cpu_texels.inc"
#undef texels_extent
#undef texels
#undef NV
#if LS_MUTANT == 1
#undef HOS_WRITTEN
#define HOS_WRITTEN(p, n) ((void)0)
#endif
#define NV(name) static void rust_##name(Ctx *c __attribute__((unused)))
#define A64_RUNTIME
#include "cut/nvn_cpu_texels.inc"

typedef void (*Call)(Ctx *);
static Result run(Call call, Ctx c) {
    memset(&result, 0, sizeof result);
    mappings = 0;
    if (!setjmp(rejected)) call(&c);
    return result;
}
int main(void) {
    for (unsigned i = 0; i < sizeof g.bytes; ++i) g.bytes[i] = i % 3 ? 0x7f : 0;
    static const int formats[] = {0, 1, 0x25, 0x41, 0x4c, 0x79, 0x86};
    static const Call ref[] = {ref_nvnTextureReadTexels, ref_nvnTextureReadTexelsStrided,
                               ref_nvnTextureWriteTexels, ref_nvnTextureWriteTexelsStrided};
    static const Call rust[] = {rust_nvnTextureReadTexels, rust_nvnTextureReadTexelsStrided,
                                rust_nvnTextureWriteTexels, rust_nvnTextureWriteTexelsStrided};
    Ctx c = {.x = {ADDR(tex), ADDR(view), ADDR(region), ADDR(bytes), [30] = 123}};
    ref_nvnTextureFlushTexels(&c);
    ref_nvnTextureInvalidateTexels(&c);
    rust_nvnTextureFlushTexels(&c);
    rust_nvnTextureInvalidateTexels(&c);
    unsigned successful = 0, errors = 0, outside = 0, avoided = 0;
    for (unsigned i = 0; i < 2048; ++i) {
        g.tex.d.format = formats[i % 7];
        g.region = (NVNcopyRegion){.width = (int)(i % 31) - 1, .height = (int)(i % 19) - 1, .depth = (int)(i % 5) - 1};
        g.view = (nvn_view){.set_levels = !!(i & 1), .base_level = 7, .set_layers = !!(i & 2), .min_layer = 533,
                            .set_format = !!(i & 4), .format = g.tex.d.format + !!(i & 8)};
        c.x[1] = i & 16 ? ADDR(view) : 0;
        c.x[4] = i & 32 ? 0 : i & 64 ? 153 : i & 128 ? UINT64_MAX : 65536;
        c.x[5] = i & 256 ? 0 : i & 512 ? UINT64_MAX : 3072;
        for (int j = 0; j < 4; ++j) {
            Result a = run(ref[j], c);
            unsigned before = mappings;
            Result b = run(rust[j], c);
            if (memcmp(&a, &b, sizeof a)) {
                fprintf(stderr, "transfer %u/%d: expected %s span %llu, saw %s span %llu\n", i, j,
                        a.order, (unsigned long long)a.span, b.order, (unsigned long long)b.span);
                return 1;
            }
            if (b.order[0] == 'E') ++errors;
            else if (b.order[0] == 'X') ++outside;
            else {
                if (strcmp(b.order, j < 2 ? "LRM" : "LWS") || (j < 2 ? b.marked != b.span : b.watched != b.image)) return 1;
                if (before != 3 || mappings != 1) {
                    fprintf(stderr, "data translations C %u Rust %u\n", before, mappings);
                    return 1;
                }
                ++successful;
                avoided += before - mappings;
            }
        }
    }
    g.tex.d.format = 0x25;
    g.region = (NVNcopyRegion){.width = 1, .height = 1, .depth = 1};
    c.x[1] = c.x[3] = 0;
    for (int j = 0; j < 4; ++j) {
        Result missing = run(rust[j], c);
        if (strcmp(missing.order, "E") || strcmp(missing.message, "missing texel transfer data")) return 1;
    }
    printf("CPU texels: %u completed, %u errors, %u outside, %u diagnostic translations avoided\n",
           successful, errors, outside, avoided);
    return successful && errors && outside ? 0 : 1;
}
