/* The pop-out hosts' shared key check: a C source defines Pop (its host's cut), key(vk, repeat) and includes the drain cut
   in read_pop. Fresh presses kept at capacity, repeats marked and coalesced between reads. */
#pragma once
static int pop_lock;
static void AcquireSRWLockExclusive(void *l) { (void)l; }
static void ReleaseSRWLockExclusive(void *l) { (void)l; }
/* (host/rx_backend.c: the key last down, 0 once let go: what the menu confirms by, MkwVkHost.key_state) */
static unsigned key_held;
static void hos_vk_note_key_down(unsigned vk) { key_held = vk; }
static void hos_vk_note_key_up(unsigned vk) { if (key_held == vk) key_held = 0; }
static void key(int vk, int repeat);   /* (repeat -1: let go) */
static MkwVkPopout read_pop(Pop *p);
#define REP(vk) (MKW_VK_POPOUT_REPEAT | (vk))
/* its buttons: a press and a release between two reads each where they were, and none of a button held as the focus goes */
static void check_buttons(Pop *p) {
    enum { LEFT = HOS_MOUSE_LEFT, RIGHT = HOS_MOUSE_RIGHT };
    p->x = 90, p->y = 91;
    mkw_vk_popout_button(&p->b, LEFT, 1, 1, 2), mkw_vk_popout_button(&p->b, LEFT, 0, 30, 40);
    MkwVkPopout got;
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.pressed == LEFT && got.released == LEFT && !got.held && !got.lost);
    CHECK(got.x == 1 && got.y == 2 && got.release_x == 30 && got.release_y == 40);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(!got.pressed && !got.released && got.x == 90 && got.y == 91);
    mkw_vk_popout_button(&p->b, LEFT, 1, 1, 2), mkw_vk_popout_button(&p->b, RIGHT, 1, 5, 6);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.held == (LEFT | RIGHT) && got.x == 1);
    mkw_vk_popout_lost(&p->b);
    mkw_vk_popout_button(&p->b, LEFT, 0, 1, 2);   /* (let go back in it before the read: lost still) */
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.lost == (LEFT | RIGHT) && !got.held && got.released == LEFT);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(!got.lost && !got.released);
    /* (the right button at one place, then the left pressed at another and let go at the first: the left's own press) */
    mkw_vk_popout_button(&p->b, RIGHT, 1, 1, 1), mkw_vk_popout_button(&p->b, LEFT, 1, 50, 50);
    mkw_vk_popout_button(&p->b, RIGHT, 0, 50, 50), mkw_vk_popout_button(&p->b, LEFT, 0, 1, 1);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.pressed == (LEFT | RIGHT) && got.x == 50 && got.release_x == 1);
    /* (two clicks between two reads: the newest, its press and its release; and one pressed again and held) */
    mkw_vk_popout_button(&p->b, LEFT, 1, 1, 1), mkw_vk_popout_button(&p->b, LEFT, 0, 2, 2);
    mkw_vk_popout_button(&p->b, LEFT, 1, 50, 50), mkw_vk_popout_button(&p->b, LEFT, 0, 51, 51);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.x == 50 && got.release_x == 51);
    mkw_vk_popout_button(&p->b, LEFT, 1, 1, 1), mkw_vk_popout_button(&p->b, LEFT, 0, 2, 2);
    mkw_vk_popout_button(&p->b, LEFT, 1, 50, 50);
    mkw_vk_popout_read(&got, &p->b, p->x, p->y);
    CHECK(got.x == 50 && got.held == LEFT && !got.released);
    mkw_vk_popout_button(&p->b, LEFT, 0, 50, 50), mkw_vk_popout_read(&got, &p->b, p->x, p->y);
}
static void check_keys(Pop *p) {
    check_buttons(p);
    key(VK_DOWN, 0), key(VK_DOWN, 1), key(VK_DOWN, 1), key(VK_RETURN, 0), key(VK_RETURN, 1);
    MkwVkPopout got = read_pop(p);
    CHECK(got.nkeys == 2 && got.keys[0] == VK_DOWN && got.keys[1] == VK_RETURN);
    CHECK(got.nrepeats == 2 && got.repeats[0] == REP(VK_DOWN) && got.repeats[1] == REP(VK_RETURN));
    key(VK_DOWN, 1);   /* still held after the read: repeats again */
    got = read_pop(p);
    CHECK(got.nkeys == 0 && got.nrepeats == 1 && got.repeats[0] == REP(VK_DOWN));
    for (int i = 0; i < MKW_VK_POPOUT_KEYS - 1; i++) key(VK_DOWN, 0);
    key(VK_F2, 1), key(VK_RETURN, 0);   /* an F2 repeat leaves room for the last fresh Enter */
    got = read_pop(p);
    CHECK(got.nkeys == MKW_VK_POPOUT_KEYS && got.keys[MKW_VK_POPOUT_KEYS - 1] == VK_RETURN);
    CHECK(got.nrepeats == 1 && got.repeats[0] == REP(VK_F2));
    for (int i = 0; i < MKW_VK_POPOUT_KEYS - 1; i++) CHECK(got.keys[i] == VK_DOWN);
    key(VK_PRIOR, 1), key(VK_NEXT, 1);
    got = read_pop(p);
    CHECK(got.nkeys == 0 && got.nrepeats == 2 && got.repeats[0] == REP(VK_PRIOR) && got.repeats[1] == REP(VK_NEXT));
    key(VK_RETURN, 0);   /* held, through its repeats, until it is let go */
    CHECK(key_held == VK_RETURN);
    key(VK_RETURN, 1);
    CHECK(key_held == VK_RETURN);
    key(VK_RETURN, -1);
    CHECK(key_held == 0);
    got = read_pop(p);
    CHECK(got.nkeys == 1 && got.nrepeats == 1);
}
