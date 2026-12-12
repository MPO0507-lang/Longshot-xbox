"""The Direct3D 12 back end keeps large ASTC textures as BC3, as the Vulkan back end does, not RGBA8 (a quarter of the VRAM).

On an 8 GB card (an Arc A750, ~6.9 GB allowed) Kokiri Forest's textures alone took 3.5-4.4 GB as RGBA8: past the budget
once render targets and pipelines were added, command lists failed to close (0x8007000e), textures drew white and the
screen flashed. docs/d3d12.md section 8.3. Cut out of the sources and run here:
  - astc_bc_wanted (gpu/d3d12/d3d_texture.cpp) with astc_bc_policy.h (the Vulkan back end's): which textures go BC3. The
    terrain arrays (1365 x 1365 x 90, 8x8 blocks) do where the device takes sizes other than whole blocks, and not where it
    does not; a fine-footprint texture (4x4) under 64 MB only where every large one goes (an 8 GB card's budget); nothing
    past 2048 texels;
  - astc_bc_layout (gpu/d3d12/d3d_draw.cpp): where the encoder puts a level's blocks for the copy into the texture: each
    row of blocks at the copy's row pitch (a multiple of 256 bytes), each layer at a multiple of 512, none overlapping,
    a pitch that is not a multiple of 256 refused.
And read from the sources:
  - the encoder's variant (gpu/vk/host_shaders/bc3_from_texels.comp built with OUT_PITCH, recipes.toml's
    bc3_texels_pitched, with its notice): Vulkan's own build of it keeps its index as it was;
  - the push blocks astc_decode_bc gives the decoder to texels (its eleven words, then level_w, level_h, out_offset: the
    decoder's UNIFORM(11)-(13)) and the encoder (in_offset, width, height, out_offset, mode, out_pitch, out_layer: its Push);
  - a BC3 texture made BC3_TYPELESS without unordered access, uploaded through astc_decode_bc in COPY_DEST, viewed as BC3
    (bc3_view, sRGB as sRGB), made RGBA8 again when a copy takes it (held_for), counted on the textures line;
  - RX_D3D12_ASTC_BC in gpu/vk/switches.def.

    python -I -B gpu/d3d12/tests/test_d3d12_astc_bc.py [--cxx clang++]
"""
import argparse
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (gpu/d3d12/tests/srccut.py: python -I leaves this folder off the path)
from srccut import between, block   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]

ROOT = Path(__file__).resolve().parents[3]
TEXTURE = ROOT / "gpu" / "d3d12" / "d3d_texture.cpp"
DRAW = ROOT / "gpu" / "d3d12" / "d3d_draw.cpp"
POLICY = ROOT / "gpu" / "vk" / "astc_bc_policy.h"
ENCODER = ROOT / "gpu" / "vk" / "host_shaders" / "bc3_from_texels.comp"
DECODER = ROOT / "gpu" / "vk" / "host_shaders" / "astc_decoder.comp"
RECIPES = ROOT / "gpu" / "vk" / "shaders" / "recipes.toml"
NOTICE = ROOT / "gpu" / "vk" / "host_shaders" / "bc3_texels_pitched.notice"
SWITCHES = ROOT / "gpu" / "vk" / "switches.def"

HARNESS = r"""
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include "astc_bc_policy.h"
#define D3D12_TEXTURE_DATA_PITCH_ALIGNMENT 256
#define D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT 512
@WANTED@
@LAYOUT@

static int fails = 0;
#define CHECK(c, what) do { if (!(c)) { std::printf("FAIL: %s\n", what); fails++; } } while (0)

int main() {
    const uint64_t gb = 1ull << 30;
    // (astc_bc_policy: an 8 GB card's ~6.9 GB allowed keeps every large one BC3; a 12 GB card's not)
    CHECK(astc_bc_policy::all(6930ull << 20, false), "an 8 GB card's budget keeps every large ASTC texture BC3");
    CHECK(!astc_bc_policy::all(10 * gb, false), "a 12 GB card's budget keeps the fine ones RGBA8");
    CHECK(astc_bc_policy::all(10 * gb, true), "an integrated GPU keeps every large one BC3");
    // (the terrain arrays: 1365 x 1365 x 90, 11 levels, 8x8 blocks)
    CHECK(astc_bc_wanted(1365, 1365, 11, 90, 8, 8, true, true), "the terrain arrays go BC3 where unaligned sizes are taken");
    CHECK(astc_bc_wanted(1365, 1365, 11, 90, 8, 8, false, true), "8x8 blocks go BC3 whatever the budget");
    CHECK(!astc_bc_wanted(1365, 1365, 11, 90, 8, 8, true, false), "a size not of whole blocks stays RGBA8 where not taken");
    CHECK(astc_bc_wanted(1024, 1024, 11, 1, 6, 6, false, false), "6x6 blocks of any size go BC3");
    CHECK(!astc_bc_wanted(1024, 1024, 11, 1, 4, 4, false, true), "a 4x4 texture under 64 MB stays RGBA8 on a large card");
    CHECK(astc_bc_wanted(1024, 1024, 11, 1, 4, 4, true, true), "and goes BC3 where every large one does");
    CHECK(astc_bc_wanted(2048, 2048, 12, 4, 4, 4, false, true), "a 4x4 texture of 64 MB and more goes BC3");
    CHECK(!astc_bc_wanted(4096, 4096, 13, 1, 8, 8, true, true), "past 2048 texels stays RGBA8");
    CHECK(!astc_bc_wanted(0, 64, 1, 1, 8, 8, true, true), "no texels: no");
    // (astc_bc_layout: rows at the copy's pitch, layers at 512 bytes)
    uint32_t pitch = 0, layer = 0;
    CHECK(!astc_bc_layout(300, 4, &pitch, &layer), "a row pitch not of 256 bytes is refused");
    CHECK(!astc_bc_layout(0, 4, &pitch, &layer), "no row pitch is refused");
    const uint32_t widths[] = {1365, 683, 342, 171, 86, 43, 22, 11, 6, 3, 2, 1, 2048, 64, 4};
    for (uint32_t w : widths) {
        const uint32_t columns = (w + 3) / 4, rows = (w + 3) / 4;
        const uint32_t row_pitch = (columns * 16 + 255) / 256 * 256;   // (GetCopyableFootprints' for BC3)
        if (!astc_bc_layout(row_pitch, rows, &pitch, &layer)) { CHECK(false, "a copy's row pitch is taken"); continue; }
        CHECK(pitch * 16 == row_pitch, "a row of blocks is the copy's row pitch apart");
        CHECK(pitch >= columns, "a row of blocks fits its pitch");
        CHECK((uint64_t)layer * 16 % 512 == 0, "each layer starts at a multiple of 512 bytes");
        CHECK((uint64_t)layer >= (uint64_t)pitch * rows, "a layer's rows fit before the next layer");
        // (the encoder's index for the last block of layer k stays under layer k + 1's first)
        for (uint32_t k = 0; k < 3; k++) {
            const uint64_t last = (uint64_t)k * layer + (uint64_t)(rows - 1) * pitch + (columns - 1);
            CHECK(last < (uint64_t)(k + 1) * layer, "no layer's blocks overlap the next's");
        }
    }
    if (!fails) std::printf("ok: astc_bc_wanted and astc_bc_layout\n");
    return fails ? 1 : 0;
}
"""


def static_problems(texture, draw, encoder, decoder, recipes, switches):
    problems = []
    if not re.search(r'name = "bc3_texels_pitched", source = "bc3_from_texels", defines = \["OUT_PITCH"\]', recipes):
        problems.append("recipes.toml does not build bc3_from_texels with OUT_PITCH as bc3_texels_pitched")
    if not NOTICE.exists():
        problems.append("gpu/vk/host_shaders/bc3_texels_pitched.notice is missing (gen-shaders opens the header with it)")
    # (Vulkan's own build: the index as it was, outside OUT_PITCH)
    if "#else\n    bc_store(pc.mode, pc.out_offset, (id.z * rows + id.y) * columns + id.x);\n#endif" not in encoder:
        problems.append("bc3_from_texels.comp's index for the Vulkan back end changed")
    push = between(encoder, "layout(push_constant) uniform Push {", "} pc;")
    members = re.findall(r"^\s*uint (\w+);", push, re.M)
    if members != ["in_offset", "width", "height", "out_offset", "mode", "out_pitch", "out_layer"]:
        problems.append("the encoder's push block is %s, not what astc_decode_bc gives it" % members)
    if "const uint32_t ep[7] = {0, a.w, a.h, 0, 0, pitch, per_layer};" not in draw:
        problems.append("astc_decode_bc does not give the encoder in_offset 0, the level's size, out_offset 0, BC3, its pitches")
    uniforms = dict((int(n), name) for n, name in re.findall(r"UNIFORM\((\d+)\) uint (\w+);", decoder))
    if [uniforms.get(i) for i in (11, 12, 13)] != ["level_w", "level_h", "out_offset"]:
        problems.append("the decoder's texel words 11-13 are not level_w, level_h, out_offset")
    if "dp[11] = a.w, dp[12] = a.h, dp[13] = 0;" not in draw:
        problems.append("astc_decode_bc does not give the decoder the level's size and the texel buffer's first word")
    for name in ("ASTC_TEXELS_NO_TABLES_COMP_SPV", "BC3_TEXELS_PITCHED_COMP_SPV"):
        if name not in block(draw, "void astc_ahead() {"):
            problems.append("astc_ahead does not translate %s" % name)
    # (made on the workers from the set-up on, never by the replay at the first ASTC texture: it held a frame for 1.2 s and more)
    setup, ready = block(draw, "bool setup() {"), block(draw, "bool astc_gpu_ready() {")
    if "ready = true;\n    astc_ahead();" not in setup or "early_root.store" not in setup.split("astc_ahead();")[0]:
        problems.append("setup does not start the ASTC decoders on the workers once the root signatures are made")
    if block(draw, "void astc_ahead() {").count("job_push(") != 3:
        problems.append("astc_ahead does not give the workers the three passes")
    if "job_wait(astc.making);" not in ready or "builtin_program" in ready:
        problems.append("astc_gpu_ready does not wait for the workers' decoder, or makes it itself")
    bc = block(draw, "bool astc_bc_ready() {")
    if not 0 < bc.find("job_wait(astc_bc.dec_making), job_wait(astc_bc.enc_making);") < bc.find("astc_bc.dec_pso"):
        problems.append("astc_bc_ready reads the workers' passes before they are done")
    make = block(texture, "Tex* tex_make(")
    if "if (x->bc) rd.Format = DXGI_FORMAT_BC3_TYPELESS;\n    else if (x->astc_gpu) rd.Flags |= D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;" not in make:
        problems.append("tex_make does not make a BC3 one BC3_TYPELESS without unordered access")
    if "astc_bc_wanted(w, h, levels, layers, bw, bh, astc_bc_all(), unaligned_ok())" not in make or "bc_refused.count" not in make:
        problems.append("tex_make does not ask astc_bc_wanted, or takes one a copy made RGBA8 again")
    refresh = block(texture, "bool tex_refresh(Tex* x) {")
    if "x->bc ? D3D12_RESOURCE_STATE_COPY_DEST : D3D12_RESOURCE_STATE_UNORDERED_ACCESS" not in refresh:
        problems.append("tex_refresh does not upload a BC3 one in COPY_DEST")
    if "(x->bc ? astc_decode_bc : astc_decode)" not in block(texture, "bool upload_astc(Tex* x) {"):
        problems.append("upload_astc does not send a BC3 one through astc_decode_bc")
    if "x->bc ? bc3_view(vf.view) : vf.view" not in texture:
        problems.append("texture_srv does not view a BC3 one as BC3")
    view = block(texture, "DXGI_FORMAT bc3_view(")
    if "DXGI_FORMAT_BC3_UNORM_SRGB" not in view or "R8G8B8A8_UNORM_SRGB" not in view:
        problems.append("bc3_view does not keep sRGB as sRGB")
    held, back = block(texture, "bool held_for("), block(texture, "void bc_back(")
    if "if (slot && slot->bc) bc_back(t, h.f, slot);" not in held or "bc_refused.insert" not in back or "tex_graves" not in back:
        problems.append("held_for does not make a BC3 one RGBA8 again for a copy, letting the old one go after the GPU")
    if "ASTC ones made as BC3" not in texture:
        problems.append("the textures line does not count those made as BC3")
    if "SW(RX_D3D12_ASTC_BC," not in switches:
        problems.append("RX_D3D12_ASTC_BC is not in gpu/vk/switches.def")
    return problems


def constant_arrays(header):
    """How many constant arrays a compiled shader's header holds (OpConstantComposite of an OpTypeArray)"""
    text = header.read_text(encoding="utf-8")
    words = [int(w, 0) for w in re.findall(r"\b(?:0x[0-9a-fA-F]+|\d+)\b", text[text.index("{"):])]
    at, arrays, found = words.index(0x07230203) + 5, set(), 0
    while at < len(words) and words[at] >> 16:
        op = words[at] & 0xFFFF
        if op == 28:
            arrays.add(words[at + 1])
        found += op == 44 and words[at + 1] in arrays
        at += words[at] >> 16
    return found


def table_problems(draw):
    """The ASTC passes hold no constant array: Mesa's spirv_to_dxil makes every read of one an array each invocation fills in
    scratch memory, which decoded 10 to 70 times slower on an Arc A750 (3-5 M blocks/s, 80-250 M without)"""
    out = []
    for name in re.findall(r'#include "\.\./vk/host_shaders/(\w+)_spv\.h"', draw):
        header = ROOT / "gpu" / "vk" / "host_shaders" / (name + "_spv.h")
        if constant_arrays(header):
            out.append("%s, which gpu/d3d12/d3d_draw.cpp runs, holds a constant array" % header.name)
    if not constant_arrays(ROOT / "gpu" / "vk" / "host_shaders" / "astc_texels_comp_spv.h"):
        out.append("this check finds no constant array in the Vulkan back end's decoder, which has three")
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--cxx", default=os.environ.get("CXX", "c++"))
    args = parser.parse_args()
    texture, draw = TEXTURE.read_text(encoding="utf-8"), DRAW.read_text(encoding="utf-8")
    problems = static_problems(texture, draw, ENCODER.read_text(encoding="utf-8"), DECODER.read_text(encoding="utf-8"),
                               RECIPES.read_text(encoding="utf-8"), SWITCHES.read_text(encoding="utf-8"))
    problems += table_problems(draw)
    for p in problems:
        print("FAIL:", p)
    source = HARNESS.replace("@WANTED@", block(texture, "bool astc_bc_wanted(")).replace("@LAYOUT@", block(draw, "bool astc_bc_layout("))
    with tempfile.TemporaryDirectory() as tmp:
        cpp, exe = os.path.join(tmp, "t.cpp"), os.path.join(tmp, "t")
        with open(cpp, "w", encoding="utf-8") as f:
            f.write(source)
        built = subprocess.run([args.cxx, "-std=c++17", "-I", str(POLICY.parent), cpp, "-o", exe], capture_output=True,
                               text=True)
        if built.returncode:
            print(built.stdout + built.stderr)
            print("FAIL: the harness does not compile")
            return 1
        ran = subprocess.run([exe], capture_output=True, text=True)
        print(ran.stdout, end="")
        if ran.returncode:
            return 1
    if problems:
        return 1
    print("ok: the BC3 route's wiring")
    return 0


if __name__ == "__main__":
    sys.exit(main())
