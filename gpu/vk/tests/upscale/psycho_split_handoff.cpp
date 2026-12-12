#include "psycho_fit_submit.h"

#include <algorithm>
#include <array>
#include <cassert>
#include <cstdint>
#include <memory>
#include <vector>
using VkCommandBuffer = uint64_t;
using VkImage = uint64_t;
using VkImageView = uint64_t;
using VkBuffer = uint64_t;
using VmaAllocation = void*;
constexpr uint64_t VK_NULL_HANDLE = 0;
struct Texture {
    VkImage image = 0;
    uint32_t width = 0, height = 0;
    VmaAllocation allocation = nullptr;
};
void destroy_image_later(VkImage, VmaAllocation, std::vector<VkImageView>, VkBuffer, VmaAllocation) {
    assert(false && "an active lease was sent to the reaper");
}
namespace mkwvk::psycho_fit {
struct Binding { VkBuffer buffer = 0; uint64_t generation = 0; };
}
namespace psycho_fit = mkwvk::psycho_fit;

#include "cut/psycho_fit_witness_type.inc"
;
#include "cut/psycho_wide_aa_type.inc"
;

struct RecordingRes {
    uint64_t private_colour_seq = 0;
    FitAaWitness fit_aa, wide_upscale;
    std::shared_ptr<WideAaImage> fit_coverage, produced_wide_aa, borrowed_fit, borrowed_wide_aa;
};
std::array<RecordingRes, 3> res;
std::array<bool, 3> recorder_finished{true, true, true};
RecordingRes* cur = &res[0];
VkCommandBuffer rec_cmd = 101;
uint64_t rec_value = 7, frame = 19, reached = 0;
bool armed = true;
bool private_wide_dlss_on() { return armed; }
bool vk_part_recorder_finished(int slot) { return recorder_finished.at(slot); }
uint64_t vk_parts_reached() { return reached; }
uint64_t texture_frame_no() { return frame; }

using PrivateColourPool = std::vector<std::shared_ptr<WideAaImage>>;
static PrivateColourPool private_fit_images, private_aa_images;
static uint64_t private_colour_last_used = 0;
constexpr uint64_t kPrivateColourIdleFrames = 120;
#include "cut/psycho_split_owners.inc"

int main() {
    auto* image = acquire_private_colour(private_aa_images, res[0].produced_wide_aa, 1067, 598);
    assert(image);
    image->texture = {37, 1067, 598};
    image->view = 43;
    image->coverage_buffer = 149;
    image->coverage_generation = (uint64_t{4} << 32) | 57;
    image->ordered_write.recorded();
    res[0].wide_upscale = {29, 37, 19, 7, 200, 31, 1067, 598, 101, 8192, 2048, 1};
    draw_submit_private_colour(0, 5);
    const auto writes = draw_ordered_part_writes(0);
    assert(!writes.fit && writes.aa == &image->ordered_write);

    cur = &res[1], rec_cmd = 103;
    draw_carry_private_wide_aa(0, 999); // Wrong recorded command identity.
    assert(!res[1].borrowed_wide_aa && res[0].wide_upscale.stock_image);
    armed = false;
    draw_carry_private_wide_aa(0, 101);
    assert(!res[1].borrowed_wide_aa && !draw_ordered_part_writes(0).aa);
    armed = true;
    draw_carry_private_wide_aa(0, 101);
    assert(res[1].borrowed_wide_aa.get() == image && !res[0].wide_upscale.stock_image);
    assert(res[1].wide_upscale.command == 103 && res[1].wide_upscale.epoch == 200);

    cur = &res[2], rec_cmd = 105;
    draw_carry_private_wide_aa(1, 103); // Keep the original verdict through a further split.
    const psycho_fit::OrderedWrite* verdict = nullptr;
    bool crossed = false;
    auto binding = draw_ordered_wide_coverage(43, verdict, crossed);
    assert(binding.buffer == 149 && binding.generation == image->coverage_generation);
    assert(crossed && verdict == writes.aa && !verdict->ready(crossed)); // A pending submit is never accepted.
    assert(!draw_ordered_wide_coverage(47, verdict, crossed).buffer);
    ++frame;
    assert(!draw_ordered_wide_coverage(43, verdict, crossed).buffer);
    --frame;
    writes.finish(false);
    assert(!verdict->ready(crossed));
    image->ordered_write.recorded();
    writes.finish(true);
    assert(verdict->ready(crossed));

    draw_submit_private_colour(1, 6);
    draw_submit_private_colour(2, 7);
    recorder_finished[0] = false;
    retire_completed_private_colour(reached = 5);
    assert(res[0].produced_wide_aa.get() == image); // Timeline can beat the recorder finalizer.
    recorder_finished[0] = true;
    retire_completed_private_colour(reached = 6);
    assert(!res[0].produced_wide_aa && !res[1].borrowed_wide_aa && res[2].borrowed_wide_aa.get() == image);
    auto* alternate = acquire_private_colour(private_aa_images, res[0].produced_wide_aa, 1067, 598);
    assert(alternate && alternate != image && image->coverage_buffer == 149);
    assert(!acquire_private_colour(private_aa_images, res[0].produced_wide_aa, 1920, 1080));

    draw_discard_private_colour(99, 8192 + 2047, 2);
    assert(!draw_ordered_wide_coverage(43, verdict, crossed).buffer);
    assert(res[2].borrowed_wide_aa.get() == image); // Invalidating the witness cannot free pending reads.
    retire_completed_private_colour(reached = 7);
    assert(acquire_private_colour(private_aa_images, res[2].produced_wide_aa, 1067, 598) == image);
    assert(!image->ordered_write.ready(true));
}
