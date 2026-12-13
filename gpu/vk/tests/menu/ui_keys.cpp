// The keys UI takes from the window's queue (vk_ui.cpp take_keys, drop_untaken_keys: cut): a debug page's own key is
// left for the game with the menu closed, so it closes the page (#2434); keys pressed in play are dropped, not given to
// the menu when it opens again; a press as the menu takes the keyboard is kept.
#include "check.h"
#include "source_text.h"
#include <algorithm>
#include <atomic>
#include <utility>
#include <vector>
enum { VK_UP = 0x26, VK_DOWN = 0x28, VK_LEFT = 0x25, VK_RIGHT = 0x27, VK_RETURN = 0x0D, VK_SPACE = 0x20, VK_ESCAPE = 0x1B, VK_PRIOR = 0x21, VK_NEXT = 0x22, VK_DELETE = 0x2E };
enum { MKW_UI_NAV_UP = 1, MKW_UI_NAV_DOWN = 2, MKW_UI_NAV_LEFT = 4, MKW_UI_NAV_RIGHT = 8, MKW_UI_NAV_CONFIRM = 16, MKW_UI_NAV_BACK = 32,
       MKW_UI_NAV_TAB_PREV = 64, MKW_UI_NAV_TAB_NEXT = 128, MKW_UI_NAV_RESET = 256, MKW_UI_NAV_ENTER = 1024 };
enum : uint32_t { MKW_UI_BUTTON_ENTER = 256, MKW_UI_BUTTON_SPACE = 512 };
enum { MKW_VK_KEY_PRESS_OWN = 1, MKW_VK_KEY_PRESS_BRIDGE = 2 };
enum { MKW_VK_KEY_UP = 0, MKW_VK_KEY_HELD = 1, MKW_VK_KEY_LOST = 2 };
enum : uint32_t { MKW_UI_IN_POINTER_IN = 2, MKW_UI_IN_POINTER_STILL = 1024 };
struct MkwUiInput { uint32_t nav, buttons, released; };
static int queue[256];   // (the window's latched presses)
static int take(int vk) { const int g = queue[vk]; return queue[vk] = 0, g; }
static int state_of[256];   // (the window's keys as its events left them)
static int state(int vk) { return std::exchange(state_of[vk], state_of[vk] & 1); }   // (MKW_VK_KEY_LOST told once)
static struct { int (*take_key_press)(int); uint32_t version; int (*key_state)(int); } host_v{take, 106, state}, *host = &host_v;
static bool pad_last = true;
static uint32_t reserved_keys[8];   // (the game's keys of this present, ui_begin)
static void reserve(int vk, bool on) { reserved_keys[vk >> 5] = on ? reserved_keys[vk >> 5] | 1u << (vk & 31) : reserved_keys[vk >> 5] & ~(1u << (vk & 31)); }
#define MKW_UI_OUT_LISTENS 2048u
std::atomic<uint32_t> asked{0};
static bool keys_taken;
static uint32_t bridge_taps;
#include "cut/ui_take_keys.inc"
static std::vector<uint16_t> present(bool takes) {   // (as ui_tick: take_keys while the keys are UI's, then the drop)
  keys_taken = false;
  MkwUiInput in{};
  std::vector<uint16_t> keys;
  if (takes) take_keys(in, keys);
  drop_untaken_keys();
  return keys;
}

TEST_CASE("a debug page's key is left in the queue with the menu closed") {
  reserve('K', true);   // (Enemy Names' Open debug page on K)
  queue['K'] = queue['J'] = 1;
  MkwUiInput in{};
  std::vector<uint16_t> keys;
  take_keys(in, keys);
  CHECK(keys == std::vector<uint16_t>{'J'});
  CHECK(queue['K'] == 1);
  reserve('K', false);   // (the menu open: its page takes K)
  keys.clear();
  take_keys(in, keys);
  CHECK((keys == std::vector<uint16_t>{'K'} && queue['K'] == 0));
}

TEST_CASE("keys pressed in play don't move the menu when it opens") {
  present(true);
  reserve('K', true), reserve(0x70, true);   // (a debug page's key and F1: the game's this present)
  for (int i = 0; i < 100; i++) {
    queue['W'] = queue['A'] = queue['S'] = queue['D'] = queue[' '] = queue['K'] = queue[0x70] = 1;
    present(false);
    REQUIRE((queue['K'] == 1 && queue[0x70] == 1));
  }
  reserve('K', false), queue['K'] = 0;
  CHECK(present(true).empty());
  queue['W'] = 1, present(false);
  queue['D'] = 1;
  CHECK(present(true) == std::vector<uint16_t>{'D'});
  CHECK(src_has(src_block(read_repo_file("gpu/vk/vk_ui.cpp"), "void ui_tick()"), "~DropUntaken() { drop_untaken_keys(); }"));
}

TEST_CASE("Enter and Space are told held, then let go; dropped with the window's focus") {
  struct Told { uint32_t enter, held, up; bool operator==(const Told&) const = default; };
  const auto tick = [](int press, int vk, int now) {   // (a present: vk pressed or not, and how its events left it)
    MkwUiInput in{};
    std::vector<uint16_t> keys;
    queue[vk] = press, state_of[vk] = now;
    take_keys(in, keys), confirm_keys(in, keys);
    return Told{in.nav, in.buttons, in.released};
  };
  for (const int vk : {(int)VK_RETURN, (int)VK_SPACE}) {
    CAPTURE(vk);
    const uint32_t bit = vk == VK_RETURN ? MKW_UI_BUTTON_ENTER : MKW_UI_BUTTON_SPACE, nav = vk == VK_RETURN ? MKW_UI_NAV_ENTER : 0;
    CHECK(tick(0, vk, MKW_VK_KEY_HELD) == Told{0, 0, 0});   // (held since before UI had the keys: never its)
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, 0});
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, 0});
    CHECK(tick(0, vk, MKW_VK_KEY_HELD) == Told{0, bit, 0});
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, bit});   // (let go and pressed again between two presents)
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, bit});
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, 0});   // (told once)
    CHECK(tick(1, vk, MKW_VK_KEY_UP) == Told{nav, 0, bit});   // (a tap, and the control bridge's press)
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, 0});
    CHECK(tick(0, vk, MKW_VK_KEY_LOST) == Told{0, 0, 0});   // (the window lost the keyboard: not let go)
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, 0});
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, 0});   // (lost and back before the present: let go there...)
    CHECK(tick(0, vk, MKW_VK_KEY_LOST) == Told{0, 0, 0});
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, 0});   // (... or pressed anew: that press alone is held)
    CHECK(tick(1, vk, MKW_VK_KEY_HELD | MKW_VK_KEY_LOST) == Told{nav, bit, 0});
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, bit});
    CHECK(tick(1, vk, MKW_VK_KEY_LOST) == Told{nav, 0, 0});   // (pressed and lost since the last present)
    CHECK(tick(0, vk, MKW_VK_KEY_LOST) == Told{0, 0, 0});   // (one of play's: read, and forgotten)
    CHECK(tick(1, vk, MKW_VK_KEY_UP) == Told{nav, 0, bit});
    CHECK(tick(MKW_VK_KEY_PRESS_BRIDGE, vk, MKW_VK_KEY_LOST) == Told{nav, 0, bit});   // (the bridge's, whatever the keyboard does)
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, bit, 0});
    CHECK(tick(MKW_VK_KEY_PRESS_BRIDGE, vk, MKW_VK_KEY_HELD) == Told{nav, bit, bit});
    CHECK(tick(0, vk, MKW_VK_KEY_UP) == Told{0, 0, bit});
    host_v.version = 105;   // (a host that does not say: let go at once)
    CHECK(tick(1, vk, MKW_VK_KEY_HELD) == Told{nav, 0, bit});
    host_v.version = 106;
  }
}

TEST_CASE("a delayed first cursor sample after a controller reopen is not a move") {
  menu_pointer_moved(true, 0, 0);
  CHECK_FALSE(menu_pointer_moved(false, 12, 20));
  CHECK(menu_pointer_moved(false, 15, 20));
  // No pointer callback while closed or during the first frames of the new menu.
  menu_pointer_moved(true, 0, 0);
  CHECK_FALSE(menu_pointer_moved(false, 500, 200));
  CHECK(menu_pointer_moved(false, 500, 212));
}

TEST_CASE("the mouse is still while the host's count of its moves stays the same") {
  CHECK_FALSE(pointer_still(7));   // (the first read)
  CHECK(pointer_still(7));
  CHECK_FALSE(pointer_still(8));
  CHECK(pointer_still(8));
  CHECK_FALSE(pointer_still(0));   // (a host that does not count them: never said to be still)
  CHECK_FALSE(pointer_still(0));
}

TEST_CASE("a mouse left out of the window that leaves fullscreen is still, until it moves") {
  const uint32_t in = MKW_UI_IN_POINTER_IN, still = MKW_UI_IN_POINTER_STILL;
  CHECK(pointer_flags(true, 20) == in);
  CHECK(pointer_flags(true, 20) == (in | still));
  CHECK(pointer_flags(false, 20) == still);   // (the window no longer covers it)
  CHECK(pointer_flags(true, 20) == (in | still));
  CHECK(pointer_flags(false, 21) == 0);   // (moved out by the player)
}
