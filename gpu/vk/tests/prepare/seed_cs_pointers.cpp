// The seed's compute programs answer the storage buffer pass's pointer question from their control section (issue 940:
// left to the run-time search, one hung the GPU in Kokiri Forest): vk_bank.cpp's CsLayout and seed_cs_buffer_word, cut.
#include "check.h"
#include "src_rules.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#include <optional>
unsigned decodes;
#ifdef LS_NVN_PARITY
extern "C" nvn_control_layout_fn hos_nvn_replay_control_layout;
nvn_control_layout_fn* transfer_control_layout() { ++decodes; return hos_nvn_replay_control_layout; }
#else
nvn_control_layout_fn* transfer_control_layout() { ++decodes; return nullptr; }
#endif
#include "cut/seed_cs_layout.inc"
TEST_CASE("aligned seed queries read only address words from the two buffer tables") {
    uint8_t control[0xd8]{};
    control[0xa9] = 5, control[0xb1] = 17, control[0xb2] = 19;
    decodes = 0;
    set_seed_cs_control(control);
    CHECK(has_seed_cs_control());
    for (uint32_t o = 0; o < 0xa00; o += 4) {
        const bool bound = (o >= 0x30 && o < 0x130) || (o >= 0x140 && o < 0x240);
        CHECK(seed_cs_buffer_word(o) == (bound && !(o & 15)));
    }
    set_seed_cs_control(nullptr);
    CHECK(!has_seed_cs_control());
    CHECK(decodes == 1);
}
TEST_CASE("the seed's compute programs take c0's uniform and storage buffer table entries for pointers, nothing else") {
    auto want = [](uint32_t offset, bool expected) { CAPTURE(offset); CHECK(seed_cs_buffer_word(offset) == expected); };
    uint8_t control[0xd8]{};
    control[0xa9] = 5;   // (push constants: 5 words, the area rounded to 32 bytes: tables from 0x30)
    control[0xb1] = 2, control[0xb2] = 3, control[0xb3] = 4, control[0xb6] = 1;
    want(0x30, false);   // (nothing given: not the seed's)
    set_seed_cs_control(control);
    for (uint32_t o : {0x30u, 0x40u, 0x50u, 0x60u, 0x70u}) want(o, true);   // (2 uniform buffers at 0x30, 3 storage at 0x50)
    for (uint32_t o : {0x0u, 0x8u, 0x10u, 0x18u, 0x20u, 0x28u, 0x34u, 0x38u, 0x58u, 0x78u, 0x80u, 0x88u, 0x90u, 0xa0u, 0x880u})
        want(o, false);   // (workgroup counts, push area, an entry's high word and size, texture handles, past the layout)
    control[0xb1] = 0, control[0xb2] = 20, control[0xa9] = 0;   // (more slots than the 16 the back end binds)
    set_seed_cs_control(control);
    want(0x10, true), want(0x100, true), want(0x110, false);
    set_seed_cs_control(nullptr);
    want(0x10, false);
    const std::string ask = repo_block("gpu/vk/vk_shader.cpp", "bool IsCbufStorageBufferPointer(u32 index, u32 offset) override {");
    src_in_order(ask, {"has_seed_cs_control()", "seed_cs_buffer_word(offset)", "ReadCbufValue("});
}

TEST_CASE("the declared table extent survives clamping the number of usable slots") {
    uint8_t control[0xd8]{};
    for (unsigned i = 0; i < 256; ++i) {
        control[0xa9] = uint8_t(i);
        control[0xb1] = uint8_t(255 - i);
        control[0xb2] = uint8_t(i);
        control[0xb3] = uint8_t(i ^ 0x55);
        control[0xb6] = uint8_t(i ^ 0xaa);
        set_seed_cs_control(control);
        const auto l = cs_layout_of(control + 0x58);
        const uint32_t u = 16 + ((4 * i + 15) & ~15u);
        const uint32_t s = u + (255 - i) * 16;
        CHECK(l.ubo_at() == u);
        CHECK(l.ssbo_at() == s);
        CHECK(l.tex_at() == s + i * 16);
        CHECK(l.tex == (i ^ 0x55));
        CHECK(l.img == (i ^ 0xaa));
        for (auto off : {u, u + 240, u + 256, s, s + 240, s + 256, UINT32_MAX}) {
            const bool hit = (off >= u && off < s && off - u < 256) ||
                             (off >= s && off < s + 16 * i && off - s < 256);
            CHECK(seed_cs_buffer_word(off) == hit);
        }
    }
    set_seed_cs_control(nullptr);
}
