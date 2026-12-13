/* On Linux a key pressed in the game's window reaches the key press queue (host/rx_backend.c, take_key_press): the
   event loop's key-down case (host/posix/display_sdl.c, cut) fed SDL events: a press taken once, repeats and Alt+ keys
   not presses, Shift as VK_SHIFT; the control bridge's key counts with the window unfocused, a real one does not. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#include "host/hos_sdl.h"
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); exit(1); } } while (0)

#include "cut/kpq_api.inc"

#include "cut/kpq_queue.inc"

/* ---- host/posix/display_sdl.c: the window's state the key-down case reads, stood in for ---- */
volatile uint8_t hos_posix_keys[256];
volatile int hos_posix_window[4] = {1};
volatile int hos_posix_bridge_held;   /* (a key the control bridge holds: none here) */
const uint8_t *hos_sdl_keys(int *n) { *n = 0; return NULL; }   /* (no key held: the presses come from the events) */
uint32_t hos_sdl_mouse_buttons(void) { return 0; }
static volatile LONG mouse_captured;
static int menu_open, esc_had_capture, fullscreen, fullscreen_set;
static void mouse_capture(int on) { mouse_captured = on; }
static void set_fullscreen(int on) { fullscreen = on, fullscreen_set++; }
static int hos_text_focus(void) { return 0; }
static void text_key(const HosSdlEvent *e) { (void)e; }
static void hos_log(const char *fmt, ...) { (void)fmt; }   /* (the keys' part logs the bridge's presses: no log here) */
/* (host/nn_hid.c's keyboard policy, #152: the keyboard counts here, On) */
int hos_keyboard_counts(int key) { (void)key; return 1; }
void hos_keyboard_note_dropped(void) {}
static int ff_presses;   /* (host/nn_hid.c's Fast-forward toggle: F3's presses the window notes; its latch is
                            fast_forward_toggle.c's) */
static void hos_fast_forward_key_down(void) { ff_presses++; }
static int focus_reported;   /* (display_sdl.c's: SDL has said the window has the focus) */

#include "cut/kpq_keys.inc"

static void key_event(int scancode, int repeat, int mod, int bridge) {
    HosSdlEvent e;
    memset(&e, 0, sizeof e);
    e.type = repeat < 0 ? HOS_SDL_EV_KEY_UP : HOS_SDL_EV_KEY_DOWN;
    e.scancode = scancode, e.repeat = repeat > 0, e.mod = (uint16_t)mod, e.bridge = bridge;
    switch (e.type) {
#include "cut/kpq_key_down.inc"
    }
}
static void key_down(int scancode, int repeat, int mod) { key_event(scancode, repeat, mod, 0); }
static void key_up(int scancode, int bridge) { key_event(scancode, -1, 0, bridge); }

int main(void) {
    int (*take)(int) = host_take_key_press;
    CHECK(take != NULL);                        /* the renderer has the queue on Linux (MkwVkHost.take_key_press) */
    CHECK(!take(VK_INSERT));
    key_down(73, 0, 0);                         /* Insert */
    CHECK(take(VK_INSERT));                     /* one press... */
    CHECK(!take(VK_INSERT));                    /* ...taken once */
    key_down(73, 1, 0);                         /* SDL's repeat of a held key: no new press */
    CHECK(!take(VK_INSERT));
    key_down(81, 0, 0), key_down(81, 1, 0), key_down(81, 1, 0);   /* Down, held */
    CHECK(take(VK_DOWN) && !take(VK_DOWN));
    key_down(4, 0, 0);                          /* A */
    CHECK(take('A'));
    key_down(40, 0, 0), key_down(41, 0, 0);     /* Enter, Esc */
    CHECK(take(VK_RETURN) && take(VK_ESCAPE) && !esc_had_capture);   /* (the mouse was free: none to give back) */
    /* a key as the events left it (MkwVkHost.key_state): the menu confirms as Enter or Space is let go */
    int (*state)(int) = host_key_state;
    CHECK(state(VK_RETURN) == MKW_VK_KEY_HELD && state(VK_SPACE) == MKW_VK_KEY_UP);
    key_down(40, 1, 0);
    CHECK(state(VK_RETURN) == MKW_VK_KEY_HELD);
    key_up(40, 0);
    CHECK(state(VK_RETURN) == MKW_VK_KEY_UP && !take(VK_RETURN));
    key_down(44, 0, 0), key_down(88, 0, 0);     /* Space, and the keypad's Enter, which is Enter */
    CHECK(take(VK_SPACE) && take(VK_RETURN));
    hos_vk_note_keys_lost();                    /* (the window lost the keyboard with both held: told once) */
    CHECK(state(VK_SPACE) == MKW_VK_KEY_LOST && state(VK_RETURN) == MKW_VK_KEY_LOST && state(VK_RETURN) == MKW_VK_KEY_UP);
    CHECK(state('B') == MKW_VK_KEY_UP && state(-1) == MKW_VK_KEY_UP && state(256) == MKW_VK_KEY_UP);
    key_down(44, 0, 0), key_down(88, 0, 0);
    hos_vk_note_keys_lost();                    /* (lost, then back in the window before a read: up there, or pressed anew) */
    key_up(44, 0), key_up(88, 0), key_down(88, 0, 0);
    CHECK(state(VK_SPACE) == MKW_VK_KEY_LOST && state(VK_RETURN) == (MKW_VK_KEY_LOST | MKW_VK_KEY_HELD));
    CHECK(state(VK_SPACE) == MKW_VK_KEY_UP && state(VK_RETURN) == MKW_VK_KEY_HELD && take(VK_SPACE) && take(VK_RETURN));
    key_event(40, 0, 0, 1), key_up(40, 1);      /* (the bridge's Enter let go: the player's stays held) */
    CHECK(state(VK_RETURN) == MKW_VK_KEY_HELD && take(VK_RETURN) == MKW_VK_KEY_PRESS_BRIDGE);
    key_up(88, 0);
    key_event(40, 0, 0, 1);                     /* the bridge's: a tap, never held */
    CHECK(state(VK_RETURN) == MKW_VK_KEY_UP && take(VK_RETURN) == MKW_VK_KEY_PRESS_BRIDGE);
    key_up(40, 1);
    key_down(229, 0, 3);                        /* right Shift: VK_SHIFT, as Windows' WM_KEYDOWN gives it */
    CHECK(take(VK_SHIFT));
    key_down(40, 0, 0x100);                     /* Alt+Enter: fullscreen, not Enter (Windows: WM_SYSKEYDOWN) */
    CHECK(fullscreen_set == 1 && !take(VK_RETURN));
    /* the control bridge's key (hos_display_push_key: SDL's event marked, read back with bridge set), the window not
       focused, as a windowed test run's: taken as the bridge's, and the menu counts it; a real press there it does not */
    hos_posix_window[0] = 0;
    key_event(73, 0, 0, 1);
    const int bridged = take(VK_INSERT);
    CHECK(bridged == MKW_VK_KEY_PRESS_BRIDGE && mkw_vk_key_press_counts(bridged, 0));
    CHECK(!take(VK_INSERT));
    key_down(73, 0, 0);
    const int own = take(VK_INSERT);
    CHECK(own == MKW_VK_KEY_PRESS_OWN && !mkw_vk_key_press_counts(own, 0) && mkw_vk_key_press_counts(own, 1));
    key_down(73, 0, 0), key_event(73, 0, 0, 1);   /* (both before a take: the bridge's, so it counts) */
    CHECK(take(VK_INSERT) == MKW_VK_KEY_PRESS_BRIDGE);
    CHECK(!mkw_vk_key_press_counts(0, 1));
    hos_posix_window[0] = 1;
    /* Fast-forward toggle's F3 presses: F3's first key-down in the window, never a repeat or Alt+F3; the control
       bridge's only once SDL has said the window has the focus (focus_reported): pressed unfocused, or while the
       launcher still has the window hidden at startup (hos_posix_window[0] is 1 from the start), it would turn on with
       no focus loss to come and turn it off */
    key_down(60, 0, 0);                         /* F3 */
    CHECK(ff_presses == 1);
    key_down(60, 1, 0), key_down(60, 0, 0x100); /* its repeat; Alt+F3 */
    CHECK(ff_presses == 1);
    key_event(60, 0, 0, 1);                     /* the bridge's F3 at startup: no focus reported yet */
    CHECK(ff_presses == 1);
    focus_reported = 1;
    key_event(60, 0, 0, 1);                     /* the bridge's F3, the window focused */
    CHECK(ff_presses == 2);
    focus_reported = 0;
    key_event(60, 0, 0, 1);                     /* the bridge's F3 after the focus was lost */
    CHECK(ff_presses == 2);
    return 0;
}
