//! The native mouse in the player camera's other nodes (super::super::nodes): the aim, the turn functions, the locked-on
//! aim and Z-targeting, with the follow camera they hand the view to and from, against the stand-in host. The cases and
//! numbers are those tests/test_mouse_native.py checked of host/mouse_native.c before the game side moved to Rust.

use super::*;

const NODE: u64 = 0x9100_0040;
const SH: u64 = 0x9101_0000;

/// Maps the page of `a` in the fake guest.
fn page(a: u64) {
    fake::map(a & !0xfff, 0x1000);
}

/// The bytes of the pages of `at`, to see that nothing was written.
fn snapshot(at: &[u64]) -> Vec<Vec<u8>> {
    at.iter().map(|&a| fake::read(a & !0xfff, 0x1000)).collect()
}

/// An aiming node at `n` sharing the camera state at `shared`, its pitch limits -60 and 70 (both pages mapped).
fn aim_node(n: u64, shared: u64) {
    fake::write_u64(n + 0x20, shared);
    putf(n + 0x224, -60.0);
    putf(n + 0x228, 70.0);
}

impl T {
    fn aim(&mut self, n: u64) {
        self.look.aim(&mut self.h, n);
    }
    fn turn(&mut self, axis: usize) -> f32 {
        self.look.node_turn(&mut self.h, axis)
    }
    fn lock_aim(&mut self, n: u64) {
        self.look.lock_aim(&mut self.h, n);
    }
    fn lock_on(&mut self, n: u64, mode: u32, axis: usize) -> f32 {
        self.look.lock_on(&mut self.h, n, mode, axis)
    }
    fn update(&mut self) {
        self.look.update(&mut self.h, CAM);
    }
    fn moves(&mut self, x: i32, y: i32) {
        self.h.move_x = x;
        self.h.move_y = y;
    }
}

#[test]
fn the_aim_turns_by_the_mouse_and_takes_it_from_the_stick() {
    let mut t = T::new();
    page(NODE);
    page(SH);
    aim_node(NODE, SH);
    putf(NODE + 0x194, 10.0);
    putf(NODE + 0x18c, 10.0);
    putf(NODE + 0x190, 30.0);
    putf(SH + 0x52c, 30.0);
    t.h.clock_ns += 1_000_000_000;
    assert_eq!(t.h.controller(), -1, "nothing live: the stick");
    t.h.held_buttons(true, false); // (ZR goes down)
    t.h.move_x = 7;
    assert!(t.h.controller() == 1 && t.h.move_x == 7, "the motion waits for the aiming camera");
    t.h.clock_ns += FRAME_NS;
    t.moves(10, 4);
    t.aim(NODE);
    assert!(t.h.move_x == 0 && near(getf(SH + 0x52c), 29.0) && near(getf(NODE + 0x190), 29.0), "right: the yaw falls");
    assert!(near(getf(NODE + 0x194), 10.4) && near(getf(NODE + 0x18c), 10.4), "down: the pitch rises");
    assert_eq!(t.h.controller(), 1);
    // (the follow camera in the same frame leaves the motion alone while the game aims)
    state(CAM, 4);
    putf(CAM + 0x1a4, 0.0);
    t.h.move_x = 10;
    t.h.clock_ns += 1000;
    t.update();
    assert!(t.h.move_x == 10 && near(yaw(), 0.0));
    t.aim(NODE);
    assert!(near(getf(SH + 0x52c), 28.0));
    t.h.move_y = 100_000;
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 70.0) && near(getf(NODE + 0x18c), 70.0), "the limits");
    t.h.move_y = -100_000;
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), -60.0));
    putf(SH + 0x52c, -179.5);
    putf(NODE + 0x190, -179.5);
    t.h.move_x = 10;
    t.aim(NODE);
    assert!(near(getf(SH + 0x52c), 179.5) && near(getf(NODE + 0x190), 179.5), "wrapped");
    t.h.invert_y = true;
    putf(NODE + 0x194, 0.0);
    putf(NODE + 0x18c, 0.0);
    t.h.move_y = 10;
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), -1.0), "Invert mouse vertical");
    t.h.invert_y = false;
    // (the game takes no turn: dropped)
    fake::write_u64(SH + 0x218, 1 << 30);
    putf(SH + 0x52c, 0.0);
    t.h.move_x = 10;
    t.aim(NODE);
    assert!(t.h.move_x == 0 && near(getf(SH + 0x52c), 0.0));
    fake::write_u64(SH + 0x218, 0);
    // (the item wheel: the mouse points, as the stick)
    t.h.held_buttons(true, true);
    t.h.game_free = false;
    t.h.move_x = 10;
    t.aim(NODE);
    assert!(t.h.move_x == 10 && near(getf(SH + 0x52c), 0.0) && t.h.controller() == -1);
    t.h.held_buttons(true, false);
    t.h.game_free = true;
    t.h.move_x = 0;
    t.aim(NODE);
    assert_eq!(t.h.controller(), 1);
    // (R keeps the stick even while ZR is held)
    t.h.game_free = false;
    t.h.move_x = 10;
    t.aim(NODE);
    assert!(t.h.move_x == 10 && t.h.controller() == -1);
    t.h.game_free = true;
    t.h.move_x = 0;
    // (the aim ends: 150 ms without the node and ZR up, the stick again; no camera here)
    t.h.held_buttons(false, false);
    state(CAM, 0);
    t.h.clock_ns += FRAME_NS;
    t.update();
    t.h.clock_ns += 200_000_000;
    assert_eq!(t.h.controller(), -1);
    // (ZR with nothing to aim: what waited is dropped, not pushed into the stick)
    t.h.held_buttons(true, false);
    t.h.move_x = 50;
    assert!(t.h.controller() == 1 && t.h.move_x == 50);
    t.h.clock_ns += 300_000_000;
    assert!(t.h.controller() == -1 && t.h.move_x == 0);
    t.h.move_x = 5;
    assert!(t.h.controller() == -1 && t.h.move_x == 5);
    t.h.held_buttons(false, false);
    t.h.move_x = 0;
    // (ZR held with the follow camera still the view: it keeps the mouse)
    t.h.held_buttons(true, false);
    state(CAM, 4);
    t.seed_at(0.0, 0.0);
    t.frame(10, 0);
    assert!(near(yaw(), -1.0) && t.h.controller() == 1);
    t.h.held_buttons(false, false);
    // (not a node: untouched)
    putf(NODE + 0x194, f32::NAN);
    t.h.move_x = 9;
    t.h.clock_ns += 400_000_000;
    t.aim(NODE);
    assert_eq!(t.h.move_x, 9);
}

#[test]
fn a_mods_turn_moves_the_aim_while_the_game_aims_with_the_mouse_on_or_off() {
    let mut t = T::new();
    page(NODE);
    page(SH);
    aim_node(NODE, SH);
    putf(NODE + 0x194, 10.0);
    putf(NODE + 0x18c, 10.0);
    putf(NODE + 0x190, 30.0);
    putf(SH + 0x52c, 30.0);
    t.h.clock_ns += 1_000_000_000;
    assert!(!t.look.mod_turn(&mut t.h, "m", 2.0, 1.0), "the game does not aim yet: dropped");
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 10.0) && near(getf(SH + 0x52c), 30.0), "nothing waited");
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "m", 2.0, 1.0));
    assert!(t.look.mod_turn(&mut t.h, "m", 1.0, 0.0), "two turns add up");
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 7.0) && near(getf(NODE + 0x18c), 7.0), "up: the pitch falls");
    assert!(near(getf(SH + 0x52c), 29.0) && near(getf(NODE + 0x190), 29.0), "right: the yaw falls");
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 7.0) && near(getf(SH + 0x52c), 29.0), "taken once");
    // (the game's limits, and at most MOD_TURN_MAX waiting)
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "m", 500.0, 0.0));
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 7.0 - super::super::nodes::MOD_TURN_MAX), "held to the most a turn waits with");
    assert!(t.look.mod_turn(&mut t.h, "m", 45.0, 0.0));
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), -60.0) && near(getf(NODE + 0x18c), -60.0), "the aim's limit");
    // (the mouse camera off, or the stick's: a mod's turn still moves the aim)
    t.h.native = false;
    putf(NODE + 0x194, 0.0);
    putf(NODE + 0x18c, 0.0);
    assert!(t.look.mod_turn(&mut t.h, "m", -3.0, -2.0));
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 3.0) && near(getf(SH + 0x52c), 31.0), "down and left, the mouse off");
    // (the game takes no turn from now on, after the turn was queued: dropped, not kept for later)
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "m", 5.0, 5.0));
    fake::write_u64(SH + 0x218, 1 << 30);
    t.aim(NODE);
    fake::write_u64(SH + 0x218, 0);
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 3.0) && near(getf(SH + 0x52c), 31.0), "dropped");
    // (the game takes no turn while the aim runs: not queued at all)
    fake::write_u64(SH + 0x218, 1 << 30);
    t.h.clock_ns += FRAME_NS;
    t.aim(NODE);
    assert!(!t.look.mod_turn(&mut t.h, "m", 5.0, 5.0), "the aim blocks input: refused");
    fake::write_u64(SH + 0x218, 0);
    t.h.clock_ns += FRAME_NS;
    t.aim(NODE);
    t.aim(NODE);
    assert!(near(getf(NODE + 0x194), 3.0) && near(getf(SH + 0x52c), 31.0), "and nothing waited");
    t.h.clock_ns += FRAME_NS;
    t.aim(NODE);
    // (the aim ended: dropped)
    t.h.clock_ns += super::super::nodes::MOD_TURN_LIVE_NS;
    assert!(!t.look.mod_turn(&mut t.h, "m", 1.0, 0.0));
    assert!(!t.look.mod_turn(&mut t.h, "m", f32::NAN, 0.0));
}

/// A turn waiting when an aim begins is made after the aim's first update put its pitch at the view's: on top of it, not
/// lost to it, and the aim's end (where the follow camera starts from) is the turned aim.
#[test]
fn a_mods_turn_at_the_aims_first_update_is_made_on_top_of_it() {
    const N: u64 = 0x9107_0040;
    const S: u64 = 0x9108_0000;
    let mut t = T::new();
    page(N);
    page(S);
    aim_node(N, S);
    t.h.clock_ns += 1_000_000_000;
    putf(N + 0x194, 4.0);
    putf(N + 0x18c, 4.0);
    putf(N + 0x190, 40.0);
    putf(S + 0x52c, 40.0);
    t.aim(N); // (an aim with no blend: it took back its last pitch)
    // (a new aim: the game began it at 4, the view at 10, the blend's 6; a turn of 2 up and 1 right made before it)
    putf(N + 0x194, 4.0);
    putf(N + 0x18c, 4.0);
    putf(N + 0x198, 6.0);
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "m", 2.0, 1.0));
    t.aim(N);
    assert!(near(getf(N + 0x194), 8.0) && near(getf(N + 0x18c), 8.0), "the view's 10, then 2 up: {}", getf(N + 0x194));
    assert!(near(getf(N + 0x198), 0.0), "begun at the view's pitch");
    assert!(near(getf(S + 0x52c), 39.0), "and 1 right");
    let end = t.look.nodes.aim_end.expect("the aim's end");
    assert!(near(end.pitch, 8.0) && near(end.yaw, 39.0), "the aim's end is the turned aim");
}

/// While the aim is locked on (Z-targeting), the aiming node's update does not run, only the locked-on aim's: a turn is
/// not taken once the aim's last update is older than [`MOD_TURN_LIVE_NS`], and one made just before the lock-on does
/// not wait for the aim after it.
#[test]
fn a_mods_turn_is_not_taken_while_the_aim_is_locked_on() {
    const N: u64 = 0x9109_0040;
    const S: u64 = 0x910a_0000;
    const L: u64 = 0x910b_0040;
    let mut t = T::new();
    page(N);
    page(S);
    page(L);
    aim_node(N, S);
    putf(N + 0x194, 10.0);
    putf(N + 0x18c, 10.0);
    putf(N + 0x190, 30.0);
    putf(S + 0x52c, 30.0);
    putf(L + 0x1d0, 5.0);
    putf(L + 0x1d4, 20.0);
    let locked = |t: &mut T| {
        // (locked on: the locked-on aim's node updates, the aiming node's does not, for a fifth of a second)
        for _ in 0..12 {
            t.h.clock_ns += FRAME_NS;
            t.lock_aim(L);
        }
    };
    t.h.clock_ns += 1_000_000_000;
    t.aim(N);
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "m", 3.0, 2.0), "the aim updated a frame ago: queued");
    locked(&mut t);
    // (the lock-on let go: the aim again, the turn made before it not made now)
    t.h.clock_ns += FRAME_NS;
    t.aim(N);
    assert!(near(getf(N + 0x194), 10.0) && near(getf(S + 0x52c), 30.0), "nothing waited across the lock-on");
    locked(&mut t);
    assert!(!t.look.mod_turn(&mut t.h, "m", 1.0, 0.0), "locked on: not taken");
    t.h.clock_ns += FRAME_NS;
    t.aim(N);
    assert!(near(getf(N + 0x194), 10.0), "and nothing made after it");
}

#[test]
fn the_aim_begins_at_the_views_pitch_and_the_follow_camera_keeps_its_view() {
    const N2: u64 = 0x9103_0040;
    const S2: u64 = 0x9104_0000;
    let mut t = T::new();
    page(N2);
    page(S2);
    aim_node(N2, S2);
    t.h.clock_ns += 1_000_000_000;
    putf(N2 + 0x194, 4.0);
    putf(N2 + 0x18c, 4.0);
    putf(N2 + 0x198, 6.0);
    putf(N2 + 0x190, 40.0);
    putf(S2 + 0x52c, 40.0);
    t.aim(N2); // (the view was at 10: the game began the aim at 4)
    assert!(near(getf(N2 + 0x194), 10.0) && near(getf(N2 + 0x18c), 10.0) && near(getf(N2 + 0x198), 0.0));
    putf(N2 + 0x194, 12.0);
    putf(N2 + 0x18c, 12.0);
    t.h.clock_ns += FRAME_NS;
    t.aim(N2);
    assert!(near(getf(N2 + 0x194), 12.0), "once an aim");
    putf(N2 + 0x194, 65.0);
    putf(N2 + 0x18c, 65.0);
    putf(N2 + 0x198, 10.0);
    t.aim(N2); // (a new aim, past the limit)
    assert!(near(getf(N2 + 0x194), 70.0) && near(getf(N2 + 0x198), 5.0));
    putf(N2 + 0x194, 20.0);
    putf(N2 + 0x18c, 20.0);
    putf(N2 + 0x198, 0.0);
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    t.aim(N2);
    assert!(near(getf(S2 + 0x52c), 39.0));
    // (the aim ends: with Disable camera centering the follow camera starts from the aim's view)
    t.h.centering_disabled = true;
    t.h.clock_ns += 100_000_000;
    state(CAM, 4);
    putf(CAM + 0x18c, 0.0);
    putf(CAM + 0x1a4, 0.0);
    t.h.move_x = 0;
    t.update();
    assert!(near(yaw(), 39.0) && near(pitch(), 20.0), "(no view to measure: the aim's pitch as it is)");
    // (the follow camera's pitch is not the view's: what they differed by as the aim began is given back when it ends,
    // so an aim begun and ended with no motion leaves the view where it was)
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 4);
    t.seed_at(25.0, 40.0);
    putf(N2 + 0x194, 4.0);
    putf(N2 + 0x18c, 4.0);
    putf(N2 + 0x198, 6.0);
    putf(S2 + 0x52c, 40.0);
    t.h.clock_ns += FRAME_NS;
    t.aim(N2); // (the view's pitch 10, 4 and the blend's 6; the follow camera at 25)
    assert!(near(getf(N2 + 0x194), 10.0));
    t.h.clock_ns += 100_000_000;
    putf(CAM + 0x18c, 0.0); // (the game put it back behind Link)
    t.update();
    assert!(near(pitch(), 25.0) && near(yaw(), 40.0));
    // (with no blend, the aim took back its last pitch, the view's pitch is its direction's, as f_80738800 gives it:
    // shared +0x450 less +0x45c, here (0, 1, 1), 45 degrees)
    {
        const N4: u64 = 0x9105_0040;
        const S4: u64 = 0x9106_0000;
        page(N4);
        page(S4);
        aim_node(N4, S4);
        putf(S4 + 0x450, 0.0);
        putf(S4 + 0x454, 1.0);
        putf(S4 + 0x458, 1.0);
        t.h.clock_ns += 1_000_000_000;
        state(CAM, 4);
        t.seed_at(50.0, 40.0);
        putf(N4 + 0x194, 20.0);
        putf(N4 + 0x18c, 20.0);
        putf(N4 + 0x198, 0.0);
        putf(N4 + 0x190, 40.0);
        putf(S4 + 0x52c, 40.0);
        t.h.clock_ns += FRAME_NS;
        t.aim(N4);
        assert!(near(getf(N4 + 0x194), 20.0), "the aim's own pitch is left alone");
        t.h.clock_ns += 100_000_000;
        putf(CAM + 0x18c, 0.0);
        t.update();
        assert!(near(pitch(), 25.0), "20 and the 5 the follow camera (50) was above the view (45)");
        // (and cut to the follow camera's limits, -85 and 89)
        t.h.clock_ns += 1_000_000_000;
        t.seed_at(88.0, 40.0);
        putf(S4 + 0x458, 2.0); // (a new view: (0, 1, 2) is 26.57 degrees)
        let n5 = N4 + 0x400;
        aim_node(n5, S4);
        putf(n5 + 0x194, 60.0);
        putf(n5 + 0x18c, 60.0);
        putf(n5 + 0x198, 0.0);
        t.h.clock_ns += FRAME_NS;
        t.aim(n5); // (a new node: a new aim; 88 - 26.57 above the view)
        t.h.clock_ns += 100_000_000;
        putf(CAM + 0x18c, 0.0);
        t.update();
        assert!(near(pitch(), 89.0));
    }
    // (the aim's end is kept from the very next frame, not after the aim's 50 ms yield: three frames of the game's
    // recentring first were a flick up and back, seen in play. The motion of that frame still waits for the aim)
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 4);
    t.seed_at(10.0, 40.0);
    putf(N2 + 0x194, 30.0);
    putf(N2 + 0x18c, 30.0);
    putf(N2 + 0x198, 0.0);
    putf(S2 + 0x52c, 50.0);
    t.h.clock_ns += FRAME_NS;
    t.aim(N2); // (the aim's last frame, at 30)
    t.h.move_x = 7;
    t.h.clock_ns += FRAME_NS;
    putf(CAM + 0x18c, -20.0);
    putf(CAM + 0x1a4, 0.0);
    t.update(); // (the next frame)
    assert!(near(pitch(), 30.0) && near(yaw(), 50.0) && t.h.move_x == 7);
    t.h.move_x = 0;
    t.h.clock_ns += FRAME_NS;
    putf(CAM + 0x18c, -20.0);
    t.update();
    assert!(near(pitch(), 30.0), "and held there, not recentred");
    // (the drawn pitch is +0x18c plus (1 - blend) * +0x190: as the aim ends the game puts +0x18c at rest (-20) and
    // +0x190 at the last view less it (30 - -20 = 50); with +0x18c the aim's, +0x190 becomes 0, so the drawn view starts
    // and stays at 30 instead of 80 easing back)
    t.h.clock_ns += 1_000_000_000;
    t.seed_at(10.0, 40.0);
    t.h.clock_ns += FRAME_NS;
    t.aim(N2);
    t.h.clock_ns += FRAME_NS;
    putf(CAM + 0x18c, -20.0);
    putf(CAM + 0x190, 50.0);
    t.update();
    assert!(near(pitch(), 30.0) && near(getf(CAM + 0x190), 0.0));
    assert!(near(pitch() + getf(CAM + 0x190), 30.0), "where the drawn view starts: the game's own start");
    t.h.clock_ns += FRAME_NS;
    t.update();
    assert!(near(getf(CAM + 0x190), 0.0), "once: the frames after leave it to the game");
    putf(CAM + 0x190, 0.0);
    // (without Disable camera centering the follow camera still waits out the yield and leaves the game's angles)
    t.h.centering_disabled = false;
    t.h.clock_ns += 1_000_000_000;
    t.seed_at(10.0, 40.0);
    t.h.clock_ns += FRAME_NS;
    t.aim(N2);
    t.h.clock_ns += FRAME_NS;
    putf(CAM + 0x18c, -20.0);
    putf(CAM + 0x1a4, 0.0);
    t.update();
    assert!(near(pitch(), -20.0) && near(yaw(), 0.0));
}

#[test]
fn the_turned_cameras_and_the_locked_on_aim_turn_by_the_mouse() {
    const LN: u64 = 0x9107_0000;
    const LS: u64 = 0x9108_0000;
    let mut t = T::new();
    page(LN);
    page(LS);
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 0);
    t.update();
    assert_eq!(t.h.controller(), -1);
    t.moves(10, 4);
    assert!(near(t.turn(0), -1.0) && t.h.move_x == 0, "the first call takes the frame's motion");
    assert!(near(t.turn(1), 0.4), "the other axis kept for the second");
    assert!(near(t.turn(1), 0.0) && t.h.controller() == 1);
    t.h.move_y = 5;
    assert!(near(t.turn(0), 0.0));
    t.h.clock_ns += 200_000_000;
    assert!(near(t.turn(1), 0.0), "kept too long: dropped");
    t.h.game_free = false;
    t.moves(10, 4);
    assert!(t.turn(0) == 0.0 && t.h.controller() == -1 && t.h.move_x == 10 && t.h.move_y == 4);
    putf(LN + 0x1d0, 1.0);
    putf(LN + 0x1d4, 2.0);
    t.lock_aim(LN);
    assert!(t.h.move_x == 10 && t.h.move_y == 4 && near(getf(LN + 0x1d4), 2.0));
    t.h.game_free = true;
    putf(LN + 0x1d0, 1.0);
    putf(LN + 0x1d4, 2.0);
    t.moves(10, 10);
    t.lock_aim(LN);
    assert!(near(getf(LN + 0x1d0), 2.0) && near(getf(LN + 0x1d4), 1.0) && t.h.move_x == 0);
    // (the view's own angles turn with the offsets; the game's limits cut both)
    putf(LN + 0x1d8, -20.0);
    putf(LN + 0x1dc, 20.0);
    putf(LN + 0x1e0, -30.0);
    putf(LN + 0x1e4, 30.0);
    putf(LN + 0x1a4, -60.0);
    putf(LN + 0x1a8, 10.0);
    putf(LN + 0x1ac, 5.0);
    putf(LN + 0x1d0, 0.0);
    putf(LN + 0x1d4, 0.0);
    putf(LN + 0x1c0, 3.0);
    putf(LN + 0x1c4, 100.0);
    t.moves(-50, 20);
    t.lock_aim(LN);
    assert!(near(getf(LN + 0x1d0), 2.0) && near(getf(LN + 0x1d4), 5.0));
    assert!(near(getf(LN + 0x1c0), 5.0) && near(getf(LN + 0x1c4), 105.0));
    t.moves(-1000, 1000);
    t.lock_aim(LN); // (the target's 5 plus the offset at most 10; the yaw's at most 30)
    assert!(near(getf(LN + 0x1d0), 5.0) && near(getf(LN + 0x1d4), 30.0));
    assert!(near(getf(LN + 0x1c0), 8.0) && near(getf(LN + 0x1c4), 130.0));
    t.h.move_y = -1000;
    t.lock_aim(LN);
    assert!(near(getf(LN + 0x1d0), -20.0) && near(getf(LN + 0x1c0), -17.0));
    // (the game masks the stick: dropped)
    fake::write_u64(LN + 0x20, LS);
    fake::write(LS + 0x7db, &[0x10]);
    fake::write(LS + 0x7d5, &[0x40]);
    t.h.move_x = 100;
    t.lock_aim(LN);
    assert!(t.h.move_x == 0 && near(getf(LN + 0x1d4), 30.0) && near(getf(LN + 0x1c4), 130.0));
    fake::write(LS + 0x7db, &[0]);
    t.h.move_x = 100;
    t.lock_aim(LN);
    assert!(near(getf(LN + 0x1d4), 20.0) && near(getf(LN + 0x1c4), 120.0));
    t.h.clock_ns += 200_000_000;
    assert_eq!(t.h.controller(), -1);
}

#[test]
fn a_mouse_at_rest_writes_nothing() {
    const N3: u64 = 0x9109_0040;
    const S3: u64 = 0x910a_0000;
    const L3: u64 = 0x910b_0000;
    let mut t = T::new();
    page(N3);
    page(S3);
    aim_node(N3, S3);
    page(L3);
    putf(N3 + 0x194, 12.5);
    putf(N3 + 0x18c, 13.25);
    putf(N3 + 0x190, -0.0);
    putf(S3 + 0x52c, 179.99);
    putf(L3 + 0x1d0, 1.5);
    putf(L3 + 0x1d4, -0.0);
    putf(L3 + 0x1c0, 3.0);
    putf(L3 + 0x1c4, 100.0);
    putf(L3 + 0x1d8, -20.0);
    putf(L3 + 0x1dc, 20.0);
    putf(L3 + 0x1e0, -30.0);
    putf(L3 + 0x1e4, 30.0);
    let pages = [N3, S3, L3, CAM];
    let before = snapshot(&pages);
    t.h.clock_ns += 1_000_000_000;
    for _ in 0..3 {
        t.h.clock_ns += FRAME_NS;
        t.aim(N3); // (+0x198 is 0: no blend to take over, the one write the aim makes by itself)
        assert!(t.turn(0).to_bits() == 0 && t.turn(1).to_bits() == 0, "exactly +0: the lifted code adds nothing");
        t.lock_aim(L3);
        assert_eq!(snapshot(&pages), before);
    }
    // (a mouse the game has not captured is at rest too, whatever it reports)
    t.h.captured = false;
    t.moves(40, -30);
    t.h.clock_ns += FRAME_NS;
    t.aim(N3);
    assert!(t.turn(0).to_bits() == 0 && t.turn(1).to_bits() == 0);
    t.lock_aim(L3);
    assert_eq!(snapshot(&pages), before);
    t.h.captured = true;
    // (Mouse camera not Native: nothing at all, with motion)
    t.h.native = false;
    t.moves(40, -30);
    t.h.clock_ns += FRAME_NS;
    t.aim(N3);
    assert!(t.turn(0).to_bits() == 0 && t.turn(1).to_bits() == 0);
    t.lock_aim(L3);
    t.update();
    assert!(snapshot(&pages) == before && t.h.move_x == 40 && t.h.move_y == -30);
}

#[test]
fn another_node_that_is_the_view_takes_the_motion_from_the_follow_camera() {
    const L4: u64 = 0x910c_0000;
    let mut t = T::new();
    page(L4);
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 4);
    t.seed_at(10.0, 30.0);
    t.frame(0, 0); // (the stick let go: that update starts from the camera's angles again, the seed's, #3365)
    for i in 0..3u8 {
        // (the follow camera first in the frame, then the view's turn functions)
        t.h.clock_ns += FRAME_NS;
        t.moves(10, 4);
        let (p, y) = (11.0 + f32::from(i), 31.0 + f32::from(i));
        putf(CAM + 0x18c, p); // (the game's own angles: not put back, not turned)
        putf(CAM + 0x1a4, y);
        t.update();
        if i == 0 {
            // (the first frame is still the follow camera's: no other node had run yet)
            assert!(near(yaw(), 29.0) && t.turn(0) == 0.0 && t.turn(1) == 0.0);
        } else {
            assert!(t.h.move_x == 10 && t.h.move_y == 4 && near(pitch(), p) && near(yaw(), y));
            assert!(near(t.turn(0), -1.0) && near(t.turn(1), 0.4));
        }
        assert_eq!(t.h.controller(), 1);
    }
    // (the locked-on aim counts the same)
    t.h.clock_ns += 1_000_000_000;
    t.moves(0, 0);
    state(CAM, 4);
    t.seed_at(10.0, 30.0);
    t.h.clock_ns += FRAME_NS;
    t.lock_aim(L4);
    t.h.clock_ns += 1000;
    t.h.move_x = 10;
    putf(CAM + 0x1a4, 50.0);
    t.update();
    assert!(t.h.move_x == 10 && near(yaw(), 50.0));
    t.h.move_x = 0;
    // (the view is the follow camera's again: it starts from the game's angles, 50 ms after the other node's last turn)
    t.h.clock_ns += 60_000_000;
    putf(CAM + 0x18c, 5.0);
    putf(CAM + 0x1a4, 60.0);
    t.h.move_x = 10;
    t.update();
    assert!(near(yaw(), 59.0) && near(pitch(), 5.0) && t.h.move_x == 0);
    t.h.clock_ns += 200_000_000;
    assert_eq!(t.h.controller(), -1);
}

#[test]
fn z_targeting_turns_by_the_mouse_in_the_players_mode_only() {
    const ZN: u64 = 0x910d_0000;
    const ZS: u64 = 0x910e_0000;
    let mut t = T::new();
    page(ZN);
    page(ZS);
    fake::write_u64(ZN + 0x20, ZS);
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 0);
    t.update();
    putf(ZN + 0xec, 5.0);
    putf(ZN + 0xd8, -3.0);
    fake::write_u32(ZN + 0x164, 2);
    t.look.lock_on_seen(&mut t.h, ZN);
    // (as it begins, 2, and while the game turns it, 0: the right stick's, which is what enters the player's mode)
    for mode in [0, 2] {
        t.moves(10, 4);
        t.h.clock_ns += FRAME_NS;
        assert!(t.lock_on(ZN, mode, 0) == 0.0 && t.lock_on(ZN, mode, 1) == 0.0);
        assert!(t.h.move_x == 10 && t.h.move_y == 4 && near(getf(ZN + 0xec), 5.0) && near(getf(ZN + 0xd8), -3.0));
        assert_eq!(t.h.controller(), -1);
    }
    // (the player's, 1: right, the yaw's offset falls; down, the pitch rises; the degrees go back to the game's turn)
    fake::write_u32(ZN + 0x164, 1);
    t.look.lock_on_seen(&mut t.h, ZN);
    t.moves(10, 4);
    t.h.clock_ns += FRAME_NS;
    assert!(near(t.lock_on(ZN, 1, 0), -1.0) && t.h.move_x == 0 && near(getf(ZN + 0xec), 4.0));
    assert!(near(t.lock_on(ZN, 1, 1), 0.4) && near(getf(ZN + 0xd8), -2.6));
    assert_eq!(t.h.controller(), 1, "not the stick's: the stick stays at rest and the game stays in the mode");
    // (at rest: nothing written, exactly 0)
    t.h.clock_ns += FRAME_NS;
    assert!(t.lock_on(ZN, 1, 0).to_bits() == 0 && t.lock_on(ZN, 1, 1).to_bits() == 0);
    assert!(near(getf(ZN + 0xec), 4.0) && near(getf(ZN + 0xd8), -2.6));
    putf(ZN + 0xec, -179.5);
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    assert!(near(t.lock_on(ZN, 1, 0), -1.0) && near(getf(ZN + 0xec), 179.5), "wrapped");
    t.h.invert_y = true;
    putf(ZN + 0xd8, 0.0);
    t.h.move_y = 10;
    t.h.clock_ns += FRAME_NS;
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && near(t.lock_on(ZN, 1, 1), -1.0) && near(getf(ZN + 0xd8), -1.0));
    t.h.invert_y = false;
    // (the game masks the stick: dropped)
    fake::write(ZS + 0x7db, &[0x10]);
    fake::write(ZS + 0x7d5, &[0x08]);
    putf(ZN + 0xec, 0.0);
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && t.h.move_x == 0 && near(getf(ZN + 0xec), 0.0));
    fake::write(ZS + 0x7db, &[0]);
    // (the item wheel: the mouse points, as the stick)
    t.h.held_buttons(false, true);
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && t.h.move_x == 10 && near(getf(ZN + 0xec), 0.0));
    assert_eq!(t.h.controller(), -1);
    t.h.held_buttons(false, false);
    t.h.game_free = false;
    t.h.move_x = 10;
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && t.h.move_x == 10 && t.h.controller() == -1);
    t.h.game_free = true;
    // (Mouse camera not Native, or not a node: nothing)
    t.h.native = false;
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && t.h.move_x == 10);
    t.h.native = true;
    putf(ZN + 0xec, f32::NAN);
    assert!(t.lock_on(ZN, 1, 0) == 0.0 && t.h.move_x == 10);
    t.h.move_x = 0;
    t.h.clock_ns += 200_000_000;
    assert_eq!(t.h.controller(), -1);
}

#[test]
fn the_aim_sensitivity_scales_the_aims_alone() {
    const N7: u64 = 0x910f_0040;
    const S7: u64 = 0x910f_0800;
    let mut t = T::new();
    page(N7);
    aim_node(N7, S7);
    putf(N7 + 0x194, 0.0);
    putf(N7 + 0x18c, 0.0);
    putf(N7 + 0x190, 0.0);
    putf(S7 + 0x52c, 0.0);
    t.h.clock_ns += 1_000_000_000;
    t.aim(N7); // (a new aim: its start, no motion)
    t.h.aim_percent = 200;
    t.moves(10, 4);
    t.h.clock_ns += FRAME_NS;
    t.aim(N7);
    assert!(near(getf(S7 + 0x52c), -2.0) && near(getf(N7 + 0x194), 0.8));
    t.h.aim_percent = 25;
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    t.aim(N7);
    assert!(near(getf(S7 + 0x52c), -2.25));
    for bad in [0, 24, 401] {
        // (outside 25 to 400: the camera's)
        t.h.aim_percent = bad;
        putf(S7 + 0x52c, 0.0);
        t.h.move_x = 10;
        t.h.clock_ns += FRAME_NS;
        t.aim(N7);
        assert!(near(getf(S7 + 0x52c), -1.0), "{bad}");
    }
    // (the follow camera keeps the Mouse sensitivity alone)
    t.h.aim_percent = 400;
    t.h.clock_ns += 1_000_000_000;
    state(CAM, 4);
    t.seed_at(0.0, 0.0);
    t.frame(10, 0);
    assert!(near(yaw(), -1.0));
}

#[test]
fn an_input_recording_leaves_the_other_nodes_to_the_stick() {
    const N6: u64 = 0x9110_0040;
    const S6: u64 = 0x9111_0000;
    let mut t = T::new();
    page(N6);
    page(S6);
    aim_node(N6, S6);
    putf(N6 + 0x194, 10.0);
    putf(N6 + 0x18c, 10.0);
    putf(N6 + 0x190, 30.0);
    putf(N6 + 0x198, 6.0);
    putf(S6 + 0x52c, 30.0);
    putf(N6 + 0xec, 5.0);
    putf(N6 + 0x1d0, 1.0);
    putf(N6 + 0x1d4, 2.0);
    t.h.clock_ns += 1_000_000_000;
    t.h.movie = 0; // (one is recorded)
    let pages = [N6, S6];
    let before = snapshot(&pages);
    t.h.held_buttons(true, false); // (ZR goes down)
    t.moves(10, 4);
    t.h.clock_ns += FRAME_NS;
    t.aim(N6); // (nothing taken, nothing written: not even the aim's start at the view's pitch)
    assert!(t.h.move_x == 10 && t.h.move_y == 4 && snapshot(&pages) == before);
    assert!(t.turn(0) == 0.0 && t.turn(1) == 0.0 && t.h.move_x == 10 && t.h.move_y == 4);
    t.lock_aim(N6);
    assert!(t.lock_on(N6, 1, 0) == 0.0 && t.h.move_x == 10 && snapshot(&pages) == before);
    assert!(t.h.controller() == -1 && t.h.move_x == 10, "the stick's at once: no wait for an aiming camera");
    t.moves(0, 0);
    // (the follow camera, still in state 4 while ZR aims: the game's, the motion the stick's, as before)
    state(CAM, 4);
    putf(CAM + 0x1a4, 0.0);
    t.h.move_x = 10;
    t.h.clock_ns += FRAME_NS;
    t.update();
    assert!(t.h.move_x == 10 && near(yaw(), 0.0) && t.h.controller() == -1);
    t.h.move_x = 0;
    t.h.held_buttons(false, false); // (ZR up: the follow camera's again)
    t.frame(10, 0);
    assert!(near(yaw(), -1.0) && t.h.controller() == 1);
}

/// The aim's node, its pitch limits -60 and 70, at pitch 10 and yaw 30, with its follow-up state mapped: the set-up the
/// mods' turn tests share.
fn turn_aim_set() -> (T, u64, u64) {
    const N: u64 = 0x9111_0040;
    const S: u64 = 0x9112_0000;
    let mut t = T::new();
    page(N);
    page(S);
    aim_node(N, S);
    putf(N + 0x194, 10.0);
    putf(N + 0x18c, 10.0);
    putf(N + 0x190, 30.0);
    putf(S + 0x52c, 30.0);
    t.h.clock_ns += 1_000_000_000;
    t.aim(N);
    (t, N, S)
}

/// A lock-on of one frame ends the aim for a mod's turn at once, though the aim's last update is a frame old: the turn
/// waiting is dropped, none is taken during it, and none waits for the aim after it. With the mouse look off too.
#[test]
fn a_lock_on_of_one_frame_drops_the_turn_waiting_and_refuses_more() {
    const L: u64 = 0x9113_0040;
    let (mut t, n, s) = turn_aim_set();
    page(L);
    putf(L + 0x1d0, 5.0);
    putf(L + 0x1d4, 20.0);
    for native in [true, false] {
        t.h.native = native;
        t.h.clock_ns += FRAME_NS;
        assert!(t.look.mod_turn(&mut t.h, "m", 3.0, 2.0), "the aim updated a frame ago: queued");
        t.h.clock_ns += FRAME_NS;
        t.lock_aim(L); // (one locked-on frame)
        assert!(!t.look.mod_turn(&mut t.h, "m", 1.0, 0.0), "locked on: refused, the aim's last update is a frame old");
        t.h.clock_ns += FRAME_NS;
        t.aim(n);
        assert!(near(getf(n + 0x194), 10.0) && near(getf(s + 0x52c), 30.0), "nothing waited across the lock-on");
    }
}

/// The turns waiting are cut once, as a sum: the same calls in another order leave the same aim.
#[test]
fn a_mods_turns_are_cut_once_as_a_sum_whatever_their_order() {
    for calls in [[45.0, 45.0, -45.0], [-45.0, 45.0, 45.0], [45.0, -45.0, 45.0]] {
        let (mut t, n, _) = turn_aim_set();
        t.h.clock_ns += FRAME_NS;
        for up in calls {
            assert!(t.look.mod_turn(&mut t.h, "m", up, 0.0));
        }
        t.aim(n);
        assert!(near(getf(n + 0x194), 10.0 - 45.0), "{calls:?}: the sum's 45 up: {}", getf(n + 0x194));
    }
    // (two mods: their turns add, and the sum is cut once)
    let (mut t, n, _) = turn_aim_set();
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "a", 40.0, 0.0) && t.look.mod_turn(&mut t.h, "b", 40.0, 0.0));
    assert!(t.look.mod_turn(&mut t.h, "a", -20.0, 0.0));
    t.aim(n);
    assert!(near(getf(n + 0x194), 10.0 - 45.0), "40 + 40 - 20 = 60, cut to 45: {}", getf(n + 0x194));
}

/// The mouse's turn and a mod's opposite one cancel near the limit: the sum is cut once, not each in turn.
#[test]
fn the_mouses_turn_and_a_mods_opposite_one_cancel_near_the_pitch_limit() {
    let (mut t, n, _) = turn_aim_set();
    putf(n + 0x194, 68.0);
    putf(n + 0x18c, 68.0);
    t.h.clock_ns += FRAME_NS;
    t.moves(0, 30); // (the mouse turns the aim down by 3 degrees, past the limit of 70 on its own)
    assert!(t.look.mod_turn(&mut t.h, "m", 3.0, 0.0), "and the mod up by 3");
    t.aim(n);
    assert!(near(getf(n + 0x194), 68.0) && near(getf(n + 0x18c), 68.0), "left where it was: {}", getf(n + 0x194));
}

/// The follow camera's start is the turned aim, though the clock moves between the aim's reads of it.
#[test]
fn the_aims_end_is_the_turned_aim_as_the_clock_moves_between_reads() {
    let (mut t, n, s) = turn_aim_set();
    t.h.clock_ns += FRAME_NS;
    t.h.tick_ns = 1_000;
    assert!(t.look.mod_turn(&mut t.h, "m", 2.0, 1.0));
    t.aim(n);
    assert!(near(getf(n + 0x194), 8.0) && near(getf(s + 0x52c), 29.0));
    let end = t.look.nodes.aim_end.expect("the aim's end");
    assert!(near(end.pitch, 8.0) && near(end.yaw, 29.0), "the aim's end is the turned aim: {end:?}");
}

/// A mod that stops takes its turn waiting with it; the others' stay.
#[test]
fn a_stopped_mods_turn_is_dropped_and_the_others_stay() {
    let (mut t, n, s) = turn_aim_set();
    t.h.clock_ns += FRAME_NS;
    assert!(t.look.mod_turn(&mut t.h, "gone", 20.0, 20.0) && t.look.mod_turn(&mut t.h, "stays", 2.0, 1.0));
    t.look.drop_mod_turns("gone");
    t.aim(n);
    assert!(near(getf(n + 0x194), 8.0) && near(getf(s + 0x52c), 29.0), "only the other's turn: {}", getf(n + 0x194));
}
