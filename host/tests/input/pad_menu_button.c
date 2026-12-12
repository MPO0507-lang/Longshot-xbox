/* host/pad_mods.c menu_button_read and hos_pad_menu_button (cut): the A of the pause menu's cursor moving onto a mod's
   button (#3767). The game reads A during the move and acts on it as the move ends, on a button of its own it does not
   know; the host must count that A as the mod's button's press when the cursor arrives, not lose it. */
#include <stdint.h>
#include <stdio.h>

#define SET_LIVE_NS 250000000LL
#define MS 1000000LL
static int64_t now;
int64_t hos_now_ns(void) { return now; }
#include "cut/pad_menu_button.inc"

static int failed;
static void expect(unsigned got, unsigned want, const char *why) {
    if (got != want) {
        fprintf(stderr, "%s: %u presses, wanted %u\n", why, got, want);
        failed = 1;
    }
}
/* One read of the controller with A held or not, 16 ms on; the game's side of it comes back. */
static uint64_t read_a(int down) {
    uint64_t buttons = down ? 1ull : 0ull;
    now += 16 * MS;
    menu_button_read(&buttons);
    return buttons;
}
int main(void) {
    hos_pad_menu_button(0);   /* (the cursor on Title Screen: mods' buttons exist, none selected) */
    read_a(0);
    /* A on the frame after Down: the cursor is still moving, the game gets A */
    expect((unsigned)read_a(1), 1, "the game's A read while the cursor moves is the game's");
    read_a(1);
    read_a(0);
    for (int i = 0; i < 4; i++) read_a(0);
    now += 16 * MS;
    hos_pad_menu_button(1);   /* the cursor arrives on Longshot Options */
    expect(hos_pad_menu_presses(1), 1, "an A pressed during the move to the button");

    /* an A long before the move, never held into it: nothing */
    hos_pad_menu_button(0);
    read_a(1);
    read_a(0);
    now += 2000 * MS;
    read_a(0);
    hos_pad_menu_button(1);
    expect(hos_pad_menu_presses(1), 1, "an A seconds before the cursor arrived is not a press");

    /* then A on the button is its press, as before */
    read_a(0);
    expect((unsigned)read_a(1), 0, "A on the button is kept from the game");
    expect(hos_pad_menu_presses(1), 2, "A on the button");

    /* an A held through the arrival stays the button's after the cursor leaves it, until let go */
    hos_pad_menu_button(0);
    read_a(0);
    read_a(1);
    now += 16 * MS;
    hos_pad_menu_button(2);   /* arrives with A down: its press */
    expect(hos_pad_menu_presses(2), 1, "an A held through the cursor's arrival");
    hos_pad_menu_button(0);   /* leaves the button with A still down */
    expect((unsigned)read_a(1), 0, "a credited hold is not given to the game when the cursor leaves");
    read_a(0);
    expect((unsigned)read_a(1), 1, "the next A is the game's");
    return failed;
}
