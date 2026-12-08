/* host/game_module.c run on fake game modules: fixture_main(<module path or "-">, <expect: ok, or
   a piece of the refusal's sentence>). module.cpp builds the fakes and runs it. */
#include "hos.h"
#include "game_host.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>

#ifndef _WIN32
#include <dlfcn.h>
#include <unistd.h>

static char load_error[512];
HMODULE LoadLibraryA(LPCSTR name) {
    HMODULE m = dlopen(name, RTLD_NOW | RTLD_LOCAL);
    const char *why = m ? "" : dlerror();
    snprintf(load_error, sizeof load_error, "%s", why ? why : "");
    return m;
}
FARPROC GetProcAddress(HMODULE m, LPCSTR name) { return (FARPROC)dlsym(m, name); }
DWORD GetModuleFileNameA(HMODULE m, LPSTR out, DWORD cap) {
    (void)m;
    const ssize_t n = readlink("/proc/self/exe", out, cap ? cap - 1 : 0);
    if (n <= 0) return 0;
    out[n] = 0;
    return (DWORD)n;
}
const char *hos_load_error(void) { return load_error; }
#endif

int fixture_main(int argc, char **argv) {
    if (argc != 3) return 2;
    if (strcmp(argv[1], "-")) {
#ifdef _WIN32
        if (_putenv_s("LONGSHOT_GAME_MODULE", argv[1])) return 2;
#else
        if (setenv("LONGSHOT_GAME_MODULE", argv[1], 1)) return 2;
#endif
    }
    char why[1024] = "";
    const uint64_t *ranges = (const uint64_t *)1;
    const int64_t unloaded = hos_patch_ranges(&ranges);   /* (before the load: the module has said nothing) */
    if (unloaded != -1 || ranges) {
        printf("FAIL: patch ranges before any module loaded\n");
        return 1;
    }
    const int ok = hos_game_module_load(why, sizeof why);
    if (strcmp(argv[2], "ok")) {
        if (ok || !strstr(why, argv[2])) {
            printf("FAIL: %s: expected a refusal saying \"%s\", got %s \"%s\"\n", argv[1], argv[2], ok ? "a load" : "", why);
            return 1;
        }
        printf("refused: %s\n", why);
        return 0;
    }
    if (!ok) {
        printf("FAIL: %s did not load: %s\n", argv[1], why);
        return 1;
    }
    /* (the fake's constants and calls, through the runtime's names) */
    const A64Image *im = hos_game_image();
    Ctx c = {0};
    hos_game_icall(&c, 0x80001000);
    hos_site_callee_set(0x80005678);
    const uint64_t *at = NULL;
    const char *const *names = hos_locations_resolved(&at);
    const int good = hos_image_base == 0x80000000ULL && hos_image_end == 0x80100000ULL && hos_program_id == 0x0100ULL &&
                     !strcmp(hos_main_build_id, "fakebuild") && hos_main_base == 0x80004000ULL && im->module_count == 1 &&
                     hos_game_lookup(0x80001000) != NULL && hos_game_lookup(0x1234) == NULL && c.x[0] == 42 &&
                     hos_site_callee_get() == 0x80005678 && names && !strcmp(names[0], "a.place") && at[0] == 0x80002000 &&
                     A64_DIRTY != NULL && A64_GPU_PAGES != NULL && hos_game_module_apart() &&
                     hos_patch_ranges(&ranges) == 2 && ranges &&
                     ranges[0] == 0x40 && ranges[1] == 0x44 && ranges[2] == 0x100 && ranges[3] == 0x108;
    if (!good) {
        printf("FAIL: %s loaded, but the runtime's view of it is wrong\n", argv[1]);
        return 1;
    }
    A64_DIRTY[3] = 1;   /* (the module's own marks, written through the runtime's pointer) */
    typedef int (*Marked)(void);
#ifdef _WIN32
    wchar_t wide[1024];
    if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, hos_game_module_path(), -1, wide, 1024)) return 1;
    const HMODULE module = GetModuleHandleW(wide);
#else
    const HMODULE module = dlopen(hos_game_module_path(), RTLD_NOW | RTLD_NOLOAD);
#endif
    const Marked marked = module ? (Marked)(void *)GetProcAddress(module, "fake_page_marked") : NULL;
    if (!marked || !marked()) {
        printf("FAIL: a mark the runtime set is not the module's\n");
        return 1;
    }
    printf("loaded: %s\n", argv[1]);
    return 0;
}
