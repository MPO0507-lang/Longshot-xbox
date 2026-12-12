/* pad_sdl.c's poll tells the Controller page whether the controller used last is a Switch 2 Pro Controller, which names
   its back buttons GR and GL: with an Xbox Elite connected too, each is named while it is the one in use. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "c_check.h"
#include "host/vibration.h"
enum { MAX_PADS = 2 };
typedef struct { uint16_t vendor, product; int64_t used_ns; } Pad;
static const Pad ELITE = {0x045e, 0x0b00, 0}, SWITCH2_PRO = {0x057e, 0x2069, 0};
static int named_switch2(int count, Pad first, int64_t first_used, Pad second, int64_t second_used) {
    Pad pads[MAX_PADS] = {first, second};
    pads[0].used_ns = first_used, pads[1].used_ns = second_used;
    int64_t status_used = -1;
    int status_pad = -1, state_switch2_pro = 0;
    for (int i = 0; i < count; i++) {
#include "cut/pad_used_pick.inc"
    }
#include "cut/pad_used_switch2.inc"
    return state_switch2_pro;
}
int main(void) {
    CHECK(!named_switch2(0, SWITCH2_PRO, 1, SWITCH2_PRO, 1));   /* (no controller) */
    CHECK(named_switch2(1, SWITCH2_PRO, 1, ELITE, 0));
    CHECK(!named_switch2(1, ELITE, 1, SWITCH2_PRO, 0));
    /* both connected, in either order: the one used last */
    CHECK(named_switch2(2, ELITE, 1, SWITCH2_PRO, 2));
    CHECK(!named_switch2(2, ELITE, 2, SWITCH2_PRO, 1));
    CHECK(named_switch2(2, SWITCH2_PRO, 2, ELITE, 1));
    CHECK(!named_switch2(2, SWITCH2_PRO, 1, ELITE, 2));
    return LS_DONE();
}
