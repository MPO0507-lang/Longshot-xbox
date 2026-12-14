/* display_sdl.c's pop-out sizes (pop_size_*): a size the player gives a pop-out's system window goes to UI, and UI's asks,
   which lag a present or more behind the player (each saying the player's resize it answers), never size the window back,
   and the host's own asks come back, late or out of turn, are never the player's; and its edges resize it (pop_edge). */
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
    check("made: its size come back is the host's own, not the player's", pop_size_now(&s, 400, 300, k) == 0 && s.user[0] == 0 && s.gen == 0);
    check("the same ask again: nothing sized", pop_size_ask(&s, 400, 300, 0) == 0);

    /* (the player drags its edge, step by step, while UI's asks follow a present or more behind, each answering the
       player's resize it had seen) */
    check("a player's step: theirs, numbered", pop_size_now(&s, 500, 360, k) == 1 && s.user[0] == 250.0f && s.user[1] == 180.0f && s.gen == 1);
    check("UI's old ask, answering none of the player's: the window not sized back", pop_size_ask(&s, 400, 300, 0) == 0);
    check("the next step: theirs", pop_size_now(&s, 520, 380, k) == 1 && s.user[0] == 260.0f && s.user[1] == 190.0f && s.gen == 2);
    check("UI asking the first step: behind the player, not sized back", pop_size_ask(&s, 500, 360, 1) == 0);
    check("UI asking the newest step (rounded a unit off): caught up, nothing sized", pop_size_ask(&s, 521, 380, 2) == 0);

    /* (its mod's own size after the player's: asked of SDL, and that ask come back is the host's own) */
    check("a mod's new size: asked of SDL", pop_size_ask(&s, 600, 300, 2) == 1 && s.npend == 1);
    check("that ask come back: the host's own", pop_size_now(&s, 600, 300, k) == 0 && s.user[0] == 260.0f && s.gen == 2 && s.npend == 0);
    check("then the player again: theirs", pop_size_now(&s, 400, 300, k) == 1 && s.user[0] == 200.0f && s.user[1] == 150.0f && s.gen == 3);
    check("a size of UI's own that is not the player's: asked", pop_size_ask(&s, 700, 500, 3) == 1);
    check("nothing asked for a broken size", pop_size_ask(&s, 0, 300, 3) == 0 && pop_size_now(&s, 0, 0, k) == 0);

    /* (the host asks A, then B, before A comes back (an asynchronous compositor): both are the host's, neither the
       player's) */
    PopSize a;
    memset(&a, 0, sizeof a);
    pop_size_made(&a, 100, 100);
    pop_size_now(&a, 100, 100, k);
    check("A asked", pop_size_ask(&a, 300, 200, 0) == 1);
    check("B asked before A came back", pop_size_ask(&a, 400, 250, 0) == 1 && a.npend == 2);
    check("A come back late: the host's own, not the player's", pop_size_now(&a, 300, 200, k) == 0 && a.gen == 0 && a.user[0] == 0 && a.npend == 1);
    check("B come back: the host's own", pop_size_now(&a, 400, 250, k) == 0 && a.gen == 0 && a.npend == 0);
    check("then the player: theirs", pop_size_now(&a, 300, 200, k) == 1 && a.gen == 1 && a.user[0] == 150.0f);

    /* (a long drag, its steps many more than any queue, UI's ask for its first step come back at the end: stale) */
    PopSize t;
    memset(&t, 0, sizeof t);
    pop_size_made(&t, 100, 100);
    pop_size_now(&t, 100, 100, k);
    for (int i = 1; i <= 40; i++) pop_size_now(&t, 100 + 10 * i, 100, k);
    check("a long drag: every step numbered", t.gen == 40 && t.user[0] == 250.0f);
    check("UI's ask for its first step, come back late: never sizes it back", pop_size_ask(&t, 110, 100, 1) == 0);
    check("nor for a step near the end", pop_size_ask(&t, 480, 100, 38) == 0);
    check("UI caught up with the newest", pop_size_ask(&t, 500, 100, 40) == 0);
    check("then a size of its own, answering the newest: asked", pop_size_ask(&t, 520, 140, 40) == 1);

    /* (the player gives the same size again after the mod's: a new resize, numbered) */
    PopSize r;
    memset(&r, 0, sizeof r);
    pop_size_made(&r, 100, 100);
    pop_size_now(&r, 100, 100, k);
    pop_size_now(&r, 200, 200, k);
    check("the mod's B after the player's A", pop_size_ask(&r, 300, 300, 1) == 1 && pop_size_now(&r, 300, 300, k) == 0);
    check("the player's A again: a new number", pop_size_now(&r, 200, 200, k) == 1 && r.gen == 2);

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
