#version 450
// Picture adjustment's one pass (game/mods/colour-adjust, docs/modding/gfx.md#output-effects): brightness, contrast,
// saturation and gamma over the finished picture, for a screen that shows the game too dark, too flat or too dull. Run
// after the CRT filter and before Colour vision's correction. The grade is taken in light, with the picture's white at 1:
//  - On the SDR picture (hdr 0) its colours are as the display shows them, sRGB-encoded: they are decoded to light,
//    graded and encoded again.
//  - While the game presents HDR (hdr 1, the effect asks for nits) the picture is linear light in nits: it is divided by
//    the paper white, graded and multiplied back, so the sliders move the same way.
// brightness is in stops (0 as it is), contrast and saturation are factors (1 as it is) and gamma the exponent the
// display's gamma is moved by (1 as it is, above 1 lifts the middle tones with black and white kept). The mod makes no
// effect while all four are as they are.
layout(set = 0, binding = 0) uniform sampler2D picture;
layout(location = 0) out vec4 colour;
layout(push_constant) uniform Params {
    vec4 OutputSize;    // the output: width, height, 1/width, 1/height
    float hdr;          // 1: nits
    float paperWhite;   // SDR white's nits in HDR
    float brightness;   // stops: 0 as it is, 1 twice as bright
    float contrast;     // 1 as it is, around mid grey
    float saturation;   // 1 as it is, 0 grey
    float gamma;        // 1 as it is, above 1 lifts the middle tones
} pc;

// (the SDR picture's sRGB curve, exact: linear near black, a 2.4 power above)
vec3 srgb_decode(vec3 c) {
    c = clamp(c, 0.0, 1.0);
    return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), greaterThan(c, vec3(0.04045)));
}
vec3 srgb_encode(vec3 c) {
    c = clamp(c, 0.0, 1.0);
    return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, greaterThan(c, vec3(0.0031308)));
}

void main() {
    const bool hdr = pc.hdr > 0.5;
    // (luma: Rec.2020's weights for the HDR picture's primaries, Rec.709's (sRGB's) for SDR)
    const vec3 weights = hdr ? vec3(0.2627, 0.6780, 0.0593) : vec3(0.2126, 0.7152, 0.0722);
    const vec4 pixel = hdr ? vec4(texelFetch(picture, ivec2(gl_FragCoord.xy), 0).rgb, 1.0)
                           : textureLod(picture, gl_FragCoord.xy * pc.OutputSize.zw, 0.0);
    vec3 c = hdr ? max(pixel.rgb, vec3(0.0)) / pc.paperWhite : srgb_decode(pixel.rgb);
    c *= exp2(pc.brightness);
    // (contrast in log light, around mid grey: it never clips the highlights; black stays black)
    const float grey = 0.18;
    c = grey * pow(max(c, vec3(1e-5)) / grey, vec3(pc.contrast)) * step(vec3(1e-5), c);
    // (gamma moves the tones between black and white and leaves both: the HDR highlights above white are left alone)
    c = mix(pow(c, vec3(1.0 / pc.gamma)), c, greaterThan(c, vec3(1.0)));
    const float y = dot(c, weights);
    c = max(mix(vec3(y), c, pc.saturation), vec3(0.0));
    colour = hdr ? vec4(c * pc.paperWhite, 1.0) : vec4(srgb_encode(c), pixel.a);
}
