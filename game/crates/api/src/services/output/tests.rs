use super::*;

/// One line of what the capabilities hold, as the old renderer's output engine printed it (the golden lines below were
/// taken from that C++ before it was removed): each size and its picture (`n` the screen's own), the player's own size
/// (`c`), the Aspect ratio's value past its own (`*` the monitor's shape, `?` Monitor's shape where it is not known:
/// the old engine listed every shape, the monitor's among them) and the default size. An empty Custom (no
/// size of the player's own) is not printed: the old engine had none. A 16:9 size's picture is its own now (the old
/// engine widened it where the Aspect ratio followed the monitor; the Aspect ratio moves the Output resolution instead),
/// and a new install's size is the default at the monitor's shape there.
fn line(o: &Output) -> String {
    let mut c = LsCapabilities::default();
    o.capabilities(&mut c);
    let mut s = String::from("sizes:");
    for z in c.sizes() {
        if z.custom == 1 && z.w == 0 {
            continue;
        }
        if z.custom == 1 {
            s += &format!(" {}x{}c", z.w, z.h);
        } else {
            let n = if z.native == 1 { "n" } else { "" };
            s += &format!(" {}x{}>{}x{}{n}", z.w, z.h, z.picture_w, z.picture_h);
        }
    }
    s += "; aspects:";
    for (name, monitor) in c.aspects() {
        let name = if name.is_empty() { "?".to_owned() } else { name };
        s += &format!(" {name}{}", if monitor { "*" } else { "" });
    }
    s + &format!("; boot: {}x{}", c.boot_output_w, c.boot_output_h)
}

fn run(modes: &str, window: Size, main: Size, handheld: bool, ultrawide: bool, size: Size) -> Output {
    let known = |s: Size| (s.0 > 0).then_some(s);
    let start = Start { handheld, ultrawide, size, ..Start::default() };
    Output::new(start, Screens { modes: parse_list(modes), window: known(window), main: known(main) })
}

#[test]
fn the_sizes_pictures_and_shapes_are_the_renderers_before() {
    let cases: [(&str, Size, Size, bool, bool, Size, &str); 11] = [
        (
            "",
            (1920, 1080),
            (1920, 1080),
            false,
            true,
            (2560, 1440),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080n 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 16:9*; boot: 1920x1080",
        ),
        (
            "",
            (3440, 1440),
            (3440, 1440),
            false,
            true,
            (3440, 1440),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440n 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 21:9*; boot: 3440x1440",
        ),
        (
            "1920x1080,2560x1440,5120x1440,3840x1080",
            (5120, 1440),
            (5120, 1440),
            false,
            true,
            (0, 0),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440n 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 32:9*; boot: 5120x1440",
        ),
        (
            "",
            (0, 0),
            (0, 0),
            false,
            true,
            (1360, 768),
            "sizes: 2560x1080>2560x1080 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 5120x1440>5120x1440 5120x2160>5120x2160 1360x768c; aspects: ?*; boot: 2560x1440",
        ),
        (
            "",
            (1280, 800),
            (1280, 800),
            false,
            true,
            (1280, 800),
            "sizes: 1280x720>1280x720 1280x800>1280x800n 1920x1080>1920x1080 1920x1200>1920x1200 2560x1080>2560x1080 2560x1440>2560x1440 2560x1600>2560x1600 2880x1800>2880x1800 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 3840x2400>3840x2400 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 16:10*; boot: 1280x800",
        ),
        (
            "",
            (2560, 1440),
            (5120, 1440),
            false,
            false,
            (1920, 1080),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440n 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 16:9*; boot: 2560x1440",
        ),
        (
            "1280x720,1920x1080,2560x1440,3840x2160,7680x4320",
            (3840, 2160),
            (3840, 2160),
            false,
            true,
            (3000, 1200),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160n 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880 3000x1200c; aspects: 16:9*; boot: 2560x1440",
        ),
        (
            "",
            (5120, 1440),
            (5120, 1440),
            true,
            true,
            (3840, 2160),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: 32:9*; boot: 2560x1440",
        ),
        (
            "1920x1200,2560x1600,3840x2400",
            (2560, 1600),
            (2560, 1600),
            false,
            true,
            (3840, 2160),
            "sizes: 1280x800>1280x800 1920x1200>1920x1200 2560x1080>2560x1080 2560x1600>2560x1600n 2880x1800>2880x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2400>3840x2400 5120x1440>5120x1440 5120x2160>5120x2160 3840x2160c; aspects: 16:10*; boot: 2304x1440",
        ),
        (
            "",
            (3440, 1440),
            (3440, 1440),
            false,
            true,
            (1920, 1200),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440n 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880 1920x1200c; aspects: 21:9*; boot: 3440x1440",
        ),
        (
            "",
            (1080, 1920),
            (1080, 1920),
            false,
            true,
            (0, 0),
            "sizes: 1280x720>1280x720 1920x1080>1920x1080 2560x1080>2560x1080 2560x1440>2560x1440 3200x1800>3200x1800 3440x1440>3440x1440 3840x1080>3840x1080 3840x1600>3840x1600 3840x2160>3840x2160 5120x1440>5120x1440 5120x2160>5120x2160 5120x2880>5120x2880; aspects: ?*; boot: 2560x1440",
        ),
    ];
    for (modes, window, main, handheld, ultrawide, size, want) in cases {
        let got = line(&run(modes, window, main, handheld, ultrawide, size));
        assert_eq!(got, want, "modes {modes:?}, window {window:?}, size {size:?}");
    }
}

#[test]
fn shapes_are_named_as_screens_are_sold() {
    for (size, name) in [
        ((1360, 768), "16:9"),
        ((3440, 1440), "21:9"),
        ((2560, 1080), "21:9"),
        ((1920, 1200), "16:10"),
        ((1280, 1024), "5:4"),
        ((7680, 1440), "48:9"),
        ((1600, 1024), "25:16"),
        ((1856, 1000), "1.86:1"),
    ] {
        assert_eq!(shape(size), name, "{size:?}");
    }
    assert_eq!(parse_list("1920x1080, 2560X1080;junk 800x600"), [(1920, 1080), (2560, 1080), (800, 600)]);
}

#[test]
fn the_default_is_the_games_or_a_smaller_screens_own() {
    for (screen, want) in [
        ((1280, 800), (1280, 800)),
        ((1366, 768), (1360, 768)),
        ((2560, 1080), (2560, 1080)),
        ((3840, 2160), (2560, 1440)),
        ((3440, 1440), (2560, 1440)),
        ((800, 1280), (2560, 1440)),
    ] {
        assert_eq!(default_size(Some(screen)), want, "{screen:?}");
    }
    assert_eq!(default_size(None), (2560, 1440));
}

#[test]
fn another_monitors_shapes_are_offered_and_the_sizes_stay() {
    let mut o = run("", (1920, 1080), (1920, 1080), false, true, (0, 0));
    let (mut before, mut after) = (LsCapabilities::default(), LsCapabilities::default());
    o.capabilities(&mut before);
    o.follow(Screens { modes: Vec::new(), window: Some((3440, 1440)), main: Some((1920, 1080)) });
    o.capabilities(&mut after);
    assert_eq!(before.sizes().len(), after.sizes().len());
    assert_eq!(before.aspects(), [("16:9".to_owned(), true)]);
    // (the Aspect ratio's monitor's shape is the one the host widened to at the start, not the window's now)
    assert_eq!(after.aspects(), [("16:9".to_owned(), true)], "started on the 16:9 one");
    assert!(o.summary().contains("shapes 16:9, 21:9, 32:9"), "{}", o.summary());
    assert_ne!(before.generation, after.generation);
    // (a size chosen while running brings its shape too)
    o.chose((1920, 1200));
    assert!(o.summary().contains("16:10"), "{}", o.summary());
}

/// The Aspect ratio's monitor's shape is the one the host widened the picture to: the window's monitor as read before
/// there was a window (the saved fullscreen monitor when Fullscreen is on, else the main one), kept while the window
/// moves to another.
#[test]
fn the_aspect_ratios_monitor_is_the_one_the_host_widened_to() {
    let shape = |o: &Output| {
        let mut c = LsCapabilities::default();
        o.capabilities(&mut c);
        c.aspects()
    };
    let at = |w: u32, h: u32| Screens { modes: Vec::new(), window: Some((w, h)), main: Some((1920, 1080)) };
    // (Fullscreen saved on a 21:9 monitor beside a 16:9 main one: the host widens to 21:9)
    let mut o = run("", (3440, 1440), (1920, 1080), false, true, (0, 0));
    assert_eq!(shape(&o), [("21:9".to_owned(), true)]);
    // (the window there, then moved to the 16:9 main monitor: the picture is still the one widened at the start)
    o.relist(at(3440, 1440));
    o.follow(at(1920, 1080));
    assert_eq!(shape(&o), [("21:9".to_owned(), true)], "the window moved");
    // (windowed on the 16:9 main monitor, moved to the 21:9: still 16:9)
    let mut o = run("", (1920, 1080), (1920, 1080), false, true, (0, 0));
    o.relist(at(1920, 1080));
    o.follow(at(3440, 1440));
    assert_eq!(shape(&o), [("16:9".to_owned(), true)], "the window moved to the 21:9 monitor");
}

/// Custom is always the list's last entry: the player's own size (the one started with, or one typed since: the one
/// before kept for its shape), else empty; a size the list has is never Custom.
#[test]
fn custom_is_last_empty_or_the_players_own_size() {
    let custom = |o: &Output| {
        let mut c = LsCapabilities::default();
        o.capabilities(&mut c);
        let last = *c.sizes().last().expect("a Custom entry");
        assert_eq!(last.custom, 1, "Custom last");
        assert_eq!(c.sizes().iter().filter(|z| z.custom == 1).count(), 1, "one Custom");
        (u32::from(last.w), u32::from(last.h))
    };
    let mut o = run("", (1920, 1080), (1920, 1080), false, true, (0, 0));
    assert_eq!(custom(&o), (0, 0), "none of the player's own: empty");
    o.chose((2560, 1440));
    assert_eq!(custom(&o), (0, 0), "a listed size is not Custom");
    o.chose((2880, 1200));
    assert_eq!(custom(&o), (2880, 1200), "a size typed is Custom");
    o.chose((1920, 1200));
    assert_eq!(custom(&o), (1920, 1200), "the next one typed");
    assert!(o.summary().contains("21:9"), "the one before kept for its shape: {}", o.summary());
    let started = run("", (1920, 1080), (1920, 1080), false, true, (3000, 1250));
    assert_eq!(custom(&started), (3000, 1248), "the size started with, rounded down to 8");
}

/// The window moved to another monitor: its shapes are offered, Custom stays as it was (a size of the player's own
/// its size, an empty one empty), whatever modes that monitor has.
#[test]
fn a_monitor_followed_leaves_custom_as_it_was() {
    let custom = |o: &Output| {
        let mut c = LsCapabilities::default();
        o.capabilities(&mut c);
        let last = *c.sizes().last().expect("a Custom entry");
        (u32::from(last.w), u32::from(last.h))
    };
    let other = || Screens {
        modes: parse_list("3440x1440,2560x1080,3840x1600"),
        window: Some((3440, 1440)),
        main: Some((1920, 1080)),
    };
    let mut set = run("", (1920, 1080), (1920, 1080), false, true, (3000, 1250));
    set.follow(other());
    assert_eq!(custom(&set), (3000, 1248), "a size of the player's own keeps its size");
    let mut empty = run("", (1920, 1080), (1920, 1080), false, true, (0, 0));
    empty.follow(other());
    assert_eq!(custom(&empty), (0, 0), "an empty Custom stays empty");
    let mut c = LsCapabilities::default();
    empty.capabilities(&mut c);
    // (the monitor's shape the host widened to at the start: the window's 21:9 now is not)
    assert_eq!(c.aspects(), [("16:9".to_owned(), true)], "the started monitor's shape offered");
}

/// More sizes than the menu's 64 choices hold (the game's own and Custom with them): the largest LISTED kept, and a
/// size chosen past them is Custom.
#[test]
fn past_the_menus_choices_the_largest_are_listed_and_a_size_past_them_is_custom() {
    let list: Vec<String> =
        (0..80).map(|i| format!("{}x{}", 1280 + 32 * i, (1280 + 32 * i) * 9 / 16 / 8 * 8)).collect();
    let smallest = (1280, 720);
    let start = Start { ultrawide: true, size: smallest, forced_modes: Some(list.join(",")), ..Start::default() };
    let o = Output::new(start, Screens { modes: Vec::new(), window: Some((1920, 1080)), main: Some((1920, 1080)) });
    let mut c = LsCapabilities::default();
    o.capabilities(&mut c);
    assert_eq!(c.sizes().len(), LISTED + 1, "the sizes listed and Custom");
    let last = c.sizes()[LISTED];
    assert_eq!(
        (last.custom, u32::from(last.w), u32::from(last.h)),
        (1, smallest.0, smallest.1),
        "the size cut is Custom"
    );
    assert!(c.sizes()[..LISTED].iter().all(|z| u32::from(z.w) > 1280 + 32 * 17), "the largest kept");
}

#[test]
fn a_wide_picture_keeps_a_native_size_past_the_budget() {
    let surround = Ratio::new(32, 9);
    assert_eq!(wide_size::wide_picture((7680, 2160), surround, wide_size::WIDE_MAX_PX, false), (7680, 2160));
    assert_eq!(wide_size::wide_picture((3840, 2160), surround, wide_size::WIDE_MAX_PX, false), (6256, 1760));
}

#[test]
fn a_screens_modes_become_the_sizes_the_game_takes() {
    // (a 21:9 monitor's list as Windows gives it: every refresh rate again, a portrait mode, odd sizes, too small)
    let modes = parse_list(
        "640x480,800x600,1024x768,1280x720,1280x1024,1366x768,1600x900,1680x1050,1920x1080,1920x1080,1920x1200,\
         2560x1080,3440x1440,3440x1440,1080x1920,320x240,7680x4320,5120x1440;3840x1600 2560x1440,junk,720x576",
    );
    assert_eq!(modes.len(), 21);
    let want = "640x480 720x576 800x600 1024x768 1280x720 1280x1024 1360x768 1600x896 1680x1048 1920x1080 1920x1200 \
                2560x1080 2560x1440 3440x1440 3840x1600 5120x1440";
    let text = |v: &[Size]| v.iter().map(|(w, h)| format!("{w}x{h}")).collect::<Vec<_>>().join(" ");
    assert_eq!(text(&offered(&modes)), want);
    assert_eq!(shapes(&offered(&modes)), ["5:4", "4:3", "16:10", "16:9", "21:9", "32:9"]);
    assert_eq!(
        text(&with_common(&offered(&parse_list("1024x768,1280x720,1920x1080")))),
        "1024x768 1280x720 1280x960 1440x1080 1600x1200 1920x1080 1920x1440 2048x1536 2560x1080 2560x1440 2880x2160 \
         3200x1800 3440x1440 3840x1080 3840x1600 3840x2160 5120x1440 5120x2160 5120x2880",
        "the screen's shapes' common sizes, and the ultrawide ones whatever the screen"
    );
    assert_eq!(text(&with_common(&[(3440, 1440)])), "2560x1080 3440x1440 3840x1080 3840x1600 5120x1440 5120x2160");
    for c in COMMON {
        assert!(valid(c) && rounded(c) == c && !shape(c).contains('.'), "{c:?}");
    }
    assert!(!own_shape((1920, 1080)) && !own_shape((1600, 896)) && !own_shape((0, 0)));
    assert!(own_shape((2560, 1080)) && own_shape((1920, 1200)) && own_shape((5760, 1080)));
    assert!(valid((7680, 2160)) && !valid((7680, 4320)));
    let own = Ratio::of((5120, 2800));
    assert_eq!(wide_size::wide_picture((5120, 2800), own, wide_size::WIDE_MAX_PX, false), (5120, 2800));
    // (a run's budget caps a native output too)
    let capped = wide_size::wide_picture((7680, 2160), Ratio::new(32, 9), 8_294_400, true);
    assert!(u64::from(capped.0) * u64::from(capped.1) <= 8_294_400);
}

#[test]
fn ultrawide_on_is_the_screens_shape_as_the_aspect_ratio_has_it() {
    let o = run("1920x1080,2560x1080", (1920, 1080), (1920, 1080), false, false, (0, 0));
    assert!(o.follows_screen((0, 0), false), "16:9 on a 16:9 screen");
    assert!(!o.follows_screen((2560, 1080), true), "21:9 chosen on a 16:9 screen");
    let o = run("1920x1080,3440x1440", (3440, 1440), (3440, 1440), false, false, (0, 0));
    assert!(!o.follows_screen((1920, 1080), false), "16:9 chosen on a 21:9 screen");
    assert!(o.follows_screen((1920, 1080), true));
    assert!(o.follows_screen((3440, 1440), false));
}

/// The Aspect ratio and the Output resolution move each other, one picture: a 16:9 size (the game's own too) at the
/// monitor's shape keeps its height, its width at the monitor's ratio in multiples of 8, as the host widens; the way
/// back is the 16:9 size at that height; a size larger than the game draws at that shape is none.
#[test]
fn the_aspect_ratio_moves_the_output_resolution_to_its_shape_and_back() {
    let uw = Ratio::of((3440, 1440));
    let cases = [
        (uw, (1920, 1080), (2584, 1080)),
        (uw, (2560, 1440), (3440, 1440)),
        (uw, GAME, (2752, 1152)),
        (uw, (3840, 2160), (5160, 2160)),
        (Ratio::of((2560, 1080)), (1920, 1080), (2560, 1080)),
        (Ratio::new(32, 9), (3840, 2160), (7680, 2160)),
        (Ratio::new(16, 10), (1920, 1080), (1728, 1080)),
        (Ratio::new(4, 3), (2560, 1440), (1920, 1440)),
        (Ratio::new(5, 4), (1920, 1080), (1352, 1080)),
    ];
    for (r, from, to) in cases {
        assert_eq!(monitor_size(from, r), Some(to), "{from:?} at {r:?}");
        assert!(valid(to), "{to:?}");
        assert_eq!(game_size(to, r), Some(from), "{to:?} back at {r:?}");
    }
    assert!(!valid(monitor_size((5120, 2880), uw).expect("a 16:9 size")), "6880x2880: larger than the game draws");
    assert_eq!(monitor_size((1920, 1080), Ratio::GAME), None, "a 16:9 monitor: one picture");
    assert_eq!(monitor_size((1920, 1080), Ratio::NONE), None, "a monitor not known");
    assert_eq!(monitor_size((1920, 1080), Ratio::of((1080, 1920))), None, "portrait: the game's 16:9");
    assert_eq!(monitor_size((1024, 768), uw), None, "a size of another shape");
    assert_eq!(game_size((1024, 768), uw), None, "a third shape: no way back");
}

/// A file's Aspect ratio and Output resolution where they part are moved to the picture the pair stands for.
#[test]
fn a_files_pair_moves_to_one_picture() {
    let uw = Ratio::of((3440, 1440));
    assert_eq!(pair_move((1920, 1080), uw, true), Some(PairMove::Output((2584, 1080))));
    assert_eq!(pair_move((1920, 1080), uw, false), None);
    assert_eq!(pair_move((5120, 2880), uw, true), Some(PairMove::Aspect(false)), "past what the game draws");
    assert_eq!(pair_move(GAME, uw, true), Some(PairMove::Aspect(false)), "the game's own: never widened");
    assert_eq!(pair_move((0, 0), uw, true), Some(PairMove::Aspect(false)), "0x0: the game's own");
    assert_eq!(pair_move((2560, 1080), uw, false), Some(PairMove::Aspect(true)), "the monitor's shape");
    assert_eq!(pair_move((2560, 1080), uw, true), None);
    assert_eq!(pair_move((1024, 768), uw, true), None, "a third shape: the Aspect ratio locked to it");
    assert_eq!(pair_move((1920, 1080), Ratio::GAME, true), None, "a 16:9 monitor");
}

/// The run's Output: the Aspect ratio's moves at the monitor the host widened to, and the Aspect ratio an Output
/// resolution draws; a new install's size is the default at the monitor's shape where the Aspect ratio says so.
#[test]
fn the_output_moves_with_the_aspect_ratio_at_the_widened_to_monitor() {
    let screen = Some((3440, 1440));
    let start = Start { ultrawide: true, ..Start::default() };
    let o = Output::new(start, Screens { modes: vec![(3440, 1440)], window: screen, main: screen });
    assert_eq!(o.aspect_output((1920, 1080), true), Some((2584, 1080)));
    assert_eq!(o.aspect_output((2584, 1080), false), Some((1920, 1080)));
    assert_eq!(o.aspect_output((5120, 2880), true), None);
    assert_eq!(o.output_aspect((3440, 1440)), Some(true));
    assert_eq!(o.output_aspect(GAME), Some(false));
    assert_eq!(o.output_aspect((1024, 768)), None);
    let mut c = LsCapabilities::default();
    o.capabilities(&mut c);
    assert_eq!((c.boot_output_w, c.boot_output_h), (3440, 1440), "2560x1440 at the monitor's shape");
    let o = Output::new(Start::default(), Screens { modes: vec![(3440, 1440)], window: screen, main: screen });
    o.capabilities(&mut c);
    assert_eq!((c.boot_output_w, c.boot_output_h), (2560, 1440), "the game's 16:9");
}

/// An options line's Output resolution as the host reads it (sscanf's "%u%*[xX]%u", then atoi), and the way back to 16:9 by a listed size: a size comes
/// back as it went (1360x768 at 21:9 is 1832x768, back 1360x768, not 1368x768), and none the game cannot draw.
#[test]
fn a_size_comes_back_as_it_went_and_lines_read_as_the_host_reads_them() {
    for (line, size) in [
        ("1920x1080", (1920, 1080)),
        (" 2584x 1080", (2584, 1080)),
        ("2584 x1080", GAME),
        ("1920xX1080", (1920, 1080)),
        ("1920x1080junk", (1920, 1080)),
        ("3abc", (1920, 1080)),
        ("x1080", GAME),
        ("+1920x+1080", (1920, 1080)),
        ("+3", (1920, 1080)),
        ("-3", GAME),
        ("-1920x1080", GAME),
        ("2583x1081", (2576, 1080)),
        ("0x0", GAME),
        ("100x100", GAME),
        ("0", GAME),
        ("1", (2560, 1440)),
        ("3", (1920, 1080)),
        ("9", GAME),
        ("", GAME),
    ] {
        assert_eq!(line_size(line), size, "{line:?}");
    }
    let screen = Some((3440, 1440));
    let o =
        Output::new(Start::default(), Screens { modes: vec![(3440, 1440), (1360, 768)], window: screen, main: screen });
    let wide = o.aspect_output((1360, 768), true).expect("a 16:9 size");
    assert_eq!(wide, (1832, 768));
    assert_eq!(o.aspect_output(wide, false), Some((1360, 768)), "the listed size, not 1368x768");
    let o = Output::new(
        Start::default(),
        Screens { modes: vec![(3440, 1440), (1360, 768), (1368, 768)], window: screen, main: screen },
    );
    assert_eq!(o.aspect_output(wide, false), Some((1368, 768)), "its own size where that is listed");
    assert!(o.widens_to((2584, 1080)) && o.widens_to((5120, 2160)), "within the host's widening budget");
    assert!(!o.widens_to((5160, 2160)), "past it: the host draws it shorter");
    let o =
        Output::new(Start::default(), Screens { modes: vec![(1600, 1200)], window: Some((1600, 1200)), main: None });
    assert_eq!(o.aspect_output((4400, 3304), false), None, "5872x3304: none the game draws");
    let start = Start { ultrawide: true, aspect_set: true, ..Start::default() };
    let o = Output::new(start, Screens { modes: vec![(3440, 1440)], window: screen, main: screen });
    let mut c = LsCapabilities::default();
    o.capabilities(&mut c);
    assert_eq!((c.boot_output_w, c.boot_output_h), (2560, 1440), "HOS_ASPECT: no monitor's shape for a new install");
}
