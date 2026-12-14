/* (longshot) The headset's controllers as one more controller (docs/dev/reference/headset.md#the-controllers): the renderer
   reads them on the headset's thread (gpu/vk/vk_headset_controls.cpp) and hands them over by host/rx_backend.c's
   hos_headset_read. Here they become a pad's buttons and sticks beside SDL's and XInput's (host/nn_hid.c pads_read, before
   the player's Button mapping, so its page binds them as any pad's), a pad's motion sensors (host/pad_sdl.c motion_poll:
   the Aim hand row) and the place the game's vibration goes (host/nn_hid.c vibration_send, host/pad_sdl.c's poll).

   With the Headset row off at the start every call returns at one test. */
#include <string.h>

#include "game_host.h"
#include "game_settings.h"
#include "headset_pad.h"
#include "stick_filter.h"   /* (hos_filter_stick, stick_max) */

int hos_headset_read(MkwVkHeadsetPad *out);           /* host/rx_backend.c */
void hos_headset_vibrate(float left, float right);   /* host/rx_backend.c */
void hos_stick_range(int percent, int32_t v[4]);      /* host/nn_hid.c */

static int headset_on(void) { return HOS_SETTING_START(headset, 0) != 0; }

/* (nn_hid.c pads_read, its reader's thread) the controllers' buttons into raw (1 << HOS_PAD_*) and their sticks into stick
   where pushed further, as the pads' are: the Controls page's Stick dead zone and Stick range, and Invert camera on the right
   stick. 1 while there are controllers (they count as one controller) */
int hos_headset_pads(uint64_t *raw, int32_t stick[4]) {
    static uint32_t pulled;   /* (unguarded, as pads_read's own statics are: one reader at a time in practice) */
    static int said = -1;
    MkwVkHeadsetPad p;
    const int live = headset_on() && hos_headset_read(&p) && (p.hand[0].active || p.hand[1].active);
    if (live != said) {
        if (live || said > 0) hos_log("hid: VR controllers %s", live ? "in use, as a pad" : "gone");
        said = live;
    }
    if (!live) {
        pulled = 0;
        return 0;
    }
    *raw |= hs_pad_buttons(&p, &pulled);
    const int z = HOS_SETTING(stick_dead_zone_percent, 20);
    int32_t v[4] = {0};
    for (int h = 0; h < 2; h++)
        if (p.hand[h].active) hos_filter_stick(hs_axis(p.hand[h].stick[0]), hs_axis(p.hand[h].stick[1]), z, v + 2 * h);
    hos_stick_range(HOS_SETTING(stick_range, 100), v);
    if (HOS_SETTING(invert_camera_x, 0)) v[2] = -v[2];
    if (HOS_SETTING(invert_camera_y, 0)) v[3] = -v[3];
    stick_max(stick, v);
    return 1;
}

/* (nn_hid.c, the Hookshot's squeeze to fire and let go to cancel) the right controller's trigger pull, 0 to 1000, as
   pad_sdl.c's hos_pad_r2_pull has a pad's R2: the trigger that is the pad's right trigger (ZR by default); -1 while
   there is no right controller (no headset, or that hand gone) */
int hos_headset_r2_pull(void) {
    MkwVkHeadsetPad p;
    if (!headset_on() || !hos_headset_read(&p) || !p.hand[1].active) return -1;
    const float t = p.hand[1].trigger;
    return !(t > 0) ? 0 : t >= 1 ? 1000 : (int)lrintf(t * 1000.0f);
}

/* (nn_hid.c npad_states) the Hookshot's pull: the deeper of a pad's R2 (pad: -1 none, or its poll stale) and the right VR
   controller's while its ZR reaches the game (counts: in front, or with the pads counting behind other windows). *gone 1
   when the VR controller went away since the read before (disconnected, the headset off, or its input no longer counting)
   while it was the one pulling: deeper than the pad, which doesn't hold its trigger on its own. The pull and ZR falling
   then are no let-go, so the assist forgets what was under way, as with a stale pad. An idle VR controller going, or one
   a pad still holds the trigger beside, leaves the pad's Hookshot as it is. Its reader's thread only */
int hos_headset_hookshot_pull(int pad, int counts, int *gone) {
    /* (pad_sdl.c presses a pad's trigger past 8000 of 32767: about 244 of its R2 pull's 1000. A pull under it holds
       no ZR) */
    enum { HS_PAD_R2_HOLDS = 244 };
    static int was = -1;   /* (the VR pull at the read before, -1 none) */
    const int vr = counts ? hos_headset_r2_pull() : -1;
    *gone = vr < 0 && was > 0 && was > pad && pad < HS_PAD_R2_HOLDS;
    was = vr;
    return vr > pad ? vr : pad;
}

/* (nn_hid.c) whether the controllers are there now: while the headset shows the game the player is in it, so the pads
   count with the game's window behind another one */
int hos_headset_live(void) {
    MkwVkHeadsetPad p;
    return headset_on() && hos_headset_read(&p) && (p.hand[0].active || p.hand[1].active);
}

/* (pad_sdl.c motion_poll, its thread only) The Aim hand's controller as a pad's motion sensors: -1 none now (the row Off, no
   headset, that hand not tracked); else its reading into accel and gyro (the pad frame: m/s^2, rad/s), *used_ns the last
   time the controllers' own input changed (0 never), *hand the hand and *dt the time since the pose before (s, the poses' own
   clock: 0 on the first or the same pose), the time the reading's turn covers: 1 a new pose, 0 the same as the last reading */
int hos_headset_motion(int64_t now, float accel[3], float gyro[3], float *dt_out, int64_t *used_ns, int *hand_out) {
    static uint32_t last_seq, last_recentres;
    static float last_q[4];
    static int64_t last_ns, used;   /* (last_ns: the last pose's time, the runtime's clock) */
    static uint64_t sig_was;
    static int have, last_hand = -1;
    static HsSmooth smooth;
    const int hand = headset_on() ? HOS_SETTING(headset_aim_hand, 2) - 1 : -1;
    MkwVkHeadsetPad p;
    *dt_out = 0;
    if (hand < 0 || hand > 1 || !hos_headset_read(&p) || !p.hand[hand].aimed) {
        have = 0;
        return -1;
    }
    const uint64_t sig = hs_used_signature(&p);
    if (sig != sig_was) sig_was = sig, used = now;
    *used_ns = used, *hand_out = hand;
    /* (another hand, a recentre (every pose turned at once), a gap past 0.1 s (the poll stopped and came back) or the
       runtime's clock stepping back: started again, so none is read as a flick and none is waited for) */
    if (hand != last_hand || p.recentres != last_recentres ||
        (have && (p.time_ns - last_ns > 100000000 || p.time_ns < last_ns)))
        have = 0;
    last_hand = hand, last_recentres = p.recentres;
    const float *q = p.hand[hand].aim;
    if (have && (p.seq == last_seq || p.time_ns <= last_ns)) {   /* (a pose comes once a headset frame: between two, no turn) */
        hs_motion_reading(q, q, 0, accel, gyro);
        return 0;
    }
    const float dt = have ? (float)((p.time_ns - last_ns) / 1e9) : 0;   /* (the poses' own times: the poll's clock is coarser) */
    if (!have) smooth.have = 0;
    hs_motion_reading(have ? last_q : q, q, dt, accel, gyro);
    hs_smooth(&smooth, gyro, dt);
    for (int i = 0; i < 4; i++) last_q[i] = q[i];
    last_seq = p.seq, last_ns = p.time_ns, have = 1;
    *dt_out = dt;
    return 1;
}

/* the game's vibration for each side, as nn_hid.c's motors have it (0 to 1, the float's bits) */
static volatile uint32_t side_amp[2];
void hos_headset_rumble_side(int side, float amp) {
    uint32_t bits;
    memcpy(&bits, &amp, sizeof bits);
    __atomic_store_n(&side_amp[side & 1], bits, __ATOMIC_RELAXED);
}
/* (pad_sdl.c's poll) the controllers' vibration: the game's on each side, as the Controls page plays it (hs_rumble_amp);
   asked again often enough that it never lapses while it plays */
void hos_headset_rumble_poll(int64_t now, int testing, float mod, int strength, int off) {
    static float sent[2];
    static int64_t sent_ns;
    if (!headset_on()) return;
    float a[2];
    for (int s = 0; s < 2; s++) {
        const uint32_t bits = __atomic_load_n(&side_amp[s], __ATOMIC_RELAXED);
        float game;
        memcpy(&game, &bits, sizeof game);
        a[s] = hs_rumble_amp(game, testing, mod, strength, off);
    }
    const int changed = fabsf(a[0] - sent[0]) > 0.01f || fabsf(a[1] - sent[1]) > 0.01f;
    if (!changed && (a[0] + a[1] <= 0 || now - sent_ns < 50000000)) return;
    hos_headset_vibrate(a[0], a[1]);
    sent[0] = a[0], sent[1] = a[1], sent_ns = now;
}
