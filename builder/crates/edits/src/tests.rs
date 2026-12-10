//! The edits' planning on synthetic images and placements (nothing of the game's).

use super::*;
use sites::{Hook, Placed, Placement, Point};

const BASE: u64 = 0x8000_0000;
const ADD_X0_1: u32 = 0x9100_0400;
const RET: u32 = 0xd65f_03c0;

fn image(words: &[u32], build_id: &str) -> Image {
    let mut mem = Vec::new();
    for w in words {
        mem.extend_from_slice(&w.to_le_bytes());
    }
    let size = mem.len() as u64;
    let module = image::Module {
        name: "main".into(),
        base: BASE,
        size,
        build_id: build_id.into(),
        segments: vec![image::Segment { name: ".text".into(), addr: BASE, size }],
    };
    Image::new(BASE, mem, vec![module]).unwrap()
}

fn plan(functions: &[(u64, u64)]) -> Plan {
    let mut p = Plan::default();
    for &(entry, n) in functions {
        p.entries.insert(entry);
        p.functions.insert(entry, cfg::plan::Function::from_pcs((0..n).map(|i| entry + 4 * i), BTreeSet::new()));
    }
    p
}

fn site(name: &str, entry: u64, point: Point) -> Placed {
    Placed {
        name: name.into(),
        ident: sites::ident(name),
        entry,
        point,
        hook: Hook::Callback,
        args: Vec::new(),
        holders: if point.pc().is_some() { vec![entry] } else { Vec::new() },
    }
}

fn planned(img: &Image, p: &Plan, sites: Vec<Placed>) -> Planned {
    let placement = Placement { sites, ..Placement::default() };
    plan_edits(&Inputs { image: img, plan: p, placement: Some(&placement), entry_hooks: &[] }).unwrap()
}

#[test]
fn entry_hooks_are_read_from_the_host_s_lines() {
    let text = "#include \"hos.h\"\nENTRY_HOOK_SYM(memcpy) {\n  ENTRY_HOOK_SYM(nested)\nENTRY_HOOK_SYM_FROM(memset, 8) {\n\
                #define ENTRY_HOOK_SYM(sym) int entry_sym_##sym(Ctx *c)\nENTRY_HOOK_SYM_FROM(bad, x)\n";
    let hooks = entry_hooks::parse(text);
    assert_eq!(
        hooks,
        vec![
            entry_hooks::EntryHook { symbol: "memcpy".into(), least: 0 },
            entry_hooks::EntryHook { symbol: "memset".into(), least: 8 },
        ]
    );
}

#[test]
fn an_entry_hook_needs_the_sdk_s_function() {
    let img = image(&[ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2)]);
    let (found, notes) = entry_hooks::place(&[entry_hooks::EntryHook { symbol: "memcpy".into(), least: 0 }], &img, &p);
    assert!(found.is_empty());
    assert_eq!(notes, vec!["memcpy: no module defines it".to_string()]);
}

#[test]
fn each_site_lands_in_its_function_alone_and_its_key_changes_alone() {
    let img = image(&[ADD_X0_1, RET, ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2), (BASE + 8, 2)]);
    let a = site("t.a", BASE, Point::After { pc: BASE });
    let b = site("t.b", BASE + 8, Point::Before { pc: BASE + 8 });
    let one = planned(&img, &p, vec![a.clone(), b.clone()]).edits;
    let again = planned(&img, &p, vec![a.clone(), b.clone()]).edits;
    assert_eq!(one[&BASE].key(), again[&BASE].key(), "the same edits, the same key");
    assert_eq!(one.keys().copied().collect::<Vec<_>>(), vec![BASE, BASE + 8]);
    // (site b moved to an after site: only its function's edits and key change)
    let b2 = site("t.b", BASE + 8, Point::After { pc: BASE + 8 });
    let two = planned(&img, &p, vec![a, b2]).edits;
    assert_eq!(one[&BASE], two[&BASE]);
    assert_eq!(one[&BASE].key(), two[&BASE].key());
    assert_ne!(one[&(BASE + 8)].key(), two[&(BASE + 8)].key());
}

#[test]
fn several_sites_at_one_place_keep_the_table_s_order() {
    let img = image(&[ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2)]);
    let e = planned(
        &img,
        &p,
        vec![site("t.first", BASE, Point::After { pc: BASE }), site("t.second", BASE, Point::After { pc: BASE })],
    )
    .edits;
    let text = format!("{:?}", e[&BASE].after[&BASE]);
    assert!(text.find("t_first").unwrap() < text.find("t_second").unwrap(), "{text}");
}

#[test]
fn two_replacements_of_one_instruction_stop_the_plan() {
    let img = image(&[ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2)]);
    let r = |n| site(n, BASE, Point::Replace { pc: BASE, callee: None });
    let placement = Placement { sites: vec![r("t.one"), r("t.two")], ..Placement::default() };
    let err = plan_edits(&Inputs { image: &img, plan: &p, placement: Some(&placement), entry_hooks: &[] }).err();
    assert!(matches!(err, Some(EditError::Clash { .. })), "{err:?}");
}

#[test]
fn an_edit_on_a_plt_stub_stops_the_plan() {
    // (a stub is lifted as its jump: a site's code there would never run)
    let img = image(&[ADD_X0_1, RET], "");
    let mut p = plan(&[(BASE, 2)]);
    p.plt.insert(BASE, cfg::plan::Plt { target: BASE + 0x100, slot: BASE + 0x200 });
    let placement =
        Placement { sites: vec![site("t.stub", BASE, Point::Entry { can_return: false })], ..Placement::default() };
    let err = plan_edits(&Inputs { image: &img, plan: &p, placement: Some(&placement), entry_hooks: &[] }).err();
    assert!(matches!(&err, Some(EditError::Clash { why, .. }) if why.contains("PLT stub")), "{err:?}");
}

#[test]
fn return_sites_share_one_wrapper_in_order() {
    let img = image(&[ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2)]);
    let e = planned(&img, &p, vec![site("t.one", BASE, Point::Return), site("t.two", BASE, Point::Return)]).edits;
    let Some(w @ Wrap::Return(after)) = &e[&BASE].wrap else { panic!("{e:?}") };
    assert_eq!(after.len(), 2);
    let f = w.wrapper(BASE);
    f.verify().unwrap();
    assert!(f.wrapper);
    assert_eq!(f.name(), format!("f_{BASE:08x}"));
}

#[test]
fn a_wrap_site_runs_its_function_under_the_host_s_wrapper() {
    let img = image(&[ADD_X0_1, RET], "");
    let p = plan(&[(BASE, 2)]);
    let wrap = Placed { hook: Hook::Wrapper { host: "hos_test_wrap".into() }, ..site("t.wrap", BASE, Point::Wrap) };
    let e = planned(&img, &p, vec![wrap.clone(), site("t.entry", BASE, Point::Entry { can_return: false })]).edits;
    assert_eq!(e[&BASE].wrap, Some(Wrap::Host { host: "hos_test_wrap".into() }));
    assert_eq!(e[&BASE].why, ["site: t.wrap", "site: t.entry"]);
    assert_eq!(e[&BASE].entry.len(), 1, "an entry site goes in the body, inside the wrapper");
    let f = e[&BASE].wrap.as_ref().unwrap().wrapper(BASE);
    f.verify().unwrap();
    assert!(f.to_string().contains(&format!("host call hos_test_wrap(ctx, @f_1{BASE:08x})")), "{f}");
    // (one wrapper a function: a return site's or a wrap's, in either order, and never two wraps)
    for sites in [
        vec![wrap.clone(), site("t.ret", BASE, Point::Return)],
        vec![site("t.ret", BASE, Point::Return), wrap.clone()],
        vec![wrap.clone(), Placed { name: "t.again".into(), ..wrap.clone() }],
    ] {
        let placement = Placement { sites, ..Placement::default() };
        let err = plan_edits(&Inputs { image: &img, plan: &p, placement: Some(&placement), entry_hooks: &[] }).err();
        assert!(matches!(err, Some(EditError::Clash { function: BASE, .. })), "{err:?}");
    }
}

/// A native piece's site at `entry` (an entry site that can return, of the area `t`).
fn native_site(name: &str, entry: u64) -> Placed {
    Placed { hook: Hook::Native { area: "t".into() }, ..site(name, entry, Point::Entry { can_return: true }) }
}

/// The plan of a native piece and what became of it, on `img` with these patch ranges (offsets in main).
fn native_plan(img: Image, p: &Plan, ranges: Option<Vec<(u64, u64)>>, more: Vec<Placed>) -> Planned {
    let img = img.with_patch_ranges(ranges);
    let mut sites = vec![native_site("t.piece", BASE)];
    sites.extend(more);
    planned(&img, p, sites)
}

#[test]
fn a_native_piece_runs_under_its_wrapper_where_its_code_is_the_game_s_own() {
    let p = plan(&[(BASE, 2)]);
    // (a patch elsewhere in main: the piece's code is the game's own)
    let out = native_plan(image(&[ADD_X0_1, RET, RET], ""), &p, Some(vec![(8, 12)]), Vec::new());
    let e = &out.edits[&BASE];
    assert_eq!(e.wrap, Some(Wrap::Native { area: "t".into(), ident: "t_piece".into() }));
    assert_eq!(e.why, ["site: t.piece"]);
    assert!(e.entry.is_empty() && e.before.is_empty() && e.after.is_empty(), "the body is the function's own: {e:?}");
    assert!(out.notes.iter().any(|n| n.contains("t.piece") && n.contains("hos_native_t")), "{:?}", out.notes);
    let w = e.wrap.as_ref().unwrap().wrapper(BASE);
    w.verify().unwrap();
    assert!(w.wrapper);
    let text = w.to_string();
    for want in [
        "host load i8 @hos_native_t Relaxed".to_string(),
        format!("host call native_t_piece(ctx, @f_1{BASE:08x})"),
        format!("host call native_check_t_piece(ctx, @f_1{BASE:08x})"),
        format!("tail f_1{BASE:08x}"),
    ] {
        assert!(text.contains(&want), "{want} not in {w}");
    }
    let start = w.block(w.start);
    let [load, zero, compare] = start.insts[..] else { panic!("{w}") };
    let mir::Op::HostAtomicLoad { ty: mir::Type::I8, order: mir::Order::Relaxed, .. } = w.inst(load).op else {
        panic!("{w}")
    };
    assert!(matches!(w.inst(zero).op, mir::Op::Const { ty: mir::Type::I8, value: 0 }));
    assert_eq!(w.inst(compare).op, mir::Op::Cmp(mir::Pred::Eq, load, zero));
    let Some(mir::Term::Branch { cond, then, .. }) = start.term else { panic!("{w}") };
    assert_eq!(cond, compare);
    let mir::Dest::Block(off) = then.to else { panic!("{w}") };
    assert!(w.block(off).insts.is_empty());
    assert!(matches!(w.block(off).term, Some(mir::Term::Jump(e)) if e.to == mir::Dest::Body(BASE)));
}

#[test]
fn a_patched_native_tail_target_keeps_the_piece_translated() {
    let tail = BASE + 4;
    let mut p = plan(&[(BASE, 1), (tail, 1)]);
    let br_x8 = 0xd61f_0100;
    p.jump_tables.insert(BASE, vec![tail]);
    let cases = [("jump-table case", br_x8), ("fallthrough", ADD_X0_1), ("conditional fallthrough", 0x5400_0000)];
    for (edge, word) in cases {
        let out = native_plan(image(&[word, RET], ""), &p, Some(vec![(4, 8)]), Vec::new());
        assert!(!out.edits.contains_key(&BASE), "{edge}: {:?}", out.edits);
        assert!(out.notes.iter().any(|n| n.contains("writes f_80000004")), "{edge}: {:?}", out.notes);
    }
}

#[test]
fn a_patched_or_unknown_native_piece_keeps_its_translated_code_alone() {
    let p = plan(&[(BASE, 2)]);
    for (ranges, why) in [
        (Some(vec![(4, 5)]), "an ExeFS patch of the build writes f_80000000 at 0x80000004"),
        (None, "the image does not say which bytes"),
    ] {
        let out = native_plan(image(&[ADD_X0_1, RET], ""), &p, ranges, Vec::new());
        assert!(!out.edits.contains_key(&BASE), "no edit at all, as without the row: {:?}", out.edits);
        assert!(out.notes.iter().any(|n| n.contains("runs translated") && n.contains(why)), "{:?}", out.notes);
    }
    // (a patch of a function it calls: its kernel does that function's work too)
    let p = plan(&[(BASE, 2), (BASE + 8, 2)]);
    const BL_FWD_8: u32 = 0x9400_0002;
    let out = native_plan(image(&[BL_FWD_8, RET, ADD_X0_1, RET], ""), &p, Some(vec![(8, 12)]), Vec::new());
    assert!(!out.edits.contains_key(&BASE), "{:?}", out.edits);
    assert!(out.notes.iter().any(|n| n.contains("writes f_80000008")), "{:?}", out.notes);
    let calls = native::reached(&image(&[BL_FWD_8, RET, ADD_X0_1, RET], ""), &p, BASE).unwrap();
    assert_eq!(calls, [BASE, BASE + 8].into());
    // (a call through a register: what it stands in for is not known)
    const BLR_X8: u32 = 0xd63f_0100;
    let p = plan(&[(BASE, 2)]);
    let out = native_plan(image(&[BLR_X8, RET], ""), &p, Some(Vec::new()), Vec::new());
    assert!(!out.edits.contains_key(&BASE), "{:?}", out.edits);
    assert!(out.notes.iter().any(|n| n.contains("through a register")), "{:?}", out.notes);
}

#[test]
fn a_native_piece_stands_aside_for_any_other_edit_of_its_function() {
    let p = plan(&[(BASE, 2)]);
    // (a mod's entry site in the function: the mod's code runs, as it would without the row)
    let other = site("m.seen", BASE, Point::Entry { can_return: false });
    let out = native_plan(image(&[ADD_X0_1, RET], ""), &p, Some(Vec::new()), vec![other.clone()]);
    let e = &out.edits[&BASE];
    assert_eq!(e.wrap, None);
    assert_eq!(e.why, ["site: m.seen"]);
    assert_eq!(*e, planned(&image(&[ADD_X0_1, RET], ""), &p, vec![other]).edits[&BASE], "as without the row");
    assert!(out.notes.iter().any(|n| n.contains("has other edits")), "{:?}", out.notes);
}
