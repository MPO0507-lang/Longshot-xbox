/* host/headset_pad.c over a stubbed renderer and settings: the Headset row off asks the renderer nothing; the controllers'
   sticks take the dead zone and Invert camera and lose to a pad pushed further; the right trigger's pull is the Hookshot's;
   the Aim hand's turn is read once a pose, over
   the poses' own times, and started again at a recentre or another hand; the vibration is asked again while it plays and
   stopped once. */
#include <math.h>
#include <string.h>
#include "c_check.h"
#include "cut/headset_pad.inc"
#include "stick_filter.h"

static struct { int headset, headset_aim_hand, stick_dead_zone_percent, stick_range, invert_camera_x, invert_camera_y; } set = {
    1, 2, 20, 100, 0, 0};
#define HOS_SETTING(field, otherwise) (set.field)
#define HOS_SETTING_START(field, otherwise) (set.field)
static void hos_log(const char *fmt, ...) { (void)fmt; }
void hos_stick_range(int percent, int32_t v[4]) { (void)percent, (void)v; }
static MkwVkHeadsetPad pad;
static int have_pad, reads, vibrates;
static float vib[2];
int hos_headset_read(MkwVkHeadsetPad *out) {
    reads++;
    if (have_pad) *out = pad;
    return have_pad;
}
void hos_headset_vibrate(float left, float right) { vibrates++, vib[0] = left, vib[1] = right; }

#include "cut/headset_pad_glue.inc"

static void about_y(float degrees, float q[4]) {
    const float h = degrees / 57.29578f / 2;
    q[0] = 0, q[1] = sinf(h), q[2] = 0, q[3] = cosf(h);
}
static void pose(uint32_t seq, int64_t t, float yaw) {
    pad.seq = seq, pad.time_ns = t;
    about_y(yaw, pad.hand[1].aim);
    about_y(0, pad.hand[0].aim);
}

int main(void) {
    memset(&pad, 0, sizeof pad);
    pad.hand[0].active = pad.hand[1].active = pad.hand[0].aimed = pad.hand[1].aimed = 1;
    have_pad = 1;
    /* ---- the row off: the renderer is not asked ---- */
    {
        set.headset = 0;
        uint64_t raw = 0;
        int32_t s[4] = {0};
        float a[3], g[3], dt;
        int64_t used;
        int hand;
        pad.hand[1].buttons = MKWVK_HAND_LOWER;
        CHECK(hos_headset_pads(&raw, s) == 0 && raw == 0);
        CHECK(!hos_headset_live());
        CHECK(hos_headset_motion(1, a, g, &dt, &used, &hand) == -1);
        CHECK(hos_headset_r2_pull() == -1);
        hos_headset_rumble_side(1, 0.5f);
        hos_headset_rumble_poll(1, 0, -1, 100, 0);
        CHECK(reads == 0 && vibrates == 0);
        set.headset = 1, pad.hand[1].buttons = 0;
    }
    /* ---- the pad: buttons, the dead zone, Invert camera, the stronger stick ---- */
    {
        uint64_t raw = 0;
        int32_t s[4] = {0};
        pad.hand[1].buttons = MKWVK_HAND_LOWER, pad.hand[0].stick[0] = 0.1f, pad.hand[1].stick[0] = 0.8f;
        CHECK(hos_headset_pads(&raw, s) == 1 && raw == 1ULL << HOS_PAD_SOUTH);
        CHECK(s[0] == 0 && s[1] == 0);   /* (inside the 20% dead zone) */
        CHECK(s[2] == hs_axis(0.8f));
        set.invert_camera_x = 1;
        int32_t t[4] = {0, 0, 0, 0};
        raw = 0;
        hos_headset_pads(&raw, t);
        CHECK(t[2] == -hs_axis(0.8f));
        set.invert_camera_x = 0;
        int32_t u[4] = {0, 0, 32000, 0};   /* (a pad pushed further keeps its stick) */
        hos_headset_pads(&raw, u);
        CHECK(u[2] == 32000);
        CHECK(hos_headset_live());
        pad.hand[0].active = pad.hand[1].active = 0;
        CHECK(!hos_headset_live() && hos_headset_pads(&raw, u) == 0);
        pad.hand[0].active = pad.hand[1].active = 1, pad.hand[1].buttons = 0;
        pad.hand[0].stick[0] = pad.hand[1].stick[0] = 0;
    }
    /* ---- the right trigger's pull for the Hookshot's squeeze, as a pad's R2 (0 to 1000); none without a right hand ---- */
    {
        pad.hand[0].trigger = 0.9f, pad.hand[1].trigger = 0.6f;
        CHECK(hos_headset_r2_pull() == 600);
        pad.hand[1].trigger = 1.2f;
        CHECK(hos_headset_r2_pull() == 1000);
        pad.hand[1].trigger = -0.1f;
        CHECK(hos_headset_r2_pull() == 0);
        pad.hand[1].active = 0;
        CHECK(hos_headset_r2_pull() == -1);
        pad.hand[1].active = 1;
        have_pad = 0;
        CHECK(hos_headset_r2_pull() == -1);
        have_pad = 1, pad.hand[1].trigger = 0.6f;
        /* the Hookshot's pull, the deeper of a pad's and the VR controller's; the VR controller gone is no let-go */
        int gone = -1;
        CHECK(hos_headset_hookshot_pull(800, 1, &gone) == 800 && gone == 0);
        CHECK(hos_headset_hookshot_pull(0, 1, &gone) == 600 && gone == 0);
        pad.hand[1].active = 0;   /* (disconnected, a pad's R2 at rest) */
        CHECK(hos_headset_hookshot_pull(0, 1, &gone) == 0 && gone == 1);
        CHECK(hos_headset_hookshot_pull(0, 1, &gone) == 0 && gone == 0);   /* (once: then a pad's alone) */
        pad.hand[1].active = 1;
        CHECK(hos_headset_hookshot_pull(0, 1, &gone) == 600 && gone == 0);
        CHECK(hos_headset_hookshot_pull(0, 0, &gone) == 0 && gone == 1);   /* (its input no longer counting) */
        CHECK(hos_headset_hookshot_pull(-1, 0, &gone) == -1 && gone == 0);   /* (a stale pad, no VR: none) */
        /* the VR controller going while it was not the one pulling leaves the pad's Hookshot as it is: not blocked, so the
           assist keeps a Hookshot the pad's R2 fired and holds, and no fresh ZR press comes through (review F13) */
        pad.hand[1].active = 1, pad.hand[1].trigger = 0;   /* (idle, beside a pad squeezing R2 all the way) */
        CHECK(hos_headset_hookshot_pull(1000, 1, &gone) == 1000 && gone == 0);
        pad.hand[1].active = 0;
        CHECK(hos_headset_hookshot_pull(1000, 1, &gone) == 1000 && gone == 0);
        pad.hand[1].active = 1, pad.hand[1].trigger = 0.7f;   /* (pulled, beside a pad that holds its trigger) */
        CHECK(hos_headset_hookshot_pull(600, 1, &gone) == 700 && gone == 0);
        pad.hand[1].active = 0;
        CHECK(hos_headset_hookshot_pull(600, 1, &gone) == 600 && gone == 0);
        pad.hand[1].active = 1, pad.hand[1].trigger = 0.1f;   /* (a light pull, beside a pad squeezing deeper) */
        CHECK(hos_headset_hookshot_pull(200, 1, &gone) == 200 && gone == 0);
        pad.hand[1].active = 0;
        CHECK(hos_headset_hookshot_pull(200, 1, &gone) == 200 && gone == 0);
        pad.hand[1].active = 1, pad.hand[1].trigger = 0.6f;   /* (pulling, beside a pad's light pull that holds no ZR) */
        CHECK(hos_headset_hookshot_pull(100, 1, &gone) == 600 && gone == 0);
        pad.hand[1].active = 0;
        CHECK(hos_headset_hookshot_pull(100, 1, &gone) == 100 && gone == 1);
        pad.hand[1].active = 1;
        pad.hand[0].trigger = pad.hand[1].trigger = 0;
    }
    /* ---- the motion: once a pose, over the poses' times ---- */
    {
        float a[3], g[3], dt = -1;
        int64_t used;
        int hand = -1;
        const int64_t T = 1000000000LL, ms = 1000000;   /* (the polls 4 ms apart on the same clock as the poses) */
        pose(1, T, 0);
        CHECK(hos_headset_motion(T + 4 * ms, a, g, &dt, &used, &hand) == 1 && hand == 1 && g[1] == 0 && dt == 0);   /* (the first: no turn) */
        CHECK(hos_headset_motion(T + 8 * ms, a, g, &dt, &used, &hand) == 0 && g[1] == 0 && dt == 0);   /* (the same pose: none) */
        pose(2, T + 11111111, 1);   /* (one 90 Hz frame later, 1 degree: 90 degrees a second) */
        CHECK(hos_headset_motion(T + 16 * ms, a, g, &dt, &used, &hand) == 1);   /* (the poll's own clock says 16 ms: not used) */
        CHECK(fabsf(dt - 0.011111111f) < 1e-6f);   /* (the time the aim integrates the turn over: the poses', too) */
        /* (90 degrees a second, smoothed from the reading before, 0: a = dt / (dt + 1 / (2 pi 2 Hz)) of it) */
        const float k = dt / (dt + 1 / (2 * 3.14159265f * 2));
        CHECK(fabsf(g[1] - k * 90 / 57.29578f) < 0.002f);
        pad.recentres++;   /* (a recentre: every pose jumps at once) */
        pose(3, T + 22222222, 40);
        CHECK(hos_headset_motion(T + 24 * ms, a, g, &dt, &used, &hand) == 1 && g[1] == 0 && dt == 0);
        set.headset_aim_hand = 1;   /* (Left) */
        pose(4, T + 33333333, 41);
        CHECK(hos_headset_motion(T + 36 * ms, a, g, &dt, &used, &hand) == 1 && hand == 0 && g[1] == 0);
        set.headset_aim_hand = 0;   /* (Off) */
        CHECK(hos_headset_motion(T + 48 * ms, a, g, &dt, &used, &hand) == -1);
        set.headset_aim_hand = 2;
        pad.hand[1].aimed = 0;   /* (the hand not tracked) */
        CHECK(hos_headset_motion(T + 60 * ms, a, g, &dt, &used, &hand) == -1);
        pad.hand[1].aimed = 1;
        /* (the runtime's clock steps back: started again, not waited on until it passes the old time) */
        pose(5, T + 77777777, 2);
        CHECK(hos_headset_motion(T + 80 * ms, a, g, &dt, &used, &hand) == 1);
        pose(6, T + 70000000, 3);
        CHECK(hos_headset_motion(T + 84 * ms, a, g, &dt, &used, &hand) == 1 && g[1] == 0 && dt == 0);
        pose(7, T + 81111111, 4);
        CHECK(hos_headset_motion(T + 92 * ms, a, g, &dt, &used, &hand) == 1 && g[1] > 0 && dt > 0);
        /* (a gap past 0.1 s: started again, no turn read over it) */
        pose(8, T + 300000000, 30);
        CHECK(hos_headset_motion(T + 300 * ms, a, g, &dt, &used, &hand) == 1 && g[1] == 0 && dt == 0);
    }
    /* ---- the vibration: sent when it changes, again every 50 ms while it plays, its stop once ---- */
    {
        vibrates = 0;
        hos_headset_rumble_side(1, 0);   /* (the right side's from the row-off part above) */
        hos_headset_rumble_side(0, 0.4f);
        hos_headset_rumble_poll(1000000000LL, 0, -1, 100, 0);
        CHECK(vibrates == 1 && fabsf(vib[0] - 0.4f) < 1e-6f && vib[1] == 0);
        hos_headset_rumble_poll(1020000000LL, 0, -1, 100, 0);
        CHECK(vibrates == 1);
        hos_headset_rumble_poll(1060000000LL, 0, -1, 100, 0);
        CHECK(vibrates == 2);
        hos_headset_rumble_poll(1070000000LL, 0, -1, 50, 0);   /* (Vibration strength 50%) */
        CHECK(vibrates == 3 && fabsf(vib[0] - 0.2f) < 1e-6f);
        hos_headset_rumble_side(0, 0);
        hos_headset_rumble_poll(1080000000LL, 0, -1, 100, 0);
        CHECK(vibrates == 4 && vib[0] == 0);
        hos_headset_rumble_poll(1200000000LL, 0, -1, 100, 0);
        CHECK(vibrates == 4);
    }
    return LS_DONE();
}
