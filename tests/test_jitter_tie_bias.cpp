// tests/test_jitter_tie_bias.py's C++ part: gpu/vk/jitter_tie_bias.h on the Master Sword cutscene's light wall and the draws
// it must leave as the game set them.
#include "../gpu/vk/jitter_tie_bias.h"

#include <cstdio>
#include <cstdlib>

namespace jt = mkwvk::jitter_tie;

static int failures = 0;

static void check(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "FAIL: %s\n", what);
        failures++;
    }
}

// (the light wall's draws: blended, testing the scene's depth LESS_OR_EQUAL, not writing it, no polygon offset of their own)
static jt::Draw wall(bool jitter) {
    jt::Draw d;
    d.jitter = jitter, d.scene_depth = true, d.tests = true, d.writes = false, d.blends = true, d.ties_win = true;
    d.own_bias = false;
    return d;
}

// (what dynamic_state hands over: the game's polygon offset, or zeros with it off)
static bool biased(const jt::Draw& d, float out[3], float game_constant = 0.0f, float game_slope = 0.0f) {
    out[0] = game_constant, out[1] = 0.0f, out[2] = game_slope;
    bool on = d.own_bias;
    jt::apply(d, out, on);
    return on;
}

int main() {
    float b[3];

    // (the wall while a temporal upscaler jitters: the game's own decal bias, so it wins the tie at every jitter step)
    check(biased(wall(true), b), "the light wall, jitter on: biased");
    check(b[0] == -5.0f && b[1] == 0.0f && b[2] == -0.5f, "the light wall, jitter on: constant -5, clamp 0, slope -0.5");

    // (no jitter: Upscaler Off and the game's own network: as the game set it, as on the console)
    check(!biased(wall(false), b) && b[0] == 0.0f && b[2] == 0.0f, "jitter off: no bias");

    // (a draw the game biases itself keeps the game's bias, not ours on top)
    jt::Draw own = wall(true);
    own.own_bias = true;
    check(biased(own, b, -5.0f, -0.5f) && b[0] == -5.0f && b[2] == -0.5f, "the game's own bias kept as it is");
    check(biased(own, b, -2.0f, -1.0f) && b[0] == -2.0f && b[2] == -1.0f, "another bias of the game's kept as it is");

    // (each condition on its own)
    jt::Draw d = wall(true);
    d.writes = true;
    check(!biased(d, b), "a draw that writes depth: no bias");
    d = wall(true);
    d.blends = false;
    check(!biased(d, b), "a draw that does not blend: no bias");
    d = wall(true);
    d.tests = false;
    check(!biased(d, b), "a draw that does not test depth: no bias");
    d = wall(true);
    d.ties_win = false;
    check(!biased(d, b), "a draw that tests LESS (the game leaves ties to the surface) or keeps the farther: no bias");
    d = wall(true);
    d.scene_depth = false;
    check(!biased(d, b), "a draw on another depth than the scene's (a shadow map, a portrait): no bias");

    if (failures) {
        std::fprintf(stderr, "%d check(s) failed\n", failures);
        return EXIT_FAILURE;
    }
    std::printf("jitter tie bias: 11 cases ok\n");
    return EXIT_SUCCESS;
}
