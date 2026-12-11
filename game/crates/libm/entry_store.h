/* Appended to a vendored translation unit so clang can inline its kernel. */
#include "a64.h"

#define LIBM_FLOAT_STORE(entry, kernel) \
    int entry(Ctx *c, uint64_t guest_entry) { \
        (void)guest_entry; \
        uint32_t bits = (uint32_t)c->vreg[0][0]; \
        float arg; \
        __builtin_memcpy(&arg, &bits, sizeof arg); \
        float value = kernel(arg); \
        __builtin_memcpy(&bits, &value, sizeof bits); \
        c->vreg[0][0] = bits; \
        c->vreg[0][1] = 0; \
        return 1; \
    }
