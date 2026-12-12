// #1449: a flow-map water's slide in the motion image (vk_temporal.cpp flow_phase_step; vk_temporal.h CaptureFlow). The
// game moves a layer's texture along the flow map by fract(rate x time): the phase's step from one frame to the next is
// rate x the time's step, modulo one cycle (a whole cycle is the cross-fade back where it was), the nearer way round. The
// river has two such layers, its ripples and its foam, each with a rate of its own.
// Also the push constants of shaders/dlss_flow.vert and .frag against FlowPush.
#include "check.h"
#include "source_text.h"
#include "capture_push.h"
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <string>
#include <vector>

#include "cut/capture_flow_phase_step.inc"
#include "cut/capture_flow_push.inc"
;

TEST_CASE("a flow layer's phase step is its rate x the time's step, the same when the time starts again") {
    // (Zora's River's ripples: rate 80, the time moves 1/1800 a frame at 30 fps)
    const float frame = 1.0f / 1800.0f;
    CHECK(flow_phase_step(80, 0.4f + frame, 0.4f) == doctest::Approx(80.0 / 1800.0).epsilon(2e-3));
    const float usual = flow_phase_step(80, 0.4f + frame, 0.4f);
    // (the time is a cycle of 1: 0.9998 to 0.00036 is the same step on, and the rate is a whole number, so the phase
    // goes on where it was. A step back was once taken for a reset and gave no slide for that frame)
    CHECK(flow_phase_step(80, 0.9998f + frame - 1.0f, 0.9998f) == doctest::Approx(usual).epsilon(2e-2));
    CHECK_MESSAGE((flow_phase_step(80, 0.9998f + frame - 1.0f, 0.9998f) > 0.03f), "the slide goes on when the time starts again");
    // (another layer of the same water, another rate: the foam's)
    CHECK(flow_phase_step(30, 0.4f + frame, 0.4f) == doctest::Approx(30.0 / 1800.0).epsilon(2e-3));
    // (a step of more than half a cycle is the cross-fade the nearer way round: 0.8 of a cycle on is 0.2 back)
    CHECK(flow_phase_step(80, 0.41f, 0.4f) == doctest::Approx(-0.2).epsilon(2e-2));
    CHECK(flow_phase_step(80, 0.4f, 0.4f + frame) == doctest::Approx(-usual).epsilon(2e-3));
}

TEST_CASE("a flow layer that does not slide: a time that stands, no rate, a time that is not a number") {
    CHECK(flow_phase_step(80, 0.4f, 0.4f) == 0.0f);
    CHECK(flow_phase_step(0, 0.5f, 0.4f) == 0.0f);
    const float nan = std::numeric_limits<float>::quiet_NaN(), inf = std::numeric_limits<float>::infinity();
    for (const float bad : {nan, inf, -inf}) {
        CAPTURE(bad);
        CHECK(flow_phase_step(80, bad, 0.4f) == 0.0f);
        CHECK(flow_phase_step(80, 0.4f, bad) == 0.0f);
        CHECK(flow_phase_step(bad, 0.5f, 0.4f) == 0.0f);
    }
}

TEST_CASE("the flow shaders' push constants are FlowPush's, and the foam layer is what the chain and the shader say") {
    // (std430: the two addresses, a vec2 at 16, a uint, then five floats from 28)
    CHECK(offsetof(FlowPush, now) == 0u);
    CHECK(offsetof(FlowPush, then) == 8u);
    CHECK(offsetof(FlowPush, jitter_then) == 16u);
    CHECK(offsetof(FlowPush, tolerance) == 24u);
    CHECK(offsetof(FlowPush, k) == 28u);
    CHECK(offsetof(FlowPush, foam_k) == 32u);
    CHECK(offsetof(FlowPush, foam_phase) == 36u);
    CHECK(offsetof(FlowPush, foam_reach) == 40u);
    CHECK(offsetof(FlowPush, foam_scale) == 44u);
    CHECK(sizeof(FlowPush) == 48u);
    const std::vector<std::string> want = {"uint64_t now", "uint64_t then", "vec2 jitter_then", "uint tolerance", "float k",
                                           "float foam_k", "float foam_phase", "float foam_reach", "float foam_scale"};
    for (const char* name : {"dlss_flow.vert", "dlss_flow.frag"}) {
        CAPTURE(name);
        CHECK(declarations(read_repo_file(std::string("gpu/vk/shaders/") + name), "uniform P {", "} pc;") == want);
    }
    // the chain: both layers' steps from the same two times; a water with no foam layer pushes a scale of 0 (FlowPush's
    // start) and the flow map at the mask's binding, and the shader then leaves every pixel the ripples' slide
    const std::string chain = read_repo_file("gpu/vk/vk_temporal.cpp");
    CHECK(src_has(chain, "const float dphase = flow_phase_step(c.fl.rate, c.fl.time, then_time);"));
    CHECK(src_has(chain, "dfoam = flow_phase_step(c.fl.foam_rate, c.fl.time, then_time);"));
    CHECK(src_has(chain, "f.foam = c.fl.foam.imageView ? c.fl.foam : c.fl.map"));
    const std::string frag = read_repo_file("gpu/vk/shaders/dlss_flow.frag");
    CHECK(src_has(frag, "if (pc.foam_scale != 0.0) {"));
    CHECK(src_has(frag, "slide = mix(slide, foam_slide, clamp(foam * 2.0, 0.0, 1.0));"));
    CHECK(src_has(frag, "px -= slide;"));
    // the mask is looked up before the first discard: its lookups take derivatives
    CHECK(src_at(frag, "textureGrad(foam_mask,") < src_at(frag, "discard;"));
    // the draw reads the foam's values with the ripples', and a foam it cannot read leaves the capture the ripples' alone
    const std::string draw = read_repo_file("gpu/vk/vk_draw.cpp");
    CHECK(src_has(draw, "f.foam = *foam, f.foam_strength = fa, f.foam_rate = std::nearbyint(fb / fa * 0.4f), f.foam_scale = fs;"));
    CHECK(src_has(draw, "{0xffbbbce750243eb1ull, 19, 9, 81, 11, 76, 11, 78, 20, 11, 77, 11, 79, 11, 57},"));
}
