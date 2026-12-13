use super::*;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = at(root, rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn every_source_the_recipes_name_is_there() {
    let root = repository();
    let scratch = Scratch::new().unwrap();
    // (the patches too, each found in the SDK's headers as many times as it says)
    let (jobs, inputs) = jobs(&root, &Set::ALL, &scratch.0).unwrap();
    for rel in &inputs {
        assert!(at(&root, rel).is_file(), "{rel}");
    }
    let outputs: BTreeSet<&str> = jobs.iter().map(|j| j.out.as_str()).collect();
    assert_eq!(outputs.len(), jobs.len(), "an output is made twice");
    for set in Set::ALL {
        assert!(jobs.iter().any(|j| j.set == set), "{} has no shader", set.name());
    }
    let patched = at(&scratch.0, "patched-gpu/frameinterpolation/ffx_frameinterpolation.h");
    assert_eq!(read_text(&patched).unwrap().matches("FfxBoolean LongshotHud(").count(), 1);
}

#[test]
fn a_patch_found_another_number_of_times_stops() {
    let s = Scratch::new().unwrap();
    write(&s.0, "sdk/a.h", "x = 0.5;\r\nx = 0.5;\n");
    let patch =
        |file: &str, count| Patch { file: file.into(), old: "x = 0.5;\n".into(), new: "x = t;\n".into(), count };
    let apply = |p: Patch| patch_headers(&s.0.join("sdk"), &s.0.join("out"), &[p]);
    let e = apply(patch("a.h", 1)).unwrap_err();
    assert!(e.contains("a.h: expected 1") && e.contains("found 2"), "{e}");
    assert!(apply(patch("b.h", 1)).unwrap_err().contains("b.h"));
    assert!(!s.0.join("out/a.h").exists());
    apply(patch("a.h", 2)).unwrap();
    assert_eq!(fs::read_to_string(s.0.join("out/a.h")).unwrap(), "x = t;\nx = t;\n");
    assert_eq!(fs::read_to_string(s.0.join("sdk/a.h")).unwrap(), "x = 0.5;\r\nx = 0.5;\n", "the SDK is left as it is");
}

#[test]
fn a_stamp_is_current_while_its_inputs_and_outputs_are() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    assert!(!current(root, root, "1"), "no STAMP");
    write(root, "in.comp", "a");
    let stamp = |digest: &str| format!("glslang 1\n{digest}  in.comp\nout  out.h\n");
    write(root, "gen/shaders/STAMP", &stamp(&sha256(&root.join("in.comp")).unwrap()));
    assert!(!current(root, root, "1"), "an output gone");
    write(root, "out.h", "whatever");
    assert!(current(root, root, "1"));
    assert!(!current(root, root, "2"), "made by another glslang");
    write(root, "in.comp", "b");
    assert!(!current(root, root, "1"), "an input changed");
    fs::remove_file(root.join("in.comp")).unwrap();
    assert!(!current(root, root, "1"), "an input gone");
}

/// A tree made read-only for one test, and writable again afterwards: the real seal, for what only the OS can say
/// (its own error, a write that fails). Where it does not take (root ignores permission bits, and the checks run as
/// root) there is no seal, and the test says it skipped; each such test has a twin that asks through the seam
/// ([`build_asking`]) and runs everywhere.
#[cfg(unix)]
struct Sealed(PathBuf);

#[cfg(unix)]
impl Sealed {
    fn new(dir: &Path) -> Option<Self> {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
        let sealed = Self(dir.to_path_buf());
        // (asked directly rather than through the code under test, and the file given back when the seal let it in)
        let probe = dir.join(".longshot-seal-probe");
        match fs::File::create_new(&probe) {
            Ok(_) => {
                let _ = fs::remove_file(&probe);
                None
            }
            Err(_) => Some(sealed),
        }
    }
}

#[cfg(unix)]
impl Drop for Sealed {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// A test that could not seal its tree, said where it shows: straight to the process's stderr, which the test harness
/// does not capture, so every run lists the tests it skipped. A skip is not a pass.
#[cfg(unix)]
fn skipped(test: &str) {
    use std::io::Write as _;
    let _ = writeln!(
        std::io::stderr(),
        "SKIPPED {test}: a folder of mode 555 takes new files here (running as root); its seam twin ran instead"
    );
}

/// A read-only tree: refused, its name said, and nothing of it touched. Its twin through the seam:
/// `a_tree_refused_a_file_has_its_shaders_made_beside_it`.
#[cfg(unix)]
#[test]
fn a_tree_that_cannot_be_written_is_refused_by_name() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let Some(_sealed) = Sealed::new(&tree) else { return skipped("a_tree_that_cannot_be_written_is_refused_by_name") };
    let why = unwritable(&tree).unwrap().unwrap();
    assert!(why.contains("gen") && why.contains("Permission denied"), "the folder and the OS error: {why}");
    assert!(make(&tree, &glslang, &Set::ALL).is_err(), "make fails at the same write");
    assert!(!tree.join("gen").exists(), "it made no gen folder in the tree: {why}");
    let mut names: Vec<String> =
        fs::read_dir(&tree).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
    names.sort();
    assert_eq!(names.join(","), "builder,game,glslang,gpu", "the tree is as it was");
}

/// The same tree's shaders made beside it: read from the tree, written outside it, and current to its sources.
#[cfg(unix)]
#[test]
fn a_read_only_tree_has_its_shaders_made_beside_it() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = absolute(&s.0.join("out")).unwrap();
    let before: Vec<String> = files_under(&tree, |_| true).unwrap().iter().map(|p| rel_of(&tree, p).unwrap()).collect();
    let sealed = denying("gen", std::io::ErrorKind::PermissionDenied);
    let made = build_asking(&tree, &out, &glslang, &Set::ALL, &sealed).unwrap();
    assert_eq!(made.at, out, "the shaders are made outside the tree");
    assert_eq!(made.made, 2);
    assert!(made.why.is_some(), "and why is said: {:?}", made.why);
    let header = fs::read_to_string(at(&out, "gpu/vk/shaders/a_comp_spv.h")).unwrap();
    assert!(header.starts_with("// a.comp sha256 ") && header.ends_with("a.comp\n"), "{header}");
    assert_eq!(fs::read_to_string(at(&out, "gen/shaders/mods/m/effects/e.glsl.spv")).unwrap(), "e.glsl\n");
    let stamp = fs::read_to_string(at(&out, "gen/shaders/STAMP")).unwrap();
    assert!(stamp.starts_with("glslang Glslang Version: 11:9.9.9\n"), "{stamp}");
    assert!(at(&out, "gen/shaders.lock").is_file(), "the lock is with them");
    assert!(!tree.join("gen").exists(), "nothing was written into the tree");
    let after: Vec<String> = files_under(&tree, |_| true).unwrap().iter().map(|p| rel_of(&tree, p).unwrap()).collect();
    assert_eq!(after, before, "and nothing changed there");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(0), "its own STAMP says they are current");
    write(&tree, "gpu/vk/shaders/a.comp", "void main() { }\n");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "a source of the tree changed");
    // (a tree that can be written again keeps its own shaders, which is what its builder reads)
    let back = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap();
    assert_eq!(back.at, absolute(&tree).unwrap(), "the tree again");
    assert_eq!((back.made, back.why.as_ref()), (2, None));
    assert!(at(&tree, "gen/shaders/STAMP").is_file() && !at(&tree, "gen/shaders/OWNER").exists());
}

/// The two ways of making them are the same shaders, and a tree's own STAMP is the one its builder reads.
#[cfg(unix)]
#[test]
fn the_shaders_made_beside_a_tree_are_the_shaders_made_in_it() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2));
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2));
    for rel in ["gpu/vk/shaders/a_comp_spv.h", "gen/shaders/mods/m/effects/e.glsl.spv", "gen/shaders/STAMP"] {
        assert_eq!(fs::read(at(&out, rel)).unwrap(), fs::read(at(&tree, rel)).unwrap(), "{rel} differs");
    }
    // (and a writable tree keeps its own, which is what its builder reads)
    let made = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap();
    assert_eq!(made.at, absolute(&tree).unwrap(), "the tree holds its own shaders");
    assert_eq!((made.made, made.why.as_ref()), (0, None));
}

/// A folder answered as refused for a test, whoever runs it: the error a sealed tree gives, for the folder `denied`
/// names, and the real question for every other.
#[cfg(unix)]
fn denying(denied: &'static str, kind: std::io::ErrorKind) -> impl Fn(&Path) -> std::io::Result<()> {
    move |dir: &Path| if dir.ends_with(denied) { Err(std::io::Error::from(kind)) } else { probe(dir) }
}

/// A tree that refuses a file, for want of permission or on a read-only filesystem, has its shaders made beside it,
/// the reason naming the folder and the error. Asked through the seam, so root (CI) runs it too.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_tree_refused_a_file_has_its_shaders_made_beside_it() {
    for kind in [std::io::ErrorKind::PermissionDenied, std::io::ErrorKind::ReadOnlyFilesystem] {
        let s = Scratch::new().unwrap();
        let tree = s.0.join("tree");
        let glslang = made_up_tree(&tree, "9.9.9");
        let out = s.0.join("out");
        let made = build_asking(&tree, &out, &glslang, &Set::ALL, &denying("gen", kind)).unwrap();
        assert_eq!(made.at, absolute(&out).unwrap(), "{kind:?}: made beside the tree");
        assert_eq!(made.made, 2);
        let why = made.why.unwrap_or_default();
        assert!(why.contains("gen") && why.contains(&std::io::Error::from(kind).to_string()), "{kind:?}: {why}");
        assert_eq!(read_text(&at(&out, OWNER)).unwrap(), format!("{}\n", absolute(&tree).unwrap().display()));
        assert!(!tree.join("gen").exists(), "{kind:?}: the tree is as it was");
    }
}

/// Every folder a full run writes into is asked, each built-in mod's effect folder included: one refused moves the
/// whole run, so a build never half-writes a tree it was told to leave alone.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn every_folder_a_full_run_writes_in_is_asked() {
    for folder in [
        "gen",
        "gen/shaders",
        "gpu/vk/shaders",
        "gpu/vk/host_shaders",
        "gen/shaders/mods",
        "gen/shaders/mods/m/effects",
    ] {
        let s = Scratch::new().unwrap();
        let tree = s.0.join("tree");
        let glslang = made_up_tree(&tree, "9.9.9");
        let out = s.0.join("out");
        let ask = denying(folder, std::io::ErrorKind::PermissionDenied);
        let made = build_asking(&tree, &out, &glslang, &Set::ALL, &ask).unwrap();
        assert_eq!(made.at, absolute(&out).unwrap(), "{folder}: {:?}", made.why);
        assert!(made.why.as_deref().is_some_and(|w| w.contains(folder)), "{folder}: {:?}", made.why);
        assert!(at(&out, "gen/shaders/mods/m/effects/e.glsl.spv").is_file(), "{folder}");
    }
}

/// Only a refusal means the tree cannot hold its shaders. A full disk, an I/O error or a process out of files is a
/// fault of this build, said as it is, and not a reason to compile everything somewhere else.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn any_other_error_asking_a_folder_stops_the_build() {
    for code in [28, 5, 24] {
        let s = Scratch::new().unwrap();
        let tree = s.0.join("tree");
        let glslang = made_up_tree(&tree, "9.9.9");
        let out = s.0.join("out");
        let failing = move |dir: &Path| {
            if dir.ends_with("gen") { Err(std::io::Error::from_raw_os_error(code)) } else { probe(dir) }
        };
        let e = build_asking(&tree, &out, &glslang, &Set::ALL, &failing).unwrap_err();
        let said = std::io::Error::from_raw_os_error(code).to_string();
        assert!(e.contains("gen") && e.contains(&said), "os error {code}: {e}");
        assert!(!out.exists(), "os error {code}: nothing was made beside the tree");
    }
}

/// A file where the run needs a folder is not a tree that cannot be written: it stops the build, naming the file, and
/// nothing is made beside the tree.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_file_in_the_way_of_a_folder_the_run_needs_stops_the_build() {
    for blocked in
        ["gen", "gen/shaders/mods", "gen/shaders/mods/m", "gen/shaders/mods/m/effects", "gpu/vk/host_shaders"]
    {
        let s = Scratch::new().unwrap();
        let tree = s.0.join("tree");
        let glslang = made_up_tree(&tree, "9.9.9");
        write(&tree, blocked, "not a folder");
        let out = s.0.join("out");
        let e = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap_err();
        assert!(e.contains(blocked) && e.contains("in the way"), "{blocked}: {e}");
        assert!(!out.exists(), "{blocked}: nothing was made beside the tree");
        assert_eq!(read_text(&at(&tree, blocked)).unwrap(), "not a folder", "{blocked}: the tree is as it was");
    }
}

/// A `game/mods` that is there and cannot be listed hides the effect folders a run would need: the build stops on it
/// rather than guessing. A link to itself gives ELOOP, which root cannot ignore either.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_mods_folder_that_cannot_be_listed_stops_the_build() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let mods = tree.join("game/mods");
    fs::remove_dir_all(&mods).unwrap();
    std::os::unix::fs::symlink(&mods, &mods).unwrap();
    let out = s.0.join("out");
    let e = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("game/mods"), "{e}");
    assert!(!out.exists(), "nothing was made beside the tree");
}

/// A tree that already holds current shaders is answered without a probe and without a compile: the test farm's and a
/// release pack's path, where the shaders are made before the tree is sealed read-only. Any folder asked fails the test.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_tree_that_holds_its_shaders_needs_nothing_made_elsewhere() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2), "made in the tree first, as a pack or the farm does");
    let out = s.0.join("out");
    let never =
        |dir: &Path| -> std::io::Result<()> { panic!("{} was asked: a current tree needs no probe", dir.display()) };
    let made = build_asking(&tree, &out, &glslang, &Set::ALL, &never).unwrap();
    assert_eq!(made.at, absolute(&tree).unwrap(), "the tree's own, which is what its builder reads");
    assert_eq!((made.made, made.why.as_ref()), (0, None), "nothing recompiled, nothing said: {:?}", made.why);
    assert!(!out.exists(), "and nothing was made beside it: {:?}", files_under(&out, |_| true));
}

/// A tree that can hold its lock but not its renderer's headers goes elsewhere as a whole, rather than failing halfway
/// through a run that promised to write nothing.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_tree_that_cannot_hold_its_headers_has_their_folder_made_beside_it_too() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    let sealed = denying("gpu/vk/shaders", std::io::ErrorKind::PermissionDenied);
    let made = build_asking(&tree, &out, &glslang, &Set::ALL, &sealed).unwrap();
    assert_eq!(made.at, absolute(&out).unwrap(), "the whole run moves: {:?}", made.why);
    assert!(made.why.as_deref().is_some_and(|w| w.contains("gpu/vk/shaders")), "{:?}", made.why);
    assert!(at(&out, "gpu/vk/shaders/a_comp_spv.h").is_file());
}

/// An output folder belongs to one tree: another tree's claim is refused by name, and its shaders are left where they are.
#[cfg(unix)]
#[test]
fn an_output_folder_of_another_tree_is_refused_by_name() {
    let s = Scratch::new().unwrap();
    let (a, b) = (s.0.join("tree-a"), s.0.join("tree-b"));
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2));
    let kept = fs::read(at(&out, "gen/shaders/mods/m/effects/e.glsl.spv")).unwrap();
    let e = make_into(&out, &b, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("belongs to the tree") && e.contains(&absolute(&a).unwrap().display().to_string()), "{e}");
    assert_eq!(fs::read(at(&out, "gen/shaders/mods/m/effects/e.glsl.spv")).unwrap(), kept, "nothing was pruned");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(0), "its own tree is still served from it");
}

/// A folder that already holds generated shaders it did not make is refused rather than cleaned: the stale-output
/// removal of a full run only ever touches a folder this command claimed.
#[cfg(unix)]
#[test]
fn an_output_folder_holding_strangers_shaders_is_refused() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    write(&out, "gen/shaders/mods/somebody-elses/e.glsl.spv", "not ours");
    write(&out, "gpu/vk/shaders/not_ours_spv.h", "not ours");
    let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("did not make there"), "{e}");
    for rel in ["gen/shaders/mods/somebody-elses/e.glsl.spv", "gpu/vk/shaders/not_ours_spv.h"] {
        assert_eq!(fs::read_to_string(at(&out, rel)).unwrap(), "not ours", "{rel}");
    }
    assert!(!at(&out, "gen/shaders/STAMP").exists(), "and nothing was written there");
}

/// A read-only checkout with a writable `target/` inside it is cargo's own layout: a build's `OUT_DIR` is under
/// `<tree>/target`, and its shaders are made there, the tree's own folders left as they are.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_inside_the_tree_but_apart_from_its_shaders_is_taken() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = tree.join("target/debug/build/api-0/out/shaders");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2));
    assert!(at(&out, "gen/shaders/STAMP").is_file() && at(&out, "gpu/vk/shaders/a_comp_spv.h").is_file());
    assert!(!tree.join("gen").exists(), "the tree's own gen is not made");
    assert!(!at(&tree, "gpu/vk/shaders/a_comp_spv.h").exists(), "nor its headers");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(0), "and the next run finds them current");
}

/// An output folder is never the tree itself, nor in or over a folder the tree's own run writes into: the two runs
/// would write, and sweep, the same files.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_over_the_trees_own_shaders_is_refused() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    for rel in ["", "gen", "gen/out", "gpu", "gpu/vk", "gpu/vk/shaders", "gpu/vk/host_shaders/out"] {
        let out = if rel.is_empty() { tree.clone() } else { at(&tree, rel) };
        let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
        assert!(e.contains("the tree"), "{rel}: {e}");
    }
    assert!(!tree.join("gen").exists(), "nothing was made");
    assert!(!at(&tree, OWNER).exists() && !at(&tree, "gpu/vk/gen").exists());
}

/// A folder claimed under one spelling of its tree is still claimed under another: the same tree through a `..` and
/// through a symlink is not a second tree being refused its own output folder.
#[cfg(unix)]
#[test]
fn one_tree_spelled_two_ways_keeps_its_output_folder() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2));
    let spelled = s.0.join("..").join(s.0.file_name().unwrap()).join("tree");
    assert_eq!(make_into(&out, &spelled, &glslang, &Set::ALL), Ok(0), "the same tree, named through its parent");
    let link = s.0.join("link");
    std::os::unix::fs::symlink(fs::canonicalize(&tree).unwrap(), &link).unwrap();
    assert_eq!(make_into(&out, &link, &glslang, &Set::ALL), Ok(0), "the same tree, through a symlink");
    let e = make_into(&spelled.join("gen/inside"), &spelled, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("the tree"), "{e}");
}

/// Two builds reaching for one folder: whoever makes the claim first holds it, and the other is refused before either
/// writes, so neither prunes what the other is making.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn two_builds_claim_one_folder_between_them() {
    let s = Scratch::new().unwrap();
    let (a, b) = (s.0.join("tree-a"), s.0.join("tree-b"));
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    let out = s.0.join("out");
    let (one, two) = std::thread::scope(|sided| {
        let a_side = sided.spawn(|| make_into(&out, &a, &glslang, &Set::ALL));
        let b_side = sided.spawn(|| make_into(&out, &b, &glslang, &Set::ALL));
        (a_side.join().unwrap(), b_side.join().unwrap())
    });
    let took = [&one, &two].iter().filter(|r| r.is_ok()).count();
    assert_eq!(took, 1, "one build holds the folder: {:?} {:?}", one.as_ref().err(), two.as_ref().err());
    let refused = [&one, &two].into_iter().find_map(|r| r.as_ref().err());
    assert!(refused.is_some_and(|e| e.contains("belongs to the tree")), "{refused:?}");
}

/// A folder holding a stamp and no claim was made there before the claim existed: it is taken over, so a build that
/// worked keeps working instead of stopping on a file nobody was asked to leave behind.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_stamped_folder_claimed_by_no_one_is_taken_over() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2));
    fs::remove_file(at(&out, OWNER)).unwrap();
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(0), "taken over, and still current");
    assert_eq!(read_text(&at(&out, OWNER)).unwrap().trim(), absolute(&tree).unwrap().display().to_string());
}

/// A tree that holds current shaders is answered before any folder is asked, and asked in a way root can see: a folder a
/// later run would need is blocked by a file, so a build that probed first would move the whole run elsewhere.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_tree_holding_its_shaders_is_answered_though_a_folder_is_blocked() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2), "made in the tree first, as a pack or the farm does");
    write(&tree, "gpu/vk/host_shaders", "not a folder");
    let out = s.0.join("out");
    let made = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap();
    assert_eq!(made.at, absolute(&tree).unwrap(), "the tree's own, which is what its builder reads: {:?}", made.why);
    assert_eq!((made.made, made.why.as_ref()), (0, None), "nothing recompiled, nothing said: {:?}", made.why);
    assert!(!out.exists(), "and nothing was made beside it: {:?}", files_under(&out, |_| true));
}

/// An output folder cannot sit inside another tree's output folder: the run that owns the outer one removes outputs no
/// set makes any more, and would be removing the inner one's shaders.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_inside_another_output_folder_is_refused() {
    let s = Scratch::new().unwrap();
    let (a, b) = (s.0.join("tree-a"), s.0.join("tree-b"));
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2));
    let e = make_into(&out.join("gen/shaders/mods/nested"), &b, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("is inside") && e.contains("already claimed"), "{e}");
}

/// A folder that leads back into the tree is not a folder beside it: an output whose `shaders` is a link into the
/// checkout would have the run write the whole of it, which is the one thing a read-only tree is promised.
#[cfg(unix)]
#[test]
fn an_output_folder_that_leads_back_into_the_tree_is_refused() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen")).unwrap();
    fs::create_dir_all(at(&tree, "gen")).unwrap();
    std::os::unix::fs::symlink(fs::canonicalize(tree.join("gen")).unwrap(), at(&out, "gen/shaders")).unwrap();
    let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("would write into the tree after all"), "{e}");
    assert!(!at(&out, OWNER).exists(), "and it claimed nothing");
}

/// Probing and claiming are done for a checkout: a path that is not a tree is refused rather than asked about folders
/// that can never exist.
#[test]
fn a_tree_that_is_not_there_is_refused() {
    let s = Scratch::new().unwrap();
    let (out, absent) = (s.0.join("out"), s.0.join("no-such-tree"));
    let e = make_into(&out, &absent, Path::new("glslang"), &Set::ALL).unwrap_err();
    assert!(e.contains("no tree at"), "{e}");
    let e = make_for_build(&absent, &out, Path::new("glslang"), &Set::ALL).unwrap_err();
    assert!(e.contains("no tree at"), "{e}");
    assert!(unwritable(&absent).is_err_and(|e| e.contains("no tree at")), "and the asking says so");
    assert!(!out.exists(), "nothing was made for a tree that is not there");
}

/// A path that climbs out of a folder that is not there yet keeps its climb: it must not be read as a folder inside the
/// folder that is missing, which would be a different place.
#[test]
fn a_climb_out_of_a_missing_folder_is_kept() {
    let s = Scratch::new().unwrap();
    let deep = s.0.join("nowhere").join("..").join("out");
    let got = absolute(&deep).unwrap();
    assert!(got.to_string_lossy().ends_with("nowhere/../out"), "{got:?}");
}

/// An output folder cannot be spelled into the tree through a folder that is not there yet: making that folder turns
/// the climb back into the checkout, which is the one thing a read-only tree is promised.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_whose_climb_lands_in_the_tree_is_refused() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("nowhere").join("..").join("tree").join("gen").join("out");
    let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("the tree"), "{e}");
    assert!(!s.0.join("nowhere").exists(), "and it made nothing on the way to the refusal");
    assert!(!at(&tree, "gen").exists(), "and the tree holds no output folder");
}

/// A link in one of the deeper output folders is the tree under another name: the effects of a built-in mod, asked
/// because a full run writes there, lead back into the checkout.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_whose_effects_folder_links_into_the_tree_is_refused() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen/shaders/mods/m")).unwrap();
    fs::create_dir_all(at(&tree, "sink")).unwrap();
    std::os::unix::fs::symlink(fs::canonicalize(tree.join("sink")).unwrap(), at(&out, "gen/shaders/mods/m/effects"))
        .unwrap();
    let before = files_under(&tree, |_| true).unwrap();
    let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("would write"), "{e}");
    assert_eq!(files_under(&tree, |_| true).unwrap(), before, "and the tree holds what it held");
}

/// A lock left as a link is replaced, not written through: `File::create` follows a link, and a tree that was promised
/// nothing inside it would have one of its own files truncated by a build running beside it.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_lock_that_links_into_the_tree_is_replaced_not_followed() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    write(&tree, "lock-sentinel", "do not touch me");
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen")).unwrap();
    std::os::unix::fs::symlink(fs::canonicalize(tree.join("lock-sentinel")).unwrap(), at(&out, "gen/shaders.lock"))
        .unwrap();
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "the link gives way to a real lock");
    assert_eq!(read_text(&at(&tree, "lock-sentinel")).unwrap(), "do not touch me", "the tree's file was not written");
    let lock = at(&out, "gen/shaders.lock");
    assert!(lock.is_file() && !lock.symlink_metadata().unwrap().file_type().is_symlink(), "{lock:?}");
}

/// A stamp that is otherwise current does not mean the tree's sources are all in it: a mod added since the last run
/// has an effect that was never compiled, and the folder's clean-up would treat it as stale.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_newly_added_mod_effect_is_made_though_the_stamp_is_current() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2));
    write(&tree, "game/mods/m/effects/new.glsl", "one more shader");
    let made = make(&tree, &glslang, &Set::ALL).unwrap();
    assert_eq!(made, 3, "the new source is compiled, not read past");
    assert!(at(&tree, "gen/shaders/mods/m/effects/new.glsl.spv").is_file());
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(0), "and now the stamp covers it");
}

/// A claim below an output folder is another run's folder: the run above would clean the folders it owns, and the
/// shaders below are in them.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn an_output_folder_with_a_claim_below_it_is_refused() {
    let s = Scratch::new().unwrap();
    let (a, b) = (s.0.join("tree-a"), s.0.join("tree-b"));
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out.join("inner"), &b, &glslang, &Set::ALL), Ok(2), "the folder below first");
    let e = make_into(&out, &a, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("is claimed below it"), "{e}");
    assert!(at(&out, "inner/gen/shaders/mods/m/effects/e.glsl.spv").is_file(), "the folder below is left alone");
}

/// An unclaimed stamp is taken over when it is this tree's: one naming sources the tree does not have belongs to
/// another tree, and taking it over would sweep that tree's files.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_stamp_of_another_tree_is_not_taken_over() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let out = s.0.join("out");
    write(
        &out,
        "gen/shaders/STAMP",
        &format!("glslang 11:9.9.9\n{}  game/mods/other/effects/x.glsl\n", "0".repeat(64)),
    );
    write(&out, "gen/shaders/mods/other/effects/x.glsl.spv", "not mine");
    let e = make_into(&out, &tree, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("does not have"), "{e}");
    assert_eq!(read_text(&at(&out, "gen/shaders/mods/other/effects/x.glsl.spv")).unwrap(), "not mine");
    assert!(!at(&out, OWNER).exists(), "and nothing was claimed");
}

/// The claim is compared as the filesystem spells a path: two folders whose names differ only in bytes a lossy text
/// would drop, or in a trailing space, are not one tree, and neither may take over the other's output folder.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn trees_whose_names_differ_only_in_a_trailing_space_keep_their_own_claims() {
    let s = Scratch::new().unwrap();
    let (a, b) = (s.0.join("tree"), s.0.join("tree "));
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2));
    let e = make_into(&out, &b, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("belongs to the tree"), "{e}");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(0), "the first tree still holds the folder, still current");
    assert_eq!(fs::read(at(&out, OWNER)).unwrap(), claim_bytes(&absolute(&a).unwrap()).as_slice());
}

/// A tree that already holds current shaders, and the lock a run leaves, is left alone when it is sealed: nothing is
/// written beside it, and the build's own folder stays empty. Its twin through the seam:
/// `a_tree_that_holds_its_shaders_needs_nothing_made_elsewhere`.
#[cfg(unix)]
#[test]
fn a_sealed_tree_with_current_shaders_is_left_alone() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2));
    assert!(at(&tree, "gen/shaders.lock").is_file(), "the lock is there before the seal");
    let out = s.0.join("out");
    fs::create_dir_all(&out).unwrap();
    let Some(_sealed) = Sealed::new(&tree) else { return skipped("a_sealed_tree_with_current_shaders_is_left_alone") };
    let made = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap();
    assert_eq!(made.at, absolute(&tree).unwrap(), "the tree's own shaders are read");
    assert_eq!(made.made, 0);
    assert_eq!(made.why, None);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0, "nothing is written to the build's folder");
}

/// A sealed tree keeps the bytes it holds, and the folder beside it loses the outputs this run no longer makes: the
/// stale clean-up runs in the output folder, never in the tree. The reason names the OS error, not only the folder. Its
/// twin through the seam: `a_refused_tree_keeps_its_bytes_and_the_fallback_folder_loses_stale_outputs`.
#[cfg(unix)]
#[test]
fn a_sealed_tree_keeps_its_bytes_and_the_fallback_folder_loses_stale_outputs() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    write(&tree, "gpu/vk/shaders/a_comp_spv.h", "stale tree header");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "the folder is claimed while the tree is writable");
    write(&out, "gpu/vk/shaders/old_comp_spv.h", "stale output header");
    write(&tree, "game/mods/m/effects/e.glsl", "e changed");
    let Some(_sealed) = Sealed::new(&tree) else {
        return skipped("a_sealed_tree_keeps_its_bytes_and_the_fallback_folder_loses_stale_outputs");
    };
    let made = make_for_build(&tree, &out, &glslang, &Set::ALL).unwrap();
    assert_eq!(made.at, absolute(&out).unwrap(), "made beside the tree");
    assert!(
        made.why.as_deref().is_some_and(|w| w.contains("Permission denied")),
        "the OS error is named: {:?}",
        made.why
    );
    assert_eq!(
        read_text(&at(&tree, "gpu/vk/shaders/a_comp_spv.h")).unwrap(),
        "stale tree header",
        "the tree keeps its bytes"
    );
    assert!(!at(&out, "gpu/vk/shaders/old_comp_spv.h").exists(), "the stale header is swept from the output folder");
    assert!(at(&out, "gen/shaders/STAMP").is_file(), "and the new stamp is there");
}

/// The same through the seam, whoever runs it: a tree refused a file keeps the bytes it holds, and the folder beside it
/// loses the outputs this run no longer makes.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_refused_tree_keeps_its_bytes_and_the_fallback_folder_loses_stale_outputs() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    write(&tree, "gpu/vk/shaders/a_comp_spv.h", "stale tree header");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "the folder is claimed while the tree is writable");
    write(&out, "gpu/vk/shaders/old_comp_spv.h", "stale output header");
    write(&tree, "game/mods/m/effects/e.glsl", "e changed");
    let sealed = denying("gen", std::io::ErrorKind::PermissionDenied);
    let made = build_asking(&tree, &out, &glslang, &Set::ALL, &sealed).unwrap();
    assert_eq!(made.at, absolute(&out).unwrap(), "made beside the tree");
    assert!(
        made.why.as_deref().is_some_and(|w| w.contains("gen") && w.contains("permission denied")),
        "the folder and the error are named: {:?}",
        made.why
    );
    assert_eq!(
        read_text(&at(&tree, "gpu/vk/shaders/a_comp_spv.h")).unwrap(),
        "stale tree header",
        "the tree keeps its bytes"
    );
    assert!(!at(&out, "gpu/vk/shaders/old_comp_spv.h").exists(), "the stale header is swept from the output folder");
    assert!(at(&out, "gen/shaders/STAMP").is_file(), "and the new stamp is there");
}

/// A hard link shares the inode of the file it points at, so writing through a part file in the output folder changes
/// the tree's own file. The part file is removed before it is written, not opened.
#[cfg(unix)]
#[test]
fn a_part_file_hard_linked_into_the_tree_is_replaced_not_written_through() {
    let s = Scratch::new().unwrap();
    let a = s.0.join("tree");
    let glslang = made_up_tree(&a, "9.9.9");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2), "the folder is claimed first");
    let sentinel = a.join("sentinel.txt");
    fs::write(&sentinel, b"do not touch me").unwrap();
    fs::hard_link(&sentinel, at(&out, "gen/shaders/STAMP.part")).unwrap();
    write(&a, "game/mods/m/effects/e.glsl", "e changed");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2), "the stamp is written again");
    assert_eq!(fs::read(&sentinel).unwrap(), b"do not touch me", "the tree's own file keeps its bytes");
}

/// A lock hard-linked to another file is taken, not refused: a copy of a writable tree made with `cp -al` or `rsync
/// --link-dest` links every file, the lock too. It is opened without truncating and never written, so the file it
/// shares its bytes with keeps them, in the tree's own run and in a run beside it.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_hard_linked_lock_is_taken_and_the_file_it_shares_keeps_its_bytes() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    let sentinel = s.0.join("elsewhere.txt");
    fs::write(&sentinel, b"do not touch me").unwrap();
    fs::create_dir_all(at(&tree, "gen")).unwrap();
    fs::hard_link(&sentinel, at(&tree, "gen/shaders.lock")).unwrap();
    assert_eq!(make(&tree, &glslang, &Set::ALL), Ok(2), "the tree's own run takes its linked lock");
    assert_eq!(fs::read(&sentinel).unwrap(), b"do not touch me", "and the linked file keeps its bytes");
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen")).unwrap();
    fs::hard_link(tree.join("gpu/vk/shaders/a.comp"), at(&out, "gen/shaders.lock")).unwrap();
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "so does a run beside it");
    assert_eq!(read_text(&tree.join("gpu/vk/shaders/a.comp")).unwrap(), "void main() {}\n", "the tree's file too");
}

/// A folder of the output folder that is a link elsewhere sends the writes, and the clean-up of stale files, into
/// somebody else's tree. Every folder asked must stay inside the folder this run claims.
#[cfg(unix)]
#[test]
fn a_folder_of_the_output_that_links_elsewhere_is_refused() {
    let s = Scratch::new().unwrap();
    let a = s.0.join("tree");
    let glslang = made_up_tree(&a, "9.9.9");
    let out = s.0.join("out");
    let foreign = s.0.join("foreign");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("sentinel.txt"), b"do not touch me").unwrap();
    fs::create_dir_all(at(&out, "gpu/vk")).unwrap();
    std::os::unix::fs::symlink(&foreign, at(&out, "gpu/vk/shaders")).unwrap();
    let e = make_into(&out, &a, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("outside the output folder"), "{e}");
    assert_eq!(fs::read(foreign.join("sentinel.txt")).unwrap(), b"do not touch me");
}

/// An unclaimed stamp whose paths all exist here, but whose bytes are other bytes, belongs to another checkout with
/// the same layout. Taking the folder would replace its shaders and prune what it made.
#[cfg(unix)]
#[test]
fn an_unclaimed_stamp_with_other_bytes_is_not_taken_over() {
    let s = Scratch::new().unwrap();
    let a = s.0.join("tree-a");
    let b = s.0.join("tree-b");
    let glslang = made_up_tree(&a, "9.9.9");
    made_up_tree(&b, "9.9.9");
    write(&b, "game/mods/m/effects/e.glsl", "other bytes");
    let out = s.0.join("out");
    assert_eq!(make_into(&out, &a, &glslang, &Set::ALL), Ok(2), "a makes the folder first");
    fs::remove_file(at(&out, OWNER)).unwrap();
    let e = make_into(&out, &b, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains("other bytes"), "{e}");
}

/// A folder that is there but cannot be listed is not an absent folder: the tree must not answer current from a stamp
/// it cannot check against the sources. A link to itself gives ELOOP, which root cannot ignore either.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_listed_is_not_answered_as_current() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    let glslang = made_up_tree(root, "9.9.9");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(2), "a full run first");
    let gpu = root.join(FFX_GPU);
    fs::create_dir_all(gpu.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&gpu, &gpu).unwrap();
    let e = make(root, &glslang, &Set::ALL).unwrap_err();
    assert!(e.contains(FFX_GPU), "a tree that cannot list its inputs is not current, and says which: {e}");
}

/// A tree whose name ends in a line end keeps its own claim: only the line end the claim wrote comes off, so a tree
/// without that line end is a different tree and may not take the folder.
#[cfg(unix)]
#[test]
fn a_tree_whose_name_ends_in_a_line_end_keeps_its_own_claim() {
    use std::os::unix::ffi::OsStrExt as _;
    let s = Scratch::new().unwrap();
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen/shaders")).unwrap();
    let lf = s.0.join(std::ffi::OsStr::from_bytes(b"tree\n"));
    let plain = s.0.join("tree");
    fs::create_dir_all(&lf).unwrap();
    fs::create_dir_all(&plain).unwrap();
    claim(&out, &lf).unwrap();
    let e = claim(&out, &plain).unwrap_err();
    assert!(e.contains("belongs to the tree"), "{e}");
    claim(&out, &lf).unwrap();
}

/// The claim holds a path's bytes, not a spelling of it: a folder whose name has bytes the text cannot hold, and a
/// different folder literally named with what that text would have written, are not one tree, and the second may not
/// take over the first's output folder.
#[cfg(unix)] // (raw path bytes)
#[test]
fn a_claim_holds_the_paths_bytes_and_not_a_spelling_of_them() {
    use std::os::unix::ffi::OsStrExt as _;
    let s = Scratch::new().unwrap();
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen/shaders")).unwrap();
    let odd = s.0.join(std::ffi::OsStr::from_bytes(b"tree\xff"));
    let twin = s.0.join(format!("tree{}", std::char::REPLACEMENT_CHARACTER));
    fs::create_dir_all(&odd).unwrap();
    fs::create_dir_all(&twin).unwrap();
    claim(&out, &odd).unwrap();
    let e = claim(&out, &twin).unwrap_err();
    assert!(e.contains("belongs to the tree"), "{e}");
    claim(&out, &odd).unwrap();
    assert_eq!(fs::read(at(&out, OWNER)).unwrap(), claim_bytes(&absolute(&odd).unwrap()).as_slice());
}

/// The same on Windows, where a name is UTF-16 and may hold a lone surrogate: its lossy spelling is the replacement
/// character, which another folder can be named with, so the claim holds the name's own encoding.
#[cfg(windows)]
#[test]
fn a_claim_holds_the_paths_own_encoding_on_windows_too() {
    use std::os::windows::ffi::OsStringExt as _;
    let s = Scratch::new().unwrap();
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen/shaders")).unwrap();
    let odd =
        s.0.join(OsString::from_wide(&[u16::from(b't'), u16::from(b'r'), u16::from(b'e'), u16::from(b'e'), 0xD800]));
    let twin = s.0.join(format!("tree{}", std::char::REPLACEMENT_CHARACTER));
    fs::create_dir_all(&odd).unwrap();
    fs::create_dir_all(&twin).unwrap();
    claim(&out, &odd).unwrap();
    let e = claim(&out, &twin).unwrap_err();
    assert!(e.contains("belongs to the tree"), "{e}");
    claim(&out, &odd).unwrap();
}

/// Windows' names as the claim writes them, checked on every system: text as its UTF-8, and a lone surrogate as bytes
/// no text has, so it never reads as the replacement character a lossy spelling would give it.
#[test]
fn a_windows_name_is_written_as_wtf8() {
    let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    assert_eq!(wtf8(units("tree é 樹").into_iter()), "tree é 樹".as_bytes());
    let lone = [u16::from(b't'), 0xD800];
    assert_eq!(wtf8(lone.into_iter()), [b't', 0xED, 0xA0, 0x80]);
    assert_ne!(wtf8(lone.into_iter()), wtf8(units("t\u{FFFD}").into_iter()));
    assert_eq!(wtf8(units("a😀").into_iter()), "a😀".as_bytes(), "a pair is one character");
}

/// A `STAMP.part` left as a link elsewhere is replaced, not written through: `fs::write` follows a link, and the bytes
/// of a build beside a tree would land in one of the tree's own files.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_part_file_that_links_into_the_tree_is_replaced_not_followed() {
    let s = Scratch::new().unwrap();
    let tree = s.0.join("tree");
    let glslang = made_up_tree(&tree, "9.9.9");
    write(&tree, "stamp-sentinel", "do not touch me");
    let out = s.0.join("out");
    fs::create_dir_all(at(&out, "gen/shaders")).unwrap();
    std::os::unix::fs::symlink(
        fs::canonicalize(tree.join("stamp-sentinel")).unwrap(),
        at(&out, "gen/shaders/STAMP.part"),
    )
    .unwrap();
    assert_eq!(make_into(&out, &tree, &glslang, &Set::ALL), Ok(2), "the link gives way to a real part file");
    assert_eq!(read_text(&at(&tree, "stamp-sentinel")).unwrap(), "do not touch me", "the tree's file was not written");
    assert!(at(&out, "gen/shaders/STAMP").is_file(), "and the stamp is there");
}

#[test]
fn the_pinned_version_is_tools_locks_third_word() {
    let s = Scratch::new().unwrap();
    assert_eq!(pinned_version(&s.0), None);
    write(&s.0, "tools.lock", "# glslang\ntool headers v1 linux-x64 00 1\ntool glslang 16.6.0 windows-x64 00 1\n");
    assert_eq!(pinned_version(&s.0).as_deref(), Some("16.6.0"));
}

/// A tree with one builtin shader, and a stand-in glslang of `version` that writes the arguments it was given.
#[cfg(unix)]
fn made_up_tree(root: &Path, version: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let family = "passes = \"p\"\noptions = []\nvariants = []\n";
    write(
        root,
        RECIPES,
        &format!(
            "host = []\nbuiltin = [{{ name = \"a_comp\", source = \"a.comp\", target = \"vulkan1.3\", defines = [\"X=1\"] }}]\n\
             [fsr3]\npatches = []\n[fsr3.upscaler]\n{family}[fsr3.interpolation]\n{family}[fsr3.optical_flow]\n{family}"
        ),
    );
    write(root, CODE, "");
    write(root, "gpu/vk/shaders/a.comp", "void main() {}\n");
    write(root, "game/mods/m/effects/e.glsl", "e");
    write(root, "game/mods/m/dist/e.glsl", "not looked at");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && echo 'Glslang Version: 11:{version}' && exit\n\
         out=\nfor a; do [ \"$last\" = -o ] && out=$a; last=$a; done\necho \"$last\" | sed 's,.*/,,' > \"$out\"\n"
    );
    let glslang = root.join("glslang");
    fs::write(&glslang, script).unwrap();
    fs::set_permissions(&glslang, fs::Permissions::from_mode(0o755)).unwrap();
    ready(&glslang);
    glslang
}

/// The stand-in asked once, so that the run under test is not the first to reach it: a program exec'd straight after it
/// is written answers `Text file busy` now and then when the suite runs these trees in parallel, and that is the
/// fixture's timing, not anything the code under test does. Single-threaded, it never happens.
#[cfg(unix)]
fn ready(program: &Path) {
    for _ in 0..40 {
        match Command::new(program).arg("--version").output() {
            Ok(_) => return,
            Err(e) if e.raw_os_error() == Some(26) => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => panic!("{}: {e}", program.display()),
        }
    }
    panic!("{}: still busy after a second", program.display());
}

#[cfg(unix)]
#[test]
fn a_full_run_writes_the_outputs_and_the_stamp_once_and_removes_what_no_set_makes() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    let glslang = made_up_tree(root, "9.9.9");
    write(root, "gpu/vk/shaders/old_spv.h", "x");
    write(root, "gen/shaders/mods/gone/e.glsl.spv", "x");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(2));
    let digest = sha256(&at(root, "gpu/vk/shaders/a.comp")).unwrap();
    assert_eq!(
        fs::read_to_string(at(root, "gpu/vk/shaders/a_comp_spv.h")).unwrap(),
        format!(
            "// a.comp sha256 {digest} (gen-shaders builtin: glslangValidator -V --target-env vulkan1.3 -DX=1 --vn \
             A_COMP_SPV)\na.comp\n"
        )
    );
    assert_eq!(fs::read_to_string(at(root, "gen/shaders/mods/m/effects/e.glsl.spv")).unwrap(), "e.glsl\n");
    let stamp = fs::read_to_string(at(root, "gen/shaders/STAMP")).unwrap();
    assert!(stamp.starts_with("glslang Glslang Version: 11:9.9.9\n"), "{stamp}");
    assert!(stamp.contains(&format!("{digest}  gpu/vk/shaders/a.comp\n")) && stamp.contains(RECIPES), "{stamp}");
    assert!(
        stamp.ends_with("out  gen/shaders/mods/m/effects/e.glsl.spv\nout  gpu/vk/shaders/a_comp_spv.h\n"),
        "{stamp}"
    );
    assert!(!at(root, "gpu/vk/shaders/old_spv.h").exists() && !at(root, "gen/shaders/mods/gone/e.glsl.spv").exists());
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(0), "current");
    write(root, "gpu/vk/shaders/a.comp", "void main() { }\n");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(2), "an input changed");
    assert_eq!(check(root, &glslang, &Set::ALL, None), Ok(2));
}

/// The stale-output sweep leaves another run's probe and claim files alone: a folder being asked whether it can hold a
/// file holds one for a moment, and a sweep that removes it makes the other run fail at giving it back, or report a
/// file it never made.
#[cfg(unix)] // (the stand-in glslang is a shell script: see `made_up_tree`)
#[test]
fn a_full_run_leaves_another_runs_probe_and_claim_files_alone() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    let glslang = made_up_tree(root, "9.9.9");
    let kept = ["gen/shaders/mods/m/effects/.longshot-writable-1-0", "gen/shaders/mods/.longshot-claim-1-0-0"];
    for rel in kept {
        write(root, rel, "");
    }
    write(root, "gen/shaders/mods/gone/e.glsl.spv", "stale");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(2));
    for rel in kept {
        assert!(at(root, rel).is_file(), "{rel} is another run's, and is left");
    }
    assert!(!at(root, "gen/shaders/mods/gone/e.glsl.spv").exists(), "a stale output is still swept");
}

/// A stale output that is gone by the time the sweep reaches it is not an error: it was being removed anyway.
#[test]
fn a_stale_output_already_gone_is_swept_without_an_error() {
    let s = Scratch::new().unwrap();
    assert_eq!(remove_stale(&s.0.join("gone_spv.h")), Ok(()));
    fs::create_dir(s.0.join("a_folder_spv.h")).unwrap();
    assert!(remove_stale(&s.0.join("a_folder_spv.h")).is_err(), "any other error is still said");
}

#[cfg(unix)]
#[test]
fn only_a_glslang_of_the_pinned_version_is_taken() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    let glslang = made_up_tree(root, "9.9.9");
    let nothing = |_: &str| None;
    let named = Some(glslang.clone().into_os_string());
    write(root, "tools.lock", "tool glslang 9.9.9 linux-x64 00 1\n");
    assert_eq!(pinned_of(root, named.clone(), nothing), Some(glslang.clone()));
    assert_eq!(pinned_of(root, None, |n| (n == "glslang").then(|| glslang.clone())), Some(glslang.clone()));
    assert_eq!(pinned_of(root, None, nothing), None);
    let tree = at(root, "toolchain/glslang/bin/glslang");
    fs::create_dir_all(tree.parent().unwrap()).unwrap();
    fs::copy(&glslang, &tree).unwrap();
    ready(&tree);
    assert_eq!(pinned_of(root, None, nothing), Some(tree));
    assert_eq!(pinned_of(root, Some("none".into()), |_| Some(glslang.clone())), None);
    write(root, "tools.lock", "tool glslang 9.9.8 linux-x64 00 1\n");
    assert_eq!(pinned_of(root, named, |_| Some(glslang.clone())), None);
}

#[cfg(unix)]
#[test]
fn a_new_input_file_in_a_folder_the_compile_globs_makes_the_stamp_stale() {
    let s = Scratch::new().unwrap();
    let root = &s.0;
    let glslang = made_up_tree(root, "9.9.9");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(2));
    write(root, "game/mods/m/effects/new.glsl", "n");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(3), "a new mod effect is compiled");
    assert_eq!(fs::read_to_string(at(root, "gen/shaders/mods/m/effects/new.glsl.spv")).unwrap(), "new.glsl\n");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(0), "current again");
    write(root, "gpu/vk/host_shaders/inc.glsl", "i");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(3), "a new host include is an input");
    write(root, "third_party/fidelityfx-sdk/include/FidelityFX/gpu/new.h", "h");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(3), "a new FidelityFX header is an input");
    assert_eq!(make(root, &glslang, &Set::ALL), Ok(0), "current again");
}
