#include <cstdint>
#include <cstdio>
namespace upscaler_rows {
enum { GAME, DLSS, DLAA };
int snap_render(int, int resolution) { return resolution; }
int percent(int resolution) { return resolution; }
}
struct Settings { int game_aa = 0, dlss5 = 0, hdr_tone_mapper = 1, frame_generation = 0; };
struct Opts { int resolution = 67, hdr = 2; } opts;
Settings config;
struct { bool hdr = true, offscreen = false; } dev;
int row = upscaler_rows::DLSS, effective = upscaler_rows::DLSS;
bool enabled = true, quality = true;
const Settings& settings_now() { return config; }
bool env_on(const char*) { return false; }
bool private_wide_dlss_on() { return enabled; }
int temporal_row() { return row; }
int temporal_mode() { return effective; }
bool dlss_feature_quality() { return quality; }
bool streamline = false, recorder_parts = true;
int running_fg = 0;
uint64_t recording_part = 1;
int framegen_running() { return running_fg; }
bool dlssg_active() { return streamline; }
namespace rec { bool parts_wanted() { return recorder_parts; } }
uint64_t private_fit_recording_part() { return recording_part; }
bool sharpen_on() { return false; }
int failures = 0;
void check(bool result, const char* reason) {
    if (!result) { std::fprintf(stderr, "%s\n", reason); ++failures; }
}

#include "cut/psycho_fit_route_guards.inc"

// The environment switch is read once, so give each policy its own copy of the production guard.
namespace retained {
bool env_on(const char*) { return true; }
#include "cut/psycho_fit_route_guards.inc"
}

int main() {
    check(wide_fit_requested(), "DLSS Quality with cleared AA weights should enter the private producer");
    check(retained::wide_fit_requested(), "retained game AA should still allow the private producer");
    config.game_aa = 1;
    check(!wide_fit_requested() && !retained::wide_fit_requested(), "the explicit AA Off row must still bypass the fit");
    config.game_aa = 0;
    enabled = false;
    check(!wide_fit_requested() && !retained::wide_fit_requested(), "default-off should leave the producer idle");
    enabled = true;
    effective = upscaler_rows::DLAA;
    check(!wide_fit_requested(), "saved Quality with an effective DLAA override ran private work");
    effective = upscaler_rows::GAME;
    check(!wide_fit_requested(), "unavailable DLSS ran private work");
    effective = upscaler_rows::DLSS;
    quality = false;
    check(!wide_fit_requested(), "an uncreated Quality feature ran private work");
    quality = true;
    config.frame_generation = 2;
    check(!wide_fit_requested(), "a pending FG row ran private fit work");
    config.frame_generation = 0;
    running_fg = 2;
    check(!wide_fit_requested(), "a held renderer FG route ran private fit work");
    running_fg = 0;
    streamline = true;
    check(!wide_fit_requested(), "active Streamline ran private fit work while renderer FG was off");
    streamline = false;
    recorder_parts = false;
    check(!wide_fit_requested(), "an unsupported recorder ran private fit work");
    recorder_parts = true;
    recording_part = 0;
    check(!wide_fit_requested(), "a held or absent recording part ran private fit work");
    return failures != 0;
}
