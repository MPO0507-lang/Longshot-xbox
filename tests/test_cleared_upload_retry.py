"""The CPU's writes over a texture the GPU only cleared survive an upload that failed (gpu/vk/vk_texture.cpp texture_touch,
its branch for a texture the GPU wrote and has not finalized: by default the one it only cleared, the game's font cache).

The game clears its font cache on the GPU and writes the letters with the CPU as text appears; texture_touch uploads the
pages the CPU wrote since upload_gen. With the VRAM or RAM full the upload can fail for want of staging memory. upload_gen
moved on all the same, so those pages were never found again and the letters stayed missing until the game wrote them
again. Checked here: a failed upload leaves upload_gen, waits 30 frames like the main path's retry, then uploads the pages;
a texture no upload takes (upload_never) moves on as before, not tried forever; a virtual texture's page mapped anew,
which texture_dirty reports once (it keeps the mapping it saw), is still taken by the retry.

The branch is cut out of the source (tests/srccut.py) and compiled with stand-ins; no game or GPU.

python -I tests/test_cleared_upload_retry.py [--cxx g++]
"""
import argparse
import os
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))  # (python -I leaves tests/ off sys.path)
from compiler_command import compiler_command, parse_compiler  # noqa: E402
from srccut import block  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx_command}"]
ROOT = Path(__file__).resolve().parents[1]

PRELUDE = r"""
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <utility>
#include <vector>

#define CHECK(cond)                                                                        \
    do {                                                                                   \
        if (!(cond)) {                                                                     \
            std::fprintf(stderr, "FAIL:%d: %s\n", __LINE__, #cond);                        \
            std::exit(1);                                                                  \
        }                                                                                  \
    } while (0)

using Ranges = std::vector<std::pair<uint64_t, uint64_t>>;
struct Texture {
    uint32_t width = 64, height = 64, layers = 1, nvn_format = 0x25;
    uint64_t gpu = 0, guest_size = 0;
    bool gpu_written = false, released = false, only_cleared = false;
    uint64_t upload_gen = 0, gpu_gen = 0, retry_frame = 0;
    uint32_t checked_epoch = 0;
    Ranges retry_dirty;
    bool never = false;   // (stand-in: upload_never)
};
static void logf(const char*, ...) {}
static bool env_on(const char*) { return false; }
static uint32_t epoch = 1;
static uint64_t frame_no = 1, mem_gen = 100;
static uint64_t memory_generation() { return mem_gen; }
// the CPU wrote [0x1000, 0x2000) of the texture at generation cpu_gen; a virtual texture's page [0x3000, 0x4000) mapped
// anew is reported once, by the scan that notes the new mapping (texture_dirty keeps the mapping it saw)
static uint64_t cpu_gen = 0;
static bool remap_pending = false;
static bool texture_dirty(Texture&, uint64_t gen, Ranges& out) {
    out.clear();
    if (cpu_gen && cpu_gen >= gen) out.push_back({0x1000, 0x2000});
    if (remap_pending) out.push_back({0x3000, 0x4000}), remap_pending = false;
    return !out.empty();
}
static bool upload_ok = true;
static int uploads = 0;
static Ranges uploaded;   // (what the last upload that went through took)
static bool upload(Texture& t, const Ranges* dirty) {
    if (!dirty || dirty->empty()) return true;
    if (!upload_ok || t.never) return false;
    ++uploads;
    uploaded = *dirty;
    return true;
}
static bool upload_never(const Texture& t) { return t.never; }
"""

TESTS = r"""
static void frame(Texture& t, uint32_t e, uint64_t f, uint64_t g) {
    epoch = e, frame_no = f, mem_gen = g;
    touch_written(&t);
}

static void test_failed_then_retried() {
    Texture t;
    t.gpu = 0x40000000ull, t.guest_size = 0x10000, t.gpu_written = true, t.only_cleared = true, t.gpu_gen = 50;
    cpu_gen = 90;   // (a page of letters the CPU wrote after the GPU's clear)
    uploads = 0;
    upload_ok = false;   // (no staging memory)
    frame(t, 10, 100, 101);
    CHECK(uploads == 0);
    upload_ok = true;
    frame(t, 11, 101, 102);   // (the next frame: it waits its 30 frames, as the main path does)
    CHECK(uploads == 0);
    frame(t, 12, 131, 103);   // (30 frames on: the page is found again and uploaded)
    CHECK(uploads == 1);
    CHECK(t.upload_gen == 103);
    frame(t, 13, 132, 104);   // (once taken, not again)
    CHECK(uploads == 1);
}

static void test_never_moves_on() {
    Texture t;
    t.gpu = 0x50000000ull, t.guest_size = 0x10000, t.gpu_written = true, t.only_cleared = true, t.gpu_gen = 50;
    t.never = true;   // (a texture no upload takes: nothing to try again)
    cpu_gen = 90;
    uploads = 0;
    upload_ok = true;
    frame(t, 20, 200, 201);
    CHECK(t.upload_gen == 201 && t.retry_frame == 0);
}

static void test_remap_kept() {
    Texture t;
    t.gpu = 0x10000000000ull, t.guest_size = 0x10000, t.gpu_written = true, t.only_cleared = true, t.gpu_gen = 50;
    cpu_gen = 0;   // (no CPU write: a page mapped anew over memory that already holds the letters)
    remap_pending = true;
    uploads = 0;
    upload_ok = false;
    frame(t, 40, 400, 401);
    CHECK(uploads == 0);
    upload_ok = true;
    frame(t, 41, 431, 402);   // (30 frames on: the remapped page is taken, though the scan no longer reports it)
    CHECK(uploads == 1);
    CHECK(uploaded.size() == 1 && uploaded[0].first == 0x3000 && uploaded[0].second == 0x4000);
    frame(t, 42, 432, 403);   // (and not again)
    CHECK(uploads == 1);
}

int main() {
    test_failed_then_retried();
    test_never_moves_on();
    test_remap_kept();
    std::printf("PASS: the CPU's pages over a cleared texture whose upload failed are uploaded 30 frames on\n");
    return 0;
}
"""


def fixture_source():
    src = (ROOT / "gpu/vk/vk_texture.cpp").read_text(encoding="utf-8")
    return "\n".join([
        PRELUDE,
        "static Texture* touch_written(Texture* tex) {\n"
        + block(src, "if (tex->gpu_written && !tex->released) {")
        + "\n    return tex;\n}\n",
        TESTS,
    ])


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--cxx", default="")
    args = p.parse_args()
    cxx = parse_compiler(args.cxx) if args.cxx else compiler_command("CXX", "c++", "g++", "clang++")
    if not cxx or not cxx[0]:
        raise SystemExit("FAIL: no C++ compiler found")
    with tempfile.TemporaryDirectory(prefix="cleared-upload-retry-") as tmp_dir:
        tmp = Path(tmp_dir)
        (tmp / "fixture.cpp").write_text(fixture_source(), encoding="utf-8")
        exe = tmp / ("fixture.exe" if os.name == "nt" else "fixture")
        r = subprocess.run([*cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                            str(tmp / "fixture.cpp"), "-o", str(exe)], capture_output=True, text=True)
        if r.returncode:
            raise SystemExit(f"FAIL: fixture compile failed:\n{r.stdout}{r.stderr}")
        env = dict(os.environ)   # (a compiler's runtime DLLs, llvm-mingw's: next to it, found through PATH)
        env["PATH"] = str(Path(shutil.which(cxx[0]) or cxx[0]).parent) + os.pathsep + env.get("PATH", "")
        r = subprocess.run([str(exe)], env=env, capture_output=True, text=True, timeout=60)
        print(r.stdout.strip())
        if r.returncode:
            raise SystemExit(f"FAIL: fixture run failed:\n{r.stdout}{r.stderr}")


if __name__ == "__main__":
    main()
