"""A renderer and a game side whose UI output differs in size are refused at mkwvk_init, before any UI call, game-free.

ui_present (MkwVkHost, gpu/vk/vk_api.h) takes the renderer's MkwUiInput and fills its MkwUiOutput (gpu/vk/ui_draw.h)
before the renderer reads the frame's MKW_UI_VERSION. MkwUiOutput grew from 104 to 112 bytes with its `moves`
(MKW_UI_VERSION 17): a renderer of MKWVK_API_VERSION 102 beside a newer game would hand game_ui_present a 104-byte
output on its stack, and the game side would write 112. Only the load's version check stands between them, so the
change came with MKWVK_API_VERSION 105.

  - vk_main.cpp's init_body, up to its load_global, is cut out and run with the real vk_api.h: a host of version 102
    is refused before the renderer keeps it or loads anything; a host of its own version gets that far;
  - host/rx_backend.c's load_vulkan is cut out and run against a stand-in library whose mkwvk_init answers version 102:
    no renderer (rx_start then draws nothing, and never calls ui_present); one of its own version is taken;
  - MkwUiOutput is 112 bytes: a new size needs a new MKWVK_API_VERSION, and OLD_PEER below named again.

    python -I -B tests/test_ui_output_abi.py
"""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import between  # noqa: E402
from test_settings_before_start import STAND_INS  # noqa: E402   (init_body's stand-ins)

ROOT = Path(__file__).resolve().parents[1]
OLD_PEER = 102   # (the last MKWVK_API_VERSION whose MkwUiOutput was 104 bytes, MKW_UI_VERSION 16)
OUTPUT_SIZE = 112

HOST_STAND_INS = r'''
#include "ui_draw.h"
#include <cstring>
static_assert(sizeof(MkwUiOutput) == OUTPUT_SIZE,
              "MkwUiOutput changed size: bump MKWVK_API_VERSION, and name its last version of the old size in OLD_PEER");
typedef unsigned long DWORD;
typedef void *HMODULE;
typedef void *PVOID;
#define MAX_PATH 260
static DWORD GetModuleFileNameA(void*, char* to, DWORD) {
    static const char exe[] = "C:\\game\\longshot.exe";
    std::memcpy(to, exe, sizeof exe);
    return sizeof exe - 1;
}
static int library;
static HMODULE LoadLibraryA(const char*) { return &library; }
static DWORD GetLastError(void) { return 0; }
static void hos_log(const char*, ...) {}
static void hos_start_mark(const char*) {}
static void* InterlockedExchangePointer(PVOID* at, void* v) { void* was = *at; *at = v; return was; }
static MkwVkRenderer peer;   // (what the library's mkwvk_init answers)
static const MkwVkRenderer* peer_init(const MkwVkHost*) { return &peer; }
static void* GetProcAddress(HMODULE, const char* name) {
    return std::strcmp(name, "mkwvk_init") ? nullptr : reinterpret_cast<void*>(peer_init);
}
static HMODULE vk_module;
static void* texture_decoder;
static MkwVkHost vk_host;
'''

MAIN = r'''
    return nullptr;
}
int main() {
    (void)vk_module, (void)GetLastError;
    MkwVkHost h{};
    h.version = OLD_PEER;
    init_body(&h);
    if (seen != -1 || mkwvk::host)
        return std::printf("the renderer took a host of version %u, whose MkwUiOutput is 104 bytes\n", h.version), 1;
    h.version = MKWVK_API_VERSION;
    init_body(&h);
    if (seen == -1) return std::puts("a host of the renderer's own version was refused: the cut stops too early"), 1;
    peer.version = OLD_PEER;
    if (load_vulkan("longshot_vk.dll"))
        return std::printf("the host took a renderer of version %u, whose MkwUiOutput is 104 bytes\n", peer.version), 1;
    peer.version = MKWVK_API_VERSION;
    if (load_vulkan("longshot_vk.dll") != &peer) return std::puts("the host refused a renderer of its own version"), 1;
    return 0;
}
'''


def main():
    main_cpp = (ROOT / "gpu/vk/vk_main.cpp").read_text(encoding="utf-8")
    backend = (ROOT / "host/rx_backend.c").read_text(encoding="utf-8")
    renderer = between(main_cpp, "static const MkwVkRenderer* init_body(const MkwVkHost* h) {", "    if (!create_instance()) {")
    host = between(backend, "static const MkwVkRenderer *load_vulkan(const char *dll) {", "\nint rx_start(void *hwnd) {")
    cxx = os.environ.get("CXX") or shutil.which("clang++") or shutil.which("g++")
    if not cxx:
        print("SKIP: no C++ compiler")
        return int(os.environ.get("RUN_ALL_SKIP", "0"))
    with tempfile.TemporaryDirectory() as tmp:
        src, exe = Path(tmp) / "t.cpp", Path(tmp) / "t.exe"
        src.write_text(STAND_INS + HOST_STAND_INS + host + "\n" + renderer + MAIN, encoding="utf-8")
        made = subprocess.run([cxx, "-std=c++20", "-DOLD_PEER=%du" % OLD_PEER, "-DOUTPUT_SIZE=%d" % OUTPUT_SIZE,
                               "-I", str(ROOT / "gpu/vk"), str(src), "-o", str(exe)], capture_output=True, text=True)
        if made.returncode:
            raise SystemExit("FAIL: the cut does not build:\n" + made.stderr[:3000])
        ran = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
        if ran.returncode:
            raise SystemExit("FAIL: " + (ran.stdout.strip() or "ended with %d" % ran.returncode))
    print("PASS: a renderer or a host of version %d (a %d-byte MkwUiOutput) is refused at mkwvk_init" % (OLD_PEER, 104))


if __name__ == "__main__":
    sys.exit(main())
