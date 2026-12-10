#include "crowd_kernels.h"
#include "crowd_layout.h"
#include <immintrin.h>
#include <string.h>

#ifdef __clang__
#pragma STDC FENV_ACCESS ON
#endif

typedef __m128 Row;
typedef __m128i Word;
typedef const unsigned char *Bytes;
#define INLINE static inline __attribute__((always_inline))
#define Z _mm_setzero_ps()
#define ADD _mm_add_ps
#define SUB _mm_sub_ps
#define AND _mm_and_ps
#define OR _mm_or_ps
#define XOR _mm_xor_ps
#define ANDNOT _mm_andnot_ps
#define ROOT _mm_sqrt_ps
#define I _mm_castps_si128
#define F _mm_castsi128_ps
#define SPLAT(v,k) _mm_shuffle_ps(v,v,_MM_SHUFFLE(k,k,k,k))

INLINE unsigned status(void) {
    unsigned csr;
    __asm__ volatile("stmxcsr %0" : "=m"(csr) :: "memory");
    return csr;
}
INLINE void set_status(unsigned csr) {
    __asm__ volatile("ldmxcsr %0" :: "m"(csr) : "memory");
}
INLINE Row load(const void *p) { return _mm_loadu_ps((const float *)p); }
INLINE void save(void *p, Row v) { _mm_storeu_ps((float *)p,v); }
INLINE Row pair(const void *p) { return F(_mm_loadl_epi64((const Word *)p)); }
INLINE uint64_t address(Bytes p) { uint64_t a; memcpy(&a,p,8); return a; }
INLINE Row twice(Row v) { return _mm_movelh_ps(v,v); }
INLINE Row sign_bit(void) { return _mm_set1_ps(-0.0f); }
INLINE Row magnitude(Row v) { return ANDNOT(sign_bit(),v); }
INLINE Row select4(Row m, Row a, Row b) {
#ifdef __SSE4_1__
    return _mm_blendv_ps(b,a,m);
#else
    return OR(AND(m,a),ANDNOT(m,b));
#endif
}
INLINE Row lt(Row a, Row b) {
#ifdef __AVX__
    __asm__("vcmpltps %2,%1,%0":"=x"(a):"x"(a),"x"(b));
#else
    __asm__("cmpltps %1,%0":"+x"(a):"x"(b));
#endif
    return a;
}
/* In this integer ordering both signed zeros wrap to the largest key.
   The keys below limit - 1 are exactly the nonzero magnitudes below limit. */
INLINE Row tiny4(Row v, int limit) {
    Word key = _mm_and_si128(_mm_sub_epi32(I(v),_mm_set1_epi32(1)),_mm_set1_epi32(0x7fffffff));
    return F(_mm_cmpgt_epi32(_mm_set1_epi32(limit-1),key));
}
INLINE Row invalid_output(Row v) {
    return OR(tiny4(v,0x00800000),F(_mm_cmpgt_epi32(I(magnitude(v)),_mm_set1_epi32(0x7f800000))));
}
INLINE int overlap(uint64_t a, uint64_t n, uint64_t b, uint64_t m) {
    return a<=b ? b-a<n : a-b<m;
}
typedef struct Memory {
    CrowdRange range;
    uint64_t stack, frame;
    int error;
} Memory;
INLINE Bytes resolve(Memory *m, uint64_t a, unsigned n) {
    Bytes p = m->range(a,n);
    if (!p) m->error=CROWD_RANGE;
    else if (m->frame && overlap(a,n,m->stack-m->frame,m->frame)) {
        m->error=CROWD_ALIAS;
        return NULL;
    }
    return p;
}
#define READ(p,a,n) do { if (!((p)=resolve(&mem,(a),(n)))) goto finish; } while (0)
#define FAIL(reason) do { mem.error=(reason); goto finish; } while (0)

/* The lane-independent part runs on two groups per iteration on AVX2. */
#ifdef __AVX2__
typedef __m256 Batch;
typedef __m256i IntBatch;
#define LANES 8
#define BLOAD(p) _mm256_loadu_ps((const float *)(p))
#define BSAVE(p,v) _mm256_storeu_ps((float *)(p),(v))
#define BI _mm256_castps_si256
#define BF _mm256_castsi256_ps
#define ICON _mm256_set1_epi32
#define IADD _mm256_add_epi32
#define ISUB _mm256_sub_epi32
#define IAND _mm256_and_si256
#define IGT _mm256_cmpgt_epi32
#define IEQ _mm256_cmpeq_epi32
#define BADD _mm256_add_ps
#define BSUB _mm256_sub_ps
#define BAND _mm256_and_ps
#define BOR _mm256_or_ps
#define BXOR _mm256_xor_ps
#define BANDNOT _mm256_andnot_ps
#define BMULT _mm256_mul_ps
#define BDIVIDE _mm256_div_ps
#define BSQRT _mm256_sqrt_ps
#define BMAX _mm256_max_ps
#define BZERO _mm256_setzero_ps()
#define BEQ(a,b) _mm256_cmp_ps(a,b,_CMP_EQ_OQ)
#define BUNORD(a,b) _mm256_cmp_ps(a,b,_CMP_UNORD_Q)
#define BMASK _mm256_movemask_ps
INLINE Batch bcast(Row v) { return _mm256_broadcast_ps(&v); }
INLINE Batch blt(Batch a, Batch b) {
    __asm__("vcmpltps %2,%1,%0":"=x"(a):"x"(a),"x"(b)); return a;
}
INLINE Batch pick(Batch m,Batch a,Batch b) { return _mm256_blendv_ps(b,a,m); }
#else
typedef Row Batch;
typedef Word IntBatch;
#define LANES 4
#define BLOAD load
#define BSAVE save
#define BI I
#define BF F
#define ICON _mm_set1_epi32
#define IADD _mm_add_epi32
#define ISUB _mm_sub_epi32
#define IAND _mm_and_si128
#define IGT _mm_cmpgt_epi32
#define IEQ _mm_cmpeq_epi32
#define BADD ADD
#define BSUB SUB
#define BAND AND
#define BOR OR
#define BXOR XOR
#define BANDNOT ANDNOT
#define BMULT _mm_mul_ps
#define BDIVIDE _mm_div_ps
#define BSQRT ROOT
#define BMAX _mm_max_ps
#define BZERO Z
#define BEQ _mm_cmpeq_ps
#define BUNORD _mm_cmpunord_ps
#define BMASK _mm_movemask_ps
#define blt lt
#define pick select4
INLINE Batch bcast(Row v) { return v; }
#endif
INLINE Batch abs_batch(Batch v) { return BF(IAND(BI(v),ICON(0x7fffffff))); }
INLINE Batch too_small(Batch v, int limit) {
    IntBatch key=IAND(ISUB(BI(v),ICON(1)),ICON(0x7fffffff));
    return BF(IGT(ICON(limit-1),key));
}
INLINE Batch arm_max(Batch a,Batch b) {
    return pick(BEQ(a,b),BAND(a,b),BMAX(a,b));
}
/* Includes the final decoded group. Some paths still project its velocity. */
typedef struct Candidates {
    float u[132], w[132];
} Candidates;
INLINE void unpack(Bytes p,Batch *u,Batch *w) {
#ifdef __AVX2__
    Word raw=_mm_loadu_si128((const Word *)p);
    Word ubytes=_mm_shuffle_epi32(raw,_MM_SHUFFLE(2,0,2,0));
    Word wbytes=_mm_shuffle_epi32(raw,_MM_SHUFFLE(3,1,3,1));
    *u=_mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(ubytes));
    *w=_mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(wbytes));
#else
    Word z=_mm_setzero_si128();
    Word shorts=_mm_unpacklo_epi8(_mm_loadl_epi64((const Word *)p),z);
    *u=_mm_cvtepi32_ps(_mm_unpacklo_epi16(shorts,z));
    *w=_mm_cvtepi32_ps(_mm_unpackhi_epi16(shorts,z));
#endif
}
INLINE Batch boundary(Batch *bad,Batch v) {
    *bad=BOR(*bad,BF(IEQ(BI(abs_batch(v)),ICON(0x00800000))));
    return v;
}
#define CM(a,b) boundary(&boundary_hit,BMULT((a),(b)))
INLINE Row nan_read(Row v) { return F(_mm_cmpgt_epi32(I(magnitude(v)),_mm_set1_epi32(0x7f800000))); }
INLINE Row invalid_read(Row v,int fz) {
    return fz ? invalid_output(v) : nan_read(v);
}
INLINE void update_winner(Row score,Row *best,Row *indices,Word index) {
    Row better=lt(*best,score);
    *best=select4(better,score,*best);
    *indices=select4(better,F(index),*indices);
}

int crowd_choose(const CrowdChooseCall *call,CrowdChooseOut *o,int *why) {
    Memory mem={call->range,0,0,0};
    Bytes p,raw,times,pen;
    unsigned saved=status();
    READ(p,call->monitor_cell,8);
    Bytes cell=p;
    READ(raw,call->bytes_base+CROWD_BYTES_FIRST_GROUP,256);
    READ(times,call->times,512);
    READ(pen,call->pen,512);
    uint64_t monitor=address(cell);
    if (!monitor) FAIL(CROWD_MONITOR);
    READ(p,monitor+CROWD_MONITOR_STREAM,8);
    uint64_t stream=address(p);
    if (stream) {
        READ(p,stream+CROWD_STREAM_STATE,8);
        uint64_t q=address(p);
        READ(p,q+CROWD_STATE_RECORDING,1);
        if (*p) FAIL(CROWD_MONITOR);
    }
    int fz=call->fz;
    Row du=twice(pair(call->desire_u)), dw=twice(pair(call->desire_w)), scale=twice(pair(call->scale));
    Row invalid=OR(invalid_read(du,fz),OR(invalid_read(dw,fz),invalid_read(scale,fz)));
#define READ_ROW(name) Row name=load(call->name); invalid=OR(invalid,invalid_read(name,fz))
    READ_ROW(cand_u); READ_ROW(cand_w); READ_ROW(offset); READ_ROW(step); READ_ROW(threshold);
    READ_ROW(reach); READ_ROW(bias); READ_ROW(shape); READ_ROW(gain); READ_ROW(axis_u); READ_ROW(axis_w);
    READ_ROW(side_u); READ_ROW(side_w); READ_ROW(k_u); READ_ROW(k_w); READ_ROW(w_far); READ_ROW(w_near);
    READ_ROW(best);
#undef READ_ROW
    if (_mm_movemask_ps(invalid)) FAIL(CROWD_VALUE);
    Batch table_invalid=BZERO;
    for (int i=0;i<512;i+=4*LANES) {
        Batch t=BLOAD(times+i), pv=BLOAD(pen+i);
        table_invalid=BOR(table_invalid,BOR(BF(IGT(BI(abs_batch(t)),ICON(0x7f800000))),
                                             BF(IGT(BI(abs_batch(pv)),ICON(0x7f800000)))));
        if (fz) table_invalid=BOR(table_invalid,BOR(too_small(t,0x00800000),too_small(pv,0x00800000)));
    }
    if (BMASK(table_invalid)) FAIL(CROWD_VALUE);
    set_status(fz ? 0x9fc0 : 0x1f80);
    Candidates v;
    save(v.u,cand_u); save(v.w,cand_w);
    Batch boundary_hit=BZERO;
    for (int i=0;i<128;i+=LANES) {
        Batch u,w;
        unpack(raw+2*i,&u,&w);
        BSAVE(v.u+4+i,BADD(bcast(offset),CM(bcast(step),u)));
        BSAVE(v.w+4+i,BADD(bcast(offset),CM(bcast(step),w)));
    }
    Row mask=load(call->lane_mask), best_index=load(call->best_index);
    Word index=I(load(call->index)), stride=I(load(call->index_step));
    for (int i=0;i<128;i+=LANES) {
        Batch u=BLOAD(v.u+i), w=BLOAD(v.w+i);
        Batch time=arm_max(BLOAD(times+4*i),bcast(step));
        Batch ak=CM(BADD(CM(bcast(k_w),w),CM(bcast(k_u),u)),bcast(gain));
        Batch ad=BSUB(CM(bcast(gain),BADD(CM(u,bcast(du)),CM(w,bcast(dw)))),bcast(bias));
        Batch second=blt(ak,ad);
        Batch approach=pick(second,ad,ak);
        /* A partial lane mask can expose the sign and payload of a generated NaN. */
        approach=pick(BUNORD(approach,approach),BF(ICON(0x7fc00000)),approach);
        approach=BAND(approach,bcast(mask));
        Batch weight=pick(second,bcast(w_far),bcast(w_near));
        Batch spread=CM(bcast(scale),CM(bcast(shape),BADD(CM(u,u),CM(CM(w,w),weight))));
        Batch lateral=CM(bcast(scale),BADD(CM(bcast(axis_w),w),
                         BADD(CM(bcast(axis_u),u),BSUB(approach,spread))));
        Batch side=BADD(CM(bcast(side_w),w),CM(bcast(side_u),u));
        Batch facing=CM(time,CM(side,bcast(scale)));
        Batch quotient=boundary(&boundary_hit,BDIVIDE(bcast(reach),time));
        Batch urgency=BANDNOT(blt(facing,bcast(threshold)),quotient);
        Batch score=BSUB(BADD(BLOAD(pen+4*i),lateral),urgency);
#ifdef __AVX2__
        /* Strict improvements in guest order preserve the earlier group's index on a tie. */
        update_winner(_mm256_castps256_ps128(score),&best,&best_index,index);
        index=_mm_add_epi32(index,stride);
        update_winner(_mm256_extractf128_ps(score,1),&best,&best_index,index);
#else
        update_winner(score,&best,&best_index,index);
#endif
        index=_mm_add_epi32(index,stride);
    }
    if (BMASK(boundary_hit)) FAIL(CROWD_VALUE);
    save(o->best,best); save(o->best_index,best_index);
finish:
    set_status(saved);
    *why=mem.error;
    return !mem.error;
}
