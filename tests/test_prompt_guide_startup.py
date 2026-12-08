"""Game-free check of the Guide's startup file selection and its all-or-nothing fallback."""

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compiler_command import compiler_command, parse_compiler

RUN_ALL_ARGS = ["--cc", "{cc}"]
ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r"""
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef long LONG;
#define MAX_PATH 260
#define FONT_PATH "font2/scalable/external.nin_ounce_nvn2.bfotf.zs"
#define TEXTURES_PATH "ui/layout2archive/common.product.100.nin_ounce_nvn2.bntx.zs"
#define LAYOUTS_PATH "ui/layout2archive/common.product.100.nin_ounce_nvn2.blarc.zs"
#define SIZES_PATH "system/resource/resourcesizetable."

static volatile LONG romfs_state[3];
static char opened_table[MAX_PATH];
static int starts, reject, replaced;
static const char *en = "mals/usen.product.110.sarc.zs";
static const char *fr = "mals/eufr.product.110.sarc.zs";

static LONG InterlockedCompareExchange(volatile LONG *at, LONG new_value, LONG expected) {
    LONG previous = *at;
    if (previous == expected) *at = new_value;
    return previous;
}

static void InterlockedExchange(volatile LONG *at, LONG new_value) { *at = new_value; }
static void Sleep(int ms) { (void)ms; assert(!"unexpected wait in serial fixture"); }
static int setup(char *dir, size_t cap, int *face) { (void)dir; (void)cap; (void)face; return 0; }
static int sizes(const char *k, const char *m, char *out, size_t cap) {
    (void)k; (void)m; (void)out; (void)cap; return 0;
}
static int own_sizes(const char *k, char *out, size_t cap) {
    (void)k; (void)out; (void)cap; return 0;
}
static int hos_mods_replaces_any(const char *const *paths, size_t count) {
    assert(count == 4 && !strcmp(paths[0], en) && !strcmp(paths[1], FONT_PATH) &&
           !strcmp(paths[2], TEXTURES_PATH) && !strcmp(paths[3], LAYOUTS_PATH));
    return replaced;
}
static int prepare_prompt(int which, char *out) {
    assert(which >= 0 && which <= 2);
    snprintf(out, MAX_PATH, "stock%d", which);
    return 1;
}
static int startup_guide_files(const char *locale, char paths[3][MAX_PATH]) {
    ++starts;
    assert(!strcmp(locale, en));
    strcpy(paths[0], "locale");
    strcpy(paths[1], "texture");
    strcpy(paths[2], "layout");
    return !reject;
}
"""

CHECKS = r"""
static void open_as(const char *key, const char *mod, const char *expected) {
    char path[MAX_PATH] = "";
    assert(hos_prompts_romfs(key, mod, path, sizeof path) == (expected != NULL));
    if (expected) assert(!strcmp(path, expected));
}

int main(int count, char **values) {
    assert(count == 2);
    const char *scenario = values[1];
    if (!strcmp(scenario, "admit")) {
        open_as(en, NULL, "locale");
        open_as(TEXTURES_PATH, NULL, "texture");
        open_as(LAYOUTS_PATH, NULL, "layout");
        open_as(FONT_PATH, NULL, "stock0");
        char pinned[MAX_PATH];
        assert(hos_prompts_startup_file(LAYOUTS_PATH, pinned, sizeof pinned) && !strcmp(pinned, "layout"));
        assert(hos_prompts_startup_file(FONT_PATH, pinned, sizeof pinned) && !strcmp(pinned, "stock0"));
        open_as(FONT_PATH, "new-font.bfotf.zs", "stock0");
        open_as(LAYOUTS_PATH, "new-layout.blarc", "layout");
        open_as(en, "new-locale.sarc.zs", "locale");
        open_as(fr, NULL, NULL);
        open_as(en, NULL, "locale");
        assert(starts == 1);
    } else {
        if (!strcmp(scenario, "early archive")) open_as(LAYOUTS_PATH, NULL, "stock2");
        if (!strcmp(scenario, "early font override")) open_as(FONT_PATH, "custom.bfotf.zs", NULL);
        reject = !strcmp(scenario, "staging fails");
        replaced = !strcmp(scenario, "overridden resources");
        const char *mod_locale = !strcmp(scenario, "custom locale") ? "custom.sarc.zs" : NULL;
        open_as(en, mod_locale, NULL);
        open_as(TEXTURES_PATH, NULL, "stock1");
        open_as(LAYOUTS_PATH, NULL, "stock2");
        assert(starts == reject);
    }
    return 0;
}
"""

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cc")
    args = parser.parse_args()
    cc = parse_compiler(args.cc) if args.cc else compiler_command("CC", "gcc", "clang")
    if not cc or not cc[0]:
        raise SystemExit("missing C compiler (set CC or install gcc or clang)")
    source = (ROOT / "host" / "prompts.c").read_text(encoding="utf-8")
    start = source.index("static char prompt_paths")
    end = source.index("\n}", source.index("int hos_prompts_romfs(", start)) + 2
    selector = source[start:end]
    with tempfile.TemporaryDirectory() as temporary:
        folder = Path(temporary)
        unit = folder / "guide_admission.c"
        tool = folder / ("guide_admission.exe" if sys.platform == "win32" else "guide_admission")
        unit.write_text(FIXTURE + selector + CHECKS, encoding="utf-8")
        subprocess.run(cc + ["-std=c11", "-Wall", "-Wextra", "-Werror", str(unit), "-o", str(tool)], check=True)
        for case in ("admit", "early archive", "early font override", "staging fails",
                     "overridden resources", "custom locale", "filesystem overlay"):
            env = os.environ.copy()
            env.pop("HOS_FS_OVERLAY", None)
            if case == "filesystem overlay":
                env["HOS_FS_OVERLAY"] = "disposable-test-overlay"
            subprocess.run([str(tool), case], env=env, check=True)
            print(f"Guide startup: {case} passed")


if __name__ == "__main__":
    main()
