/* Keep the export and result indices in step with the Rust diagnostics tables. */
#ifndef LONGSHOT_LIBM_H
#define LONGSHOT_LIBM_H
#include <stdint.h>

enum LibmExport {
    LM_POWF, LM_EXPF, LM_EXP2F, LM_SINF, LM_COSF, LM_SINCOSF, LM_ACOS, LM_ACOSF,
    LM_ATAN2F, LM_LOGF, LM_LOG2F, LM_LOG10F, LM_ATANF, LM_TANF, LM_ASINF,
    LM_FMODF, LM_ROUND, LM_COUNT
};
enum LibmResult {
    LM_ANSWER, LM_CPU, LM_FPCR, LM_TRIVIAL, LM_NAN_INPUT, LM_SUBNORMAL_INPUT,
    LM_NAN_OUTPUT, LM_TINY_OUTPUT, LM_OFF, LM_GUEST_RANGE, LM_OVERLAP,
    LM_LIFT_UNAVAILABLE, LM_COMPARED, LM_MISMATCH, LM_IMAGE
};

/* Candidate results stay local until written. Only sincosf uses addresses and words. */
typedef struct LibmOutput {
    uint64_t values[2];
    uint64_t addresses[2];
    void *words[2];
    void *stack;
    uint64_t residue[3];
} LibmOutput;
#endif
