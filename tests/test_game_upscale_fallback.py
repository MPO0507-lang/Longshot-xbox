"""LS_ROW_GAME_UPSCALE_FALLBACK vs the renderer's actual gameplay upscaling path decision.

Cuts game_upscale_fallback() out of gpu/vk/settings/caps.cpp, taau_key() out of gpu/vk/vk_draw.cpp,
and the cooperative-matrix gate out of gpu/vk/vk_shader.cpp (tests/srccut.py), compiles them together
against gpu/vk/game_upscale_policy.h, and verifies that LS_ROW_GAME_UPSCALE_FALLBACK agrees with the
renderer's actual path across:
  - native network (RTX and fitting RDNA 3/3.5/4 WMMA16)
  - software default stand-in (RX_VK_MMA_SOFTWARE=1)
  - software path with stand-in disabled (RX_VK_MMA_SOFTWARE=1, RX_VK_TAAU_KEYS=-) at 75% vs 67%
  - native GPU with RX_VK_TAAU_KEYS selecting the 75% network
  - WMMA16 program failing Wmma16Fits at 67% vs 75%
  - missing shaderFloat16 / RX_VK_NO_F16=1 / missing push_descriptor / !dev.native_mma
No game, no GPU.

Run with: python -I -B tests/test_game_upscale_fallback.py [--cxx COMPILER]
"""
import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from compiler_command import compiler_command, parse_compiler  # noqa: E402
from srccut import block  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx_command}"]

ROOT = Path(__file__).resolve().parents[1]

PREFIX = r'''
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include "game_upscale_policy.h"

using namespace mkwvk;

namespace Shader::Backend::SPIRV {
static bool mma_software = false;
static bool mma_wmma16 = false;
static bool g_wmma16_fits = true;
struct Program {
    struct { bool uses_cooperative_matrix = true; } info;
    uint32_t workgroup_size[3] = {64, 1, 1};
};
struct Profile {};
static bool Wmma16Fits(const Profile&, const Program&) { return g_wmma16_fits; }
}  // namespace Shader::Backend::SPIRV

static Shader::Backend::SPIRV::Profile profile_pinned(uint64_t) { return {}; }
static constexpr const char* network_left_out = "network_left_out";

static struct {
    bool native_mma = false;
    bool push_descriptor = true;
    struct {
        bool networks_left_out = false;
    } policy;
    struct {
        bool shaderFloat16 = false;
    } vk12;
} dev;

static void* vkCmdPushDescriptorSetKHR = reinterpret_cast<void*>(1);

static struct {
    int resolution = 0;
} g_settings;

static const decltype(g_settings)& settings_now() { return g_settings; }

static bool g_no_f16 = false;
static const char* g_env_taau_keys = nullptr;
static const char* g_env_network_keep = nullptr;
static bool g_bad_env = false;

static const char* fixture_getenv(const char* name) {
    if (!std::strcmp(name, "RX_VK_TAAU_KEYS")) return g_env_taau_keys;
    if (!std::strcmp(name, "RX_VK_NETWORK_KEEP")) return g_env_network_keep;
    if (!std::strcmp(name, "RX_VK_NO_F16")) return g_no_f16 ? "1" : nullptr;
    g_bad_env = true;
    return nullptr;
}
#define getenv fixture_getenv

static bool env_on(const char* name) {
    if (!std::strcmp(name, "RX_VK_NO_F16")) return g_no_f16;
    g_bad_env = true;
    return false;
}
'''

SUFFIX = r'''
struct Case {
    const char* name;
    int resolution;
    bool native_mma;
    bool mma_software;
    bool networks_left_out;
    bool mma_wmma16;
    bool wmma16_fits;
    bool shader_f16;
    bool no_f16;
    bool push_descriptor;
    const char* env_taau_keys;
    const char* env_network_keep;
    bool expect_fallback;
};

static bool renderer_uses_fallback(uint64_t key) {
    // 1) vk_shader.cpp: !dev.native_mma skips lowering -> upscale_stub fallback.
    if (!dev.native_mma) return true;
    // 2) vk_shader.cpp cooperative-matrix gate (actual source block).
    bool left_out = false;
    try {
        struct { uint64_t key; } p{key};
        struct { Shader::Backend::SPIRV::Program program; } t_val{};
        auto* t = &t_val;
        shader_coopmat_gate(p, t);
    } catch (const std::runtime_error&) {
        left_out = true;
    }
    if (left_out) return true;
    // 3) vk_draw.cpp taau_stand_in check (dev.push_descriptor && vkCmdPushDescriptorSetKHR && taau_key(key)).
    return dev.push_descriptor && vkCmdPushDescriptorSetKHR != nullptr && taau_key_fresh(key);
}

int main() {
    const Case cases[] = {
        // Native RTX: 75% and 67% both run the game's network natively.
        {"native-rtx-75", 2, true, false, false, false, true, true, false, true, nullptr, nullptr, false},
        {"native-rtx-67", 3, true, false, false, false, true, true, false, true, nullptr, nullptr, false},
        // Native RDNA 3/3.5/4 WMMA16 fitting: 75% and 67% both run natively.
        {"native-wmma16-fit-75", 2, true, false, true, true, true, true, false, true, nullptr, nullptr, false},
        {"native-wmma16-fit-67", 3, true, false, true, true, true, true, false, true, nullptr, nullptr, false},
        // Software default stand-in (Steam Deck / RDNA 2 / GTX 16 / RX_VK_MMA_SOFTWARE=1).
        {"software-default-auto", 0, true, true, true, false, true, true, false, true, nullptr, nullptr, true},
        {"software-default-75", 2, true, true, true, false, true, true, false, true, nullptr, nullptr, true},
        {"software-default-67", 3, true, true, true, false, true, true, false, true, nullptr, nullptr, true},
        // Software path with stand-in disabled (RX_VK_TAAU_KEYS=-): 75% keeps & runs the network, 67% is left out.
        {"software-standin-disabled-75", 2, true, true, true, false, true, true, false, true, "-", nullptr, false},
        {"software-standin-disabled-67", 3, true, true, true, false, true, true, false, true, "-", nullptr, true},
        // Native GPU with RX_VK_TAAU_KEYS selecting 75% network -> fallback stand-in runs.
        {"native-forced-taau-75", 2, true, false, false, false, true, true, false, true, "fd029a317a9a4b94", nullptr, true},
        // WMMA16 program failing Wmma16Fits: 67% is left out (-> fallback), kept 75% compiles software multiplies (no stand-in).
        {"wmma16-unfit-67", 3, true, false, true, true, false, true, false, true, nullptr, nullptr, true},
        {"wmma16-unfit-75", 2, true, false, true, true, false, true, false, true, nullptr, nullptr, false},
        // Missing shaderFloat16 or RX_VK_NO_F16=1 leaves all cooperative-matrix networks out.
        {"no-shader-f16-75", 2, true, false, false, false, true, false, false, true, nullptr, nullptr, true},
        {"rx-vk-no-f16-75", 2, true, false, false, false, true, true, true, true, "-", nullptr, true},
        // Without push descriptors, taau_stand_in declines at 75% while 67% is still left out.
        {"software-no-push-desc-75", 2, true, true, true, false, true, true, false, false, nullptr, nullptr, false},
        {"software-no-push-desc-67", 3, true, true, true, false, true, true, false, false, nullptr, nullptr, true},
        // !dev.native_mma skips lowering -> fallback.
        {"no-native-mma-75", 2, false, false, false, false, true, true, false, true, nullptr, nullptr, true},
    };

    int bad = 0;
    for (const Case& c : cases) {
        game_upscale_policy::g_wmma16_fit_failed_mask.store(0u, std::memory_order_relaxed);
        g_settings.resolution = c.resolution;
        dev.native_mma = c.native_mma;
        Shader::Backend::SPIRV::mma_software = c.mma_software;
        dev.policy.networks_left_out = c.networks_left_out;
        Shader::Backend::SPIRV::mma_wmma16 = c.mma_wmma16;
        Shader::Backend::SPIRV::g_wmma16_fits = c.wmma16_fits;
        dev.vk12.shaderFloat16 = c.shader_f16;
        g_no_f16 = c.no_f16;
        dev.push_descriptor = c.push_descriptor;
        g_env_taau_keys = c.env_taau_keys;
        g_env_network_keep = c.env_network_keep;
        g_bad_env = false;

        const uint64_t key = game_upscale_policy::gameplay_key_for_resolution(c.resolution);
        const bool renderer_fb = renderer_uses_fallback(key);
        const bool status_fb = game_upscale_fallback();
        if (renderer_fb != c.expect_fallback || status_fb != renderer_fb || g_bad_env) {
            std::printf("FAIL [%s]: renderer=%d status=%d expect=%d bad_env=%d\n",
                        c.name, renderer_fb, status_fb, c.expect_fallback, g_bad_env);
            bad = 1;
        }
    }
    if (!bad) std::printf("PASS: %zu renderer-vs-status gameplay upscale fallback cases matched\n",
                          sizeof(cases) / sizeof(cases[0]));
    return bad;
}
'''


def extract_coopmat_gate(shader_src: str, where: str) -> str:
    marker = "if (t->program.info.uses_cooperative_matrix) {"
    if marker not in shader_src:
        raise SystemExit(f"FAIL: {where} has no {marker}")
    start = shader_src.index(marker)
    depth = 0
    end = -1
    for i in range(start, len(shader_src)):
        if shader_src[i] == "{":
            depth += 1
        elif shader_src[i] == "}":
            depth -= 1
            if depth == 0:
                end = i + 1
                break
    if end < 0:
        raise SystemExit(f"FAIL: {where} unclosed {marker}")
    gate = shader_src[start:end]
    # Replace static env cache in the test wrapper so each case can vary RX_VK_NETWORK_KEEP cleanly.
    gate = re.sub(r"\bstatic\s+const\s+char\*\s+keep_env\b", "const char* keep_env", gate)
    return "template <typename P, typename T>\nstatic void shader_coopmat_gate(const P& p, const T* t) {\n" + gate + "\n}\n"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path, default=ROOT)
    p.add_argument("--cxx", default="")
    a = p.parse_args()

    caps_path = a.source / "gpu/vk/settings/caps.cpp"
    draw_path = a.source / "gpu/vk/vk_draw.cpp"
    shader_path = a.source / "gpu/vk/vk_shader.cpp"
    caps = caps_path.read_text(encoding="utf-8")
    draw = draw_path.read_text(encoding="utf-8")
    shader = shader_path.read_text(encoding="utf-8")
    where = str(caps_path)
    marker = "bool game_upscale_fallback() {"
    if marker not in caps:
        raise SystemExit(f"FAIL: {where} has no {marker}")

    status_fn = block(caps, "int fill_renderer_status(LsRendererStatus* out) {", where=where)
    if "(game_upscale_fallback() ? LS_ROW_GAME_UPSCALE_FALLBACK : 0u)" not in status_fn:
        raise SystemExit(f"FAIL: {where} fill_renderer_status() does not wire LS_ROW_GAME_UPSCALE_FALLBACK")

    fallback_fn = block(caps, marker, where=where)
    taau_fn = block(draw, "bool taau_key(uint64_t key) {", where=str(draw_path))
    # Replace static keys cache and rename so each test case can vary RX_VK_TAAU_KEYS cleanly.
    taau_fn = taau_fn.replace("bool taau_key(uint64_t key)", "bool taau_key_fresh(uint64_t key)", 1)
    taau_fn = re.sub(r"\bstatic\s+const\s+char\*\s+keys\b", "const char* keys", taau_fn)
    shader_gate_fn = extract_coopmat_gate(shader, str(shader_path))

    cxx = parse_compiler(a.cxx) if a.cxx else compiler_command("CXX", "clang++", "g++")
    if not cxx or cxx[0] is None:
        raise SystemExit("FAIL: no C++ compiler found")

    vk_inc = str(a.source / "gpu" / "vk")
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "game_upscale_fallback.cpp"
        exe = Path(tmp) / ("game_upscale_fallback" + (".exe" if os.name == "nt" else ""))
        src.write_text(PREFIX + shader_gate_fn + "\n" + taau_fn + "\n" + fallback_fn + "\n" + SUFFIX, encoding="utf-8")
        subprocess.run(cxx + ["-std=c++20", "-I", vk_inc, "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
        r = subprocess.run([str(exe)])
        raise SystemExit(r.returncode)


if __name__ == "__main__":
    main()
