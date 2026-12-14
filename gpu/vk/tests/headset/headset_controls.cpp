// The headset's controllers' tables (headset_controls.h): every profile a real one, its paths ones OpenXR takes, the same
// inputs in the same places on every controller that has them, an extension's profile offered only with it on; each rule
// broken on purpose (mutants).
#include "check.h"
#include <cctype>
#include <cstring>
#include <iterator>
#include <set>
#include <string>
#include "cut/headset_controls.inc"
using namespace mkwvk::headset_controls;
#define RULE(what, ...) CHECK_MESSAGE((__VA_ARGS__), what)

static bool path_chars(const std::string& s) {
    for (char c : s)
        if (!(std::islower((unsigned char)c) || std::isdigit((unsigned char)c) || c == '_' || c == '-' || c == '.' || c == '/'))
            return false;
    return true;
}

TEST_CASE("the controllers' actions") {
    std::set<std::string> names;
    for (const Action& a : kActions) {
        RULE("a name OpenXR takes", std::strlen(a.name) > 0 && std::strlen(a.name) < 64 && path_chars(a.name) &&
                                        !std::strchr(a.name, '/'));
        RULE("a label", std::strlen(a.label) > 0 && std::strlen(a.label) < 128);
        names.insert(a.name);
    }
    RULE("each its own name", names.size() == (size_t)kInputs);
}

TEST_CASE("the controllers' profiles") {
    std::set<std::string> paths;
    int own = 0;
    for (const Profile& p : kProfiles) {
        CAPTURE(p.path);
        const std::string path = p.path;
        RULE("an interaction profile", path.rfind("/interaction_profiles/", 0) == 0 && path_chars(path));
        RULE("each once", paths.insert(path).second);
        if (!p.extension) own++;
        else RULE("an extension's name", std::strncmp(p.extension, "XR_", 3) == 0);
        for (int h = 0; h < 2; h++) {
            CAPTURE(h);
            RULE("aims", p.hand[h][kAim] && std::strcmp(p.hand[h][kAim], "input/aim/pose") == 0);
            RULE("vibrates", p.hand[h][kHaptic] && std::strcmp(p.hand[h][kHaptic], "output/haptic") == 0);
            for (int in = 0; in < kInputs; in++) {
                char full[256];
                const bool bound = input_path(p, h, (Input)in, full, sizeof full);
                RULE("bound where it has a part", bound == (p.hand[h][in] != nullptr));
                if (!bound) continue;
                const std::string f = full, side = h ? "/user/hand/right/" : "/user/hand/left/";
                RULE("under its hand", f.rfind(side, 0) == 0 && path_chars(f));
                RULE("an input or the output", (in == kHaptic) == (f.find("/output/") != std::string::npos));
                // (a value, a press or a pose by the action's kind: a stick is the component itself)
                if (in == kTrigger) RULE("the trigger's pull", f.size() > 6 && f.compare(f.size() - 6, 6, "/value") == 0);
                if (in == kStick) RULE("a stick, or a pad", f.find("/thumbstick") != std::string::npos || f.find("/trackpad") != std::string::npos);
            }
        }
        // (no button twice on one hand: one press would be two of the pad's)
        for (int h = 0; h < 2; h++)
            for (int a = kStickClick; a <= kMenu; a++)
                for (int b = a + 1; b <= kMenu; b++)
                    RULE("no button twice", !p.hand[h][a] || !p.hand[h][b] || std::strcmp(p.hand[h][a], p.hand[h][b]) != 0);
    }
    RULE("OpenXR's own profiles are there with no extension", own >= 5);
    RULE("Touch is first, the simple controller last", std::strcmp(kProfiles[0].path, "/interaction_profiles/oculus/touch_controller") == 0 &&
                                                         std::strcmp(kProfiles[std::size(kProfiles) - 1].path, "/interaction_profiles/khr/simple_controller") == 0);
    // Touch: the letters where they are printed, the left Menu (the right one is the system's)
    const Profile& t = kProfiles[0];
    RULE("Touch's X Y A B", std::strcmp(t.hand[0][kLower], "input/x/click") == 0 && std::strcmp(t.hand[0][kUpper], "input/y/click") == 0 &&
                                std::strcmp(t.hand[1][kLower], "input/a/click") == 0 && std::strcmp(t.hand[1][kUpper], "input/b/click") == 0);
    RULE("Touch's Menu on the left only", t.hand[0][kMenu] && !t.hand[1][kMenu]);
    // an extension's profile: offered only with it on
    int with = 0, without = 0;
    for (const Profile& p : kProfiles) {
        with += offered(p, [](const char*) { return true; });
        without += offered(p, [](const char*) { return false; });
    }
    RULE("all with every extension", with == (int)std::size(kProfiles));
    RULE("OpenXR's own without", without == own);
    char small[8];
    RULE("a path too long refused", !input_path(t, 0, kTrigger, small, sizeof small));
}
