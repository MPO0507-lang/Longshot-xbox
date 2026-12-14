// #1449: the mesh capture (gpu/vk/dlss_meshcap.h; mesh_capture_spirv.h; vk_temporal.cpp meshcap_motion). A mesh program
// whose corners move by its own rule each frame (the decorative short blades) is drawn twice more after the game's draw,
// run A with this frame's c4 and c5 and run B with the frame before's, into an arena whose layout the draw recording,
// the patched modules and the upscale's shaders all take from dlss_meshcap.h. Here: that layout, the runs' parameters,
// the upscale's push constants against its shaders, and the places the chain and the draw recording hang it on.
#include "check.h"
#include "source_text.h"
#include "capture_push.h"
#include "dlss_meshcap.h"
#include "mesh_capture_spirv.h"
#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

using namespace dlss_meshcap;

TEST_CASE("the arena: the draw arguments, two counters, the trash, the map, run A's slots, run B's slots, in that order") {
    const Layout l = layout(4096, 8192);
    CHECK(kCounterA == kDrawArgs + 1);   // (run A's counter is the upscale's instance count)
    CHECK(kCounterB > kDrawArgs + 3);    // (run B's is past the draw arguments)
    CHECK(kCounterB < kTrash);
    CHECK(l.map == kTrash + kTrashWords);
    CHECK(l.slots_a == l.map + 4096 * kMeshPerTask);
    CHECK(l.slots_b == l.slots_a + 8192 * kSlotWordsA);
    CHECK(l.words == (uint64_t)l.slots_b + 8192ull * kSlotWordsB);
    CHECK(kSlotWordsA == 4 + 96 * 4 + 96);
    CHECK(kSlotWordsB == 4 + 96 * 4);
    CHECK(kVerticesPerSlot == 288);
    CHECK(kLayout.words * 4 < (64ull << 20));
    // (a workgroup with no slot writes its header, corners and indices from the trash's start: they stay in it)
    CHECK(kTrash + kSlotWordsA <= kTrash + kTrashWords);
    CHECK(mesh_capture_spirv::kSlotHead == kHead);
    CHECK(mesh_capture_spirv::kCorners == kCorners);
    CHECK(mesh_capture_spirv::kMeshPerTask == kMeshPerTask);
}

TEST_CASE("the runs' parameters: run A counts in the draw arguments and keeps the indices, run B writes the map") {
    const Params a = params(kLayout, false), b = params(kLayout, true);
    CHECK(a.run == 0);
    CHECK(b.run == 1);
    CHECK(a.counter == kCounterA);
    CHECK(b.counter == kCounterB);
    CHECK(a.slots_at == kLayout.slots_a);
    CHECK(b.slots_at == kLayout.slots_b);
    CHECK(a.slot_words == kSlotWordsA);
    CHECK(b.slot_words == kSlotWordsB);
    CHECK(a.map_write == 0);
    CHECK(b.map_write == 1);
    CHECK(a.map_at == kLayout.map);
    CHECK(a.trash == kTrash);
    CHECK(a.max_slots == kLayout.max_slots);
    CHECK(a.max_tasks == kLayout.max_tasks);
    // (the patch reads them as nine words in this order: mesh_capture_spirv.h's kRun ... kTrash)
    CHECK(offsetof(Params, run) == 0);
    CHECK(offsetof(Params, max_slots) == 4);
    CHECK(offsetof(Params, max_tasks) == 8);
    CHECK(offsetof(Params, slots_at) == 12);
    CHECK(offsetof(Params, slot_words) == 16);
    CHECK(offsetof(Params, counter) == 20);
    CHECK(offsetof(Params, map_write) == 24);
    CHECK(offsetof(Params, map_at) == 28);
    CHECK(offsetof(Params, trash) == 32);
    const std::string patch = read_repo_file("gpu/vk/mesh_capture_spirv.h");
    CHECK(src_has(patch, "enum { kRun, kMaxSlots, kMaxTasks, kSlotsAt, kSlotWords, kCounter, kMapWrite, kMapAt, kTrash };"));
}

TEST_CASE("the upscale's push constants are dlss_meshcap::Push's, and its slots are the arena's") {
    CHECK(offsetof(Push, reproject) == 0u);
    CHECK(offsetof(Push, arena) == 64u);
    CHECK(offsetof(Push, slots_a) == 72u);
    CHECK(offsetof(Push, slots_b) == 76u);
    CHECK(offsetof(Push, map) == 80u);
    CHECK(offsetof(Push, tolerance) == 84u);
    CHECK(offsetof(Push, show) == 88u);
    CHECK(sizeof(Push) == 96u);
    const std::vector<std::string> want = {"mat4 reproject", "uint64_t arena", "uint slots_a, slots_b, map, tolerance",
                                           "uint show", "float limit"};
    for (const char* name : {"dlss_meshcap.vert", "dlss_meshcap.frag"}) {
        CAPTURE(name);
        CHECK(declarations(read_repo_file(std::string("gpu/vk/shaders/") + name), "uniform P {", "} pc;") == want);
    }
    const std::string vert = read_repo_file("gpu/vk/shaders/dlss_meshcap.vert");
    // (the reprojection is written by rows, dlss_math.h reprojection: the shaders read it so, as dlss_prep.comp does. Read
    // by columns the moss's motion pointed to the wrong place: PM, 2026-12-13, "shifted to the wrong spot and stuck there")
    for (const char* name : {"dlss_meshcap.vert", "dlss_meshcap.frag", "dlss_prep.comp"}) {
        CAPTURE(name);
        CHECK(src_has(read_repo_file(std::string("gpu/vk/shaders/") + name), "layout(push_constant, row_major) uniform P {"));
    }
    CHECK(src_has(vert, "const uint kHead = 4u, kCorners = 96u, kSlotWordsA = kHead + kCorners * 5u, kSlotWordsB = kHead + kCorners * 4u;"));
    CHECK(kSlotWordsA == kHead + kCorners * 5);
    // (run B's corner back to the game's depth before the reprojection: the mesh stage wrote (z + w) / 2)
    CHECK(src_has(vert, "before = pc.reproject * vec4(then.xy, then.z * 2.0 - then.w, then.w);"));
    CHECK(src_has(vert, "gl_Position = vec4(now.x, -now.y, now.z, now.w);"));
}

TEST_CASE("the counts: after run B's counter, before the trash; their shader's push constants and words are the header's") {
    CHECK(kStats == kCounterB + 1);
    CHECK(kStats + kStatWords <= kTrash);
    CHECK(offsetof(CountPush, arena) == 0u);
    CHECK(offsetof(CountPush, slots_a) == 8u);
    CHECK(offsetof(CountPush, max_slots) == 20u);
    CHECK(offsetof(CountPush, half_w) == 24u);
    CHECK(offsetof(CountPush, limit) == 32u);
    CHECK(sizeof(CountPush) == 40u);
    const std::string count = read_repo_file("gpu/vk/shaders/dlss_meshcap_count.comp");
    CHECK(declarations(count, "uniform P {", "} pc;") ==
          std::vector<std::string>{"uint64_t arena", "uint slots_a, slots_b, map, max_slots", "float half_w, half_h", "float limit", "uint pad"});
    CHECK(src_has(count, "const uint kStats = 5u;"));
    CHECK(src_has(count, "const uint kHead = 4u, kCorners = 96u, kSlotWordsA = kHead + kCorners * 5u, kSlotWordsB = kHead + kCorners * 4u;"));
}

TEST_CASE("the copies of c4 and c5 and their sets: a ring as long as the chain's other host rings") {
    // (the chain's host rings are six: what a frame wrote stays as it is while later() could still free it)
    CHECK(kRing == 6);
    // (a frame's slot, and the frame before's, which its run B reads: never the same, and the frame before's is the
    // slot that frame wrote)
    for (uint64_t f = 1; f < 40; f++) {
        CHECK(ring_of(f) < kRing);
        CHECK(ring_before(f) != ring_of(f));
        CHECK(ring_before(f) == ring_of(f - 1));
    }
    // (a slot is written again only kRing frames on: a frame that reads it is then that many frames old)
    for (uint64_t f = 0; f < 40; f++)
        for (uint64_t g = f + 1; g < f + kRing; g++) CHECK(ring_of(g) != ring_of(f));
    // (the chain keeps that many copies and sets, and takes the slots from here)
    const std::string chain = read_repo_file("gpu/vk/vk_temporal.cpp");
    CHECK(src_has(chain, "VkDescriptorSet meshcap_sets[dlss_meshcap::kRing][2]{};"));
    CHECK(src_has(chain, "Upload meshcap_copies[dlss_meshcap::kRing];"));
    CHECK(src_has(chain, "constexpr uint32_t kSets = dlss_meshcap::kRing * 2;"));
    CHECK(src_has(chain, "const int ring = (int)dlss_meshcap::ring_of(frame), was = (int)dlss_meshcap::ring_before(frame), at = (int)(frame & 1);"));
}

TEST_CASE("the guard's limit: RX_VK_DLSS_MESHCAP_LIMIT in render pixels, else 6") {
    CHECK(limit_of(nullptr) == kLimit);
    CHECK(limit_of("") == kLimit);
    CHECK(limit_of("2.5") == 2.5f);
    CHECK(limit_of("0") == kLimit);
    CHECK(limit_of("-3") == kLimit);
    CHECK(limit_of("6px") == kLimit);
    CHECK(kLimit == 6.0f);
}

TEST_CASE("a program's runs: listed, native mesh shaders, one draw, into the scene's depth") {
    CHECK(wanted(true, false, true, true));
    CHECK(!wanted(false, false, true, true));
    CHECK(!wanted(true, true, true, true));    // (the compute fallback: no task or mesh stage to patch)
    CHECK(!wanted(true, false, false, true));  // (several draws: their tasks' numbers start again in each)
    CHECK(!wanted(true, false, true, false));
    CHECK(std::string(kDefault) == "8a8304edb7bdf4bf");
}

TEST_CASE("the chain and the draw recording hang the mesh capture where the others are") {
    const std::string draw = read_repo_file("gpu/vk/vk_draw.cpp"), chain = read_repo_file("gpu/vk/vk_temporal.cpp");
    CHECK(src_has(chain, "const int meshed = meshcap_motion(cmd, cam, previous, rw, rh, dview, motion);"));
    // (in the engines' path, after the turf's: the first is frame generation's inputs' path)
    const size_t turf = src_at(chain, "const int turfed = turf_motion(cmd, cam, previous, rw, rh, dview, motion, seen);");
    CHECK(chain.find("const int meshed = meshcap_motion(cmd, cam, previous, rw, rh, dview, motion);", turf) != std::string::npos);
    CHECK(src_has(chain, "if (show_motion && (actors || captured || turfed || meshed)) {"));
    // (both of the indirect mesh draws' calls are followed by the runs)
    size_t n = 0;
    const std::string call = "mesh_capture_after(cmd, p, s, at, topo, d, [&](VkCommandBuffer c) {";
    for (size_t at = draw.find(call); at != std::string::npos; at = draw.find(call, at + 1)) n++;
    CHECK(n == 2);
    // (the copy's layout has set 1 after the program's own, and only there: a copy with another set 1 is not drawn with)
    CHECK(src_has(draw, "if (rt_set_count == mesh_capture_spirv::kSet) rt_sets[rt_set_count++] = temporal_meshcap_set_layout();"));
    CHECK(mesh_capture_spirv::kSet == 1);
    // (a copy whose layout was not made lets its modules go)
    const size_t refused = src_at(draw, "its layout with set 1 not made");
    REQUIRE(refused != std::string::npos);
    const size_t let_go = draw.rfind("vkDestroyShaderModule(dev.device, st.module, nullptr), st.module = VK_NULL_HANDLE;", refused),
                 failed = draw.rfind("if (!v->layout || v->failed) {", refused);
    REQUIRE(let_go != std::string::npos);
    REQUIRE(failed != std::string::npos);
    CHECK(let_go > failed);
    // (run A before run B: B reads the frame before's c4 and c5)
    const size_t a = src_at(draw, "mesh_capture_spirv::kSet, 1, &a, 0, nullptr);"), b = src_at(draw, "mesh_capture_spirv::kSet, 1, &b, 0, nullptr);");
    REQUIRE(a != std::string::npos);
    CHECK(a < b);
}
