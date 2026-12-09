// MFG Unlocker, a community mod (made neither by NVIDIA nor by Longshot) that lets NVIDIA's DLSS Frame Generation run on
// RTX 20 and 30 GPUs, and make more frames on RTX 40 GPUs, in a game that runs it through NVIDIA Streamline. Longshot
// neither ships nor loads it: the player adds their own file in the Longshot Launcher, which places it beside the game's
// program as winmm.dll (LongshotLauncher#464), so Windows loads it with the program. The renderer only tells the FPS
// counter that the DLSS FG it shows runs with it (vk_stats.cpp, LsFrameStats.framegen_with, longshot/stats'
// frameGenerationWith): it finds it among the program's DLLs by its version resource and its folder, and never calls it.
// Tested without Windows: tests/test_mfg_unlocker.py
#pragma once
#include <cstddef>
#include <cstdint>
#include <string_view>

namespace mkwvk::mfg_unlocker_rules {

/// LsFrameStats.framegen_with's values: what the frame generation shown runs with
inline constexpr uint32_t kNothing = 0, kMfgUnlocker = 1;

/// a and b the same in any case of the ASCII letters, a slash either way
inline bool same_name(std::wstring_view a, std::wstring_view b) {
    if (a.size() != b.size()) return false;
    for (std::size_t i = 0; i < a.size(); ++i) {
        wchar_t x = a[i] == L'/' ? L'\\' : a[i], y = b[i] == L'/' ? L'\\' : b[i];
        if (x >= L'a' && x <= L'z') x = wchar_t(x - L'a' + L'A');
        if (y >= L'a' && y <= L'z') y = wchar_t(y - L'a' + L'A');
        if (x != y) return false;
    }
    return true;
}

/// Whether a DLL's version resource's ProductName is MFG Unlocker's (its source/native/single_version.rc: "MFG Unlocker"):
/// in any case, the blanks around it and a NUL the value's length counts left out
inline bool is_product(std::wstring_view name) {
    while (!name.empty() && (name.front() == L' ' || name.front() == L'\t')) name.remove_prefix(1);
    while (!name.empty() && (name.back() == L' ' || name.back() == L'\t' || name.back() == L'\0')) name.remove_suffix(1);
    return same_name(name, L"MFG Unlocker");
}

/// The folder of a path, a long path's \\?\ left out: what is before its last \ or /; empty for a bare name
inline std::wstring_view folder_of(std::wstring_view path) {
    if (path.substr(0, 4) == L"\\\\?\\") path.remove_prefix(4);
    const std::size_t at = path.find_last_of(L"\\/");
    return at == std::wstring_view::npos ? std::wstring_view{} : path.substr(0, at);
}

/// Whether module's file is in program's own folder, as Windows compares names (either slash, any case)
inline bool beside_program(std::wstring_view module, std::wstring_view program) {
    const std::wstring_view folder = folder_of(module);
    return !folder.empty() && same_name(folder, folder_of(program));
}

/// LsFrameStats.framegen_with for the frames shown: MFG Unlocker's only while DLSS FG makes them (or holds them, paused),
/// never with FSR 3.1 FG or the built-in one, which do not run NVIDIA's code
inline uint32_t framegen_with(bool framegen, bool dlss_making, bool loaded) {
    return framegen && dlss_making && loaded ? kMfgUnlocker : kNothing;
}

}  // namespace mkwvk::mfg_unlocker_rules
