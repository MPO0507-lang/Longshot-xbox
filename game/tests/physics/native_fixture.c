/* The production EPA adapter over synthetic memory at the lift ABI's fixed guest-window base. */
#ifndef _WIN32
#define _GNU_SOURCE
#endif
#include <stdio.h>
#include <stdlib.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#endif
#include "native_hook.h"

uint64_t hos_image_base, hos_image_end, hos_main_base, hos_main_size;
static uint8_t dirty[A64_DIRTY_BYTES], gpu_pages[A64_DIRTY_PAGES / 8];
uint8_t *a64_dirty_at = dirty, *a64_gpu_pages_at = gpu_pages;
extern const uint64_t physics_native_layout[];
void native_physics_epaBox(Ctx *c, A64Fn body);

#define CHECK(ok) do { if (!(ok)) { printf("%d: %s\n", __LINE__, #ok); exit(1); } } while (0)

static void map_guest(uint64_t address) {
    const size_t size = 0x10000;  /* Windows' allocation granularity */
    void *base = A64_PTR(address & ~((uint64_t)size - 1));
#ifdef _WIN32
    void *p = VirtualAlloc(base, size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
#else
    void *p = mmap(base, size, PROT_READ | PROT_WRITE,
                   MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
#endif
    CHECK(p == base);
}

static unsigned declines;
static void fallback(A64_NOESC Ctx *c) { (void)c; declines++; }

int physics_native_case(const char *mode) {
    (void)mode;
    const uint64_t initial = physics_native_layout[0];
    const uint64_t box = 0x20ff0;  /* 16 bytes on either side of the page boundary */
    const uint64_t first = A64_DIRTY_AT(box), last = A64_DIRTY_AT(box + 31);
    const uint32_t bound[4] = {0x3f800000, 0x40000000, 0x40400000, 0x40800000};
    const uint32_t want[8] = {
        bound[0], bound[1], bound[2], bound[3], 0xbf800000, 0xc0000000, 0xc0400000, 0xc0800000
    };
    unsigned char sentinel[34];
    memset(sentinel, 0x55, sizeof sentinel);
    map_guest(initial);
    map_guest(box);
    memcpy(A64_PTR(initial), bound, sizeof bound);
    Ctx c = {0};  /* count 0 returns the initial bounds without reading points or a transform */
    c.x[3] = box;
    memcpy(A64_PTR(box - 1), sentinel, sizeof sentinel);
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 0 && !memcmp(A64_PTR(box), want, sizeof want));
    CHECK(*A64_PTR(box - 1) == 0x55 && *A64_PTR(box + 32) == 0x55);
    CHECK(!dirty[first] && !dirty[last]);

    gpu_pages[last >> 3] |= (uint8_t)(1u << (last & 7));  /* only the second page has a GPU mapping */
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 0 && !memcmp(A64_PTR(box), want, sizeof want));
    CHECK(dirty[first] == 1 && dirty[last] == 1 && !dirty[first - 1] && !dirty[last + 1]);

    memcpy(A64_PTR(box - 1), sentinel, sizeof sentinel);
    dirty[first] = dirty[last] = 0;
    hos_image_base = box + 31;
    hos_image_end = hos_image_base + 1;
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 1 && !memcmp(A64_PTR(box - 1), sentinel, sizeof sentinel));
    hos_image_base = hos_image_end = 0;
    hos_main_base = box;
    hos_main_size = 1;
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 2 && !memcmp(A64_PTR(box - 1), sentinel, sizeof sentinel));
    CHECK(!dirty[first] && !dirty[last]);

    c.x[3] = NH_SPACE_END - 16;
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 3);
    c.x[3] = UINT64_MAX - 15;
    native_physics_epaBox(&c, fallback);
    CHECK(declines == 4);
    return 0;
}
