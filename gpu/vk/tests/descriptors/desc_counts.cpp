// A program's descriptor counts kept with it, packed in one word (gpu/vk/draw_key.h desc_counts_pack/unpack): every count
// back as it went in, the three apart, counts that do not fit "not counted". Test the production census and cache too.
#include <atomic>
#include <cstddef>
#include "std_all.h"
#include <sstream>
#include "check.h"
#include "gpu/vk/draw_key.h"
#include "flat_map.h"
#include "vk_shader.h"
using namespace mkwvk;

TEST_CASE("descriptor counts packed in one word come back as they went in; ones too big are not kept") {
    const size_t most = (1u << 21) - 1;
    const size_t values[] = {0, 1, 2, 7, 16, 255, 256, 4095, 65536, most - 1, most};
    for (size_t a : values)
        for (size_t b : values)
            for (size_t c : values) {
                const uint64_t w = desc_counts_pack(a, b, c);
                CAPTURE(a); CAPTURE(b); CAPTURE(c);
                REQUIRE(w != ~0ull);
                size_t x = 99, y = 99, z = 99;
                desc_counts_unpack(w, &x, &y, &z);
                CHECK(x == a); CHECK(y == b); CHECK(z == c);
            }
    CHECK(desc_counts_pack(most + 1, 0, 0) == ~0ull);
    CHECK(desc_counts_pack(0, most + 1, 0) == ~0ull);
    CHECK(desc_counts_pack(0, 0, most + 1) == ~0ull);
    CHECK(desc_counts_pack((size_t)1 << 40, 1, 1) == ~0ull);
}

namespace mkwvk {
static unsigned requests;
#ifdef LS_NVN_PARITY
extern "C" nvn_desc_plan_fn hos_nvn_desc_plan;
nvn_desc_plan_fn* transfer_desc_plan() { ++requests; return hos_nvn_desc_plan; }
#else
nvn_desc_plan_fn* transfer_desc_plan() { ++requests; return nullptr; }
#endif
#include "cut/descriptor_counts.inc"

static void verify(const Program& p, size_t buffers, size_t images, size_t views, unsigned repeats = 2) {
    const bool safe = program_ubo_delta_safe(p);
    const uint64_t word = desc_counts_pack(buffers, images, views) | (uint64_t(safe) << 63);
    const bool cached = p.ready && word != ~0ull;
    requests = 0;
    for (unsigned i = 0; i < repeats; ++i) {
        size_t b = 99, t = 99, v = 99;
        CHECK(descriptor_counts(p, b, t, v) == safe);
        CHECK(b == buffers);
        CHECK(t == images);
        CHECK(v == views);
        CHECK(p.desc_counts.load() == (cached ? word : ~0ull));
    }
    CHECK(requests == (cached ? 1u : repeats));
    if (repeats == 128) std::printf("descriptor builds %u, safety decisions %u, eligible %d\n", repeats, requests, int(safe));
}

TEST_CASE("uniform eligibility is per completed program, including empty and uncacheable counts") {
    Program p;
    verify(p, 0, 0, 0);
    auto& d = p.stages.emplace_back().info;
    d.constant_buffer_descriptors.push_back({0, 2});
    d.constant_buffer_descriptors.push_back({1, 3});
    d.storage_buffers_descriptors.push_back({0, 0, 5, false});
    d.texture_descriptors.emplace_back().count = 7;
    d.texture_buffer_descriptors.emplace_back().count = 9;
    d.image_buffer_descriptors.emplace_back().count = 11;
    p.ready = true;
    verify(p, 10, 7, 20, 128);
    CHECK(program_ubo_delta_safe(p));
    Program other;
    other.stages.emplace_back().info.storage_buffers_descriptors.push_back({0, 0, 5, true});
    other.ready = true;
    CHECK(other.key == p.key);
    verify(other, 5, 0, 0, 128);
    CHECK_FALSE(program_ubo_delta_safe(other));

    for (uint32_t n : {0u, (1u << 21) - 1, 1u << 21, ~0u}) {
        for (bool global : {false, true}) {
            Program large;
            auto& info = large.stages.emplace_back().info;
            info.native_global_bounds = global;
            info.constant_buffer_descriptors.push_back({0, n});
            info.texture_descriptors.emplace_back().count = n;
            info.texture_buffer_descriptors.emplace_back().count = n;
            large.ready = true;
            verify(large, n, n, n);
        }
    }
}

TEST_CASE("all binding families agree with the original uniform eligibility scan") {
    for (int id : {-1, 0, 1, 4, 5, 6, 7, 8, 31, 32, 256}) {
        Program p;
        p.stages.emplace_back().nvn_stage = id;
        p.ready = true;
        verify(p, 0, 0, 0);
    }
    for (size_t n : {0, 1, 8, 9}) {
        Program p;
        p.stages.resize(n);
        p.ready = true;
        verify(p, 0, 0, 0);
    }
    for (uint32_t bank : {0u, 2u, 3u, ~0u}) {
        for (uint32_t off : {0x880u, 0xff0u, 0x80000010u}) {
            for (uint32_t count : {1u, 3u}) {
                Program p;
                p.stages.emplace_back().info.storage_buffers_descriptors.push_back({bank, off, count, false});
                p.ready = true;
                verify(p, count, 0, 0);
            }
        }
        for (uint32_t handle : {0u, ~0u}) {
            Program buffer;
            auto& ib = buffer.stages.emplace_back().info.image_buffer_descriptors.emplace_back();
            ib.count = 1;
            ib.cbuf_index = bank;
            ib.handle_program = handle;
            buffer.ready = true;
            verify(buffer, 0, 0, 1);
            for (bool secondary : {false, true}) {
                for (bool enabled : {false, true}) {
                    Program p, v;
                    auto fill = [&](auto& t) {
                        t.count = 2;
                        t.cbuf_index = secondary ? 1u : bank;
                        t.handle_program = handle;
                        t.secondary_cbuf_index = bank;
                        t.has_secondary = enabled;
                    };
                    fill(p.stages.emplace_back().info.texture_descriptors.emplace_back());
                    fill(v.stages.emplace_back().info.texture_buffer_descriptors.emplace_back());
                    p.ready = v.ready = true;
                    verify(p, 0, 2, 0);
                    verify(v, 0, 0, 2);
                }
            }
        }
    }
    Program image;
    image.stages.emplace_back().info.image_descriptors.emplace_back().count = 0;
    image.ready = true;
    verify(image, 0, 0, 0);
}
} // namespace mkwvk
