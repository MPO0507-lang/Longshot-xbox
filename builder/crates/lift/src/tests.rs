//! The builder on a small synthetic image (instructions assembled here, none from the game).

use super::*;
use edits::Stmt;
use image::{Image, Module, Segment};

const BASE: u64 = 0x8000_0000;

/// No edits.
static NONE: Edits = Edits::new();

/// An image of these words from BASE, all code.
fn image(words: &[u32]) -> Image {
    let mut mem = Vec::new();
    for w in words {
        mem.extend_from_slice(&w.to_le_bytes());
    }
    let size = mem.len() as u64;
    let module = Module {
        name: "main".into(),
        base: BASE,
        size,
        build_id: String::new(),
        segments: vec![Segment { name: ".text".into(), addr: BASE, size }],
    };
    Image::new(BASE, mem, vec![module]).unwrap()
}

/// A plan with these functions (entry, number of instructions from it).
fn plan(functions: &[(u64, u64)]) -> Plan {
    let mut p = Plan::default();
    for &(entry, n) in functions {
        p.entries.insert(entry);
        p.functions.insert(entry, cfg::plan::Function::from_pcs((0..n).map(|i| entry + 4 * i), BTreeSet::new()));
    }
    p
}

const CBZ_X0_8: u32 = 0xb400_0040; // cbz x0, #8
const ADD_X0_1: u32 = 0x9100_0400; // add x0, x0, #1
const RET: u32 = 0xd65f_03c0;
const B_BACK_4: u32 = 0x17ff_ffff; // b #-4
const B_FWD_8: u32 = 0x1400_0002; // b #8
const BL_FWD_8: u32 = 0x9400_0002; // bl #8
const FMADD_H: u32 = 0x1fc2_0c20; // fmadd h0, h1, h2, h3 (a half-precision fused multiply-add: not covered)

fn terms(f: &Function) -> Vec<String> {
    f.blocks().map(|(_, b)| b.term.as_ref().unwrap().to_string()).collect()
}

#[test]
fn a_conditional_branch_and_its_fall_through() {
    let img = image(&[CBZ_X0_8, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let f = Program::new(&img, &p, &NONE).lift(BASE).unwrap().body;
    f.verify().unwrap();
    let t = terms(&f);
    assert_eq!(t.len(), 3, "{f}");
    assert!(t[0].starts_with("branch"), "{f}");
    assert!(t.iter().any(|t| t == "return"), "{f}");
}

#[test]
fn a_loop_polls_on_its_back_edge() {
    let img = image(&[ADD_X0_1, B_BACK_4]);
    let p = plan(&[(BASE, 2)]);
    let f = Program::new(&img, &p, &NONE).lift(BASE).unwrap().body;
    f.verify().unwrap();
    assert!(f.to_string().contains("jump b0 (poll)"), "{f}");
}

#[test]
fn another_entry_is_a_tail_call_and_a_call_needs_an_entry() {
    // f0: b to f1 (an entry); f1 (at +8): bl to +16, which is no entry: the guest stops there
    let img = image(&[B_FWD_8, RET, BL_FWD_8, RET, RET]);
    let p = plan(&[(BASE, 1), (BASE + 8, 2)]);
    let prog = Program::new(&img, &p, &NONE);
    let f0 = prog.lift(BASE).unwrap().body;
    assert_eq!(terms(&f0), vec![format!("jump tail f_{:08x}", BASE + 8)]);
    let f1 = prog.lift(BASE + 8).unwrap().body;
    assert!(terms(&f1)[0].starts_with("trap"), "{f1}");
}

#[test]
fn an_uncovered_instruction_stops_the_guest_there() {
    // (the build goes on: the word traps at its address when the guest reaches it)
    let img = image(&[FMADD_H, RET]);
    let p = plan(&[(BASE, 2)]);
    let l = Program::new(&img, &p, &NONE).lift(BASE).unwrap();
    assert_eq!(terms(&l.body), vec![format!("trap {BASE:#x} {FMADD_H:08x}")], "{}", l.body);
    // (and it is counted, for the lift's summary: a gap in the coverage shows in the build's log)
    assert_eq!(l.unsupported.len(), 1, "{:?}", l.unsupported);
}

// ---- the edits: each form on synthetic functions, verified, through the passes, and compiled by clang where found ----

use sites::{Arg, ArgType, Hook, Placed, Placement, Point, RegClass, Rule};

const BLR_X8: u32 = 0xd63f_0100; // blr x8

/// A placed site of this point and hook in the function at `entry`, holders as placement gives them.
fn site(name: &str, entry: u64, point: Point, hook: Hook, args: Vec<Arg>) -> Placed {
    Placed {
        name: name.into(),
        ident: sites::ident(name),
        entry,
        point,
        hook,
        args,
        holders: if point.pc().is_some() { vec![entry] } else { Vec::new() },
    }
}

/// The edits of these sites (no patches: a synthetic build; no entry hooks).
fn edits_of(img: &Image, p: &Plan, placed: Vec<Placed>, labels: &[(u64, u64)]) -> Edits {
    let mut placement = Placement { sites: placed, ..Placement::default() };
    for &(h, l) in labels {
        placement.labels.entry(h).or_default().insert(l);
    }
    let inputs = edits::Inputs { image: img, plan: p, placement: Some(&placement), entry_hooks: &[] };
    edits::plan_edits(&inputs).unwrap().edits
}

/// The function lifted with its edits, through the passes, each of its functions verified, and the whole compiled.
fn lifted(img: &Image, p: &Plan, e: &Edits, entry: u64) -> Lifted {
    let mut l = Program::new(img, p, e).lift(entry).unwrap();
    for f in l.functions_mut() {
        f.verify().unwrap_or_else(|err| panic!("{err}\n{f}"));
        passes::share_marks(f);
        passes::simplify(f);
        f.verify().unwrap_or_else(|err| panic!("after the passes: {err}\n{f}"));
    }
    let mut m = llvm::Module::new(llvm::Options::default());
    for f in l.functions() {
        m.add(f, llvm::Runs::default());
    }
    compiles(&m.finish());
    l
}

/// The clang the tests compile and run with; a test fails without one, unless `LONGSHOT_NO_CLANG=1` says to pass over
/// what needs it.
fn clang() -> Option<&'static str> {
    let found = ["clang", "clang-23"]
        .into_iter()
        .find(|c| std::process::Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success()));
    if found.is_none() && std::env::var("LONGSHOT_NO_CLANG").as_deref() != Ok("1") {
        panic!("no clang to compile the lifted IR with (LONGSHOT_NO_CLANG=1 passes over these checks)");
    }
    found
}

/// That clang compiles `text` at -O2.
fn compiles(text: &str) {
    let Some(clang) = clang() else { return };
    // (a folder of each call's own: tests run at once)
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("longshot-builder-edits-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ll = dir.join("t.ll");
    std::fs::write(&ll, text).unwrap();
    let out = std::process::Command::new(clang)
        .args(["-c", "-O2", "-Wno-override-module", "-mcx16"])
        .arg(&ll)
        .arg("-o")
        .arg(dir.join("t.o"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "{}\n{text}", String::from_utf8_lossy(&out.stderr));
}

fn arg(class: RegClass, reg: u8, ty: ArgType, name: &str) -> Arg {
    Arg { class, reg, ty, name: Some(name.into()) }
}

/// The flag test and the callback call of site `ident`, as the dump prints them.
fn hooks(f: &Function, ident: &str) -> (usize, usize) {
    let text = f.to_string();
    (
        text.matches(&format!("host load i8 @hos_site_on_{ident}")).count(),
        text.matches(&format!("host call [hos_site_fn_{ident}](ctx)")).count(),
    )
}

#[test]
fn an_entry_site_runs_once_per_call_not_on_a_loop_back_to_the_entry() {
    // (add x0, x0, #1; b back to the entry)
    let img = image(&[ADD_X0_1, B_BACK_4]);
    let p = plan(&[(BASE, 2)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.entry", BASE, Point::Entry { can_return: false }, Hook::Callback, vec![])],
        &[],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    assert_eq!(hooks(&f, "t_entry"), (1, 1), "{f}");
    assert_ne!(f.start, BlockId(0), "the hook's own head block: {f}");
    assert!(!f.block(f.start).guest_start, "{f}");
    // (the loop goes back to the guest's entry block, past the hook)
    assert!(f.to_string().contains("jump b0 (poll)"), "{f}");
}

#[test]
fn an_entry_site_that_can_return_returns_on_its_answer() {
    let img = image(&[ADD_X0_1, RET]);
    let p = plan(&[(BASE, 2)]);
    let e =
        edits_of(&img, &p, vec![site("t.skip", BASE, Point::Entry { can_return: true }, Hook::Callback, vec![])], &[]);
    let f = lifted(&img, &p, &e, BASE).body;
    let text = f.to_string();
    assert_eq!(hooks(&f, "t_skip"), (1, 1), "{f}");
    assert!(text.contains("cmp ne"), "the answer tested: {f}");
    assert_eq!(text.matches("  return").count(), 2, "the hook's return and the function's own: {f}");
}

#[test]
fn a_return_site_wraps_the_body_and_hooks_after_it() {
    // (b to another entry: a tail call, which comes back to the wrapper too)
    let img = image(&[B_FWD_8, RET, RET]);
    let p = plan(&[(BASE, 1), (BASE + 8, 1)]);
    let e = edits_of(&img, &p, vec![site("t.done", BASE, Point::Return, Hook::Callback, vec![])], &[]);
    let l = lifted(&img, &p, &e, BASE);
    assert_eq!(l.body.name(), format!("f_1{BASE:08x}"));
    let w = l.wrapper.expect("a wrapper");
    assert_eq!(w.name(), format!("f_{BASE:08x}"));
    assert!(w.wrapper);
    let text = w.to_string();
    let body_call = text.find(&format!("host call f_1{BASE:08x}(ctx)")).expect("the body called");
    let hook = text.find("host call [hos_site_fn_t_done](ctx)").expect("the hook");
    assert!(body_call < hook, "{w}");
    assert_eq!(hooks(&l.body, "t_done"), (0, 0));
}

#[test]
fn an_after_site_runs_after_its_instruction() {
    let img = image(&[ADD_X0_1, RET]);
    let p = plan(&[(BASE, 2)]);
    let e = edits_of(&img, &p, vec![site("t.after", BASE, Point::After { pc: BASE }, Hook::Callback, vec![])], &[]);
    let f = lifted(&img, &p, &e, BASE).body;
    let text = f.to_string();
    assert!(text.find("set x0").unwrap() < text.find("host load i8 @hos_site_on_t_after").unwrap(), "{f}");
    // (the add's x0 goes to the context for the callback: the host call reads every location)
    assert_eq!(hooks(&f, "t_after"), (1, 1));
}

#[test]
fn a_before_site_at_a_branch_target_runs_on_every_way_into_it() {
    // (cbz x0 to +8; add; ret at +8: both the fall-through and the branch reach the hook first)
    let img = image(&[CBZ_X0_8, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let e =
        edits_of(&img, &p, vec![site("t.before", BASE, Point::Before { pc: BASE + 8 }, Hook::Callback, vec![])], &[]);
    let f = lifted(&img, &p, &e, BASE).body;
    let ret_block = f.blocks().find(|(_, b)| b.pc == BASE + 8 && b.guest_start).map(|(id, _)| id).unwrap();
    // (that block holds the hook's flag test: control reaches the ret's code only through it)
    let first = f.block(ret_block);
    assert!(first.insts.iter().any(|&v| matches!(f.inst(v).op, Op::HostLoad { .. })), "{f}");
    assert_eq!(hooks(&f, "t_before"), (1, 1));
}

#[test]
fn a_replaced_instruction_runs_only_while_its_site_is_off() {
    let img = image(&[ADD_X0_1, RET]);
    let p = plan(&[(BASE, 2)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.swap", BASE, Point::Replace { pc: BASE, callee: None }, Hook::Callback, vec![])],
        &[],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    assert_eq!(hooks(&f, "t_swap"), (1, 1), "{f}");
    // (the add in a block of its own, the else; no x30 for a plain instruction)
    let add = f.blocks().find(|(_, b)| b.insts.iter().any(|&v| matches!(f.inst(v).op, Op::Bin(mir::BinOp::Add, ..))));
    let (_, add) = add.expect("the add kept");
    assert!(!add.insts.iter().any(|&v| matches!(f.inst(v).op, Op::HostCall { .. })), "{f}");
    assert!(!f.to_string().contains("set x30"), "{f}");
}

#[test]
fn a_replaced_call_gets_its_return_address_and_callee() {
    // (bl to +8, an entry; ret)
    let img = image(&[BL_FWD_8, RET, RET]);
    let p = plan(&[(BASE, 2), (BASE + 8, 1)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.call", BASE, Point::Replace { pc: BASE, callee: Some(BASE + 8) }, Hook::Callback, vec![])],
        &[],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    let text = f.to_string();
    assert!(text.contains("host store @hos_site_callee"), "{f}");
    assert_eq!(text.matches(&format!("call f_{:08x}", BASE + 8)).count(), 1, "the call itself kept, off: {f}");
    let on_block = f
        .blocks()
        .find(|(_, b)| b.insts.iter().any(|&v| matches!(f.inst(v).op, Op::HostStore { .. })))
        .map(|(_, b)| b)
        .unwrap();
    let sets_link = on_block.insts.iter().any(|&v| matches!(f.inst(v).op, Op::Set(Loc::X(30), _)));
    assert!(sets_link, "x30 set before the callback: {f}");
}

#[test]
fn a_devirtualised_blr_compares_the_address_it_was_seen_with_and_calls_the_function_it_leads_to() {
    // (f0: blr x8; its usual target a PLT stub at +12, whose slot holds f1 at +16)
    let img = image(&[BLR_X8, RET, RET, RET, RET]);
    let mut p = plan(&[(BASE, 2), (BASE + 12, 1), (BASE + 16, 1)]);
    let (stub, f1) = (BASE + 12, BASE + 16);
    p.plt.insert(stub, cfg::plan::Plt { target: f1, slot: BASE + 8 });
    p.devirt.insert(BASE, stub);
    let l = lifted(&img, &p, &NONE, BASE);
    assert!(l.body.to_string().contains(&format!("usually {stub:#x}: f_{f1:08x}")), "{}", l.body);
    let mut m = llvm::Module::new(llvm::Options::default());
    m.add(&l.body, llvm::Runs::default());
    let text = m.finish();
    assert!(
        text.contains(&format!(", {stub}\n")) && text.contains(&format!("call void @f_{f1:08x}(ptr %c)")),
        "{text}"
    );
    assert!(!text.contains(&format!(", {f1}\n")), "compared with the stub's function: {text}");
    // (a usual target that is a function: compared and called as it is)
    p.devirt.insert(BASE, f1);
    let f = lifted(&img, &p, &NONE, BASE).body;
    assert!(f.to_string().contains(&format!("usually f_{f1:08x}")), "{f}");
    // (one whose function is not lifted: no direct call)
    p.plt.insert(stub, cfg::plan::Plt { target: BASE + 0x1000, slot: BASE + 8 });
    p.devirt.insert(BASE, stub);
    let f = lifted(&img, &p, &NONE, BASE).body;
    assert!(!f.to_string().contains("usually"), "{f}");
}

#[test]
fn a_replaced_blr_sets_its_return_address() {
    let img = image(&[BLR_X8, RET]);
    let p = plan(&[(BASE, 2)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.icall", BASE, Point::Replace { pc: BASE, callee: None }, Hook::Callback, vec![])],
        &[],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    assert_eq!(f.to_string().matches("set x30").count(), 2, "on: the hook's, off: the blr's own: {f}");
}

#[test]
fn a_branch_site_takes_the_branch_on_its_answer_before_the_branch_s_own_test() {
    let img = image(&[CBZ_X0_8, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let e = edits_of(&img, &p, vec![site("t.take", BASE, Point::Branch { pc: BASE }, Hook::Callback, vec![])], &[]);
    let f = lifted(&img, &p, &e, BASE).body;
    let target = f.blocks().find(|(_, b)| b.pc == BASE + 8 && b.guest_start).map(|(id, _)| id).unwrap();
    // (the answer's yes goes to the branch's target, as the branch's own test does; the add falls through to it too)
    let to_target =
        f.blocks().flat_map(|(_, b)| b.term.as_ref().unwrap().edges()).filter(|e| e.to == Dest::Block(target)).count();
    assert_eq!(to_target, 3, "{f}");
    assert_eq!(hooks(&f, "t_take"), (1, 1));
    // (the hook's tests are no guest branch: a profile does not count them)
    let guest_branches =
        f.blocks().filter(|(_, b)| b.guest_term && matches!(b.term, Some(Term::Branch { .. }))).count();
    assert_eq!(guest_branches, 1, "{f}");
}

#[test]
fn an_allow_site_is_asked_only_when_the_branch_s_own_test_holds() {
    let img = image(&[CBZ_X0_8, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let e = edits_of(&img, &p, vec![site("t.may", BASE, Point::Allow { pc: BASE }, Hook::Callback, vec![])], &[]);
    let f = lifted(&img, &p, &e, BASE).body;
    // (the guest's branch first: its then goes to the site's check, its else on, as the branch's own)
    let Some(Term::Branch { then, .. }) = &f.block(BlockId(0)).term else { panic!("{f}") };
    let Dest::Block(check) = then.to else { panic!("{f}") };
    assert!(!f.block(check).guest_start, "{f}");
    assert!(f.block(check).insts.iter().any(|&v| matches!(f.inst(v).op, Op::HostLoad { .. })), "{f}");
    assert_eq!(hooks(&f, "t_may"), (1, 1));
}

#[test]
fn a_jump_site_goes_to_its_target_which_starts_a_block() {
    // (add at +0, add at +4, ret at +8: the jump site before +4 goes to +8, which starts a block for it)
    let img = image(&[ADD_X0_1, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.skip", BASE, Point::Jump { pc: BASE + 4, to: BASE + 8 }, Hook::Callback, vec![])],
        &[(BASE, BASE + 8)],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    let target = f.blocks().find(|(_, b)| b.pc == BASE + 8 && b.guest_start).map(|(id, _)| id);
    let target = target.expect("+8 starts a block");
    let jumps = f.blocks().flat_map(|(_, b)| b.term.as_ref().unwrap().edges()).filter(|e| e.to == Dest::Block(target));
    assert_eq!(jumps.count(), 2, "the fall-through and the site's jump: {f}");
}

#[test]
fn code_after_an_instruction_that_ends_its_block_stops_the_lift() {
    // (after code on a ret would never run: an edit with one is refused, not dropped)
    let img = image(&[ADD_X0_1, RET]);
    let p = plan(&[(BASE, 2)]);
    let mut e = Edits::new();
    e.entry(BASE).or_default().after.insert(BASE + 4, vec![Stmt::Set(mir::Loc::X(1), edits::Expr::k64(1))]);
    match Program::new(&img, &p, &e).lift(BASE) {
        Err(Skip::Edit { pc, .. }) => assert_eq!(pc, BASE + 4),
        other => panic!("refused, not {other:?}"),
    }
}

#[test]
fn whether_an_edit_s_goto_target_is_an_entry_is_in_the_function_s_inputs() {
    // (the jump site's target, +0x10, past the function's own instructions: whether it is an entry decides its edge,
    // so the function's key changes with it though none of its own instructions goes there)
    let img = image(&[ADD_X0_1, ADD_X0_1, RET, RET, RET]);
    let p = plan(&[(BASE, 3)]);
    let e = edits_of(
        &img,
        &p,
        vec![site("t.skip", BASE, Point::Jump { pc: BASE + 4, to: BASE + 0x10 }, Hook::Callback, vec![])],
        &[(BASE, BASE + 0x10)],
    );
    let mut q = p.clone();
    q.entries.insert(BASE + 0x10);
    let (before, after) = (Program::new(&img, &p, &e).inputs(BASE), Program::new(&img, &q, &e).inputs(BASE));
    assert_ne!(before, after, "the target's entry status");
}

#[test]
fn the_rules_are_inline_with_their_value_read_once() {
    let img = image(&[ADD_X0_1, ADD_X0_1, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 4)]);
    let rule = |rule, value: &str| Hook::Rule { rule, value: value.into(), symbol: format!("hos_{value}") };
    let e = edits_of(
        &img,
        &p,
        vec![
            site(
                "t.mul",
                BASE,
                Point::After { pc: BASE },
                rule(Rule::MulF32, "mul"),
                vec![arg(RegClass::S, 0, ArgType::F32, "out"), arg(RegClass::S, 1, ArgType::F32, "in")],
            ),
            site(
                "t.scale",
                BASE,
                Point::After { pc: BASE + 4 },
                rule(Rule::ScaleF32, "scale"),
                vec![arg(RegClass::S, 2, ArgType::F32, "out")],
            ),
            site(
                "t.note",
                BASE,
                Point::Before { pc: BASE + 8 },
                rule(Rule::NoteU64, "note"),
                vec![arg(RegClass::X, 3, ArgType::U64, "what")],
            ),
        ],
        &[],
    );
    let f = lifted(&img, &p, &e, BASE).body;
    let text = f.to_string();
    for g in ["hos_mul", "hos_scale"] {
        assert_eq!(text.matches(&format!("host load i32 @{g}")).count(), 1, "{g} read once: {f}");
    }
    assert!(text.contains("host store @hos_note"), "{f}");
    assert!(!text.contains("host call"), "no callback: {f}");
    assert!(text.contains("fmul"), "{f}");
    assert_eq!(f.block_count(), 1, "straight-line, no branch: {f}");
}

#[test]
fn hooks_in_code_two_functions_share_go_in_each() {
    // (f0 runs into f1's body: the add at +4 is in both)
    let img = image(&[ADD_X0_1, ADD_X0_1, RET]);
    let mut p = plan(&[(BASE + 4, 2)]);
    p.entries.insert(BASE);
    p.functions.insert(BASE, cfg::plan::Function::from_pcs([BASE, BASE + 4, BASE + 8], BTreeSet::new()));
    let mut s = site("t.shared", BASE + 4, Point::After { pc: BASE + 4 }, Hook::Callback, vec![]);
    s.holders = vec![BASE, BASE + 4];
    let e = edits_of(&img, &p, vec![s], &[]);
    for entry in [BASE, BASE + 4] {
        let f = lifted(&img, &p, &e, entry).body;
        assert_eq!(hooks(&f, "t_shared"), (1, 1), "{f}");
    }
}

#[test]
fn a_wrap_site_lifts_its_function_under_the_host_s_wrapper() {
    // (the gameplay HUD's: the wrapper f_<entry> calls the host's function with the body f_1<entry>, which keeps the
    // function's own sites)
    let img = image(&[ADD_X0_1, ADD_X0_1, RET]);
    let p = plan(&[(BASE, 3)]);
    let wrap = site("t.wrap", BASE, Point::Wrap, Hook::Wrapper { host: "hos_test_wrap".into() }, vec![]);
    let entry = site("t.entry", BASE, Point::Entry { can_return: false }, Hook::Callback, vec![]);
    let e = edits_of(&img, &p, vec![wrap, entry], &[]);
    let l = lifted(&img, &p, &e, BASE);
    let w = l.wrapper.expect("a wrapper");
    assert!(w.to_string().contains(&format!("host call hos_test_wrap(ctx, @f_1{BASE:08x})")), "{w}");
    assert_eq!(hooks(&l.body, "t_entry"), (1, 1), "{}", l.body);
}

#[test]
fn an_entry_hook_asks_the_host_first_from_its_size_on() {
    let img = image(&[ADD_X0_1, RET]);
    let p = plan(&[(BASE, 2)]);
    let mut e = Edits::new();
    let hook = edits::entry_hooks::EntryHook { symbol: "memset".into(), least: 8 };
    e.entry(BASE).or_default().entry = edits::entry_hooks::code(&hook);
    let f = lifted(&img, &p, &e, BASE).body;
    let text = f.to_string();
    let gate = text.find("cmp uge").expect("the size gate");
    let call = text.find("host call entry_sym_memset(ctx)").expect("the hook");
    assert!(gate < call, "{f}");
}

/// The C harness of [`the_hooks_behave_as_the_old_c_did`]: the host's side of each site (flag, slot, a callback
/// that counts its calls and answers what the test says), and the checks, run against the lifted functions.
const HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef struct { uint64_t x[32], pc; uint8_t nzcv[4]; int halted; uint64_t v[32][2]; uint8_t rest[864 - 784]; } Ctx;
uint8_t a64_dirty[4096 + 4096 / 256];   /* (the marks and their summary: rt/a64.h A64_DIRTY_BYTES) */
static int answer, calls;
static uint64_t seen;
static int cb(Ctx *c) { calls++; seen = c->x[0]; return answer; }
static int cb_set(Ctx *c) { calls++; c->x[0] = 100; return 0; }
#define SITE(id, fn) volatile uint8_t hos_site_on_##id; int (*volatile hos_site_fn_##id)(Ctx *) = fn;
SITE(t_skip, cb) SITE(t_may, cb) SITE(t_take, cb) SITE(t_swap, cb_set) SITE(t_jump, cb) SITE(t_ret, cb)
volatile uint32_t hos_mul;
void f_80000000(Ctx *); void f_80000008(Ctx *); void f_80000014(Ctx *); void f_80000020(Ctx *);
void f_80000028(Ctx *); void f_80000034(Ctx *); void f_8000003c(Ctx *);
static int bad;
#define CHECK(what, cond) do { if (!(cond)) { printf("FAIL %s\n", what); bad = 1; } } while (0)
static uint64_t run(void (*f)(Ctx *), uint64_t x0, int on, int yes) {
    Ctx c; memset(&c, 0, sizeof c); c.x[0] = x0; calls = 0; answer = yes; seen = ~0ull;
    hos_site_on_t_skip = hos_site_on_t_may = hos_site_on_t_take = on;
    hos_site_on_t_swap = hos_site_on_t_jump = hos_site_on_t_ret = on;
    f(&c); return c.x[0];
}
int main(void) {
    /* entry, can_return: if (on && fn(c)) return; */
    CHECK("entry yes", run(f_80000000, 5, 1, 1) == 5 && calls == 1);
    CHECK("entry no", run(f_80000000, 5, 1, 0) == 6 && calls == 1);
    CHECK("entry off", run(f_80000000, 5, 0, 1) == 6 && calls == 0);
    /* allow at cbz x0: if (x0 == 0 && (!on || fn(c))) goto ret; */
    CHECK("allow asked, yes", run(f_80000008, 0, 1, 1) == 0 && calls == 1);
    CHECK("allow asked, no", run(f_80000008, 0, 1, 0) == 1 && calls == 1);
    CHECK("allow off", run(f_80000008, 0, 0, 0) == 0 && calls == 0);
    CHECK("allow not asked", run(f_80000008, 5, 1, 1) == 6 && calls == 0);
    /* branch at cbz x0: if (on && fn(c)) goto ret; then its own test */
    CHECK("branch yes", run(f_80000014, 5, 1, 1) == 5 && calls == 1);
    CHECK("branch no", run(f_80000014, 5, 1, 0) == 6 && calls == 1);
    CHECK("branch no, own test", run(f_80000014, 0, 1, 0) == 0 && calls == 1);
    /* replace the add: if (on) fn(c); else add */
    CHECK("replace on", run(f_80000020, 5, 1, 0) == 100 && calls == 1);
    CHECK("replace off", run(f_80000020, 5, 0, 0) == 6 && calls == 0);
    /* jump before the second add to the ret */
    CHECK("jump yes", run(f_80000028, 5, 1, 1) == 6 && calls == 1);
    CHECK("jump no", run(f_80000028, 5, 1, 0) == 7 && calls == 1);
    /* return: the hook after the body, seeing its result */
    CHECK("return", run(f_80000034, 5, 1, 0) == 6 && calls == 1 && seen == 6);
    /* mul_f32 after the add: s0 = s1 * value, unless the value is 0 */
    {
        Ctx c; memset(&c, 0, sizeof c); float three = 3.0f, two = 2.0f, out; uint32_t k;
        memcpy(&c.v[1][0], &three, 4); c.v[0][1] = 7; memcpy(&k, &two, 4); hos_mul = k;
        f_8000003c(&c); memcpy(&out, &c.v[0][0], 4);
        CHECK("mul on", out == 6.0f && c.v[0][1] == 0 && (c.v[0][0] >> 32) == 0);
        memset(&c, 0, sizeof c); c.v[0][0] = 0x1234; hos_mul = 0; f_8000003c(&c);
        CHECK("mul off", c.v[0][0] == 0x1234);
    }
    return bad;
}
"#;

#[test]
fn the_hooks_behave_as_the_old_c_did() {
    let Some(clang) = clang() else { return };
    if !(cfg!(target_arch = "x86_64") && cfg!(target_os = "linux")) {
        return;
    }
    let words = [
        ADD_X0_1, RET, // f1: entry can_return
        CBZ_X0_8, ADD_X0_1, RET, // f2: allow
        CBZ_X0_8, ADD_X0_1, RET, // f3: branch
        ADD_X0_1, RET, // f4: replace
        ADD_X0_1, ADD_X0_1, RET, // f5: jump
        ADD_X0_1, RET, // f6: return
        ADD_X0_1, RET, // f7: mul_f32
    ];
    let img = image(&words);
    let f = [BASE, BASE + 8, BASE + 0x14, BASE + 0x20, BASE + 0x28, BASE + 0x34, BASE + 0x3c];
    let p = plan(&[(f[0], 2), (f[1], 3), (f[2], 3), (f[3], 2), (f[4], 3), (f[5], 2), (f[6], 2)]);
    let mul = Hook::Rule { rule: Rule::MulF32, value: "mul".into(), symbol: "hos_mul".into() };
    let e = edits_of(
        &img,
        &p,
        vec![
            site("t.skip", f[0], Point::Entry { can_return: true }, Hook::Callback, vec![]),
            site("t.may", f[1], Point::Allow { pc: f[1] }, Hook::Callback, vec![]),
            site("t.take", f[2], Point::Branch { pc: f[2] }, Hook::Callback, vec![]),
            site("t.swap", f[3], Point::Replace { pc: f[3], callee: None }, Hook::Callback, vec![]),
            site("t.jump", f[4], Point::Jump { pc: f[4] + 4, to: f[4] + 8 }, Hook::Callback, vec![]),
            site("t.ret", f[5], Point::Return, Hook::Callback, vec![]),
            site(
                "t.mul",
                f[6],
                Point::After { pc: f[6] },
                mul,
                vec![arg(RegClass::S, 0, ArgType::F32, "out"), arg(RegClass::S, 1, ArgType::F32, "in")],
            ),
        ],
        &[(f[4], f[4] + 8)],
    );
    let opts = llvm::Options { polls: false, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let mut m = llvm::Module::new(opts);
    for &entry in &f {
        let mut l = Program::new(&img, &p, &e).lift(entry).unwrap();
        for g in l.functions_mut() {
            passes::simplify(g);
            g.verify().unwrap();
        }
        for g in l.functions() {
            m.add(g, llvm::Runs::default());
        }
    }
    let dir = std::env::temp_dir().join(format!("longshot-builder-run-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.ll"), m.finish()).unwrap();
    std::fs::write(dir.join("h.c"), HARNESS).unwrap();
    let exe = dir.join("t");
    let built = std::process::Command::new(clang)
        .args(["-O1", "-Wno-override-module"])
        .arg(dir.join("h.c"))
        .arg(dir.join("f.ll"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
}

// ---- a function split into pieces behaves as the whole function ----

/// The C harness of [`a_split_function_runs_as_the_whole_one`]: the whole function and its split copies run from the
/// same registers, and every register and flag compared after.
const SPLIT_HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef struct { uint64_t x[32], pc; uint8_t nzcv[4]; int halted; uint64_t v[32][2]; uint8_t rest[856 - 784]; uint32_t poll, piece; } Ctx;
uint8_t a64_dirty[4096 + 4096 / 256];   /* (the marks and their summary: rt/a64.h A64_DIRTY_BYTES) */
void a64_poll_cur(void) {}
void f_80000000(Ctx *);
SPLITS
int main(void) {
    int bad = 0;
    for (unsigned k = 0; k < sizeof splits / sizeof *splits; k++)
        for (uint64_t x0 = 0; x0 < 9; x0++)
            for (uint64_t x1 = 0; x1 < 3; x1++) {
                Ctx a, b; memset(&a, 0, sizeof a); a.x[0] = x0; a.x[1] = x1; a.x[3] = 100; b = a;
                f_80000000(&a); splits[k](&b); a.piece = b.piece = 0;
                if (memcmp(&a, &b, sizeof a)) { printf("FAIL split %u x0=%llu x1=%llu\n", k, (unsigned long long)x0, (unsigned long long)x1); bad = 1; }
            }
    return bad;
}
"#;

#[test]
fn a_split_function_runs_as_the_whole_one() {
    // (cbz x0 to the end; a loop of three blocks: add x1, x1, #1; tbz x1, #0 over an add x3, x3, #1; subs x0, x0, #1;
    // b.ne back; then add x2, x2, x1; ret)
    let words = [0xb400_00c0, 0x9100_0421, 0x3600_0041, 0x9100_0463, 0xf100_0400, 0x54ff_ff81, 0x8b01_0042, RET];
    let img = image(&words);
    let p = plan(&[(BASE, 8)]);
    let mut whole = Program::new(&img, &p, &NONE).lift(BASE).unwrap().body;
    passes::simplify(&mut whole);
    // (cut at every size from a block a piece to a few: pieces entered at one block and at several)
    let opts = llvm::Options { polls: true, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let mut m = llvm::Module::new(opts);
    m.add(&whole, llvm::Runs::default());
    let (mut names, mut multi, mut most) = (Vec::new(), false, 0);
    for size in 1..=12 {
        let mut copy = whole.clone();
        copy.set_symbol(format!("t_split{size}"));
        let pieces = passes::split(copy, passes::SplitOptions { over: 1, piece: size });
        for f in &pieces {
            f.verify().unwrap_or_else(|e| panic!("{e}\n{f}"));
            m.add(f, llvm::Runs::default());
        }
        multi |= pieces.iter().any(|f| f.entries.len() > 1);
        most = most.max(pieces.len());
        names.push(format!("t_split{size}"));
    }
    assert!(
        most >= 6 && multi,
        "a piece a block ({most} functions at most), and a piece entered at two blocks ({multi})"
    );
    let text = m.finish();
    assert!(text.contains("define internal void @t_split1.p1(") && text.contains("musttail call void @t_split1.p"));
    let decls: String = names.iter().map(|n| format!("void {n}(Ctx *);\n")).collect();
    let table = format!("{decls}static void (*const splits[])(Ctx *) = {{{}}};", names.join(", "));
    let harness = SPLIT_HARNESS.replace("SPLITS", &table);
    let Some(clang) = clang() else { return };
    if !(cfg!(target_arch = "x86_64") && cfg!(target_os = "linux")) {
        return;
    }
    let dir = std::env::temp_dir().join(format!("longshot-builder-split-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.ll"), text).unwrap();
    std::fs::write(dir.join("h.c"), harness).unwrap();
    let exe = dir.join("t");
    let built = std::process::Command::new(clang)
        .args(["-O1", "-Wno-override-module"])
        .arg(dir.join("h.c"))
        .arg(dir.join("f.ll"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
}

// ---- more sites' contracts, run: the rules' gates and values, a replaced call while on, the entry hook's size
// boundary, two sites at one instruction, a callback's flags ----

/// The C harness of [`more_sites_behave_as_their_contracts_say`].
const MORE_HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef struct { uint64_t x[32], pc; uint8_t nzcv[4]; int halted; uint64_t v[32][2]; uint8_t rest[864 - 784]; } Ctx;
uint8_t a64_dirty[4096 + 4096 / 256];   /* (the marks and their summary: rt/a64.h A64_DIRTY_BYTES) */
static int answer, calls, hook_calls;
static char order[8];
static uint64_t seen_callee, seen_lr;
volatile uint32_t hos_scale;
volatile uint64_t hos_note;
_Thread_local uint64_t hos_site_callee;
void f_80000000(Ctx *); void f_80000008(Ctx *); void f_80000010(Ctx *); void f_80000018(Ctx *);
void f_80000020(Ctx *); void f_80000028(Ctx *); void f_80000034(Ctx *);
/* the replaced bl's callback: what it is told, then the call itself, as a callback makes it */
static int cb_call(Ctx *c) { calls++; seen_callee = hos_site_callee; seen_lr = c->x[30]; f_80000020(c); return 0; }
static int cb_pre(Ctx *c) { (void)c; strcat(order, "p"); return 0; }
static int cb_take(Ctx *c) { (void)c; strcat(order, "t"); return answer; }
static int cb_flags(Ctx *c) { calls++; c->nzcv[1] = 1; return 0; }   /* (Z set: the b.eq after it is taken) */
int entry_sym_memset(Ctx *c) { (void)c; hook_calls++; return 1; }
#define SITE(id, fn) volatile uint8_t hos_site_on_##id; int (*volatile hos_site_fn_##id)(Ctx *) = fn;
SITE(t_call, cb_call) SITE(t_pre, cb_pre) SITE(t_take, cb_take) SITE(t_flags, cb_flags)
static int bad;
#define CHECK(what, cond) do { if (!(cond)) { printf("FAIL %s\n", what); bad = 1; } } while (0)
static Ctx run(void (*f)(Ctx *), uint64_t x0, uint64_t x2, int on, int yes) {
    Ctx c; memset(&c, 0, sizeof c); c.x[0] = x0; c.x[2] = x2; calls = hook_calls = 0; answer = yes; order[0] = 0;
    seen_callee = seen_lr = ~0ull;
    hos_site_on_t_call = hos_site_on_t_pre = hos_site_on_t_take = hos_site_on_t_flags = on;
    f(&c); return c;
}
int main(void) {
    /* scale_f32 after the add: s0 *= value, unless the value is 0 or 1.0, when V0 keeps all of its 16 bytes */
    {
        Ctx c; memset(&c, 0, sizeof c); float three = 3.0f, two = 2.0f, one = 1.0f, out; uint32_t k;
        memcpy(&c.v[0][0], &three, 4); c.v[0][1] = 7; memcpy(&k, &two, 4); hos_scale = k;
        f_80000000(&c); memcpy(&out, &c.v[0][0], 4);
        CHECK("scale on", out == 6.0f && c.v[0][1] == 0);
        memset(&c, 0, sizeof c); memcpy(&c.v[0][0], &three, 4); c.v[0][1] = 7; memcpy(&k, &one, 4); hos_scale = k;
        f_80000000(&c); memcpy(&out, &c.v[0][0], 4);
        CHECK("scale 1.0 is off", out == 3.0f && c.v[0][1] == 7);
        memset(&c, 0, sizeof c); memcpy(&c.v[0][0], &three, 4); c.v[0][1] = 7; hos_scale = 0;
        f_80000000(&c);
        CHECK("scale 0 is off", c.v[0][1] == 7);
    }
    /* note_u64 after the add: the value noted is x0 after it */
    { Ctx c = run(f_80000008, 5, 0, 1, 0); CHECK("note", hos_note == 6 && c.x[0] == 6); }
    /* a replaced bl, on: x30 its return address, hos_site_callee the function it calls, and the callback's call runs */
    { Ctx c = run(f_80000010, 5, 0, 1, 0);
      CHECK("replaced bl on", calls == 1 && seen_callee == 0x80000020 && seen_lr == 0x80000014 && c.x[0] == 15); }
    { Ctx c = run(f_80000010, 5, 0, 0, 0); CHECK("replaced bl off", calls == 0 && c.x[0] == 15); }
    /* memset's entry hook from 8 bytes: 7 runs the function, exactly 8 asks the host (which answers: done) */
    { Ctx c = run(f_80000018, 5, 7, 1, 0); CHECK("entry hook under its size", hook_calls == 0 && c.x[0] == 6); }
    { Ctx c = run(f_80000018, 5, 8, 1, 0); CHECK("entry hook at its size", hook_calls == 1 && c.x[0] == 5); }
    /* a before site and a branch site at one cbz: the before's first, then the branch's */
    { Ctx c = run(f_80000028, 5, 0, 1, 1); CHECK("before then branch, taken", !strcmp(order, "pt") && c.x[0] == 5); }
    { Ctx c = run(f_80000028, 5, 0, 1, 0); CHECK("before then branch, not", !strcmp(order, "pt") && c.x[0] == 6); }
    /* a callback that sets Z before a b.eq: the branch reads it */
    { Ctx c = run(f_80000034, 5, 0, 1, 0); CHECK("callback's flags read", calls == 1 && c.x[0] == 5); }
    { Ctx c = run(f_80000034, 5, 0, 0, 0); CHECK("callback off", calls == 0 && c.x[0] == 6); }
    return bad;
}
"#;

#[test]
fn more_sites_behave_as_their_contracts_say() {
    let Some(clang) = clang() else { return };
    if !(cfg!(target_arch = "x86_64") && cfg!(target_os = "linux")) {
        return;
    }
    const ADD_X0_10: u32 = 0x9100_2800; // add x0, x0, #10
    const BL_FWD_16: u32 = 0x9400_0004; // bl #16
    const BEQ_8: u32 = 0x5400_0040; // b.eq #8
    let words = [
        ADD_X0_1, RET, // 0x00: scale_f32 after the add
        ADD_X0_1, RET, // 0x08: note_u64 after the add
        BL_FWD_16, RET, // 0x10: a replaced bl of 0x20
        ADD_X0_1, RET, // 0x18: memset's entry hook
        ADD_X0_10, RET, // 0x20: what the bl calls
        CBZ_X0_8, ADD_X0_1, RET, // 0x28: a before and a branch site at the cbz
        BEQ_8, ADD_X0_1, RET, // 0x34: a callback setting Z before the b.eq
    ];
    let img = image(&words);
    let fs = [(0x00, 2), (0x08, 2), (0x10, 2), (0x18, 2), (0x20, 2), (0x28, 3), (0x34, 3)];
    let p = plan(&fs.map(|(o, n)| (BASE + o, n)));
    let scale = Hook::Rule { rule: Rule::ScaleF32, value: "scale".into(), symbol: "hos_scale".into() };
    let note = Hook::Rule { rule: Rule::NoteU64, value: "note".into(), symbol: "hos_note".into() };
    let mut e = edits_of(
        &img,
        &p,
        vec![
            site("t.scale", BASE, Point::After { pc: BASE }, scale, vec![arg(RegClass::S, 0, ArgType::F32, "out")]),
            site(
                "t.note",
                BASE + 8,
                Point::After { pc: BASE + 8 },
                note,
                vec![arg(RegClass::X, 0, ArgType::U64, "what")],
            ),
            site(
                "t.call",
                BASE + 0x10,
                Point::Replace { pc: BASE + 0x10, callee: Some(BASE + 0x20) },
                Hook::Callback,
                vec![],
            ),
            site("t.pre", BASE + 0x28, Point::Before { pc: BASE + 0x28 }, Hook::Callback, vec![]),
            site("t.take", BASE + 0x28, Point::Branch { pc: BASE + 0x28 }, Hook::Callback, vec![]),
            site("t.flags", BASE + 0x34, Point::Before { pc: BASE + 0x34 }, Hook::Callback, vec![]),
        ],
        &[],
    );
    let hook = edits::entry_hooks::EntryHook { symbol: "memset".into(), least: 8 };
    e.entry(BASE + 0x18).or_default().entry = edits::entry_hooks::code(&hook);
    let opts = llvm::Options { polls: false, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let mut m = llvm::Module::new(opts);
    for &(o, _) in &fs {
        let mut l = Program::new(&img, &p, &e).lift(BASE + o).unwrap();
        for g in l.functions_mut() {
            passes::simplify(g);
            g.verify().unwrap();
        }
        for g in l.functions() {
            m.add(g, llvm::Runs::default());
        }
    }
    let dir = std::env::temp_dir().join(format!("longshot-builder-more-sites-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.ll"), m.finish()).unwrap();
    std::fs::write(dir.join("h.c"), MORE_HARNESS).unwrap();
    let exe = dir.join("t");
    let built = std::process::Command::new(clang)
        .args(["-O1", "-Wno-override-module"])
        .arg(dir.join("h.c"))
        .arg(dir.join("f.ll"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
}

// ---- LONGSHOT_FP_NATIVE comparisons and ToInt match exact semantics on real x86-64 hardware ----

const FP_NATIVE_HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#if defined(__x86_64__) || defined(_M_X64)
#include <immintrin.h>
#endif

typedef struct {
    uint64_t x[32], pc;
    uint8_t nzcv[4];
    int halted;
    uint64_t v[32][2];
    uint64_t tpidr, tpidrro, fpcr, fpsr;
    uint8_t rest[864 - 816];
} Ctx;

uint8_t a64_dirty[4096];

static void set_daz_ftz(uint64_t fpcr) {
#if defined(__x86_64__) || defined(_M_X64)
    unsigned m = _mm_getcsr();
    m = (fpcr >> 24 & 1) ? (m | 0x8040u) : (m & ~0x8040u);
    _mm_setcsr(m);
#else
    (void)fpcr;
#endif
}

static unsigned save_mxcsr(void) {
#if defined(__x86_64__) || defined(_M_X64)
    return _mm_getcsr();
#else
    return 0;
#endif
}

static void restore_mxcsr(unsigned m) {
#if defined(__x86_64__) || defined(_M_X64)
    _mm_setcsr(m);
#else
    (void)m;
#endif
}

DECLS

/* (below SSE4.1 LLVM rounds to even through the C library, and Windows' has no such function; nearbyint is it under
   MXCSR's rounding to nearest, which nothing here changes) */
float nearbyintf(float);
double nearbyint(double);
float roundevenf(float x) { return nearbyintf(x); }
double roundeven(double x) { return nearbyint(x); }

static int bad = 0;

static void check_one(unsigned idx, const char *name, const Ctx *init, uint64_t fpcr) {
    Ctx a = *init, b = *init;
    a.fpcr = b.fpcr = fpcr;
    unsigned saved = save_mxcsr();
    set_daz_ftz(0);
    exact_fns[idx](&a);
    set_daz_ftz(fpcr);
    native_fns[idx](&b);
    restore_mxcsr(saved);
    if (memcmp(&a, &b, sizeof a) != 0) {
        printf("FAIL %s fz=%d: nzcv %d%d%d%d vs %d%d%d%d, x0 %llx vs %llx, v0 %016llx:%016llx vs %016llx:%016llx\n",
               name, (int)(fpcr >> 24 & 1),
               a.nzcv[0], a.nzcv[1], a.nzcv[2], a.nzcv[3],
               b.nzcv[0], b.nzcv[1], b.nzcv[2], b.nzcv[3],
               (unsigned long long)a.x[0], (unsigned long long)b.x[0],
               (unsigned long long)a.v[0][1], (unsigned long long)a.v[0][0],
               (unsigned long long)b.v[0][1], (unsigned long long)b.v[0][0]);
        bad = 1;
    }
}

static uint64_t pack4s(uint32_t a, uint32_t b, uint32_t c, uint32_t d, uint64_t *hi) {
    *hi = ((uint64_t)d << 32) | c;
    return ((uint64_t)b << 32) | a;
}

static void run_native(unsigned idx, Ctx *c, uint64_t fpcr) {
    c->fpcr = fpcr;
    unsigned saved = save_mxcsr();
    set_daz_ftz(fpcr);
    native_fns[idx](c);
    restore_mxcsr(saved);
}

int main(void) {
    const uint32_t f32s[] = {
        0x00000000u, 0x80000000u, /* +0.0, -0.0 */
        0x00000001u, 0x80000001u, /* +min_sub, -min_sub */
        0x007fffffu, 0x807fffffu, /* +max_sub, -max_sub */
        0x00800000u, 0x80800000u, /* +min_norm, -min_norm */
        0x3f000000u, 0xbf000000u, /* +0.5, -0.5 */
        0x3f800000u, 0xbf800000u, /* +1.0, -1.0 */
        0x4f000000u, 0xcf000000u, /* +2^31 (INT32_MAX+1), -2^31 (INT32_MIN) */
        0x4f800000u, 0x4effffffu, /* +2^32 (UINT32_MAX+1), largest float < 2^31 */
        0x7f800000u, 0xff800000u, /* +inf, -inf */
        0x7fc00001u, 0xffc00002u, /* +qNaN, -qNaN */
        0x7f800001u, 0xff800002u, /* +sNaN, -sNaN */
    };
    const uint64_t f64s[] = {
        0x0000000000000000ULL, 0x8000000000000000ULL,
        0x0000000000000001ULL, 0x8000000000000001ULL,
        0x000fffffffffffffULL, 0x800fffffffffffffULL,
        0x0010000000000000ULL, 0x8010000000000000ULL,
        0x3ff0000000000000ULL, 0xbff0000000000000ULL,
        0x43e0000000000000ULL, 0xc3e0000000000000ULL, /* +2^63, -2^63 */
        0x43f0000000000000ULL, 0x7ff0000000000000ULL, /* +2^64, +inf */
        0xfff0000000000000ULL, 0x7ff8000000000001ULL, /* -inf, +qNaN */
        0x7ff0000000000001ULL, 0xfff8000000000002ULL, /* +sNaN, -qNaN */
    };
    const uint16_t f16s[] = {
        0x0000u, 0x8000u, 0x0001u, 0x8001u, 0x03ffu, 0x83ffu,
        0x0400u, 0x8400u, 0x3c00u, 0xbc00u, 0x7c00u, 0xfc00u, 0x7e01u, 0x7c01u,
    };
    const unsigned nf32 = sizeof f32s / sizeof *f32s;
    const unsigned nf64 = sizeof f64s / sizeof *f64s;
    const unsigned nf16 = sizeof f16s / sizeof *f16s;
    const uint64_t fpcrs[2] = { 0, 1ULL << 24 };

    /* 1. Compare exact vs native across all f32/f64/f16 pairs under FZ=0 and FZ=1 */
    for (int fz = 0; fz < 2; fz++) {
        uint64_t fpcr = fpcrs[fz];
        for (unsigned i = 0; i < nf32; i++) {
            for (unsigned j = 0; j < nf32; j++) {
                Ctx init; memset(&init, 0, sizeof init);
                init.nzcv[1] = (uint8_t)(i & 1);
                init.v[1][0] = f32s[i];
                init.v[2][0] = f32s[j];
                /* scalar f32 compares: indices 0..5 */
                for (unsigned k = 0; k < 6; k++) check_one(k, names[k], &init, fpcr);
                /* 4s SIMD compares: indices 12..21 */
                init.v[1][0] = pack4s(f32s[i], f32s[j], f32s[(i + 3) % nf32], f32s[(j + 5) % nf32], &init.v[1][1]);
                init.v[2][0] = pack4s(f32s[j], f32s[i], f32s[(j + 1) % nf32], f32s[(i + 7) % nf32], &init.v[2][1]);
                for (unsigned k = 12; k < 22; k++) check_one(k, names[k], &init, fpcr);
            }
            /* f32 ToInt (scalar & 4s): indices 22..35 */
            Ctx init; memset(&init, 0, sizeof init);
            init.v[1][0] = pack4s(f32s[i], f32s[(i + 2) % nf32], f32s[(i + 4) % nf32], f32s[(i + 6) % nf32], &init.v[1][1]);
            for (unsigned k = 22; k < 36; k++) check_one(k, names[k], &init, fpcr);
        }
        for (unsigned i = 0; i < nf64; i++) {
            for (unsigned j = 0; j < nf64; j++) {
                Ctx init; memset(&init, 0, sizeof init);
                init.v[1][0] = f64s[i]; init.v[1][1] = f64s[(i + 3) % nf64];
                init.v[2][0] = f64s[j]; init.v[2][1] = f64s[(j + 5) % nf64];
                /* f64 compares: indices 6..11 */
                for (unsigned k = 6; k < 12; k++) check_one(k, names[k], &init, fpcr);
            }
            /* f64 ToInt: indices 36..37 */
            Ctx init; memset(&init, 0, sizeof init);
            init.v[1][0] = f64s[i];
            check_one(36, names[36], &init, fpcr);
            check_one(37, names[37], &init, fpcr);
        }
        for (unsigned i = 0; i < nf16; i++) {
            for (unsigned j = 0; j < nf16; j++) {
                Ctx init; memset(&init, 0, sizeof init);
                init.v[1][0] = (uint64_t)f16s[i] | ((uint64_t)f16s[j] << 16) | ((uint64_t)f16s[(i + 1) % nf16] << 32) | ((uint64_t)f16s[(j + 1) % nf16] << 48);
                init.v[2][0] = (uint64_t)f16s[j] | ((uint64_t)f16s[i] << 16) | ((uint64_t)f16s[(j + 2) % nf16] << 32) | ((uint64_t)f16s[(i + 2) % nf16] << 48);
                /* f16 compares: indices 38..41 */
                for (unsigned k = 38; k < 42; k++) check_one(k, names[k], &init, fpcr);
            }
        }
    }

    /* 2. Ground-truth ARM64 subnormal & edge assertions */
    {
        /* fcmp s1, #0.0 (idx 1): +subnormal -> GT (0010) with FZ=0, EQ (0110) with FZ=1 */
        Ctx c; memset(&c, 0, sizeof c); c.v[1][0] = 0x00000001u;
        run_native(1, &c, 0);
        if (c.nzcv[0] != 0 || c.nzcv[1] != 0 || c.nzcv[2] != 1 || c.nzcv[3] != 0) { printf("FAIL fcmp +sub FZ=0\n"); bad = 1; }
        run_native(1, &c, 1ULL << 24);
        if (c.nzcv[0] != 0 || c.nzcv[1] != 1 || c.nzcv[2] != 1 || c.nzcv[3] != 0) { printf("FAIL fcmp +sub FZ=1\n"); bad = 1; }
        /* -subnormal -> LT (1000) with FZ=0, EQ (0110) with FZ=1 */
        c.v[1][0] = 0x80000001u;
        run_native(1, &c, 0);
        if (c.nzcv[0] != 1 || c.nzcv[1] != 0 || c.nzcv[2] != 0 || c.nzcv[3] != 0) { printf("FAIL fcmp -sub FZ=0\n"); bad = 1; }
        run_native(1, &c, 1ULL << 24);
        if (c.nzcv[0] != 0 || c.nzcv[1] != 1 || c.nzcv[2] != 1 || c.nzcv[3] != 0) { printf("FAIL fcmp -sub FZ=1\n"); bad = 1; }
        /* fcmp h1, #0.0 (idx 39): +f16_sub -> GT (0010) under BOTH FZ=0 and FZ=1 (halves never flushed) */
        c.v[1][0] = 0x0001u;
        for (int fz = 0; fz < 2; fz++) {
            run_native(39, &c, fpcrs[fz]);
            if (c.nzcv[0] != 0 || c.nzcv[1] != 0 || c.nzcv[2] != 1 || c.nzcv[3] != 0) { printf("FAIL fcmp h1 +sub fz=%d\n", fz); bad = 1; }
        }
        /* fcmeq v0.4s, v1.4s, #0.0 (idx 17): [+sub, -sub, +min_norm, qNaN] */
        memset(&c, 0, sizeof c);
        c.v[1][0] = pack4s(0x00000001u, 0x80000001u, 0x00800000u, 0x7fc00001u, &c.v[1][1]);
        run_native(17, &c, 0);
        if (c.v[0][0] != 0 || c.v[0][1] != 0) { printf("FAIL fcmeq 4s FZ=0\n"); bad = 1; }
        run_native(17, &c, 1ULL << 24);
        if (c.v[0][0] != 0xffffffffffffffffULL || c.v[0][1] != 0) { printf("FAIL fcmeq 4s FZ=1\n"); bad = 1; }
        /* fcvtms w0, s1 (idx 31): -sub -> -1 (0xffffffff) with FZ=0, 0 with FZ=1 */
        memset(&c, 0, sizeof c); c.v[1][0] = 0x80000001u;
        run_native(31, &c, 0);
        if (c.x[0] != 0xffffffffu) { printf("FAIL fcvtms -sub FZ=0: %llx\n", (unsigned long long)c.x[0]); bad = 1; }
        run_native(31, &c, 1ULL << 24);
        if (c.x[0] != 0) { printf("FAIL fcvtms -sub FZ=1: %llx\n", (unsigned long long)c.x[0]); bad = 1; }
        /* fcvtps w0, s1 (idx 32): +sub -> 1 with FZ=0, 0 with FZ=1 */
        memset(&c, 0, sizeof c); c.v[1][0] = 0x00000001u;
        run_native(32, &c, 0);
        if (c.x[0] != 1) { printf("FAIL fcvtps +sub FZ=0: %llx\n", (unsigned long long)c.x[0]); bad = 1; }
        run_native(32, &c, 1ULL << 24);
        if (c.x[0] != 0) { printf("FAIL fcvtps +sub FZ=1: %llx\n", (unsigned long long)c.x[0]); bad = 1; }
        /* fcvtzs w0, s1 (idx 22) & fcvtmu w0, s1 (idx 30) on -sub: 0 under both FZ=0 and FZ=1 */
        memset(&c, 0, sizeof c); c.v[1][0] = 0x80000001u;
        for (int fz = 0; fz < 2; fz++) {
            run_native(22, &c, fpcrs[fz]);
            if (c.x[0] != 0) { printf("FAIL fcvtzs -sub fz=%d\n", fz); bad = 1; }
            run_native(30, &c, fpcrs[fz]);
            if (c.x[0] != 0) { printf("FAIL fcvtmu -sub fz=%d\n", fz); bad = 1; }
        }
    }
    return bad;
}
"#;

/// The x86-64 levels this CPU runs, lowest first: the baseline always, v2 and v3 where the CPU has every feature LLVM
/// gives the level (LAHF/SAHF, which std does not detect, read from CPUID: leaf 0x8000_0001, ECX bit 0).
#[cfg(target_arch = "x86_64")]
fn host_levels() -> Vec<&'static str> {
    use std::arch::is_x86_feature_detected as has;
    use std::arch::x86_64::__cpuid;
    let lahf_sahf = __cpuid(0x8000_0000).eax >= 0x8000_0001 && __cpuid(0x8000_0001).ecx & 1 != 0;
    let v2 = lahf_sahf
        && has!("cmpxchg16b")
        && has!("popcnt")
        && has!("sse3")
        && has!("ssse3")
        && has!("sse4.1")
        && has!("sse4.2");
    let v3 = v2
        && has!("avx")
        && has!("avx2")
        && has!("bmi1")
        && has!("bmi2")
        && has!("f16c")
        && has!("fma")
        && has!("lzcnt")
        && has!("movbe")
        && has!("xsave");
    let mut levels = vec!["x86-64"];
    levels.extend(v2.then_some("x86-64-v2"));
    levels.extend(v3.then_some("x86-64-v3"));
    levels
}

#[cfg(not(target_arch = "x86_64"))]
fn host_levels() -> Vec<&'static str> {
    Vec::new()
}

#[test]
fn fp_native_comparisons_and_to_int_match_exact_under_both_fz() {
    let cases: &[(u32, &str)] = &[
        // 0..6: scalar f32 compares
        (0x1e22_2020, "fcmp s1, s2"),
        (0x1e20_2028, "fcmp s1, #0.0"),
        (0x1e22_2030, "fcmpe s1, s2"),
        (0x1e20_2038, "fcmpe s1, #0.0"),
        (0x1e22_0425, "fccmp s1, s2, #5, eq"),
        (0x1e22_1435, "fccmpe s1, s2, #5, ne"),
        // 6..12: f64 compares (scalar & vector)
        (0x1e62_2020, "fcmp d1, d2"),
        (0x1e60_2028, "fcmp d1, #0.0"),
        (0x4e62_e420, "fcmeq v0.2d, v1.2d, v2.2d"),
        (0x6e62_ec20, "facge v0.2d, v1.2d, v2.2d"),
        (0x4ee0_d820, "fcmeq v0.2d, v1.2d, #0.0"),
        (0x4ee0_e820, "fcmlt v0.2d, v1.2d, #0.0"),
        // 12..22: 4s SIMD compares
        (0x4e22_e420, "fcmeq v0.4s, v1.4s, v2.4s"),
        (0x6e22_e420, "fcmge v0.4s, v1.4s, v2.4s"),
        (0x6ea2_e420, "fcmgt v0.4s, v1.4s, v2.4s"),
        (0x6e22_ec20, "facge v0.4s, v1.4s, v2.4s"),
        (0x6ea2_ec20, "facgt v0.4s, v1.4s, v2.4s"),
        (0x4ea0_d820, "fcmeq v0.4s, v1.4s, #0.0"),
        (0x6ea0_c820, "fcmge v0.4s, v1.4s, #0.0"),
        (0x4ea0_c820, "fcmgt v0.4s, v1.4s, #0.0"),
        (0x6ea0_d820, "fcmle v0.4s, v1.4s, #0.0"),
        (0x4ea0_e820, "fcmlt v0.4s, v1.4s, #0.0"),
        // 22..36: f32 ToInt (scalar, fixed-point, vector)
        (0x1e38_0020, "fcvtzs w0, s1"),
        (0x1e39_0020, "fcvtzu w0, s1"),
        (0x1e18_e020, "fcvtzs w0, s1, #8"),
        (0x1e19_e020, "fcvtzu w0, s1, #8"),
        (0x1e20_0020, "fcvtns w0, s1"),
        (0x1e21_0020, "fcvtnu w0, s1"),
        (0x1e24_0020, "fcvtas w0, s1"),
        (0x1e25_0020, "fcvtau w0, s1"),
        (0x1e31_0020, "fcvtmu w0, s1"),
        (0x1e30_0020, "fcvtms w0, s1"),
        (0x1e28_0020, "fcvtps w0, s1"),
        (0x1e29_0020, "fcvtpu w0, s1"),
        (0x4ea1_b820, "fcvtzs v0.4s, v1.4s"),
        (0x6ea1_b820, "fcvtzu v0.4s, v1.4s"),
        // 36..38: f64 ToInt
        (0x9e78_0020, "fcvtzs x0, d1"),
        (0x9e79_0020, "fcvtzu x0, d1"),
        // 38..42: f16 compares
        (0x1ee2_2020, "fcmp h1, h2"),
        (0x1ee0_2028, "fcmp h1, #0.0"),
        (0x0e42_2420, "fcmeq v0.4h, v1.4h, v2.4h"),
        (0x0ef8_d820, "fcmeq v0.4h, v1.4h, #0.0"),
    ];
    let opts = llvm::Options { polls: false, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let (mut m_exact, mut m_native) = (llvm::Module::new(opts), llvm::Module::new(opts));
    let mut decls = String::new();
    let (mut exact_list, mut native_list, mut name_list) = (Vec::new(), Vec::new(), Vec::new());
    for (k, &(w, desc)) in cases.iter().enumerate() {
        let mut exact = single(w, BASE + 4 * k as u64).unwrap_or_else(|| panic!("{desc} ({w:08x}) did not lift"));
        let mut nat = exact.clone();
        exact.set_symbol(format!("exact_{k}"));
        nat.set_symbol(format!("native_{k}"));
        sem::native(&mut nat);
        passes::simplify(&mut exact);
        passes::simplify(&mut nat);
        exact.verify().unwrap();
        nat.verify().unwrap();
        m_exact.add(&exact, llvm::Runs::default());
        m_native.add(&nat, llvm::Runs::default());
        decls.push_str(&format!("void exact_{k}(Ctx *); void native_{k}(Ctx *);\n"));
        exact_list.push(format!("exact_{k}"));
        native_list.push(format!("native_{k}"));
        name_list.push(format!("{desc:?}"));
    }
    let ir_exact = m_exact.finish();
    let ir_native = m_native.finish();
    // (native calls a compare helper only for what the compiler knows: its tests go through is.constant (sem's own
    // test holds every one of them to it; a scalar comparison's two helpers share one test))
    let calls = |ir: &str| ir.lines().filter(|l| l.contains("call ") && l.contains("@lifter.fp.cmp.")).count();
    let known = |ir: &str| ir.lines().filter(|l| l.contains("call i1 @llvm.is.constant.i1(")).count();
    assert!(calls(&ir_exact) > 0 && known(&ir_exact) == 0, "exact IR calls compare helpers on a run-time test");
    assert!(known(&ir_native) > 0 && calls(&ir_native) == calls(&ir_exact), "native IR keeps them for known values");
    assert!(!ir_exact.contains("lifter.fp.toint.i32.s.0.zero"), "FCVTZS needs no helper");
    assert!(!ir_exact.contains("lifter.fp.toint.i32.u.0.floor"), "FCVTMU needs no helper");
    assert!(ir_native.contains("call i32 @lifter.fp.toint.i32.s.0.floor"), "FCVTMS keeps its helper call");
    assert!(ir_native.contains("call i32 @lifter.fp.toint.i32.s.0.ceil"), "FCVTPS keeps its helper call");

    let Some(clang) = clang() else { return };
    if !cfg!(target_arch = "x86_64") {
        return;
    }
    decls.push_str(&format!("static void (*const exact_fns[])(Ctx *) = {{{}}};\n", exact_list.join(", ")));
    decls.push_str(&format!("static void (*const native_fns[])(Ctx *) = {{{}}};\n", native_list.join(", ")));
    decls.push_str(&format!("static const char *const names[] = {{{}}};\n", name_list.join(", ")));
    let harness = FP_NATIVE_HARNESS.replace("DECLS", &decls);
    let dir = std::env::temp_dir().join(format!("longshot-builder-fp-native-cmp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("exact.ll"), &ir_exact).unwrap();
    std::fs::write(dir.join("native.ll"), &ir_native).unwrap();
    std::fs::write(dir.join("h.c"), &harness).unwrap();
    for arch in host_levels() {
        let exe = dir.join(format!("t-{arch}{}", if cfg!(windows) { ".exe" } else { "" }));
        let mut cmd = std::process::Command::new(clang);
        cmd.args(["-O2", &format!("-march={arch}"), "-Wno-override-module"])
            .arg(dir.join("h.c"))
            .arg(dir.join("exact.ll"))
            .arg(dir.join("native.ll"))
            .arg("-o")
            .arg(&exe);
        if !cfg!(windows) {
            cmd.arg("-lm");
        }
        let built = cmd.output().unwrap();
        assert!(built.status.success(), "{arch}: {}", String::from_utf8_lossy(&built.stderr));
        let ran = std::process::Command::new(&exe).output().unwrap();
        assert!(ran.status.success(), "{arch}: {}", String::from_utf8_lossy(&ran.stdout));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- a native operation on each side of an MSR FPCR sees the flush of its own side, compiled at -O2 ----

/// The C harness of [`an_operation_after_an_fpcr_write_is_not_the_one_before_it`]: the hook as the host's
/// (host/hos_thread.c), and each comparing function run with a positive subnormal in s1, FZ clear, and FZ in x2; the
/// multiplying one with FZ set and 0 in x2.
const FPCR_WRITE_HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <immintrin.h>
typedef struct {
    uint64_t x[32], pc;
    uint8_t nzcv[4];
    int halted;
    uint64_t v[32][2];
    uint64_t tpidr, tpidrro, fpcr, fpsr;
    uint8_t rest[864 - 816];
} Ctx;
uint8_t a64_dirty[4096];
void a64_fpn_mxcsr(uint64_t fpcr) {
    unsigned m = _mm_getcsr();
    _mm_setcsr((fpcr >> 24 & 1) ? (m | 0x8040u) : (m & ~0x8040u));
}
void in_block(Ctx *); void f_80000000(Ctx *); void arith_in_block(Ctx *);
int main(void) {
    static void (*const fns[])(Ctx *) = {in_block, f_80000000};
    static const char *const names[] = {"in one block", "in a function called between them"};
    const unsigned saved = _mm_getcsr();
    int bad = 0;
    for (unsigned k = 0; k < 2; k++) {
        Ctx c; memset(&c, 0, sizeof c);
        c.v[1][0] = 1; c.x[2] = 1ULL << 24;
        a64_fpn_mxcsr(0);
        fns[k](&c);
        _mm_setcsr(saved);
        if (c.x[1] != 1 || c.x[3] != 1 || c.fpcr != 1ULL << 24) {
            printf("FAIL the write %s: greater before %llu (1), equal after %llu (1)\n", names[k],
                   (unsigned long long)c.x[1], (unsigned long long)c.x[3]);
            bad = 1;
        }
    }
    /* (the smallest normal halved under FZ, then again with FZ cleared between the two: flushed, then a subnormal) */
    Ctx c; memset(&c, 0, sizeof c);
    c.v[1][0] = 0x00800000u; c.v[2][0] = 0x3f000000u; c.fpcr = 1ULL << 24;
    a64_fpn_mxcsr(c.fpcr);
    arith_in_block(&c);
    _mm_setcsr(saved);
    if (c.v[3][0] != 0 || c.v[4][0] != 0x00400000u || c.fpcr != 0) {
        printf("FAIL the write between two fmul: before %llx (0), after %llx (400000)\n",
               (unsigned long long)c.v[3][0], (unsigned long long)c.v[4][0]);
        bad = 1;
    }
    return bad;
}
"#;

#[test]
fn an_operation_after_an_fpcr_write_is_not_the_one_before_it() {
    const FCMP_S1_0: u32 = 0x1e20_2028; // fcmp s1, #0.0
    const CSET_W1_GT: u32 = 0x1a9f_d7e1; // cset w1, gt
    const CSET_W3_EQ: u32 = 0x1a9f_17e3; // cset w3, eq
    const MSR_FPCR_X2: u32 = 0xd51b_4402; // msr fpcr, x2
    assert_eq!(sem::NATIVE_FPCR_HOOK, llvm::FP_ENV_HOOK);
    let opts = llvm::Options { polls: false, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let mut m = llvm::Module::new(opts);
    // (the write between the two comparisons, in their block: the function's operations are their exact helpers)
    let mut f = straight(&[FCMP_S1_0, CSET_W1_GT, MSR_FPCR_X2, FCMP_S1_0, CSET_W3_EQ], BASE + 0x100).unwrap();
    f.set_symbol("in_block".to_string());
    assert_eq!(sem::native(&mut f), sem::NativeStats { plain: 0, fpcr_writes: 1 });
    passes::simplify(&mut f);
    f.verify().unwrap();
    m.add(&f, llvm::Runs::default());
    // (the same of an arithmetic operation, whose host result FTZ flushes: both of the same operands, FZ set before
    // the write (the harness) and cleared by it)
    let mut f = straight(&[0x1e22_0823, MSR_FPCR_X2, 0x1e22_0824], BASE + 0x200).unwrap(); // fmul s3 / s4, s1, s2
    f.set_symbol("arith_in_block".to_string());
    assert_eq!(sem::native(&mut f), sem::NativeStats { plain: 0, fpcr_writes: 1 });
    passes::simplify(&mut f);
    f.verify().unwrap();
    m.add(&f, llvm::Runs::default());
    // (the write in a function called between them: the caller's checks go, and the callee is not inlined into it)
    let img = image(&[FCMP_S1_0, CSET_W1_GT, BL_FWD_8 + 2, FCMP_S1_0, CSET_W3_EQ, RET, MSR_FPCR_X2, RET]);
    let p = plan(&[(BASE, 6), (BASE + 24, 2)]);
    let program = Program::new(&img, &p, &NONE);
    for (entry, stats) in [(BASE, (4, 0)), (BASE + 24, (0, 1))] {
        let mut f = program.lift(entry).unwrap().body;
        let n = sem::native(&mut f);
        assert_eq!((n.plain, n.fpcr_writes), stats, "{entry:#x}");
        passes::simplify(&mut f);
        f.verify().unwrap();
        m.add(&f, llvm::Runs::default());
    }
    let text = m.finish();
    let define = |name: &str| text.lines().find(|l| l.starts_with(&format!("define void @{name}("))).unwrap();
    assert!(define("in_block").contains(" #4"), "the function that calls the hook is noinline:\n{text}");
    assert!(define("f_80000018").contains(" #4"), "the function that calls the hook is noinline:\n{text}");
    assert!(!define("f_80000000").contains(" #4"), "{text}");
    let Some(clang) = clang() else { return };
    if host_levels().is_empty() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("longshot-builder-fpcr-write-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.ll"), text).unwrap();
    std::fs::write(dir.join("h.c"), FPCR_WRITE_HARNESS).unwrap();
    let exe = dir.join(format!("t{}", if cfg!(windows) { ".exe" } else { "" }));
    let built = std::process::Command::new(clang)
        .args(["-O2", "-Wno-override-module"])
        .arg(dir.join("h.c"))
        .arg(dir.join("f.ll"))
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let ran = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
}

// ---- a native operation of values LLVM knows has the flush of the FPCR at run time, compiled at -O2 ----

/// The C harness of [`a_native_operation_of_known_subnormals_has_the_run_s_flush`]: each function run under FZ clear
/// and set, MXCSR as the hook leaves it (host/hos_thread.c), s1 and d1 the smallest positive subnormal on entry (what
/// `run` compares; the others write their own).
const KNOWN_SUBNORMAL_HARNESS: &str = r#"
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <immintrin.h>
typedef struct {
    uint64_t x[32], pc;
    uint8_t nzcv[4];
    int halted;
    uint64_t v[32][2];
    uint64_t tpidr, tpidrro, fpcr, fpsr;
    uint8_t rest[864 - 816];
} Ctx;
uint8_t a64_dirty[4096];
void known_f32(Ctx *); void known_f64(Ctx *); void run_f32(Ctx *); void run_f64(Ctx *); void known_arith(Ctx *);
int main(void) {
    static void (*const cmps[])(Ctx *) = {known_f32, known_f64, run_f32, run_f64};
    static const char *const names[] = {"fcmp s1, #0.0 of a known 1", "fcmp d1, #0.0 of a known 1",
                                        "fcmp s1, #0.0 of the run's 1", "fcmp d1, #0.0 of the run's 1"};
    const unsigned saved = _mm_getcsr();
    int bad = 0;
    for (unsigned fz = 0; fz < 2; fz++) {
        for (unsigned k = 0; k < 4; k++) {
            Ctx c; memset(&c, 0, sizeof c);
            c.v[1][0] = 1; c.fpcr = (uint64_t)fz << 24;
            _mm_setcsr(fz ? (saved | 0x8040u) : (saved & ~0x8040u));
            cmps[k](&c);
            _mm_setcsr(saved);
            if (c.x[1] != !fz || c.x[3] != fz) {
                printf("FAIL %s, FZ=%u: greater %llu (%u), equal %llu (%u)\n", names[k], fz,
                       (unsigned long long)c.x[1], !fz, (unsigned long long)c.x[3], fz);
                bad = 1;
            }
        }
        Ctx c; memset(&c, 0, sizeof c);
        c.fpcr = (uint64_t)fz << 24;
        _mm_setcsr(fz ? (saved | 0x8040u) : (saved & ~0x8040u));
        known_arith(&c);
        _mm_setcsr(saved);
        /* (1 + 1 of subnormals: 2, or 0 + 0; the smallest normal halved: a subnormal, or flushed) */
        const uint64_t sum = fz ? 0 : 2, half = fz ? 0 : 0x00400000u;
        if (c.v[4][0] != sum || c.v[3][0] != half) {
            printf("FAIL the arithmetic, FZ=%u: fadd %llx (%llx), fmul %llx (%llx)\n", fz,
                   (unsigned long long)c.v[4][0], (unsigned long long)sum,
                   (unsigned long long)c.v[3][0], (unsigned long long)half);
            bad = 1;
        }
    }
    return bad;
}
"#;

#[test]
fn a_native_operation_of_known_subnormals_has_the_run_s_flush() {
    const MOV_W0_1: u32 = 0x5280_0020; // mov w0, #1
    const MOV_X0_1: u32 = 0xd280_0020; // mov x0, #1
    const FMOV_S1_W0: u32 = 0x1e27_0001; // fmov s1, w0
    const FMOV_D1_X0: u32 = 0x9e67_0001; // fmov d1, x0
    const FCMP_S1_0: u32 = 0x1e20_2028; // fcmp s1, #0.0
    const FCMP_D1_0: u32 = 0x1e60_2028; // fcmp d1, #0.0
    const CSET_W1_GT: u32 = 0x1a9f_d7e1; // cset w1, gt
    const CSET_W3_EQ: u32 = 0x1a9f_17e3; // cset w3, eq
    let arith = [
        MOV_W0_1,
        FMOV_S1_W0,
        0x1e21_2824, // fadd s4, s1, s1
        0x52a0_1000, // mov w0, #0x00800000 (the smallest normal)
        FMOV_S1_W0,
        0x1e2c_1002, // fmov s2, #0.5
        0x1e22_0823, // fmul s3, s1, s2
    ];
    let cases: [(&str, &[u32], usize); 5] = [
        ("known_f32", &[MOV_W0_1, FMOV_S1_W0, FCMP_S1_0, CSET_W1_GT, CSET_W3_EQ], 2),
        ("known_f64", &[MOV_X0_1, FMOV_D1_X0, FCMP_D1_0, CSET_W1_GT, CSET_W3_EQ], 2),
        ("run_f32", &[FCMP_S1_0, CSET_W1_GT, CSET_W3_EQ], 2),
        ("run_f64", &[FCMP_D1_0, CSET_W1_GT, CSET_W3_EQ], 2),
        ("known_arith", &arith, 2),
    ];
    let opts = llvm::Options { polls: false, mark_bitmap: false, dirty_pages: 4096, ..llvm::Options::default() };
    let mut m = llvm::Module::new(opts);
    for (k, (name, words, plain)) in cases.into_iter().enumerate() {
        let mut f = straight(words, BASE + 0x100 * k as u64).unwrap();
        f.set_symbol(name.to_string());
        assert_eq!(sem::native(&mut f), sem::NativeStats { plain, fpcr_writes: 0 }, "{name}");
        passes::simplify(&mut f);
        f.verify().unwrap();
        m.add(&f, llvm::Runs::default());
    }
    let text = m.finish();
    assert!(text.contains("call i1 @llvm.is.constant.i1("), "the checks left are of what the compiler knows:\n{text}");
    let Some(clang) = clang() else { return };
    if host_levels().is_empty() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("longshot-builder-known-subnormal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.ll"), text).unwrap();
    std::fs::write(dir.join("h.c"), KNOWN_SUBNORMAL_HARNESS).unwrap();
    let exe = dir.join(format!("t{}", if cfg!(windows) { ".exe" } else { "" }));
    let run = |args: &[&str], out: &std::path::Path| {
        let built = std::process::Command::new(clang)
            .args(["-O2", "-Wno-override-module"])
            .args(args)
            .arg(dir.join("f.ll"))
            .arg("-o")
            .arg(out)
            .output()
            .unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    };
    run(&["-S"], &dir.join("f.s"));
    run(&["-S", "-emit-llvm"], &dir.join("o.ll"));
    let asm = std::fs::read_to_string(dir.join("f.s")).unwrap();
    let optimized = std::fs::read_to_string(dir.join("o.ll")).unwrap();
    run(&[dir.join("h.c").to_str().unwrap()], &exe);
    let ran = std::process::Command::new(&exe).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
    // (of a value of the run, the host's comparison alone is left: no test of its class (is.fpclass, a call in the
    // IR), no helper's call)
    for (name, compare) in [("run_f32", "ucomiss"), ("run_f64", "ucomisd")] {
        let ir = optimized.split(&format!("@{name}(")).nth(1).and_then(|t| t.split("\n}").next()).expect(name);
        assert!(ir.contains(" fcmp ") && !ir.contains("call "), "{name} is its comparisons alone:\n{ir}");
        let body = asm.split(&format!("\n{name}:")).nth(1).and_then(|t| t.split("retq").next()).expect(name);
        assert!(body.contains(compare) && !body.contains("call"), "{name} compares on the host:\n{body}");
    }
    // (of a subnormal LLVM knows, the answer is not folded: it reads FPCR, in the function or in the helper it calls)
    for name in ["known_f32", "known_f64", "known_arith"] {
        let ir = optimized.split(&format!("@{name}(")).nth(1).and_then(|t| t.split("\n}").next()).expect(name);
        assert!(ir.contains("@lifter.fp."), "{name} calls the exact helper:\n{ir}");
    }
}

// ---- the lifter's key covers every crate that shapes the lifted code ----

mod key_crates {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/key_crates.rs"));

    /// The workspace's path crates a crate's Cargo.toml depends on (its [dependencies], not dev or build).
    fn deps(crates: &std::path::Path, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(crates.join(name).join("Cargo.toml")).unwrap();
        let mut out = Vec::new();
        let mut in_deps = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_deps = line == "[dependencies]";
                continue;
            }
            let Some(dep) = line.split(['.', '=', ' ']).next().filter(|d| in_deps && !d.is_empty()) else { continue };
            if crates.join(dep).join("Cargo.toml").is_file() {
                out.push(dep.to_string());
            }
        }
        out
    }

    #[test]
    fn every_workspace_crate_lift_depends_on_is_in_the_lifter_s_key_or_says_why_not() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let (mut seen, mut todo) = (std::collections::BTreeSet::new(), vec!["lift".to_string()]);
        while let Some(c) = todo.pop() {
            if seen.insert(c.clone()) {
                todo.extend(deps(&crates, &c));
            }
        }
        assert!(seen.contains("cfg") && seen.contains("a64"), "the closure is read: {seen:?}");
        // (a crate under an exempt one is still checked: sites' and edits' own dependencies shape code too)
        let missing: Vec<&String> =
            seen.iter().filter(|c| !CRATES.contains(&c.as_str()) && !NOT_IN_KEY.iter().any(|(n, _)| n == c)).collect();
        assert!(
            missing.is_empty(),
            "lift depends on {missing:?}: add them to key_crates.rs's CRATES (or NOT_IN_KEY, why)"
        );
        let _ = FILES;
    }
}
