// (tests/test_mfg_unlocker.py) gpu/vk/mfg_unlocker_rules.h: how the renderer knows MFG Unlocker by its version resource
// and its place beside the game's program, and when the FPS counter says the DLSS FG it shows runs with it
#include "../gpu/vk/mfg_unlocker_rules.h"

#include <cstdio>
#include <cstdlib>

using namespace mkwvk::mfg_unlocker_rules;

#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); std::exit(1); } } while (0)

int main() {
    // ---- its version resource's product name (MFG Unlocker's single_version.rc) ----
    CHECK(is_product(L"MFG Unlocker"));
    CHECK(is_product(L"mfg unlocker"));
    CHECK(is_product(L"  MFG Unlocker \t"));
    CHECK(is_product(std::wstring_view(L"MFG Unlocker\0", 13)));   // (a value's length may count its NUL)
    CHECK(!is_product(L"MFG Unlocker Pro"));
    CHECK(!is_product(L"Microsoft\u00ae Windows\u00ae Operating System"));   // (System32's winmm.dll)
    CHECK(!is_product(L""));

    // ---- beside the game's program ----
    const std::wstring_view program = L"C:\\Games\\Longshot\\builds\\default\\longshot-game.exe";
    CHECK(beside_program(L"C:\\Games\\Longshot\\builds\\default\\winmm.dll", program));
    CHECK(beside_program(L"c:/games/longshot/BUILDS/default/version.dll", program));   // (either slash, any case)
    CHECK(beside_program(L"\\\\?\\C:\\Games\\Longshot\\builds\\default\\winmm.dll", program));   // (a long path's prefix)
    CHECK(!beside_program(L"C:\\Windows\\System32\\winmm.dll", program));
    CHECK(!beside_program(L"C:\\Games\\Longshot\\builds\\default\\ngx\\nvngx_dlssg.dll", program));   // (a folder below)
    CHECK(!beside_program(L"C:\\Games\\Longshot\\builds\\default2\\winmm.dll", program));
    CHECK(!beside_program(L"winmm.dll", program));
    CHECK(!beside_program(L"C:\\Games\\Longshot\\builds\\default\\winmm.dll", L"longshot-game.exe"));

    // ---- what the FPS counter is told ----
    CHECK(framegen_with(true, true, true) == kMfgUnlocker);
    CHECK(framegen_with(true, true, false) == kNothing);   // (DLSS FG on its own: an RTX 40 or 50)
    CHECK(framegen_with(true, false, true) == kNothing);   // (FSR 3.1 FG or the built-in one: not NVIDIA's code)
    CHECK(framegen_with(false, true, true) == kNothing);   // (frame generation off)
    std::puts("mfg_unlocker_rules: ok");
    return 0;
}
