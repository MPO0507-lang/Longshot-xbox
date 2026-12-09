// (longshot) A depth bias for the see-through effects the game lays on a surface, while the temporal upscalers' camera
// jitter is on (vk_draw.cpp dynamic_state; RX_VK_JITTER_TIE_BIAS=0 turns it off). Plain code with no Vulkan calls:
// tests/test_jitter_tie_bias.py compiles it alone.
//
// The game draws some effects onto a surface with no depth bias of their own: the light wall in the Master Sword cutscene
// stands on the platform's rim, blended, testing the scene's depth LESS_OR_EQUAL without writing it (its draws' polygon
// offset is off, the scene's depth is DEPTH32F on the console too). Where the two surfaces meet, their depths are equal to
// the last bits, and which one wins the test depends on exactly where in the pixel it is made. Without the camera jitter
// that place never moves, so one of them always wins: steady, as on the console. With it (DLSS, DLAA, FSR, XeSS, GSR 2: a
// sub-pixel offset of the projection each frame, the hook sites jitter.view*) the place moves every frame and the winner
// flips with it: the wall's foot goes dark in flashes, with every temporal upscaler and never with Upscaler Off, and
// steady with RX_VK_DLSS_JITTER=0.
//
// The game says who wins such a tie: a draw that tests LESS_OR_EQUAL asks to be drawn where its depth equals what is there,
// one that tests LESS asks the surface to stay. Such a LESS_OR_EQUAL draw gets the bias the game gives its own decal-like
// effects (their polygon offset: constant -5, slope -0.5), so it wins the tie it asks for at every jitter step. A draw with
// a bias of its own (the game's polygon offset, or a mod's override) keeps it; a draw that writes depth, whose colour does
// not depend on what is under it, tests anything but LESS_OR_EQUAL, or draws on another depth than this frame's jittered
// scene depth (another view, another level or layer) is left as the game set it, and nothing changes while no jitter is on.
#pragma once

#include <cstdint>

namespace mkwvk::jitter_tie {

constexpr float kConstant = -5.0f;   // (units: the game's own constant for its decal-like effects)
constexpr float kSlope = -0.5f;      // (by slope: the game's own; half a pixel of the surface's depth slope)

/// A draw as dynamic_state sees it before its fast path
struct Draw {
    bool switch_on = false;        // (RX_VK_JITTER_TIE_BIAS not off)
    bool scene_jittered = false;   // (its depth is this frame's scene depth, level 0 layer 0, and that camera carries a jitter)
    bool tests = false;            // (depth test on)
    bool writes = false;           // (depth write on)
    bool reads_destination = false;// (a written target's blend reads what is under it: a see-through effect)
    bool ties_win = false;         // (the test is LESS_OR_EQUAL: the game asks to be drawn where the depths are equal)
    bool own_bias = false;         // (the game's polygon offset is on, or a mod's bias override matched it)
};

/// The jittered scene depth of a frame as one value: the frame's low 32 bits and the depth texture's creation number
/// (Texture::id). A scene camera publishes it in one atomic store when it is taken and carries a jitter (0 otherwise), and a
/// draw compares it in one load: no lock on the draw's path (vk_temporal.cpp temporal_scene_depth_jittered,
/// vk_fsr3_inputs.cpp scene_depth_jittered). Never 0: frames count from 1
inline uint64_t scene_key(uint64_t frame, uint32_t depth_id) {
    return (frame & 0xffffffffull) << 32 | depth_id;
}

/// Whether the draw gets the tie bias
inline bool wanted(const Draw& d) {
    return d.switch_on && d.scene_jittered && d.tests && !d.writes && d.reads_destination && d.ties_win && !d.own_bias;
}

/// The draw's bias (constant, clamp, slope, as DynState::bias) and whether it is on, with the tie bias where tie is set
inline void apply(bool tie, float bias[3], bool& on) {
    if (!tie) return;
    bias[0] = kConstant, bias[1] = 0.0f, bias[2] = kSlope;
    on = true;
}

}  // namespace mkwvk::jitter_tie
