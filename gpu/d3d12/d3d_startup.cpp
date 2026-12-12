// (longshot) The start-up screen's view on Direct3D 12 (MkwVkRenderer.startup_view, version 78): the game side draws the
// start-up screen and the Insert menu's banner from it (longshot-game ui.rs, screens/startup.rs), and takes the menu's
// language from its menu_lang. The Vulkan back end answers it in gpu/vk/vk_startup.cpp. Here no start-up screen shows (the
// shader preparation runs beside the game, d3d_prepare.cpp), so the view is never on: only the build's version, a
// development run's name and the menu's language are filled, which the game reads whether it shows the screen or not.
#include "d3d_internal.h"
#include "d3d_options.h"

#include "../vk/vk_progress.h"   // (version_text)

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <cstring>
#include <string>

const char* mkwvk_version();   // (gpu/vk/vk_version.cpp, built into this DLL with the build's LONGSHOT_VERSION)

namespace d3d {
namespace {

/// The menu's languages, in the Menu language row's order after its Auto (gpu/vk/vk_lang.cpp kLangs: the same codes in the
/// same order, gpu/d3d12/tests/test_d3d12_startup_view.py)
constexpr const char* kMenuLangs[] = {"en", "pt-BR", "es-419", "es", "fr", "de", "it", "nl", "pl", "ru", "ja", "ko",
                                      "zh-Hans", "zh-Hant"};
constexpr int kMenuLangCount = sizeof kMenuLangs / sizeof kMenuLangs[0];

bool same_code(const std::string& a, const char* b) {   // (as host/nn_applet.c: pt-br is pt-BR)
    const size_t n = strlen(b);
    if (a.size() != n) return false;
    for (size_t i = 0; i < n; i++)
        if (tolower((unsigned char)a[i]) != tolower((unsigned char)b[i])) return false;
    return true;
}

/// Text into a fixed field, cut at a character, never inside one (UTF-8), NUL-ended
void put(char* to, size_t cap, const std::string& t) {
    size_t n = std::min(t.size(), cap - 1);
    while (n > 0 && n < t.size() && ((unsigned char)t[n] & 0xc0) == 0x80) n--;
    memcpy(to, t.data(), n), to[n] = 0;
}

}  // namespace

/// The menu's language's code, as gpu/vk/vk_lang.cpp lang_now works it out: the Menu language row (its place in kMenuLangs
/// plus one), else Auto: the language the game plays in (played, the host's game_language: fr-CA), its code, else its first
/// part (fr), else English
const char* menu_lang_code(int menu_language, const char* played) {
    if (menu_language > 0) return kMenuLangs[std::clamp(menu_language - 1, 0, kMenuLangCount - 1)];
    const std::string code = played && *played ? played : "en-US";
    for (const char* l : kMenuLangs)
        if (same_code(code, l)) return l;
    const std::string first = code.substr(0, code.find('-'));
    for (const char* l : kMenuLangs)
        if (same_code(first, l)) return l;
    return kMenuLangs[0];
}

/// A development run's name (LONGSHOT_BUILD_NAME), as gpu/vk/settings/tick.cpp test_run_name reads it; "" none
const std::string& run_name() {
    static const std::string name = [] {
        const char* n = getenv("LONGSHOT_BUILD_NAME");
        return std::string(n && *n ? n : "");
    }();
    return name;
}

int startup_fill(LsStartupView* out) {
    if (!out) return 0;
    *out = LsStartupView{};
    out->size = sizeof(LsStartupView);
    out->layout = LS_CAPS_LAYOUT;
    out->fraction = -1.0f;   // (no bar: the view is not on)
    static const std::string version = mkwvk::version_text(mkwvk_version());
    put(out->version, sizeof out->version, version);
    put(out->run_name, sizeof out->run_name, run_name());
    const char* played = host && host->game_language ? host->game_language() : nullptr;   // (any thread: the host's, read once)
    put(out->menu_lang, sizeof out->menu_lang, menu_lang_code(settings_now().menu_language, played));
    // (the serial: a hash of what is filled, so the game side builds again only on a change)
    uint32_t h = 2166136261u;
    for (const unsigned char ch : std::string((const char*)out + 24, sizeof *out - 24)) h = (h ^ ch) * 16777619u;
    out->serial = h | 1u;
    return 1;
}

}  // namespace d3d
