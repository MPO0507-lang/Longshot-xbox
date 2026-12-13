/* One window-thread sample, consumed by the renderer without querying the window or SDL.
   The dimensions remain available while inactive/minimized; input is discarded on loss of eligibility. */
#pragma once
#include <windows.h>
#include "../gpu/vk/vk_api.h"

typedef struct HosPointer {
    SRWLOCK lock;
    MkwVkPointer point;
    int active;
    MkwVkPointer press;   /* the left button's newest pending press, else the first of another: in the geometry of its event */
    int64_t wheel;   /* 1/120 notches; a fractional notch survives a read */
    MkwVkPointer wheel_at;   /* where the pending notch turned, in the geometry of its event: the read's wheel_* */
    MkwVkPointer release;    /* the last pending left release, in the geometry of its event: the read's release_* */
} HosPointer;
#define HOS_POINTER_INIT {SRWLOCK_INIT, {0}, 0, {0}, 0, {0}, {0}}

static inline void hos_pointer_publish(HosPointer *p, MkwVkPointer sample, int active) {
    AcquireSRWLockExclusive(&p->lock);
    active = active && sample.width > 0 && sample.height > 0;
    const uint32_t pressed = p->point.pressed;
    /* (a left press forgets the release before it: what a read gives is one click's press and release, the newest's) */
    const int left = (sample.pressed & HOS_MOUSE_LEFT) != 0;
    const uint32_t released = p->point.released & ~(left ? (uint32_t)HOS_MOUSE_LEFT : 0u);
    const uint32_t lost = p->point.lost | (active ? 0 : p->point.held | pressed);
    if (active && (left || (sample.pressed && !pressed))) p->press = sample;
    /* (the wheel's point kept as the press's: a move before the read must not carry the notch to another place) */
    if (active && sample.wheel && p->wheel / 120 == 0) p->wheel_at = sample;
    if (active && (sample.released & HOS_MOUSE_LEFT)) p->release = sample;
    p->point = sample;
    p->active = active;
    p->point.pressed = active ? pressed | sample.pressed : 0;
    p->point.lost = lost;
    p->point.released = active ? released | sample.released : 0;   /* (latched as the presses: a tap between two reads) */
    if (!active) p->point.held = 0;
    p->wheel = active ? p->wheel + sample.wheel : 0;
    ReleaseSRWLockExclusive(&p->lock);
}

static inline int hos_pointer_take(HosPointer *p, MkwVkPointer *out) {
    AcquireSRWLockExclusive(&p->lock);
    *out = p->point;
    const int active = p->active;
    out->wheel = active ? (int32_t)(p->wheel / 120) : 0;
    if (active && out->pressed) {
        out->x = p->press.x, out->y = p->press.y;
        out->width = p->press.width, out->height = p->press.height;
    }
    /* (the wheel's own point beside the pointer's: a press or a move in the same read leaves it where it turned) */
    const MkwVkPointer *at = active && out->wheel ? &p->wheel_at : &p->point;
    out->wheel_x = at->x, out->wheel_y = at->y, out->wheel_width = at->width, out->wheel_height = at->height;
    at = active && (out->released & HOS_MOUSE_LEFT) ? &p->release : &p->point;
    out->release_x = at->x, out->release_y = at->y, out->release_width = at->width, out->release_height = at->height;
    p->wheel %= 120;
    p->point.pressed = p->point.released = p->point.lost = 0;
    ReleaseSRWLockExclusive(&p->lock);
    return active;
}

/* a press published and not read yet */
static inline uint32_t hos_pointer_pending_press(HosPointer *p) {
    AcquireSRWLockShared(&p->lock);
    const uint32_t pressed = p->active ? p->point.pressed : 0;
    ReleaseSRWLockShared(&p->lock);
    return pressed;
}

static inline void hos_pointer_size(HosPointer *p, int *w, int *h) {
    AcquireSRWLockShared(&p->lock);
    *w = p->point.width, *h = p->point.height;
    ReleaseSRWLockShared(&p->lock);
}

static inline void hos_pointer_reset(HosPointer *p) {
    AcquireSRWLockExclusive(&p->lock);
    p->active = 0;
    p->point.lost |= p->point.held | p->point.pressed;   /* (kept for the next read: the buttons can be the window's again by then) */
    p->point.held = p->point.pressed = p->point.released = 0;
    p->wheel = 0;
    ReleaseSRWLockExclusive(&p->lock);
}
