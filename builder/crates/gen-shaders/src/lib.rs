//! Longshot's own shaders, compiled with glslang: nothing compiled is checked in (.gitignore), every output is made here.
//!
//! Every path that builds Longshot runs this before it compiles: a developer's build (`mise run shaders`, dev.py's
//! builder), the `api` crate's build script, CI's checks, the release, whose pack carries the outputs to players
//! (build-driver's `generated_shaders`), and a build from source. The builder refuses a tree whose `gen/shaders/STAMP`
//! is missing or older than its sources (build-compile's `gen_shaders`).
//!
//! `STAMP` is glslang's version, each input's SHA-256 (`<sha256>  <path>`) and each output (`out  <path>`). What is
//! compiled is [`RECIPES`]; it and this file are among the inputs. glslang is the one `tools.lock` pins ([`pinned`]):
//! another version may emit different but equivalent SPIR-V.
//!
//! A tree that cannot be written ([`unwritable`]) has its shaders made beside it ([`make_into`], [`make_for_build`]): the
//! same paths under a folder the build owns, claimed for that tree by [`OWNER`]. Its Rust builds from there; its renderer
//! still wants the headers in the tree, and `build-compile`'s `gen_shaders` gate says so.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What is compiled, and with which options, from a tree's root.
pub const RECIPES: &str = "gpu/vk/shaders/recipes.toml";
/// This file: how it is compiled.
const CODE: &str = "builder/crates/gen-shaders/src/lib.rs";
/// The generated shaders' folder: `STAMP` and the built-in mods' effects.
const OUT: &str = "gen/shaders";
/// The FidelityFX SDK's include root.
const FFX_INCLUDE: &str = "third_party/fidelityfx-sdk/include";
/// The FidelityFX SDK's GPU headers.
const FFX_GPU: &str = "third_party/fidelityfx-sdk/include/FidelityFX/gpu";
/// The upscaler's option that is 0 in each variant that does not set it.
const SHARPENS: &str = "FFX_FSR3UPSCALER_OPTION_APPLY_SHARPENING";
/// The folders whose generated files a full run owns, and how their names end: one no set makes any more is removed.
const OWNED: [(&str, &str); 3] =
    [("gpu/vk/shaders", "_spv.h"), ("gpu/vk/host_shaders", "_spv.h"), ("gen/shaders/mods", "")];
/// glslang's program, by either of its names.
const GLSLANG: [&str; 2] = ["glslangValidator", "glslang"];

/// A set of shaders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// AMD's FSR 3.1 upscaler, frame interpolation and optical flow passes from third_party/fidelityfx-sdk (frame
    /// interpolation's GPU headers patched on a copy): `gpu/vk/shaders/fsr3_*_comp_spv.h`.
    Fsr3,
    /// The renderer's texture shaders (Eglantine's, nx2): `gpu/vk/host_shaders/*_comp_spv.h`, each opening with its
    /// `<name>.notice` (the shader's authors and licenses).
    Host,
    /// The renderer's own passes (from gpu/vk/shaders): `gpu/vk/shaders/*_spv.h`, whose first line names the source's
    /// SHA-256 and glslang's options.
    Builtin,
    /// Every built-in mod's screen effect (`game/mods/<name>/**/*.glsl`): `gen/shaders/mods/<name>/<rel>.spv`, as
    /// `mod shaders` compiles a mod's (a fragment shader for Vulkan 1.0 keeping its source, -g): the files the system
    /// mods' trust hash covers (`schema::system_mods::shipped`).
    Mods,
}

impl Set {
    /// Every set.
    pub const ALL: [Set; 4] = [Set::Fsr3, Set::Host, Set::Builtin, Set::Mods];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Set::Fsr3 => "fsr3",
            Set::Host => "host",
            Set::Builtin => "builtin",
            Set::Mods => "mods",
        }
    }
}

/// The shaders of `sets` compiled with `glslang` (the program's path) and written into the tree at `root`: how many. With
/// [`Set::ALL`], `STAMP` too, and an output no set makes any more is removed; nothing is done (0) when `STAMP` says the
/// outputs are current. Safe beside another run on the same tree: one compiles at a time (`gen/shaders.lock`), the next
/// finds its work done, and each file is put in place whole.
///
/// A tree that cannot be written stops at its first write ([`unwritable`], [`make_into`]): a read-only checkout has no
/// `gen/` to make.
pub fn make(root: &Path, glslang: &Path, sets: &[Set]) -> Result<usize, String> {
    let root = tree(root)?;
    make_at(&root, &root, glslang, sets)
}

/// [`make`], with everything it writes going under `out` instead of the tree: the sources are read from `root`, and `out`
/// holds the same paths the tree would (`gen/shaders/STAMP`, `gpu/vk/shaders/*_spv.h`,
/// `gen/shaders/mods/<mod>/<file>.spv`) beside its own `gen/shaders.lock`. Nothing in `root` is made, changed or
/// removed, so a read-only checkout keeps its shape and the caller reads the outputs from `out`. A second run into the
/// same `out` does nothing while its `STAMP` still matches `root`'s sources. A full run also removes outputs there that
/// no set makes any more, exactly as a tree's own run does, so `out` is `root`'s and no one else's: it is claimed by
/// [`OWNER`] on the first run, a folder another tree claimed is refused by name, and a folder that holds generated
/// shaders it did not make is refused rather than pruned. Unlike a tree's `gen/`, an `out` is not cleaned up with
/// anything: cargo leaves a crate's `OUT_DIR` as it is between builds, so a folder reused across them keeps what is
/// current, and the stale outputs of a source that has gone are removed by the run that finds them.
///
/// `out` may be inside `root`, as cargo's `OUT_DIR` under the tree's `target/` is, but it is never the tree itself, nor
/// in or over a folder the tree's own run writes into ([`MADE_IN_TREE`]): the two runs would write, and sweep, the same
/// files.
pub fn make_into(out: &Path, root: &Path, glslang: &Path, sets: &[Set]) -> Result<usize, String> {
    let (out, root) = (absolute(out)?, tree(root)?);
    if let Some(own) = over_trees_own(&settled(&out), &root) {
        return Err(format!(
            "the output folder {} is where the tree {} makes its own shaders ({}): pass a folder apart from it",
            out.display(),
            root.display(),
            own.display()
        ));
    }
    if let Some(why) = nested_in_claimed(&out) {
        return Err(why);
    }
    writes_outside(&out, &root)?;
    claim(&out, &root)?;
    make_at(&out, &root, glslang, sets)
}

/// The tree as the filesystem knows it, and only if it is there: probing and claiming are done for a checkout, and a
/// path that is not a folder would have a run asked about folders that can never exist.
fn tree(root: &Path) -> Result<PathBuf, String> {
    let at = absolute(root)?;
    if !at.is_dir() {
        return Err(format!("there is no tree at {}", root.display()));
    }
    Ok(at)
}

/// Whether `out` sits inside an output folder already claimed for some tree: such a folder is inside another run's
/// stale-output clean-up, and one run's shaders would be another's to remove.
fn nested_in_claimed(out: &Path) -> Option<String> {
    let mut up = out.parent();
    while let Some(parent) = up {
        if let Ok(who) = read_text(&at(parent, OWNER)) {
            return Some(format!(
                "{} is inside {}, which is an output folder already claimed by {}",
                out.display(),
                parent.display(),
                who.trim()
            ));
        }
        up = parent.parent();
    }
    None
}

/// The folders a run in the tree writes into, from its root: `gen` (the lock, `STAMP`, the mods' effects) and the
/// renderer's two header folders. An output folder beside a tree may be anywhere else in it.
const MADE_IN_TREE: [&str; 3] = ["gen", "gpu/vk/shaders", "gpu/vk/host_shaders"];

/// The folder of [`MADE_IN_TREE`] that `dir` is in or over, if any: the tree itself is over all of them.
fn over_trees_own(dir: &Path, root: &Path) -> Option<PathBuf> {
    MADE_IN_TREE.iter().map(|rel| at(root, rel)).find(|own| dir.starts_with(own) || own.starts_with(dir))
}

/// Nothing a run writes under `out` may be the tree's own shaders under another name: a `gen` linked back into the
/// checkout, an output folder spelled with a climb that lands there once its missing folders are made, or a link in
/// one of the deeper folders would let a run that was promised to leave the tree alone write the whole of it. Every
/// folder a full run writes into is asked, each built-in mod's effect folder included, named from the tree's own
/// sources.
fn writes_outside(out: &Path, root: &Path) -> Result<(), String> {
    let home = absolute(out)?;
    for dir in std::iter::once(out.to_path_buf()).chain(written(out, root)?) {
        // (the spelling and where the folders that are there already really are: a `..` over a folder that is not
        //  there yet means something different once that folder is made)
        let (spelled, real) = (settled(&dir), absolute(&dir)?);
        if let Some(own) = over_trees_own(&spelled, root).or_else(|| over_trees_own(&real, root)) {
            return Err(format!(
                "{} would write into the tree after all: {} leads to {}, which is in {}, where the tree makes its own \
                 shaders",
                out.display(),
                dir.display(),
                real.display(),
                own.display()
            ));
        }
        // (and it must stay inside the folder this run claims: a folder of the output that is a link elsewhere sends
        //  the writes, and the clean-up of stale files, into somebody else's tree)
        if !real.starts_with(&home) {
            return Err(format!(
                "{} would write outside the output folder: {} leads to {}",
                out.display(),
                dir.display(),
                real.display()
            ));
        }
    }
    Ok(())
}

/// `path` with each `..` spent on the folder before it, which is what the filesystem does to it once the folders
/// missing from it are made: an output folder spelled through a folder that is not there yet reads as lying outside a
/// tree until that folder exists, and its climb then lands inside the tree.
fn settled(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// The file that says which tree's shaders an output folder holds, and that its generated files are ours to replace.
const OWNER: &str = "gen/shaders/OWNER";

/// Take `out` for `root`, or say why it cannot be taken: it already belongs to another tree, or it already holds
/// generated shaders that no run of this command made there. Claiming it is what makes the stale-output clean-up of a
/// full run safe, so it happens before anything is written.
fn claim(out: &Path, root: &Path) -> Result<(), String> {
    let file = at(out, OWNER);
    let mine = absolute(root)?;
    if file.is_file() {
        return owned_by(&file, &mine, root);
    }
    // Nothing claimed yet. A folder carrying a stamp and no claim was made before the claim file existed, and is taken
    // over: a build that worked keeps working. A folder holding generated files with no stamp was made by a run that
    // does not stamp what it makes, and is refused rather than pruned.
    let stamp = at(out, OUT).join("STAMP");
    if !stamp.is_file() {
        for (folder, _) in OWNED {
            let dir = at(out, folder);
            if dir.is_dir() && !files_under(&dir, |_| true)?.is_empty() {
                return Err(format!(
                    "{} holds generated files this command did not make there: pass an empty output folder",
                    dir.display()
                ));
            }
        }
    } else if let Ok(text) = read_text(&stamp) {
        // (an unclaimed stamp is taken over because an earlier run of this same tree left it, before the claim existed:
        //  one naming sources this tree does not have is another tree's, and taking it over would sweep that folder)
        let foreign = text
            .lines()
            .filter_map(|l| l.split_once("  "))
            .filter(|(kind, _)| *kind != "out")
            .find(|(_, rel)| !at(root, rel).is_file());
        // (the same paths with other bytes are another checkout's too: taking the folder would replace its shaders
        //  with this tree's, and prune what it made)
        let changed = text
            .lines()
            .filter_map(|l| l.split_once("  "))
            .filter(|(kind, _)| *kind != "out")
            .find(|(digest, rel)| sha256(&at(root, rel)).is_ok_and(|now| now != *digest));
        if let Some((_, rel)) = changed {
            return Err(format!(
                "{} names {rel} with other bytes than this tree has: pass an empty output folder",
                stamp.display()
            ));
        }
        if let Some((_, rel)) = foreign {
            return Err(format!(
                "{} names {rel}, which {} does not have: pass an empty output folder",
                stamp.display(),
                root.display()
            ));
        }
    }
    // (and no folder under it may be claimed for a tree of its own: this run would clean the folder above, and that
    //  tree's shaders are in it)
    let leaf = OWNER.rsplit('/').next().unwrap_or(OWNER);
    if let Some(deeper) =
        files_under(out, |_| true)?.into_iter().find(|f| f != &file && f.file_name().is_some_and(|n| n == leaf))
    {
        return Err(format!(
            "{} is claimed below it, at {}: pass an output folder of its own",
            out.display(),
            deeper.display()
        ));
    }
    // (claimed by linking a finished file into place: whoever links first holds the folder, and a second run never reads
    // a claim that is only half written)
    static CLAIMS: AtomicUsize = AtomicUsize::new(0);
    let bytes = claim_bytes(&mine);
    fs::create_dir_all(file.parent().unwrap()).map_err(|e| said(&file, e))?;
    sweep_stale_stages(file.parent().unwrap());
    // (the staging file is taken exclusively, so two runs that name the same one, in different process-id namespaces
    // sharing a folder, cannot both write into it and both call the result their claim)
    let mut stage = None;
    for _ in 0..50 {
        let named = file.parent().unwrap().join(format!(
            ".longshot-claim-{}-{}-{}",
            std::process::id(),
            CLAIMS.fetch_add(1, Ordering::Relaxed),
            clock_nanos(),
        ));
        match fs::File::create_new(&named) {
            Ok(mut made_up) => {
                if let Err(e) = made_up.write_all(&bytes) {
                    let _ = fs::remove_file(&named);
                    return Err(said(&named, e));
                }
                stage = Some(named);
                break;
            }
            // (already taken, by a run of this moment or the leavings of one that stopped: take the next name)
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(said(&named, e)),
        }
    }
    let Some(stage) = stage else {
        return Err(format!("{} holds too many claim files left by runs that stopped: remove them", file.display()));
    };
    let took = fs::hard_link(&stage, &file);
    let _ = fs::remove_file(&stage);
    match took {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => owned_by(&file, &mine, root),
        // (a filesystem that makes no hard links: create the file, and let whoever loses read the winner's claim)
        Err(_) => match fs::File::create_new(&file) {
            Ok(mut made) => {
                if let Err(e) = made.write_all(&bytes) {
                    let _ = fs::remove_file(&file);
                    return Err(said(&file, e));
                }
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => owned_by(&file, &mine, root),
            Err(e) => Err(said(&file, e)),
        },
    }
}

/// Who owns the claim in `file`: this tree when it names her, another tree otherwise. The note is for the real case of
/// a folder whose tree has moved: the claim is only a guard, and removing it releases the folder.
fn owned_by(file: &Path, mine: &Path, root: &Path) -> Result<(), String> {
    // (a claim read in the moment it was made can still be empty: ask again briefly before deciding what it says)
    let want = path_bytes(mine);
    let mut who = fs::read(file).unwrap_or_default();
    for _ in 0..40 {
        if !named_bytes(&who).is_empty() || !file.is_file() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        who = fs::read(file).unwrap_or_default();
    }
    let who = named_bytes(&who);
    if who.is_empty() {
        return Err(format!("{} holds no name: remove it to let a tree claim this folder", file.display()));
    }
    if who == want.as_slice() {
        return Ok(());
    }
    Err(format!(
        "{} belongs to the tree {}, not {}: pass an output folder of its own (removing that file releases a folder \
         whose tree has gone)",
        file.display(),
        String::from_utf8_lossy(who),
        root.display()
    ))
}

/// A run killed mid-claim leaves its staging file behind. The names carry a clock, so one run's leavings are never
/// another run's name, but they do fill the folder until a later run is refused for too many of them: an hour of age
/// says the run that made one is gone, and it is removed.
fn sweep_stale_stages(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let Some(cutoff) = std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(3600)) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(".longshot-claim-") {
            continue;
        }
        let Ok(when) = entry.path().metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if when < cutoff {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The claim's bytes for a tree: its path as the filesystem spells it, and one line end. A lossy spelling is not safe
/// here, since two folders can spell the same: a name that differs only in bytes the text cannot hold, or one that ends
/// in a space, would otherwise stand for the other and its outputs would be swept.
fn claim_bytes(root: &Path) -> Vec<u8> {
    let mut bytes = path_bytes(root);
    bytes.push(b'\n');
    bytes
}

/// A path's own bytes, never a lossy spelling: Unix's as they are, and Windows' UTF-16 as WTF-8, which keeps a lone
/// surrogate apart from the replacement character. Written out by hand rather than taken from `as_encoded_bytes`,
/// whose encoding Rust leaves unspecified and does not promise to keep between versions: a claim is read again by a
/// later build.
fn path_bytes(root: &Path) -> Vec<u8> {
    #[cfg(unix)]
    let raw = std::os::unix::ffi::OsStrExt::as_bytes(root.as_os_str()).to_vec();
    #[cfg(windows)]
    let raw = wtf8(std::os::windows::ffi::OsStrExt::encode_wide(root.as_os_str()));
    #[cfg(not(any(unix, windows)))]
    let raw = root.as_os_str().as_encoded_bytes().to_vec();
    raw
}

/// UTF-16 as WTF-8: UTF-8, and a lone surrogate as the three bytes UTF-8's pattern gives its value, which no character
/// is ever written as.
#[cfg(any(windows, test))]
fn wtf8(units: impl Iterator<Item = u16>) -> Vec<u8> {
    let mut raw = Vec::new();
    for unit in char::decode_utf16(units) {
        match unit {
            Ok(c) => raw.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(e) => {
                let u = e.unpaired_surrogate();
                raw.extend([0xE0 | (u >> 12) as u8, 0x80 | ((u >> 6) & 0x3F) as u8, 0x80 | (u & 0x3F) as u8]);
            }
        }
    }
    raw
}

/// A claim's name, its line end taken off: the only trimming done, so a path that ends in a space stays itself.
fn named_bytes(claim: &[u8]) -> &[u8] {
    // (only the line end this crate wrote comes off: a legal Unix name can end in a line end of its own, and
    //  stripping that too would let a different tree spell the same and take the folder)
    let mut end = claim.len();
    if end > 0 && claim[end - 1] == b'\n' {
        end -= 1;
        if end > 0 && claim[end - 1] == b'\r' {
            end -= 1;
        }
    }
    &claim[..end]
}

/// Nanoseconds, to keep two runs that share a process id from naming the same staging file.
fn clock_nanos() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0)
}

/// The shaders of `sets` made where a build can read them: in the tree at `root` when it can be written ([`make`]), else
/// under `out` ([`make_into`]). A build of its own needs no lock against another: each has its own `out`.
///
/// A tree that already holds current shaders is answered before its folders are probed at all: it wrote nothing and
/// needs nothing, which is the test farm's and a release pack's path, and probing first would recompile every shader
/// into `out` for nothing.
pub fn make_for_build(root: &Path, out: &Path, glslang: &Path, sets: &[Set]) -> Result<Made, String> {
    build_asking(root, out, glslang, sets, &probe)
}

/// The test seam of [`make_for_build`]: each folder is asked with `ask` instead of [`probe`], so a test can give the
/// answer a sealed tree gives (or any other error) whoever runs it, root included.
fn build_asking(root: &Path, out: &Path, glslang: &Path, sets: &[Set], ask: &Asking) -> Result<Made, String> {
    let (root, out) = (tree(root)?, absolute(out)?);
    if sets == Set::ALL && current(&root, &root, &version_line(glslang)?) {
        return Ok(Made { at: root, made: 0, why: None });
    }
    if let Some(why) = unwritable_asking(&root, ask)? {
        let made = make_into(&out, &root, glslang, sets)?;
        return Ok(Made { at: out, made, why: Some(why) });
    }
    let made = make(&root, glslang, sets)?;
    Ok(Made { at: root, made, why: None })
}

/// What [`make_for_build`] did.
#[derive(Debug)]
pub struct Made {
    /// The folder the outputs are under, tree-shaped: their paths from it are their paths in a tree.
    pub at: PathBuf,
    /// How many were compiled now (0 when a `STAMP` said they were already current).
    pub made: usize,
    /// Why the tree could not hold them, when it could not: for the caller to say in its own words.
    pub why: Option<String>,
}

/// Whether `root` cannot hold its own generated shaders: why, when a folder that a full run writes into refuses a new
/// file for want of permission or on a read-only filesystem (a read-only checkout: a package manager's store, a
/// packaging container, a test farm's sandbox). [`make`] fails at the same write; this lets a caller pick [`make_into`]
/// before trying it. Every folder a full run writes into is asked, not only `gen`, so a tree that can hold its lock but
/// not its renderer's headers is not promised a run that fails halfway. A partial run writes into fewer of them, and
/// asking after the rest only spends a probe file. A tree that turns unwritable in between fails as it does without
/// this, and one that turns writable merely gets its shaders in the other folder, which its builder then refuses until
/// they are made in the tree.
///
/// Any other answer is an error, said as it is: a full disk, an I/O error, a process out of files, a file standing
/// where a folder is needed, or a `game/mods` that cannot be listed is a fault to fix, not a tree to build beside.
pub fn unwritable(root: &Path) -> Result<Option<String>, String> {
    unwritable_asking(root, &probe)
}

/// How a folder is asked whether it can hold a file: [`probe`], or a test's stand-in.
type Asking = dyn Fn(&Path) -> std::io::Result<()>;

fn unwritable_asking(root: &Path, ask: &Asking) -> Result<Option<String>, String> {
    if !root.is_dir() {
        return Err(format!("there is no tree at {}", root.display()));
    }
    for dir in written(root, root)? {
        match ask(&dir) {
            Ok(()) => {}
            // (only these say the tree cannot hold a file: everything else would fail the same way beside it, or is
            //  a fault the person building has to see)
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                return Ok(Some(said(&dir, e)));
            }
            Err(e) => return Err(said(&dir, e)),
        }
    }
    Ok(None)
}

/// Whether one file can be made and given back in the folder `dir` would live in: itself where it is a folder, else the
/// nearest folder above it that is, which is the one that would have to allow it. Asking this way leaves nothing behind
/// when the answer is no, and a folder blocked by a file of the same name is refused as the folder that cannot be made.
/// A file standing there instead is an error of its own, never a refusal. The probe file is removed when it can be; a
/// folder that will not give it back is answered as writable, because a program with the file open, or an antivirus on
/// Windows, is not a tree that cannot hold its shaders.
fn probe(dir: &Path) -> std::io::Result<()> {
    let held = holder(dir);
    // (a file where a folder is wanted, at any depth of the path, is not a folder that can be made: the run would
    //  fail at it with "Not a directory" after writing some of its outputs)
    if !held.is_dir() {
        return Err(std::io::Error::other(format!("{} is in the way: a folder is needed there", held.display())));
    }
    static N: AtomicUsize = AtomicUsize::new(0);
    let file = held.join(format!(".longshot-writable-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    // (made readable rather than private: a folder that will not give the file back keeps it, and a later run from
    //  another account must be able to see past it rather than fail at it)
    let mut made_up = fs::File::create_new(&file)?;
    made_up.write_all(b"")?;
    drop(made_up);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(&file, fs::Permissions::from_mode(0o644));
    }
    let _ = fs::remove_file(&file);
    Ok(())
}

/// The folder a new `dir` would be created in: the nearest thing above it that is there at all, which is a file when a
/// folder was wanted, and [`probe`] says so.
fn holder(dir: &Path) -> PathBuf {
    let mut at = dir;
    while !at.exists() {
        match at.parent() {
            Some(parent) => at = parent,
            None => break,
        }
    }
    at.to_path_buf()
}

/// A folder listing that tolerates only "there is no folder here": absent, or a file standing where one is wanted.
/// A folder that is there and cannot be listed is an error, so a caller that asks about it fails closed instead of
/// answering from a list it could not read.
fn listed(dir: &Path, found: Result<Vec<PathBuf>, String>) -> Result<Vec<PathBuf>, String> {
    match found {
        Ok(files) => Ok(files),
        Err(e) => match fs::metadata(dir) {
            Err(m) if m.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Ok(md) if !md.is_dir() => Ok(Vec::new()),
            _ => Err(e),
        },
    }
}

/// The folders a full run writes into under `dest`: `gen` (its `shaders.lock`), `gen/shaders` (its `STAMP` and the
/// effects beside it), the renderer's two header folders, and the folder each built-in mod's effect lands in. Asking
/// every folder an output needs, rather than only the top ones, is what keeps a tree that can hold its headers but not
/// one mod's deeper folder from being promised a run that fails halfway through. The effect folders mirror the sources
/// of `src`, which is how the `mods` set finds them, and `dest` is the tree itself except when a run is being asked
/// where its outputs would land beside a tree.
fn written(dest: &Path, src: &Path) -> Result<Vec<PathBuf>, String> {
    let mut dirs = vec![
        at(dest, "gen"),
        at(dest, OUT),
        at(dest, "gpu/vk/shaders"),
        at(dest, "gpu/vk/host_shaders"),
        at(dest, "gen/shaders/mods"),
    ];
    let mods = at(src, "game/mods");
    let looked = |name: &str| !name.starts_with('.') && name != "node_modules" && name != "dist";
    let mut seen = dirs.iter().cloned().collect::<std::collections::BTreeSet<_>>();
    for file in listed(&mods, files_under(&mods, looked))? {
        let Ok(rel) = rel_of(&mods, &file) else { continue };
        if !rel.ends_with(".glsl") || !rel.contains('/') {
            continue;
        }
        let Some(cut) = rel.rfind('/') else { continue };
        // (one folder for all of a mod's effects: asking it twice would spend a probe file per source)
        if seen.insert(at(dest, &format!("gen/shaders/mods/{}", &rel[..cut]))) {
            dirs.push(at(dest, &format!("gen/shaders/mods/{}", &rel[..cut])));
        }
    }
    Ok(dirs)
}

/// [`make`] with the writes under `made` and the reads from `root`: the same folder for a tree that holds its own
/// shaders, and `made` elsewhere for a build that owns its output folder ([`make_into`]).
fn make_at(made: &Path, root: &Path, glslang: &Path, sets: &[Set]) -> Result<usize, String> {
    let all = sets == Set::ALL;
    let version = version_line(glslang)?;
    if all && current(made, root, &version) {
        return Ok(0);
    }
    let lock = at(made, "gen/shaders.lock");
    fs::create_dir_all(at(made, "gen")).map_err(|e| said(&lock, e))?;
    // (a lock left as a link elsewhere is replaced, so the run can take one of its own: the open below never follows
    //  a link, and would stop at it)
    if fs::symlink_metadata(&lock).is_ok_and(|md| md.file_type().is_symlink()) {
        fs::remove_file(&lock).map_err(|e| said(&lock, e))?;
    }
    let lock_file = open_lock(&lock).map_err(|e| said(&lock, e))?;
    lock_file.lock().map_err(|e| said(&lock, e))?;
    if all && current(made, root, &version) {
        return Ok(0);
    }
    let c = compile(root, glslang, sets, None)?;
    for (rel, bytes) in &c.outputs {
        put(&at(made, rel), bytes)?;
    }
    if all {
        for (folder, end) in OWNED {
            for file in files_under(&at(made, folder), |_| true)? {
                if file.to_string_lossy().ends_with(end)
                    && !others(&file)
                    && !c.outputs.contains_key(&rel_of(made, &file)?)
                {
                    remove_stale(&file)?;
                }
            }
        }
        let mut stamp = format!("glslang {version}\n");
        stamp.extend(c.inputs.iter().map(|(rel, sha)| format!("{sha}  {rel}\n")));
        stamp.extend(c.outputs.keys().map(|rel| format!("out  {rel}\n")));
        put(&at(made, OUT).join("STAMP"), stamp.as_bytes())?;
    }
    Ok(c.outputs.len())
}

/// Whether `file` is another run's for a moment, never an output: a folder being asked whether it can hold a file
/// ([`probe`]) is asked without the lock, and its probe file comes and goes beside the outputs.
fn others(file: &Path) -> bool {
    file.file_name()
        .map(|n| n.to_string_lossy())
        .is_some_and(|n| n.starts_with(".longshot-writable-") || n.starts_with(".longshot-claim-"))
}

/// A stale output removed. One already gone is what was wanted: the probe of a run beside this one gives its file
/// back between the listing and the removal.
fn remove_stale(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(said(file, e)),
        _ => Ok(()),
    }
}

/// The lock file at `path`, made when it is not there and never written: opened without truncating, so a lock hard-linked
/// to another file (a tree copied with `cp -al`) leaves that file's bytes as they are, and without following a link, so
/// a link put there in the meantime can neither change nor make a file anywhere else.
fn open_lock(path: &Path) -> std::io::Result<fs::File> {
    let mut opening = fs::OpenOptions::new();
    opening.create(true).write(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opening, libc::O_NOFOLLOW);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(
        &mut opening,
        windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
    );
    opening.open(path)
}

/// The shaders of `sets` compiled twice, to the same bytes, nothing written: how many. Each FSR 3.1 module passes
/// `spirv_val` when it is given.
pub fn check(root: &Path, glslang: &Path, sets: &[Set], spirv_val: Option<&Path>) -> Result<usize, String> {
    let root = &absolute(root)?;
    let (a, b) = (compile(root, glslang, sets, spirv_val)?, compile(root, glslang, sets, None)?);
    let differ: Vec<&str> = a
        .outputs
        .iter()
        .filter(|(rel, bytes)| b.outputs.get(*rel) != Some(bytes))
        .map(|(rel, _)| rel.as_str())
        .collect();
    if !differ.is_empty() {
        return Err(format!("two compiles differ: {}", differ.join(", ")));
    }
    Ok(a.outputs.len())
}

/// Whether the `STAMP` under `made` names this glslang, inputs that all still have their SHA-256 in `root`, and outputs
/// that are there under `made`.
fn current(made: &Path, root: &Path, version: &str) -> bool {
    let Ok(text) = fs::read_to_string(at(made, OUT).join("STAMP")) else { return false };
    let Ok(globbed) = globbed(root) else { return false };
    let listed: BTreeSet<&str> = text.lines().filter_map(|l| l.split_once("  ")).map(|(_, rel)| rel).collect();
    text.lines().next().is_some_and(|l| l.strip_prefix("glslang ") == Some(version))
        // (a source the stamp never named is not covered by checking the lines it does name: a file added since the
        //  last run would never have its output made, and the clean-up would sweep whatever stands in its place)
        && globbed.iter().all(|rel| listed.contains(rel.as_str()))
        && text.lines().skip(1).all(|line| match line.split_once("  ") {
            Some(("out", rel)) => at(made, rel).is_file(),
            Some((digest, rel)) => sha256(&at(root, rel)).is_ok_and(|now| now == digest),
            None => false,
        })
}

/// The mods' screen effects (`.glsl` files in a folder of `game/mods`), outside dot folders, `node_modules` and `dist`, as
/// `mod shaders` looks.
fn mod_effects(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mods = at(root, "game/mods");
    let looked = |name: &str| !name.starts_with('.') && name != "node_modules" && name != "dist";
    let mut found = Vec::new();
    for file in files_under(&mods, looked)? {
        if rel_of(&mods, &file)?.contains('/') && file.to_string_lossy().ends_with(".glsl") {
            found.push(file);
        }
    }
    Ok(found)
}

/// The host shaders' `.glsl` includes: the `.glsl` files directly in `gpu/vk/host_shaders` (not its subfolders).
fn host_includes(root: &Path) -> Result<Vec<PathBuf>, String> {
    let all = files_under(&at(root, "gpu/vk/host_shaders"), |_| false)?;
    Ok(all.into_iter().filter(|f| f.extension().is_some_and(|e| e == "glsl")).collect())
}

/// The inputs a full run finds by listing folders, from the root: the mods' effects, the host includes and the FidelityFX
/// GPU tree.
fn globbed(root: &Path) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    // (a folder that is not there globs nothing rather than answering "not current": the vendor SDKs are never
    //  committed, so a checkout without them would otherwise recompile every shader on every build. A folder that IS
    //  there and cannot be listed is a different answer: swallowing that would let a tree whose sources cannot be
    //  enumerated read as current, and its stale outputs would be served and kept)
    let files = [
        listed(&at(root, "game/mods"), mod_effects(root))?,
        listed(&at(root, "gpu/vk/host_shaders"), host_includes(root))?,
        listed(&at(root, FFX_GPU), files_under(&at(root, FFX_GPU), |_| true))?,
    ];
    for file in files.iter().flatten() {
        found.insert(rel_of(root, file)?);
    }
    Ok(found)
}

// ---- glslang ----

/// The version of glslang `root`'s tools.lock pins (`tool glslang <version> ...`).
pub fn pinned_version(root: &Path) -> Option<String> {
    let lock = fs::read_to_string(root.join("tools.lock")).ok()?;
    lock.lines().find_map(|l| l.strip_prefix("tool glslang ")?.split(' ').next().map(String::from))
}

/// The pinned glslang, or `None`: `LONGSHOT_GLSLANG`'s, the tree's (`toolchain/glslang`: `mise run tools`), then the
/// PATH's, each only when its version is [`pinned_version`]. `LONGSHOT_GLSLANG=none`: none (a PC without it, for the
/// checks).
pub fn pinned(root: &Path) -> Option<PathBuf> {
    pinned_of(root, std::env::var_os("LONGSHOT_GLSLANG"), on_path)
}

fn pinned_of(root: &Path, named: Option<OsString>, on_path: impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if named.as_deref() == Some("none".as_ref()) {
        return None;
    }
    let end = format!(":{}", pinned_version(root)?);
    let bin = at(root, "toolchain/glslang/bin");
    let tree = GLSLANG.map(|n| bin.join(format!("{n}{}", std::env::consts::EXE_SUFFIX)));
    let candidates = named.map(PathBuf::from).into_iter().chain(tree).chain(GLSLANG.into_iter().filter_map(on_path));
    candidates.filter(|c| c.is_file()).find(|c| version_line(c).is_ok_and(|v| v.ends_with(&end)))
}

/// The PATH's glslang, whatever its version.
pub fn any_glslang() -> Option<PathBuf> {
    GLSLANG.into_iter().find_map(on_path)
}

/// The program `name`: a path as it is when it is a file, a bare name looked for on the PATH.
pub fn on_path(name: &str) -> Option<PathBuf> {
    if Path::new(name).components().count() > 1 {
        return Some(PathBuf::from(name)).filter(|p| p.is_file());
    }
    let exe = std::env::consts::EXE_SUFFIX;
    let file = if name.ends_with(exe) { name.to_string() } else { format!("{name}{exe}") };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&file)).find(|p| p.is_file())
}

/// The first line `glslang --version` prints.
fn version_line(glslang: &Path) -> Result<String, String> {
    let out = run(Command::new(glslang).arg("--version"), "glslang --version")?;
    Ok(String::from_utf8_lossy(&out).lines().next().unwrap_or_default().trim().to_string())
}

// ---- the recipes ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipes {
    host: Vec<HostShader>,
    builtin: Vec<Builtin>,
    fsr3: Fsr3,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostShader {
    name: String,
    /// The shader it is built from, when not its own.
    source: Option<String>,
    #[serde(default)]
    defines: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Builtin {
    name: String,
    source: String,
    target: String,
    #[serde(default)]
    defines: Vec<String>,
    /// It includes the FidelityFX SDK's GPU headers, as "FidelityFX/gpu/...".
    #[serde(default)]
    ffx: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fsr3 {
    upscaler: Family,
    interpolation: Family,
    optical_flow: Family,
    patches: Vec<Patch>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Family {
    passes: String,
    options: Vec<String>,
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Variant {
    name: String,
    source: String,
    #[serde(default)]
    defines: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    file: String,
    old: String,
    new: String,
    #[serde(default = "one")]
    count: usize,
}

fn one() -> usize {
    1
}

fn recipes(root: &Path) -> Result<Recipes, String> {
    toml::from_str(&read_text(&at(root, RECIPES))?).map_err(|e| format!("{RECIPES}: {e}"))
}

/// Frame interpolation's GPU headers with `patches` applied, in `dst`: the folder goes ahead of the SDK's on the include
/// path, so "frameinterpolation/..." and the headers' own includes of each other find these.
fn patch_headers(src: &Path, dst: &Path, patches: &[Patch]) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| said(dst, e))?;
    let mut texts = BTreeMap::new();
    for file in files_under(src, |_| true)? {
        texts.insert(rel_of(src, &file)?, read_text(&file)?);
    }
    for p in patches {
        let text = texts.get_mut(&p.file).ok_or_else(|| format!("fsr3: {} is not in {}", p.file, src.display()))?;
        let found = text.matches(&p.old).count();
        if found != p.count {
            return Err(format!(
                "fsr3: {}: expected {} of {:.70?}, found {found} (the SDK changed: write the patch again)",
                p.file,
                p.count,
                p.old.trim()
            ));
        }
        *text = text.replace(&p.old, &p.new);
    }
    texts.iter().try_for_each(|(rel, text)| put(&at(dst, rel), text.as_bytes()))
}

// ---- the compiles ----

/// One shader to compile.
struct Job {
    set: Set,
    /// glslang's arguments, but the output's.
    args: Vec<OsString>,
    /// A C header of an array of this name, its line ends `\n`; else the SPIR-V itself.
    array: Option<String>,
    /// The header's text before glslang's.
    head: String,
    /// Where glslang runs.
    cwd: PathBuf,
    /// The output, from the root.
    out: String,
}

/// The jobs of `sets`, and the files they read, from the root; what a job needs made first is made in `scratch`.
fn jobs(root: &Path, sets: &[Set], scratch: &Path) -> Result<(Vec<Job>, BTreeSet<String>), String> {
    let r = recipes(root)?;
    let mut jobs = Vec::new();
    let mut inputs = BTreeSet::from([RECIPES.to_string(), CODE.to_string()]);
    for set in sets {
        match set {
            Set::Fsr3 => {
                let gpu = at(root, FFX_GPU);
                let patched = scratch.join("patched-gpu");
                let headers = patched.join("frameinterpolation");
                patch_headers(&gpu.join("frameinterpolation"), &headers, &r.fsr3.patches)?;
                let (upscaler, flow) = (gpu.join("fsr3upscaler"), gpu.join("opticalflow"));
                for (family, includes, default) in [
                    (&r.fsr3.upscaler, vec![&gpu, &upscaler], SHARPENS),
                    (&r.fsr3.interpolation, vec![&patched, &gpu, &headers, &flow], ""),
                    (&r.fsr3.optical_flow, vec![&gpu, &flow], ""),
                ] {
                    let includes: Vec<OsString> = includes.iter().map(|d| joined("-I", d)).collect();
                    for v in &family.variants {
                        let rel = format!("{}/{}", family.passes, v.source);
                        let mut args: Vec<OsString> = vec!["-S".into(), "comp".into()];
                        args.extend(includes.iter().cloned());
                        args.extend(defines(&family.options));
                        args.extend(defines(&v.defines));
                        if !default.is_empty() && !v.defines.iter().any(|d| d.starts_with(default)) {
                            args.push(format!("-D{default}=0").into());
                        }
                        args.extend(["--target-env".into(), "spirv1.3".into(), at(root, &rel).into()]);
                        inputs.insert(rel);
                        jobs.push(Job {
                            set: *set,
                            args,
                            array: Some(format!("FSR3_{}_COMP_SPV", v.name.to_uppercase())),
                            head: String::new(),
                            cwd: root.to_path_buf(),
                            out: format!("gpu/vk/shaders/fsr3_{}_comp_spv.h", v.name),
                        });
                    }
                }
                for file in files_under(&gpu, |_| true)? {
                    inputs.insert(rel_of(root, &file)?);
                }
            }
            Set::Host => {
                for HostShader { name, source, defines } in &r.host {
                    let source = source.as_ref().unwrap_or(name);
                    let (comp, notice) =
                        (format!("gpu/vk/host_shaders/{source}.comp"), format!("gpu/vk/host_shaders/{name}.notice"));
                    let mut args: Vec<OsString> = vec!["--target-env".into(), "vulkan1.1".into()];
                    args.extend(defines.iter().map(|d| format!("-D{d}").into()));
                    // (the folder's .glsl files are what its shaders #include: GL_GOOGLE_include_directive)
                    args.push(joined("-I", &at(root, "gpu/vk/host_shaders")));
                    args.push(at(root, &comp).into());
                    jobs.push(Job {
                        set: *set,
                        // (the target as Eden builds them)
                        args,
                        array: Some(format!("{}_COMP_SPV", name.to_uppercase())),
                        head: read_text(&at(root, &notice))?,
                        cwd: root.to_path_buf(),
                        out: format!("gpu/vk/host_shaders/{name}_comp_spv.h"),
                    });
                    inputs.extend([comp, notice]);
                }
                for file in files_under(&at(root, "gpu/vk/host_shaders"), |_| false)?
                    .into_iter()
                    .filter(|f| f.extension().is_some_and(|e| e == "glsl"))
                {
                    inputs.insert(rel_of(root, &file)?);
                }
            }
            Set::Builtin => {
                for b in &r.builtin {
                    let rel = format!("gpu/vk/shaders/{}", b.source);
                    let array = format!("{}_SPV", b.name.to_uppercase());
                    let mut words = vec![format!("glslangValidator -V --target-env {}", b.target)];
                    words.extend(b.defines.iter().map(|d| format!("-D{d}")));
                    words.push(format!("--vn {array}"));
                    let mut args: Vec<OsString> = vec!["--target-env".into(), b.target.clone().into()];
                    args.extend(defines(&b.defines));
                    if b.ffx {
                        args.push(joined("-I", &at(root, FFX_INCLUDE)));
                        for file in files_under(&at(root, FFX_GPU), |_| true)? {
                            inputs.insert(rel_of(root, &file)?);
                        }
                    }
                    args.push(at(root, &rel).into());
                    jobs.push(Job {
                        set: *set,
                        args,
                        array: Some(array),
                        head: format!(
                            "// {} sha256 {} (gen-shaders builtin: {})\n",
                            b.source,
                            sha256(&at(root, &rel))?,
                            words.join(" ")
                        ),
                        cwd: root.to_path_buf(),
                        out: format!("gpu/vk/shaders/{}_spv.h", b.name),
                    });
                    inputs.insert(rel);
                }
            }
            Set::Mods => {
                let mods = at(root, "game/mods");
                // (outside dot folders, node_modules and dist, as `mod shaders` looks)
                let looked = |name: &str| !name.starts_with('.') && name != "node_modules" && name != "dist";
                for file in files_under(&mods, looked)? {
                    let in_mods = rel_of(&mods, &file)?;
                    if !in_mods.ends_with(".glsl") || !in_mods.contains('/') {
                        continue;
                    }
                    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else { continue };
                    jobs.push(Job {
                        set: *set,
                        args: vec![
                            "-g".into(),
                            "-S".into(),
                            "frag".into(),
                            "--target-env".into(),
                            "vulkan1.0".into(),
                            name.into(),
                        ],
                        array: None,
                        head: String::new(),
                        // (run beside the file, named alone: -g keeps its name and source in the module, never this
                        // PC's path)
                        cwd: dir.to_path_buf(),
                        out: format!("gen/shaders/mods/{in_mods}.spv"),
                    });
                    inputs.insert(rel_of(root, &file)?);
                }
            }
        }
    }
    Ok((jobs, inputs))
}

/// What [`compile`] made.
struct Compiled {
    /// Each output, from the root, and its bytes.
    outputs: BTreeMap<String, Vec<u8>>,
    /// Each input, from the root, and its SHA-256 (as it was before the compile: one changed during it is out of date).
    inputs: BTreeMap<String, String>,
}

/// The shaders of `sets` compiled, as many at once as the PC has threads.
fn compile(root: &Path, glslang: &Path, sets: &[Set], spirv_val: Option<&Path>) -> Result<Compiled, String> {
    let glslang = &absolute(glslang)?;
    let scratch = Scratch::new()?;
    let (jobs, read) = jobs(root, sets, &scratch.0)?;
    let mut inputs = BTreeMap::new();
    for rel in read {
        let sha = sha256(&at(root, &rel))?;
        inputs.insert(rel, sha);
    }
    let next = AtomicUsize::new(0);
    let made = Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from).min(jobs.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let result = compile_one(job, glslang, &scratch.0.join(format!("{i}.spv")), spirv_val);
                    made.lock().unwrap_or_else(|p| p.into_inner()).insert(i, result);
                }
            });
        }
    });
    let mut outputs = BTreeMap::new();
    for (i, result) in made.into_inner().unwrap_or_else(|p| p.into_inner()) {
        if outputs.insert(jobs[i].out.clone(), result?).is_some() {
            return Err(format!("{} is made twice", jobs[i].out));
        }
    }
    Ok(Compiled { outputs, inputs })
}

/// One shader's output; `to`, glslang's file. An FSR 3.1 pass is compiled to SPIR-V too for `spirv_val`.
fn compile_one(job: &Job, glslang: &Path, to: &Path, spirv_val: Option<&Path>) -> Result<Vec<u8>, String> {
    let glslang_to = |array: Option<&String>, to: &Path| -> Result<Vec<u8>, String> {
        let mut cmd = Command::new(glslang);
        cmd.current_dir(&job.cwd).args(["-V", "--quiet"]);
        if let Some(array) = array {
            cmd.args(["--vn", array]);
        }
        run(cmd.arg("-o").arg(to).args(&job.args), &format!("{}: glslang", job.out))?;
        fs::read(to).map_err(|e| said(to, e))
    };
    let bytes = glslang_to(job.array.as_ref(), to)?;
    if job.array.is_none() {
        return Ok(bytes);
    }
    if let (Set::Fsr3, Some(val)) = (job.set, spirv_val) {
        let module = to.with_extension("module.spv");
        glslang_to(None, &module)?;
        run(Command::new(val).arg(&module), &format!("{}: spirv-val", job.out))?;
    }
    let text = String::from_utf8(bytes).map_err(|e| said(to, e))?;
    Ok(format!("{}{}", job.head, text.replace("\r\n", "\n")).into_bytes())
}

fn defines(names: &[String]) -> impl Iterator<Item = OsString> {
    names.iter().map(|d| format!("-D{d}").into())
}

fn joined(option: &str, path: &Path) -> OsString {
    let mut s = OsString::from(option);
    s.push(path);
    s
}

/// The command's standard output; what it said when it fails.
fn run(cmd: &mut Command, what: &str) -> Result<Vec<u8>, String> {
    let out = cmd.output().map_err(|e| format!("{what}: {e}"))?;
    if !out.status.success() {
        let text = [out.stdout, out.stderr].concat();
        return Err(format!("{what} failed ({})\n{}", out.status, String::from_utf8_lossy(&text)));
    }
    Ok(out.stdout)
}

// ---- files ----

/// A folder for glslang's files, removed when done.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("longshot-shaders-{}-{n}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Ok(Scratch(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(said(&dir, e)),
            }
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn said(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

/// `rel` (with `/`) under `root`.
fn at(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |p, part| p.join(part))
}

fn absolute(path: &Path) -> Result<PathBuf, String> {
    // Resolved as far as the filesystem goes, then joined back. Two spellings of one folder, through a symlink or with
    // a `..`, have to be known as one folder: otherwise a tree's own claim on its output folder reads as another tree's,
    // and a folder inside the tree reads as one beside it. A path whose last folders are not there yet (`gen` and what
    // is in it before a first run) is resolved to the nearest folder that is, and the rest is added as it was said.
    if let Ok(real) = fs::canonicalize(path) {
        return Ok(real);
    }
    let full = std::path::absolute(path).map_err(|e| said(path, e))?;
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    let mut at = full.as_path();
    loop {
        if let Ok(real) = fs::canonicalize(at) {
            let mut found = real;
            for name in missing.iter().rev() {
                found.push(name);
            }
            return Ok(found);
        }
        match at.parent() {
            Some(parent) => {
                // (`..` and `.` have no file name: carry them as they were said, so a path that climbs out of a folder
                // that is not there yet still means the folder it means, rather than one inside the folder that is not)
                let name = match at.components().next_back() {
                    Some(std::path::Component::ParentDir) => Some(std::ffi::OsString::from("..")),
                    Some(std::path::Component::CurDir) => Some(std::ffi::OsString::from(".")),
                    _ => at.file_name().map(|n| n.to_os_string()),
                };
                if let Some(name) = name {
                    missing.push(name);
                }
                at = parent;
            }
            None => return Err(said(path, std::io::Error::other("no folder of it is there"))),
        }
    }
}

/// `file`'s path from `root`, with `/`.
fn rel_of(root: &Path, file: &Path) -> Result<String, String> {
    let rel = file.strip_prefix(root).map_err(|e| said(file, e))?;
    Ok(rel.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("/"))
}

/// The files under `dir` (none when it is not there), in folders whose name `enter` takes, sorted.
fn files_under(dir: &Path, enter: impl Fn(&str) -> bool + Copy) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    let entries = match fs::read_dir(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(found),
        entries => entries.map_err(|e| said(dir, e))?,
    };
    for entry in entries {
        let entry = entry.map_err(|e| said(dir, e))?;
        if entry.file_type().map_err(|e| said(dir, e))?.is_dir() {
            if enter(&entry.file_name().to_string_lossy()) {
                found.extend(files_under(&entry.path(), enter)?);
            }
        } else {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// A text file, its line ends `\n`.
fn read_text(path: &Path) -> Result<String, String> {
    Ok(fs::read_to_string(path).map_err(|e| said(path, e))?.replace("\r\n", "\n"))
}

fn sha256(path: &Path) -> Result<String, String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path).map_err(|e| said(path, e))?)))
}

/// `bytes` at `path`, through `<path>.part` (never a half-written file); a file that has them is left alone. The part
/// file is always a new one: one that is there is removed first, and the new one is made exclusively, which never
/// opens a file that is there or follows a link put there in between.
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|now| now == bytes) {
        return Ok(());
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let dir = path.parent().unwrap_or(path);
    // (a `<path>.part` that is already there is removed, not written through: a symlink there leads elsewhere, and a
    //  hard link shares the inode of a file in the tree, so writing through either changes the tree's own file)
    let part_path = Path::new(&part);
    match fs::symlink_metadata(part_path) {
        Ok(_) => fs::remove_file(part_path).map_err(|e| said(path, e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(said(part_path, e)),
    }
    fs::create_dir_all(dir)
        .and_then(|()| fs::File::create_new(part_path))
        .and_then(|mut made| made.write_all(bytes))
        .and_then(|()| fs::rename(&part, path))
        .map_err(|e| said(path, e))
}

#[cfg(test)]
mod tests;
