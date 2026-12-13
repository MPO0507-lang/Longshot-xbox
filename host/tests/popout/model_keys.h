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
static void check_keys(Pop *p) {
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
