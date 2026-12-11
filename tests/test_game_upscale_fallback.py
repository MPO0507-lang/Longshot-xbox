"""LS_ROW_GAME_UPSCALE_FALLBACK predicate and renderer status wiring (gpu/vk/settings/caps.cpp).

Cuts game_upscale_fallback() out of gpu/vk/settings/caps.cpp (tests/srccut.py), compiles it with
stand-ins, and verifies all 64 combinations of native_mma, mma_software, networks_left_out,
mma_wmma16, shaderFloat16, and RX_VK_NO_F16, plus fill_renderer_status() wiring. No game, no GPU.

Run with: python -I -B tests/test_game_upscale_fallback.py [--cxx COMPILER]
"""
import argparse
import os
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
#include <cstdio>
#include <cstring>

namespace Shader::Backend::SPIRV {
static bool mma_software = false;
static bool mma_wmma16 = false;
}  // namespace Shader::Backend::SPIRV

static struct {
    bool native_mma = false;
    struct {
        bool networks_left_out = false;
    } policy;
    struct {
        bool shaderFloat16 = false;
    } vk12;
} dev;

static bool g_no_f16 = false;
static bool g_bad_env = false;

static bool env_on(const char* name) {
    if (!std::strcmp(name, "RX_VK_NO_F16")) return g_no_f16;
    g_bad_env = true;
    return false;
}
'''

SUFFIX = r'''
int main() {
    int bad = 0;
    for (int mask = 0; mask < 64; mask++) {
        const bool native_mma = (mask & 1) != 0;
        const bool mma_software = (mask & 2) != 0;
        const bool networks_left_out = (mask & 4) != 0;
        const bool mma_wmma16 = (mask & 8) != 0;
        const bool shader_f16 = (mask & 16) != 0;
        const bool no_f16 = (mask & 32) != 0;

        dev.native_mma = native_mma;
        Shader::Backend::SPIRV::mma_software = mma_software;
        dev.policy.networks_left_out = networks_left_out;
        Shader::Backend::SPIRV::mma_wmma16 = mma_wmma16;
        dev.vk12.shaderFloat16 = shader_f16;
        g_no_f16 = no_f16;
        g_bad_env = false;

        const bool want = !native_mma || mma_software || (networks_left_out && !mma_wmma16) || no_f16 || !shader_f16;
        const bool got = game_upscale_fallback();
        if (got != want || g_bad_env) {
            std::printf("FAIL: mask=%d (native=%d sw=%d left_out=%d wmma16=%d f16=%d no_f16=%d): got=%d want=%d bad_env=%d\n",
                        mask, native_mma, mma_software, networks_left_out, mma_wmma16, shader_f16, no_f16, got, want, g_bad_env);
            bad = 1;
        }
    }
    if (!bad) std::puts("PASS: game_upscale_fallback matches all 64 GPU/switch states");
    return bad;
}
'''


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path, default=ROOT)
    p.add_argument("--cxx", default="")
    a = p.parse_args()

    caps_path = a.source / "gpu/vk/settings/caps.cpp"
    caps = caps_path.read_text(encoding="utf-8")
    where = str(caps_path)
    marker = "bool game_upscale_fallback() {"
    if marker not in caps:
        raise SystemExit(f"FAIL: {where} has no {marker}")

    status_fn = block(caps, "int fill_renderer_status(LsRendererStatus* out) {", where=where)
    if "(game_upscale_fallback() ? LS_ROW_GAME_UPSCALE_FALLBACK : 0u)" not in status_fn:
        raise SystemExit(f"FAIL: {where} fill_renderer_status() does not wire LS_ROW_GAME_UPSCALE_FALLBACK")

    fn = block(caps, marker, where=where)
    cxx = parse_compiler(a.cxx) if a.cxx else compiler_command("CXX", "clang++", "g++")
    if not cxx or cxx[0] is None:
        raise SystemExit("FAIL: no C++ compiler found")

    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp) / "game_upscale_fallback.cpp"
        exe = Path(tmp) / ("game_upscale_fallback" + (".exe" if os.name == "nt" else ""))
        src.write_text(PREFIX + fn + "\n" + SUFFIX, encoding="utf-8")
        subprocess.run(cxx + ["-std=c++20", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
        r = subprocess.run([str(exe)])
        raise SystemExit(r.returncode)


if __name__ == "__main__":
    main()
