/* The lift selects the SDK exports here. Their C entries are built by the libm crate. */
#include "hos.h"

ENTRY_HOOK_SYM_AT(powf, game_libm_active_powf);
ENTRY_HOOK_SYM_AT(expf, game_libm_active_expf);
ENTRY_HOOK_SYM_AT(exp2f, game_libm_active_exp2f);
ENTRY_HOOK_SYM_AT(sinf, game_libm_active_sinf);
ENTRY_HOOK_SYM_AT(cosf, game_libm_active_cosf);
ENTRY_HOOK_SYM_AT(sincosf, game_libm_active_sincosf);
ENTRY_HOOK_SYM_AT(acos, game_libm_active_acos);
ENTRY_HOOK_SYM_AT(acosf, game_libm_active_acosf);
ENTRY_HOOK_SYM_AT(atan2f, game_libm_active_atan2f);
ENTRY_HOOK_SYM_AT(logf, game_libm_active_logf);
ENTRY_HOOK_SYM_AT(log2f, game_libm_active_log2f);
ENTRY_HOOK_SYM_AT(log10f, game_libm_active_log10f);
ENTRY_HOOK_SYM_AT(atanf, game_libm_active_atanf);
ENTRY_HOOK_SYM_AT(tanf, game_libm_active_tanf);
ENTRY_HOOK_SYM_AT(asinf, game_libm_active_asinf);
ENTRY_HOOK_SYM_AT(fmodf, game_libm_active_fmodf);
ENTRY_HOOK_SYM_AT(round, game_libm_active_round);
