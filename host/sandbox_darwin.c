/* (longshot, macOS) The process sandbox (host/sandbox.h, docs/dev/reference/sandbox.md) has no macOS form yet: the game
   runs unconfined, the log says so, and a player's script mod is held (it starts only confined). HOS_SANDBOX=strict refuses
   to start, as on a Linux that cannot confine. */
#if defined(__APPLE__)
#include <stdlib.h>
#include <string.h>
#include "hos.h"
#include "sandbox.h"

static int strict;

int hos_sandbox_start(int argc, char **argv) {
    (void)argc, (void)argv;
    const char *v = getenv("HOS_SANDBOX");
    strict = v && !strcmp(v, "strict");
    return strict ? -1 : 0;
}
void hos_sandbox_log(void) { hos_log("sandbox: not confined (no macOS sandbox yet): player script mods are held"); }
int hos_sandbox_confined(void) { return 0; }
int hos_sandbox_lets_scripts(void) { return 0; }
const char *hos_sandbox_held_why(void) { return "the game is not confined on macOS"; }
const char *hos_sandbox_note(void) {
    const char *v = getenv("HOS_SANDBOX");
    return v && !strcmp(v, "0") ? "" : "not confined: macOS has no sandbox for the game yet";
}
#endif
