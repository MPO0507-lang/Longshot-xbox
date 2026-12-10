/* The lift selects the SDK export here. Its C entry is built by the libm crate. */
#include "hos.h"

ENTRY_HOOK_SYM_AT(expf, game_libm_active);
