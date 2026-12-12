"""LS_ROW_GAME_UPSCALE_FALLBACK / LS_ROW_GAME_UPSCALE_SOFTWARE vs the renderer's actual gameplay upscaling path decision.

Cuts game_upscale_path() out of gpu/vk/settings/caps.cpp, taau_key() out of gpu/vk/vk_draw.cpp,
and the cooperative-matrix gate out of gpu/vk/vk_shader.cpp (tests/srccut.py), compiles them together
against gpu/vk/game_upscale_policy.h, and verifies that game_upscale_path() agrees with the
renderer's actual path across:
  - native network (RTX and fitting RDNA 3/3.5/4 WMMA16) at 100%, 75%, 67%, 50%
  - software default (Steam Deck / RDNA 2 RADV / RX_VK_MMA_SOFTWARE=1):
      * 100% / 92% -> Path::Software (kept network, not replaced by taau_stand_in)
      * Auto / 75% / 83% -> Path::Fallback (taau_stand_in)
      * 67% / 58% / 50% / 42% / 33% -> Path::Fallback (left out -> upscale_stub)
  - software path with stand-in disabled (RX_VK_MMA_SOFTWARE=1, RX_VK_TAAU_KEYS=-) at 100%/75% (Software) vs 67% (Fallback)
  - native GPU with RX_VK_TAAU_KEYS selecting the 75% or 100% network (Fallback)
  - WMMA16 program failing Wmma16Fits at 67% (Fallback) vs 75%/100% (Software)
  - cached WMMA16 rejection across a simulated restart (longshot_left_out_*.bin -> program_left_out_known)
  - missing shaderFloat16 / RX_VK_NO_F16=1 / missing push_descriptor / !dev.native_mma / RX_VK_NETWORK_KEEP=-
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
#include <unordered_set>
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

static std::unordered_set<uint64_t> g_cached_left_out;
static bool left_out_known(uint64_t key) { return g_cached_left_out.count(key) != 0; }
static void left_out_remember(uint64_t key) { g_cached_left_out.insert(key); }
static bool program_left_out_known(uint64_t key) { return left_out_known(key); }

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
using Path = game_upscale_policy::Path;

struct Case {
    const char* name;
    int resolution;
    bool native_mma;
    bool mma_software;
    bool networks_left_out;
    bool mma_wmma16;
    bool wmma16_fits;
    bool preseeded_cached_left_out;
    bool shader_f16;
    bool no_f16;
    bool push_descriptor;
    const char* env_taau_keys;
    const char* env_network_keep;
    Path expect_path;
};

static Path renderer_path(uint64_t key) {
    // 1) vk_shader.cpp: !dev.native_mma skips lowering -> upscale_stub fallback.
    if (!dev.native_mma) return Path::Fallback;
    // 2) vk_shader.cpp: cached left-out short-circuit before Wmma16Fits (translate_into).
    if (left_out_known(key)) return Path::Fallback;
    // 3) vk_shader.cpp cooperative-matrix gate (actual source block).
    bool left_out = false;
    try {
        struct { uint64_t key; } p{key};
        struct { Shader::Backend::SPIRV::Program program; } t_val{};
        auto* t = &t_val;
        shader_coopmat_gate(p, t);
    } catch (const std::runtime_error&) {
        left_out_remember(key);
        left_out = true;
    }
    if (left_out) return Path::Fallback;
    // 4) vk_draw.cpp taau_stand_in check (dev.push_descriptor && vkCmdPushDescriptorSetKHR && taau_key(key)).
    if (dev.push_descriptor && vkCmdPushDescriptorSetKHR != nullptr && taau_key_fresh(key)) return Path::Fallback;
    // 5) EmitSPIRV compiles software multiplies when mma_software is set or WMMA16 does not fit.
    if (Shader::Backend::SPIRV::mma_software ||
        (Shader::Backend::SPIRV::mma_wmma16 && !Shader::Backend::SPIRV::g_wmma16_fits))
        return Path::Software;
    return Path::Native;
}

int main() {
    const Case cases[] = {
        // Native RTX: 100%, 75%, 67%, 50% all run the game's network natively.
        {"native-rtx-100", 1, true, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-rtx-92-snap-100", 9, true, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-rtx-75", 2, true, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-rtx-67", 3, true, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-rtx-50", 4, true, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Native},
        // Native RDNA 3/3.5/4 WMMA16 fitting: 100%, 75%, 67% all run natively.
        {"native-wmma16-fit-100", 1, true, false, true, true, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-wmma16-fit-75", 2, true, false, true, true, true, false, true, false, true, nullptr, nullptr, Path::Native},
        {"native-wmma16-fit-67", 3, true, false, true, true, true, false, true, false, true, nullptr, nullptr, Path::Native},
        // Software default (Steam Deck / RDNA 2 / GTX 16 / RX_VK_MMA_SOFTWARE=1):
        // 100% (9dc98871eb7fc101) is kept and not replaced by taau_stand_in -> Path::Software.
        {"software-default-100", 1, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Software},
        {"software-default-92-snap-100", 9, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Software},
        // Auto / 75% / 83% -> taau_stand_in fallback; fixed shares 67%/58%/50%/42%/33% -> left out fallback.
        {"software-default-auto", 0, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-75", 2, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-83-snap-75", 8, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-67", 3, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-58", 5, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-50", 4, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-42-snap-50", 7, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"software-default-33", 6, true, true, true, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        // Software at 100% with RX_VK_NETWORK_KEEP=- drops 9dc98871eb7fc101 -> upscale_stub fallback.
        {"software-keep-none-100", 1, true, true, true, false, true, false, true, false, true, nullptr, "-", Path::Fallback},
        // Software path with stand-in disabled (RX_VK_TAAU_KEYS=-): 100% and 75% run software multiplies, 67% is left out.
        {"software-standin-disabled-100", 1, true, true, true, false, true, false, true, false, true, "-", nullptr, Path::Software},
        {"software-standin-disabled-75", 2, true, true, true, false, true, false, true, false, true, "-", nullptr, Path::Software},
        {"software-standin-disabled-67", 3, true, true, true, false, true, false, true, false, true, "-", nullptr, Path::Fallback},
        // Native GPU with RX_VK_TAAU_KEYS selecting 75% or 100% network -> fallback stand-in runs.
        {"native-forced-taau-75", 2, true, false, false, false, true, false, true, false, true, "fd029a317a9a4b94", nullptr, Path::Fallback},
        {"native-forced-taau-100", 1, true, false, false, false, true, false, true, false, true, "9dc98871eb7fc101", nullptr, Path::Fallback},
        // WMMA16 program failing Wmma16Fits: 67% is left out (Fallback), kept 75% and 100% compile software multiplies (Software).
        {"wmma16-unfit-67", 3, true, false, true, true, false, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"wmma16-unfit-75", 2, true, false, true, true, false, false, true, false, true, nullptr, nullptr, Path::Software},
        {"wmma16-unfit-100", 1, true, false, true, true, false, false, true, false, true, nullptr, nullptr, Path::Software},
        // Cached WMMA16 rejection on a later run: in-memory fit mask is empty, Wmma16Fits is never reached, left_out_known reports Fallback.
        {"wmma16-cached-rejection-67", 3, true, false, true, true, true, true, true, false, true, nullptr, nullptr, Path::Fallback},
        {"wmma16-cached-rejection-100", 1, true, false, true, true, true, true, true, false, true, nullptr, nullptr, Path::Fallback},
        // Missing shaderFloat16 or RX_VK_NO_F16=1 leaves all cooperative-matrix networks out (including 100%).
        {"no-shader-f16-75", 2, true, false, false, false, true, false, false, false, true, nullptr, nullptr, Path::Fallback},
        {"no-shader-f16-100", 1, true, false, false, false, true, false, false, false, true, nullptr, nullptr, Path::Fallback},
        {"rx-vk-no-f16-75", 2, true, false, false, false, true, false, true, true, true, "-", nullptr, Path::Fallback},
        {"rx-vk-no-f16-100", 1, true, false, false, false, true, false, true, true, true, "-", nullptr, Path::Fallback},
        // Without push descriptors, taau_stand_in declines at 75% (runs Software) while 67% is still left out (Fallback).
        {"software-no-push-desc-75", 2, true, true, true, false, true, false, true, false, false, nullptr, nullptr, Path::Software},
        {"software-no-push-desc-67", 3, true, true, true, false, true, false, true, false, false, nullptr, nullptr, Path::Fallback},
        // !dev.native_mma (RX_VK_NATIVE_MMA=0) skips lowering -> fallback at all resolutions including 100%.
        {"no-native-mma-75", 2, false, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
        {"no-native-mma-100", 1, false, false, false, false, true, false, true, false, true, nullptr, nullptr, Path::Fallback},
    };

    int bad = 0;
    for (const Case& c : cases) {
        game_upscale_policy::g_wmma16_fit_failed_mask.store(0u, std::memory_order_relaxed);
        g_cached_left_out.clear();
        const uint64_t key = game_upscale_policy::gameplay_key_for_resolution(c.resolution);
        if (c.preseeded_cached_left_out) g_cached_left_out.insert(key);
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

        const Path r_path = renderer_path(key);
        const Path s_path = game_upscale_path();
        if (r_path != c.expect_path || s_path != r_path || g_bad_env) {
            std::printf("FAIL [%s]: renderer=%d status=%d expect=%d bad_env=%d\n",
                        c.name, (int)r_path, (int)s_path, (int)c.expect_path, g_bad_env);
            bad = 1;
        }
    }

    // Two-run restart simulation: run 1 rejects 67% via Wmma16Fits and remembers it;
    // run 2 starts with an empty in-memory fit mask and must still report Path::Fallback from cached left_out_known.
    {
        game_upscale_policy::g_wmma16_fit_failed_mask.store(0u, std::memory_order_relaxed);
        g_cached_left_out.clear();
        g_settings.resolution = 3;
        dev.native_mma = true;
        Shader::Backend::SPIRV::mma_software = false;
        dev.policy.networks_left_out = true;
        Shader::Backend::SPIRV::mma_wmma16 = true;
        Shader::Backend::SPIRV::g_wmma16_fits = false;
        dev.vk12.shaderFloat16 = true;
        g_no_f16 = false;
        dev.push_descriptor = true;
        g_env_taau_keys = nullptr;
        g_env_network_keep = nullptr;
        const uint64_t key = game_upscale_policy::gameplay_key_for_resolution(3);
        const Path run1_r = renderer_path(key);
        const Path run1_s = game_upscale_path();
        // Simulated restart: clear in-memory mask, flip g_wmma16_fits so only the cached left-out file triggers.
        game_upscale_policy::g_wmma16_fit_failed_mask.store(0u, std::memory_order_relaxed);
        Shader::Backend::SPIRV::g_wmma16_fits = true;
        const Path run2_s_before_translate = game_upscale_path();
        const Path run2_r = renderer_path(key);
        const Path run2_s_after_translate = game_upscale_path();
        if (run1_r != Path::Fallback || run1_s != Path::Fallback ||
            run2_s_before_translate != Path::Fallback || run2_r != Path::Fallback ||
            run2_s_after_translate != Path::Fallback) {
            std::printf("FAIL [wmma16-two-run-cache]: r1=%d s1=%d s2_pre=%d r2=%d s2_post=%d\n",
                        (int)run1_r, (int)run1_s, (int)run2_s_before_translate, (int)run2_r, (int)run2_s_after_translate);
            bad = 1;
        }
    }

    if (!bad) std::printf("PASS: %zu renderer-vs-status gameplay upscale path cases + cached WMMA16 restart matched\n",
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
    marker = "game_upscale_policy::Path game_upscale_path() {"
    if marker not in caps:
        raise SystemExit(f"FAIL: {where} has no {marker}")

    status_fn = block(caps, "int fill_renderer_status(LsRendererStatus* out) {", where=where)
    for required in (
        "upscale_path == game_upscale_policy::Path::Fallback ? LS_ROW_GAME_UPSCALE_FALLBACK : 0u",
        "upscale_path == game_upscale_policy::Path::Software ? LS_ROW_GAME_UPSCALE_SOFTWARE : 0u",
    ):
        if required not in status_fn:
            raise SystemExit(f"FAIL: {where} fill_renderer_status() missing {required}")

    path_fn = block(caps, marker, where=where)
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
        src.write_text(PREFIX + shader_gate_fn + "\n" + taau_fn + "\n" + path_fn + "\n" + SUFFIX, encoding="utf-8")
        subprocess.run(cxx + ["-std=c++20", "-I", vk_inc, "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
        r = subprocess.run([str(exe)])
        raise SystemExit(r.returncode)


if __name__ == "__main__":
    main()
