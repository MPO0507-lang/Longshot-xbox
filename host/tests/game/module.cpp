// The runtime loads the game module (host/game_module.c) as the builder's play does: a fitting module's
// constants, calls, callee and marks reach the runtime; a missing file, no ls_game_module, another table or lift ABI and
// an incomplete table are each refused with their sentence; with none named, game.so beside the runtime loads.
// The patch ranges are unknown before loading and come from the loaded image afterward.
#include "self_run.h"
#ifdef _WIN32
#include <io.h>
static constexpr const char* suffix = ".dll";
static constexpr const char* exe_suffix = ".exe";
static constexpr const char* shared_flags = " -shared -Wl,--export-all-symbols";
#else
#include <unistd.h>
static constexpr const char* suffix = ".so";
static constexpr const char* exe_suffix = "";
static constexpr const char* shared_flags = " -fPIC -shared";
#endif

extern "C" int fixture_main(int argc, char** argv);
static int run_case(const char* name) {   // ("<module>|<expect words>")
#ifdef _WIN32
    _dup2(1, 2);
#else
    dup2(1, 2);
#endif
    std::string s = name, mod = s.substr(0, s.find('|')), expect = s.substr(s.find('|') + 1);
    char self[] = "game_module";
    char* argv[] = {self, mod.data(), expect.data(), nullptr};
    return fixture_main(3, argv);
}

TEST_CASE("each module, and a game module beside the runtime") {
    TempDir t;
    const std::pair<const char*, const char*> fakes[] = {
#if LS_MUTANT == 1
        {"good", "-DFAKE_WRONG_PATCH_RANGE"},
#else
        {"good", ""},
#endif
        {"abi", "-DFAKE_ABI=99"}, {"abi2", "-DFAKE_ABI=2"}, {"abi3", "-DFAKE_ABI=3"},
        {"base", "-DFAKE_BASE=0x200000000000ULL"}, {"incomplete", "-DFAKE_INCOMPLETE"}, {"noentry", "-DFAKE_NO_ENTRY"}};
    auto library = [&](const char* n) { return t / (std::string(n) + suffix); };
    for (auto [n, d] : fakes)
        REQUIRE(run_command(std::string("\"") + LS_CC + "\" -std=c11 -O1" + shared_flags + " -Wall -Werror -mcx16 " + d +
                            " -I\"" + repo_path("builder/rt") + "\" \"" + repo_path("host/tests/game/module_fake.c") +
                            "\" -o \"" + library(n) + "\"") == 0);
    ScopedEnv none("LONGSHOT_GAME_MODULE", nullptr);
    const std::pair<std::string, const char*> cases[] = {
        {library("good"), "ok"}, {library("missing"), "did not load"}, {library("noentry"), "is not a game module"},
        {library("abi"), "does not speak this runtime's module ABI"},
        // (abi2: a module of the ABI before the marks' summary, whose mark table ends at its marks: the summary walk would
        // read past it, so it must be refused, as any other ABI)
        {library("abi2"), "does not speak this runtime's module ABI"},
        {library("abi3"), "does not speak this runtime's module ABI"}, // (no patch ranges in ABI 3's image)
        {library("base"), "another lift ABI"},
        {library("incomplete"), "its table is incomplete"}, {"-", "has no game in it"}};
    for (const auto& [m, expect] : cases) {
        CAPTURE(m);
        const SelfRun r = run_self(m + "|" + expect);
        CHECK_MESSAGE(r.status == 0, r.out);
    }
    const auto runtime = t / (std::string("runtime") + exe_suffix);
    std::filesystem::copy_file(ls_self_exe(), runtime);   // (with the module beside it, as RX_GAME_MODULE's folder)
    std::filesystem::copy_file(library("good"), library("game"));
    CHECK(run_command("\"" + runtime + "\" --case \"-|ok\"") == 0);
}
LS_SELF_MAIN(run_case)
