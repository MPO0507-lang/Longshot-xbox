/* Device handle calls (host/nvn_native.c, cut) on the SDK's boundary values: Castle Town's guard house passes texture
   -1 and sampler 264, which the SDK answers UINT64_MAX (a range check stopped the game); texture 0 is 0 whatever the
   sampler; only x0 changes. */
#include "../../nvn_records.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
typedef struct GuestContext { uint64_t x[32], pc, vreg[32][2]; } Ctx;
#define I(i) ((int)c->x[i])
#define U64(i) c->x[i]
#define RET(v) (c->x[0] = (uint64_t)(v))
#define NV(name) static void n_##name(Ctx *c, void *unused)
#include "cut/nvn_texture_handle.inc"
static const nvn_impl entries[] = {
#include "cut/nvn_register_entries.inc"
};
int main(void) {
    static const struct { uint64_t texture, sampler, expected; } cases[] = {
        {0xffffffff, 264, UINT64_MAX}, {0, 264, 0}, {0, 0xffffffff, 0}, {1, 264, 0x10800001}, {0xfffff, 0xfff, 0xffffffff},
        {0x100000, 264, 0x10900000}, {0xfffffffe, 264, UINT64_MAX - 1}, {1, 0xffffffff, UINT64_C(0xfffffffffff00001)},
        {0x80000000, 0, UINT64_C(0xffffffff80000000)}, {1, 0x80000000, UINT64_C(0xfff8000000000001)},
        {0xfeedface00000000, 264, 0}, {0x12345678ffffffff, 264, UINT64_MAX}, {1, 0xfeedface00000108, 0x10800001}};
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) {
        const uint64_t id = (uint64_t)(int32_t)cases[i].texture;
        const uint64_t device = UINT64_C(0xfeedface12345678);
        const struct { const char *name; void (*reference)(Ctx *, void *); uint64_t expected; } calls[] = {
            {"nvnDeviceRegisterFastClearColor", n_nvnDeviceRegisterFastClearColor, 0},
            {"nvnDeviceRegisterFastClearColori", n_nvnDeviceRegisterFastClearColori, 0},
            {"nvnDeviceRegisterFastClearColorui", n_nvnDeviceRegisterFastClearColorui, 0},
            {"nvnDeviceRegisterFastClearDepth", n_nvnDeviceRegisterFastClearDepth, 0},
            {"nvnDeviceGetImageHandle", n_nvnDeviceGetImageHandle, id},
            {"nvnDeviceGetTextureHandle", n_nvnDeviceGetTextureHandle, cases[i].expected},
            {"nvnDeviceGetTexelFetchHandle", n_nvnDeviceGetTexelFetchHandle, id},
            {"nvnDeviceGetSeparateTextureHandle", n_nvnDeviceGetSeparateTextureHandle, id},
            {"nvnDeviceGetSeparateSamplerHandle", n_nvnDeviceGetSeparateSamplerHandle, id << 20},
            {"nvnDeviceInstallDebugCallback", n_nvnDeviceInstallDebugCallback, device},
            {"nvnTextureGetRawStorageClass", n_nvnTextureGetRawStorageClass, 1},
            {"nvnSamplerGetDebugID", n_nvnSamplerGetDebugID, device},
        };
        _Static_assert(sizeof entries / sizeof *entries == sizeof calls / sizeof *calls, "guest procedure count");
        for (unsigned j = 0; j < sizeof calls / sizeof *calls; j++) {
            Ctx c, ref, expected;
            memset(&c, 0xa5, sizeof c);
            c.x[0] = device, c.x[1] = cases[i].texture, c.x[2] = cases[i].sampler;
            ref = expected = c;
            expected.x[0] = calls[j].expected;
            if (strcmp(entries[j].name, calls[j].name)) return 1;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
            if (entries[j].fn == calls[j].reference) return 1;
#endif
            calls[j].reference(&ref, NULL);
            entries[j].fn(&c, NULL);
            if (memcmp(&c, &expected, sizeof c) || memcmp(&ref, &expected, sizeof ref))
                return fprintf(stderr, "FAIL: case %u call %u: %016llx\n", i, j, (unsigned long long)c.x[0]), 1;
        }
    }
    return 0;
}
