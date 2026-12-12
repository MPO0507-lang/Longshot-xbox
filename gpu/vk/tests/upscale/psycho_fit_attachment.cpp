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


using VkCommandBuffer = int;
using VkImageUsageFlags = unsigned;
enum : VkImageUsageFlags {
    VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT = 1, VK_IMAGE_USAGE_SAMPLED_BIT = 2,
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT = 4,
};
struct Texture {};
struct WideAaImage { Texture texture; int view; };
struct Targets { unsigned width = 64, height = 32; Texture* color[2]{}; int color_view[2]{}; };
struct Recording { bool fit_coverage_used = false; WideAaImage* fit_coverage = nullptr; } recording;
Recording* cur = &recording;
WideAaImage private_fit_images;
VkImageUsageFlags declared_usage = 0;
WideAaImage* acquire_private_colour(WideAaImage& pool, WideAaImage*& active, unsigned, unsigned) {
    return active = &pool;
}
bool make_fit_target(VkCommandBuffer, unsigned, unsigned, Texture&, int& view, VkImageUsageFlags usage) {
    declared_usage = usage;
    view = 7;
    return true;
}

#include "cut/psycho_fit_attachment_setup.inc"

int main() {
    Targets target;
    check(fit_coverage_target(1, target), "fit attachment was not published");
    check(target.color[1] == &private_fit_images.texture && target.color_view[1] == 7,
          "the allocated image is not the published diagnostic attachment");
    check((declared_usage & VK_IMAGE_USAGE_TRANSFER_SRC_BIT) != 0,
          "the published fit attachment cannot be copied or blitted for diagnostics");
    return failures != 0;
}
