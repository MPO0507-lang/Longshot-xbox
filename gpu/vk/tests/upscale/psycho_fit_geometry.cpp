#include <cstdint>
#include <cstdio>
#include "../../vk_program_hooks.h"
namespace mkwvk {
const program_hooks::Table* active_hooks = nullptr;
const program_hooks::Table* program_hooks_now() { return active_hooks; }
}
using mkwvk::signed_scene_programs;
namespace upscaler_rows {
enum { GAME, DLSS, DLAA };
int snap_render(int, int resolution) { return resolution; }
int percent(int resolution) { return resolution; }
}
struct Settings { int game_aa = 0, dlss5 = 0, hdr_tone_mapper = 1, frame_generation = 0; };
struct Opts { int resolution = 67, hdr = 2; } opts;
Settings config;
int row = upscaler_rows::DLSS, effective = upscaler_rows::DLSS;
bool enabled = true, quality = true;
const Settings& settings_now() { return config; }
bool env_on(const char*) { return true; }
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


constexpr int NVN_DRAW_PRIMITIVE_TRIANGLES = 4, NVN_FACE_NONE = 0, NVN_FACE_BACK = 2;
constexpr int NVN_FRONT_FACE_CCW = 1, NVN_POLYGON_MODE_FILL = 2;
struct NvnState {
    struct { int mode = NVN_POLYGON_MODE_FILL, cull = NVN_FACE_BACK, front = NVN_FRONT_FACE_CCW; } poly;
    struct { int a2c = 0; } ms;
    bool raster_discard = false;
    float viewport[1][4] = {{0, 0, 1067, 598}};
    int32_t scissor[4] = {0, 0, 1067, 598};
};
struct Program { uint64_t codes[4] = {11, 12}; };
struct Targets { uint32_t width = 1067, height = 598; };
struct DrawArgs {
    int prim = NVN_DRAW_PRIMITIVE_TRIANGLES, count = 3, first = 0, base_vertex = 0, instances = 1, itype = 0;
    bool indexed = true;
};

#include "cut/psycho_fit_geometry_guard.inc"

int main() {
    const Targets target;
    const Program fit;
    const DrawArgs triangle;
    check(!fit_draw_shape(fit, NvnState{}, triangle, target), "no signed scene hooks reached the private producer");
    program_hooks::Table hooks;
    hooks.signed_scene = {11, 12, 13, 14};
    mkwvk::active_hooks = &hooks;
    check(!fit_draw_shape(fit, NvnState{}, triangle, target), "keys without a signed curve reached the private producer");
    hooks.signed_scene_has_curve = true;
    check(fit_draw_shape(fit, NvnState{}, triangle, target), "the recognized full viewport was declined");
    NvnState scissor;
    scissor.scissor[2] = 1066;
    check(!fit_draw_shape(fit, scissor, triangle, target), "partial scissor reached the private producer");
    NvnState viewport;
    viewport.viewport[0][3] = 597;
    check(!fit_draw_shape(fit, viewport, triangle, target), "partial viewport reached the private producer");
    NvnState wireframe;
    wireframe.poly.mode = 0;
    check(!fit_draw_shape(fit, wireframe, triangle, target), "wireframe reached the private producer");
    DrawArgs unusual;
    unusual.instances = 2;
    check(!fit_draw_shape(fit, NvnState{}, unusual, target), "an unrecognized draw reached the private producer");
    Program different;
    ++different.codes[1];
    check(!fit_draw_shape(different, NvnState{}, triangle, target), "an unrecognized shader reached the private producer");
    return failures != 0;
}
