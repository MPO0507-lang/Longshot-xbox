// The Insert menu's Trigger threshold (#3290): where L2/R2 press ZL/ZR is the player's share of their travel
// (trigger_threshold, 25% by default, 0 to 90 in steps of 5), on SDL's 0 to 32767 axis and XInput's 0 to 255 bytes;
// #2327's rest rule keeps its own 8000 bound. The row is system/controls', read by the host's snapshot; the press point
// stays below the Hookshot's squeeze to fire deep point.
#include "check.h"
#include "mod_toml.h"
#include "src_rules.h"
#include "host/stick_filter.h"

#include <cstdarg>
#include <cstdint>
#include <cstring>
#include <regex>
#include <string>
#include <vector>

// ---- stand-ins for what the cuts below need (Win32, XInput, the pad's state) ----

typedef long LONG;
typedef uint16_t WORD;
typedef uint32_t DWORD;
typedef uint8_t BYTE;
typedef void *HMODULE;
#define WINAPI
#define ERROR_SUCCESS 0
#define XUSER_MAX_COUNT 4
#define LOAD_LIBRARY_SEARCH_SYSTEM32 0x800
enum { XINPUT_GAMEPAD_DPAD_UP = 1, XINPUT_GAMEPAD_DPAD_DOWN = 2, XINPUT_GAMEPAD_DPAD_LEFT = 4, XINPUT_GAMEPAD_DPAD_RIGHT = 8,
       XINPUT_GAMEPAD_START = 16, XINPUT_GAMEPAD_BACK = 32, XINPUT_GAMEPAD_LEFT_THUMB = 64, XINPUT_GAMEPAD_RIGHT_THUMB = 128,
       XINPUT_GAMEPAD_LEFT_SHOULDER = 256, XINPUT_GAMEPAD_RIGHT_SHOULDER = 512, XINPUT_GAMEPAD_A = 4096,
       XINPUT_GAMEPAD_B = 8192, XINPUT_GAMEPAD_X = 16384, XINPUT_GAMEPAD_Y = 32768 };
typedef struct { WORD wButtons; uint8_t bLeftTrigger, bRightTrigger; int16_t sThumbLX, sThumbLY, sThumbRX, sThumbRY; } XINPUT_GAMEPAD;
typedef struct { DWORD dwPacketNumber; XINPUT_GAMEPAD Gamepad; } XINPUT_STATE;
typedef DWORD(WINAPI *XInputGetStateFn)(DWORD, XINPUT_STATE *);

static XInputGetStateFn xinput_get;
static volatile LONG xinput_pads_now;
static HMODULE LoadLibraryA(const char *name) { (void)name; return NULL; }
static HMODULE LoadLibraryExA(const char *name, void *file, unsigned flags) { (void)name; (void)file; (void)flags; return NULL; }
static void *GetProcAddress(HMODULE m, const char *name) { (void)m; (void)name; return NULL; }

// (the Insert menu's Trigger threshold: the checks below set it; unset, HOS_SETTING answers its `otherwise`)
static int trigger_threshold = 25;
static int trigger_threshold_set = 1;
static int setting_value(const char *field, int otherwise) {
    return trigger_threshold_set && !std::strcmp(field, "trigger_threshold") ? trigger_threshold : otherwise;
}
#define HOS_SETTING(field, otherwise) setting_value(#field, (otherwise))

#include "cut/input_api_pad.inc"
;
#include "cut/pad_axes_enum.inc"
;
enum { HOS_LOG_ERROR, HOS_LOG_WARN, HOS_LOG_INFO, HOS_LOG_DEBUG, HOS_LOG_TRACE };

static void hos_log(const char *format, ...) { (void)format; }
static char dbg[32][256];
static int dbg_n;
static void hos_log_at(int level, const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    if (level == HOS_LOG_DEBUG && dbg_n < 32) vsnprintf(dbg[dbg_n], sizeof dbg[0], fmt, ap);
    dbg_n += level == HOS_LOG_DEBUG;
    va_end(ap);
}

// (the pad as trigger_pull reads it; the same fields trigger_rest.c's check gives it)
static struct {
    void *gc;
    unsigned rested;
    signed char held[4];
    int64_t opened_ns;
    int64_t trig_held_ns[2];
    int64_t trig_rest_ns[2];
    uint8_t trig_said, trig_changes[2];
} pads[1];
static int16_t axis[AX_RT + 1];
static int16_t hos_sdl_pad_axis(void *gc, int a) { (void)gc; return axis[a]; }
static const char *hos_sdl_pad_name(void *gc) { (void)gc; return "Retro Controller"; }
void hos_stick_range(int percent, int32_t v[4]) { (void)percent, (void)v; }   // (the sticks at rest here)

#include "cut/trigger_threshold.inc"
#include "cut/trigger_xinput.inc"
#include "cut/trigger_pull.inc"

// ---- the SDL path: trigger_pull and the poll's press check ----

static int64_t clock_ns = 1000000000LL;
// one poll of pad 0 with its triggers at lt and rt, 4 ms after the last: the trigger bits it gives
static uint64_t poll(int lt, int rt) {
    const int i = 0;
    void *gc = NULL;
    uint64_t b = 0;
    const int64_t now = clock_ns;
    clock_ns += 4000000;
    axis[AX_LT] = (int16_t)lt, axis[AX_RT] = (int16_t)rt;
#include "cut/trigger_bits.inc"
    (void)i, (void)gc, (void)now;
    return b;
}
static uint64_t hold(int lt, int rt, int ms) {   // polls for ms milliseconds: the last poll's bits
    uint64_t b = 0;
    for (int n = 0; n < ms / 4; n++) b = poll(lt, rt);
    return b;
}
static void open_pad(void) {
    std::memset(pads, 0, sizeof pads);
    pads[0].opened_ns = clock_ns;
    dbg_n = 0;
}

// ---- the XInput path: xinput_poll's own branch ----

static BYTE fake_lt, fake_rt;
static DWORD WINAPI fake_get(DWORD slot, XINPUT_STATE *s) {
    if (slot != 0) return 1;
    std::memset(s, 0, sizeof *s);
    s->Gamepad.bLeftTrigger = fake_lt, s->Gamepad.bRightTrigger = fake_rt;
    return ERROR_SUCCESS;
}
static uint64_t xinput_bits(void) {
    uint64_t raw = 0;
    int32_t s[4] = {0};
    xinput_poll(1000000000LL, &raw, s);
    return raw;
}

static const uint64_t LT = 1ULL << HOS_PAD_LTRIGGER, RT = 1ULL << HOS_PAD_RTRIGGER;

TEST_CASE("the row is a 0 to 90 slider, 25% by default, kept in the options file and read by the host") {
    const std::string toml = read_repo_file("game/mods/controls/mod.toml");
    const std::string row = mod_setting(toml, "trigger_threshold");
    REQUIRE(!row.empty());
    CHECK(toml_line(row, "type") == "\"slider\"");
    CHECK(toml_line(row, "store") == "\"options\"");
    CHECK((toml_line(row, "min") == "0" && toml_line(row, "max") == "90" && toml_line(row, "step") == "5"));
    CHECK((toml_line(row, "default") == "25" && toml_line(row, "unit") == "\"%\""));
    CHECK((toml_line(row, "presetExempt") == "true" && toml_line(row, "stopsAtEnds") == "true"));
    CHECK(toml_strings(toml_line(row, "abi")) == std::vector<std::string>{"host"});
    CHECK(src_has(read_repo_file("game/settings_abi.h"), "trigger_threshold"));
    // (the C cap and the row's max agree)
    const std::string hid = read_repo_file("host/nn_hid.c");
    std::smatch m;
    const std::regex cap(R"(#define TRIGGER_THRESHOLD_MAX (\d+))");
    REQUIRE(std::regex_search(hid, m, cap));
    CHECK(m[1].str() == "90");
    // (the user docs' row and note)
    const std::string docs = read_repo_file("docs/user/graphics-and-controls.md");
    CHECK(src_has(docs, "| | Trigger threshold | 0% to 90%, in steps of 5 | 25% |"));
    CHECK(src_has(docs, "**Trigger threshold:**"));
}

TEST_CASE("the top press point stays below the Hookshot's squeeze to fire deep point") {
    const std::string triggers = read_repo_file("game/crates/game-core/src/triggers.rs");
    std::smatch m;
    const std::regex deep(R"(const PULL_DEEP: u32 = (\d+);)");
    REQUIRE(std::regex_search(triggers, m, deep));
    const int top_press = 90 * 32000 / 100;   // (the highest press point on SDL's 0 to 32767 axis)
    CHECK(top_press * 1000 / 32767 < std::stoi(m[1].str()));
}

TEST_CASE("the press point is the row's share of each scale, clamped to the row's ends") {
    // 25%, the game's own press point: unchanged
    CHECK(hos_trigger_pressed_sdl(25, 8000) == 0);
    CHECK(hos_trigger_pressed_sdl(25, 8001) == 1);
    CHECK(hos_trigger_pressed_xinput(25, 64) == 0);
    CHECK(hos_trigger_pressed_xinput(25, 65) == 1);
    // 0%: the slightest pull
    CHECK(hos_trigger_pressed_sdl(0, 0) == 0);
    CHECK(hos_trigger_pressed_sdl(0, 1) == 1);
    CHECK(hos_trigger_pressed_xinput(0, 0) == 0);
    CHECK(hos_trigger_pressed_xinput(0, 1) == 1);
    // 90%: the most, nearly a full pull
    CHECK(hos_trigger_pressed_sdl(90, 28800) == 0);
    CHECK(hos_trigger_pressed_sdl(90, 28801) == 1);
    CHECK(hos_trigger_pressed_xinput(90, 230) == 0);
    CHECK(hos_trigger_pressed_xinput(90, 231) == 1);
    // 10%
    CHECK(hos_trigger_pressed_sdl(10, 3200) == 0);
    CHECK(hos_trigger_pressed_sdl(10, 3201) == 1);
    CHECK(hos_trigger_pressed_xinput(10, 25) == 0);
    CHECK(hos_trigger_pressed_xinput(10, 26) == 1);
    // a value outside the row clamps to its ends: -5 to 0, 100 and 150 to 90
    CHECK(hos_trigger_pressed_sdl(-5, 0) == 0);
    CHECK(hos_trigger_pressed_sdl(-5, 1) == 1);
    CHECK(hos_trigger_pressed_xinput(-5, 0) == 0);
    CHECK(hos_trigger_pressed_xinput(-5, 1) == 1);
    for (int past : {100, 150, 91, 95}) {   // (91 and 95 too: a clamp written only at 100 would let them through)
        CAPTURE(past);
        CHECK(hos_trigger_pressed_sdl(past, 28800) == 0);
        CHECK(hos_trigger_pressed_sdl(past, 28801) == 1);
        CHECK(hos_trigger_pressed_xinput(past, 230) == 0);
        CHECK(hos_trigger_pressed_xinput(past, 231) == 1);
    }
}

TEST_CASE("the SDL path presses at the row's share, and #2327's rest bound stays 8000") {
    trigger_threshold = 25;
    open_pad();
    CHECK(hold(8000, 8000, 1100) == 0);
    CHECK(poll(8000, 8001) == RT);
    CHECK(poll(8001, 8000) == LT);
    // 10%: 5000 is still a let-go reading for #2327's rest rule (its bound stays 8000), so it counts after a second,
    // and then presses
    trigger_threshold = 10;
    open_pad();
    CHECK(hold(5000, 5000, 900) == 0);            // (inside the rest second: not counted yet)
    CHECK(hold(5000, 5000, 200) == (LT | RT));    // (counted as let go, and past 10%)
    // the same pad under the default does not press: 5000 is let go and below 8000
    trigger_threshold = 25;
    open_pad();
    CHECK(hold(5000, 5000, 1200) == 0);
    // 0% and 90% through the SDL path
    trigger_threshold = 0;
    open_pad();
    CHECK(hold(1, 1, 1200) == (LT | RT));
    trigger_threshold = 90;
    open_pad();
    CHECK(hold(0, 0, 1100) == 0);                 // (let go: it counts)
    CHECK(hold(28800, 28800, 100) == 0);
    CHECK(hold(28801, 28801, 100) == (LT | RT));
}

TEST_CASE("the XInput path presses at the row's share, each trigger on its own byte") {
    xinput_get = fake_get;
    trigger_threshold_set = 1;
    trigger_threshold = 25;
    fake_lt = fake_rt = 64;
    CHECK((xinput_bits() & (LT | RT)) == 0);
    fake_lt = fake_rt = 65;
    CHECK((xinput_bits() & (LT | RT)) == (LT | RT));
    trigger_threshold = 0;
    fake_lt = fake_rt = 0;
    CHECK((xinput_bits() & (LT | RT)) == 0);
    fake_lt = fake_rt = 1;
    CHECK((xinput_bits() & (LT | RT)) == (LT | RT));
    for (int percent : {90, 100, 150}) {   // (100 and 150 past the row: 90's points)
        CAPTURE(percent);
        trigger_threshold = percent;
        fake_lt = fake_rt = 230;
        CHECK((xinput_bits() & (LT | RT)) == 0);
        fake_lt = fake_rt = 231;
        CHECK((xinput_bits() & (LT | RT)) == (LT | RT));
    }
    // the row not set: xinput_poll's own default (25%) and each trigger's own byte
    trigger_threshold_set = 0;
    fake_lt = 65, fake_rt = 0;
    CHECK((xinput_bits() & (LT | RT)) == LT);
    fake_lt = 0, fake_rt = 65;
    CHECK((xinput_bits() & (LT | RT)) == RT);
    fake_lt = 1, fake_rt = 0;   // (a touch: the default is 25, not 0)
    CHECK((xinput_bits() & (LT | RT)) == 0);
    trigger_threshold_set = 1;
}
