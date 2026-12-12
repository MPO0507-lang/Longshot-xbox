#include <algorithm>
#include <cassert>
#include <cstdint>
#include <memory>
#include <vector>
using VkImageView = int;
struct Texture { int image = 0, allocation = 0; };
struct WideAaImage { Texture texture; int view = 0, coverage_buffer = 0, coverage_alloc = 0; };
struct RecordingRes {
    uint64_t private_colour_seq = 0;
    std::shared_ptr<WideAaImage> owner;
};
using PrivateColourPool = std::vector<std::shared_ptr<WideAaImage>>;
PrivateColourPool private_fit_images, private_aa_images;
[[maybe_unused]] uint64_t private_colour_last_used = 0;
[[maybe_unused]] constexpr uint64_t kPrivateColourIdleFrames = 120;
std::vector<RecordingRes> res(2);
bool recorder_finished[] = {false, false};
bool vk_part_recorder_finished(int slot) { return recorder_finished[slot]; }
void retire_private_colour(RecordingRes& slot) { slot = {}; }
uint64_t frame = 0;
[[maybe_unused]] uint64_t texture_frame_no() { return frame; }
struct { int device = 0; } dev;
std::vector<int> destroyed_views, destroyed_images, destroyed_buffers;
[[maybe_unused]] void vkDestroyImageView(int, int view, void*) { destroyed_views.push_back(view); }
[[maybe_unused]] void destroy_image(int image, int) { destroyed_images.push_back(image); }
[[maybe_unused]] void destroy_buffer(int buffer, int) { destroyed_buffers.push_back(buffer); }
int handed_to_reaper = 0;
[[maybe_unused]] void destroy_image_later(int image, int allocation, const std::vector<int>& views,
                                         int buffer, int buffer_allocation) {
    ++handed_to_reaper;
    for (int view : views) vkDestroyImageView(dev.device, view, nullptr);
    if (image) destroy_image(image, allocation);
    if (buffer) destroy_buffer(buffer, buffer_allocation);
}

#include "cut/psycho_retire_pool.inc"

int main() {
    private_colour_last_used = 50;
    private_fit_images.push_back(std::make_shared<WideAaImage>(WideAaImage{{1, 1}, 1}));
    private_aa_images.push_back(std::make_shared<WideAaImage>(WideAaImage{{2, 2}, 2, 2, 2}));
    res[0] = {10, private_fit_images[0]};
    res[1] = {20, private_aa_images[0]};

    // Keep hot allocations, even if already unused, and preserve both in-flight slots.
    frame = 169;
    private_aa_images.push_back(std::make_shared<WideAaImage>(WideAaImage{{3, 3}, 3}));
    retire_completed_private_colour(10);
    assert(private_aa_images.size() == 2 && "a sole-owner hot allocation was reclaimed before the idle threshold");
    assert(destroyed_images.empty());
    private_aa_images.pop_back();
    assert(res[0].owner && res[1].owner);
    frame = 170;
    retire_completed_private_colour(10);
    assert(destroyed_images.empty());

    // The fit GPU signal has arrived but recorder finalization lagged. Now recycle only the fit.
    recorder_finished[0] = true;
    recorder_finished[1] = true;
    retire_completed_private_colour(10);
    assert(private_fit_images.empty() && "idle fit allocation stayed resident after GPU and recorder retirement");
    assert((destroyed_images == std::vector<int>{1}));
    assert((destroyed_views == std::vector<int>{1}));
    assert(destroyed_buffers.empty());

    // A separate handoff reference must protect the AA image even after its recorded GPU use ends.
    auto held_by_consumer = private_aa_images[0];
    retire_completed_private_colour(20);
    assert(!res[1].owner && private_aa_images.size() == 1);
    held_by_consumer.reset();
    retire_completed_private_colour(20);
    assert(private_aa_images.empty());
    assert((destroyed_views == std::vector<int>{1, 2}));
    assert((destroyed_images == std::vector<int>{1, 2}));
    assert((destroyed_buffers == std::vector<int>{2}));
    retire_completed_private_colour(20);
    assert(destroyed_images.size() == 2);
    assert(handed_to_reaper == 2 && "idle present freed the private allocations on the render thread");
}
