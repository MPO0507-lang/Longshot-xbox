// buffer_side (vk_xfer.cpp): a buffer/image copy's layout and the pool span it binds, exactly as long as the rows it
// reads (no padding after the last row), for uploads and readbacks; a truncated pool or a short row is refused.
#include "check.h"
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include <algorithm>
#include "gpu/render/rx_nvn.h"
#ifdef LS_NVN_PARITY
extern "C" nvn_copy_layout_fn hos_nvn_replay_copy_layout;
static nvn_copy_layout_fn* transfer_layout() { return hos_nvn_replay_copy_layout; }
#else
static nvn_copy_layout_fn* transfer_layout() { return nullptr; }
#endif
struct Texture {};
struct NvnState { int64_t copy_stride = 0; };
struct BufferRef { VkBuffer buffer{}; uint64_t offset = 0, size = 0; explicit operator bool() const { return buffer != VK_NULL_HANDLE; } };
uint64_t pool_size, requested;
unsigned binds;
bool expect_written;
void warn(int, const char*) {}
BufferRef gpu_buffer_bind(uint64_t addr, uint64_t size, bool written) {
    ++binds, requested = size;
    CHECK(written == expect_written);
    return addr && size <= pool_size ? BufferRef{(VkBuffer)1, 0, size} : BufferRef{};
}
#include "cut/xfer_sub.inc"
;
#include "cut/xfer_copy_layout.inc"

static void run(uint32_t w, uint32_t h, uint32_t d, uint32_t layers_n, int bw, int bh, uint32_t bpb, int64_t stride,
                uint64_t available, uint64_t expected, bool valid) {
    Sub s;
    s.w = w, s.h = h, s.d = d, s.layers = layers_n, s.bw = bw, s.bh = bh, s.bpb = bpb;
    s.aspect = VK_IMAGE_ASPECT_COLOR_BIT, s.level = 2, s.layer = 3, s.x = 4, s.y = 8;
    for (bool written : {false, true}) {
        NvnState state{stride};
        BufferRef span;
        VkBufferImageCopy copy{};
        uint64_t size = 0;
        pool_size = available, requested = 0, binds = 0, expect_written = written;
        CAPTURE(w);
        CAPTURE(h);
        CAPTURE(written);
        REQUIRE(buffer_side(state, s, 0x1000, size, copy, span, written) == valid);
        if (!valid) {
            CHECK(binds == (expected ? 1u : 0u));
            continue;
        }
        CHECK((binds == 1 && requested == expected && size == expected));
        CHECK((copy.bufferOffset == 0 && copy.bufferRowLength == (stride > 0 ? stride / bpb * bw : ((w + bw - 1) / bw) * bw)));
        CHECK(copy.bufferImageHeight == ((h + bh - 1) / bh) * bh);
        CHECK((copy.imageSubresource.mipLevel == 2 && copy.imageSubresource.baseArrayLayer == 3 && copy.imageSubresource.layerCount == layers_n));
        CHECK((copy.imageOffset.x == 4 && copy.imageOffset.y == 8));
        CHECK((copy.imageExtent.width == w && copy.imageExtent.height == h && copy.imageExtent.depth == d));
    }
}

TEST_CASE("copy layouts and their exact spans") {
    run(2, 2, 1, 1, 1, 1, 4, 16, 24, 24, true);   // (no padding read after the last row)
    run(2, 1, 1, 1, 1, 1, 4, 16, 8, 8, true);
    run(2, 2, 1, 3, 1, 1, 4, 16, 88, 88, true);   // (layers between keep their padding)
    run(2, 2, 3, 1, 1, 1, 4, 16, 88, 88, true);
    run(5, 5, 1, 1, 4, 4, 16, 48, 80, 80, true);  // (partial BC edge blocks)
    run(2, 2, 1, 1, 1, 1, 4, 0, 16, 16, true);
    run(2, 2, 1, 1, 1, 1, 4, 16, 23, 24, false);  // (a truncated pool)
    run(2, 2, 1, 1, 1, 1, 4, 7, 32, 0, false);    // (a row too short)
    run(2, 2, 1, 1, 1, 1, 4, -1, 16, 16, true);
    run(2, 2, 1, 1, 1, 1, 4, 9, 32, 0, false);
    run(2, 2, 1, 1, 1, 1, 4, INT64_MAX - 3, 32, 0, false);
    run(1, 2, UINT32_MAX, UINT32_MAX, 1, 1, 1, 0, UINT64_MAX, 0, false);
    run(1, UINT32_MAX, 1, UINT32_MAX, 1, 1, 8, 0, UINT64_MAX, 0, false);
}

#ifdef LS_NVN_PARITY
TEST_CASE("Rust matches the C++ layout and rejection reason for odd edges, strides and overflow") {
    for (const auto& block : {nvn_copy_dims{0, 0, 0, 1, 1, 1, 1, 4, 0},
                              nvn_copy_dims{0, 0, 0, 2, 1, 4, 4, 8, 0},
                              nvn_copy_dims{0, 0, 0, 1, 2, 4, 4, 16, 0},
                              nvn_copy_dims{0, 0, 0, 1, 3, 5, 4, 16, 0},
                              nvn_copy_dims{0, 0, 0, 1, UINT32_MAX, 12, 12, 16, 0}}) {
        for (auto w : {1u, 4u, 13u, 1280u, 0x7fffffffu, UINT32_MAX - 3, UINT32_MAX}) {
            for (auto h : {1u, 5u, 720u, 0x7fffffffu, UINT32_MAX - 3, UINT32_MAX}) {
                auto dims = block;
                dims.w = w;
                dims.h = h;
                const int64_t tight = int64_t((w + dims.bw - 1) / dims.bw) * dims.bpb;
                for (int64_t stride : {int64_t(-1), int64_t(0), tight - 1, tight, tight + 1, tight + dims.bpb, INT64_MAX - 15}) {
                    dims.stride = stride;
                    nvn_copy_layout ref{}, got{};
                    const int status = copy_layout_cpp(&dims, &ref);
                    REQUIRE(transfer_layout()(&dims, &got) == status);
                    if (status == NVN_COPY_OK) {
                        CHECK(got.size == ref.size);
                        CHECK(got.row_length == ref.row_length);
                        CHECK(got.image_height == ref.image_height);
                    }
                }
            }
        }
    }
}
#endif
