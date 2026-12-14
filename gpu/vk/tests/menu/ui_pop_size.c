/* display_sdl.c's pop-out sizes (pop_size_*): a size the player gives a pop-out's system window goes to UI, and UI's asks,
   which lag a present or more behind the player, never size the window back; and its edges resize it (pop_edge). */
#include <stdio.h>
#include <string.h>
#include "../../../../host/hos_sdl.h"
#include "cut/ui_pop_size.inc"
static int bad;
static void check(const char *what, int ok) { if (!ok) printf("FAIL: pop-out size: %s\n", what), bad = 1; }
int ui_pop_size_run(void) {
    const float k = 2.0f;   /* (window units per virtual px) */
    PopSize s;
    memset(&s, 0, sizeof s);
    pop_size_made(&s, 400, 300);
    check("made: its size come back is the host's own, not the player's", pop_size_now(&s, 400, 300, k) == 0 && s.user[0] == 0);
    check("the same ask again: nothing sized", pop_size_ask(&s, 400, 300) == 0);

    /* (the player drags its edge, step by step, while UI's asks follow a present or more behind) */
    check("a player's step: theirs", pop_size_now(&s, 500, 360, k) == 1 && s.user[0] == 250.0f && s.user[1] == 180.0f);
    check("UI's old ask, unchanged: the window not sized back", pop_size_ask(&s, 400, 300) == 0);
    check("the next step: theirs", pop_size_now(&s, 520, 380, k) == 1 && s.user[0] == 260.0f && s.user[1] == 190.0f);
    check("UI asking the first step: behind the player, not sized back", pop_size_ask(&s, 500, 360) == 0);
    check("UI asking the newest step (rounded a unit off): caught up, nothing sized", pop_size_ask(&s, 521, 380) == 0 && s.nlag == 0);
    check("the newest step's ask come back: still no ask in flight", !s.sizing);

    /* (its mod's own size after the player's: asked of SDL, and that ask come back is the host's own) */
    check("a mod's new size: asked of SDL", pop_size_ask(&s, 600, 300) == 1 && s.sizing);
    check("that ask come back: the host's own", pop_size_now(&s, 600, 300, k) == 0 && s.user[0] == 260.0f && !s.sizing);
    check("then the player again: theirs", pop_size_now(&s, 400, 300, k) == 1 && s.user[0] == 200.0f && s.user[1] == 150.0f);
    check("a size of UI's own that is no step of the player's: asked", pop_size_ask(&s, 700, 500) == 1);
    check("nothing asked for a broken size", pop_size_ask(&s, 0, 300) == 0 && pop_size_now(&s, 0, 0, k) == 0);
    PopSize t;
    memset(&t, 0, sizeof t);
    pop_size_made(&t, 100, 100);
    for (int i = 1; i <= POP_LAG + 4; i++) pop_size_now(&t, 100 + 10 * i, 100, k);
    check("a long drag: its newest steps kept", t.nlag == POP_LAG && t.lag[POP_LAG - 1][0] == 100 + 10 * (POP_LAG + 4));

    /* (its edges and corners resize it; inside them nothing) */
    check("left", pop_edge(0, 150, 400, 300) == HOS_SDL_HIT_LEFT);
    check("right", pop_edge(399, 150, 400, 300) == HOS_SDL_HIT_RIGHT);
    check("top", pop_edge(200, 0, 400, 300) == HOS_SDL_HIT_TOP);
    check("bottom", pop_edge(200, 299, 400, 300) == HOS_SDL_HIT_BOTTOM);
    check("top-left", pop_edge(2, 2, 400, 300) == HOS_SDL_HIT_TOPLEFT);
    check("top-right, along the top", pop_edge(390, 1, 400, 300) == HOS_SDL_HIT_TOPRIGHT);
    check("bottom-left, along the left", pop_edge(1, 290, 400, 300) == HOS_SDL_HIT_BOTTOMLEFT);
    check("bottom-right", pop_edge(398, 298, 400, 300) == HOS_SDL_HIT_BOTTOMRIGHT);
    check("inside: its own (the title bar's drag, its controls)", pop_edge(200, 20, 400, 300) == HOS_SDL_HIT_NORMAL);
    check("no size yet: nothing", pop_edge(0, 0, 0, 0) == HOS_SDL_HIT_NORMAL);
    return bad;
}
