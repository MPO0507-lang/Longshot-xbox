//! `longshot/gfx`'s `model`: a mod's glTF models, read off the game's thread for the world layer to draw
//! (`gfx.world.model`, [`super::gfx`]; the spec's 10.1). And, with `game:` before the name (`model("game:Enemy_Octorok")`),
//! one of the game's own models (by an actor's name, through its ModelInfo, or a model's), read from the player's
//! RomFS by [`content::assets::game_model::read`] into the same form, held in memory only. A mod's path never has a
//! `:` ([`super::files::path_ok`] refuses one), so the prefix cannot name a file of the mod's.
//!
//! `model(path)` checks the path (as `longshot/files` does), makes the mod a [`Model`](crate::bindings::HandleType)
//! handle at once and hands the read to the models' reader thread: the file and the files it names (its `.bin`,
//! its images: beside it in the mod's folder, never through a link or out of it) are read and checked by
//! [`content::assets::gltf::read`], and the Promise settles with the handle once the model is held, or is rejected
//! saying why. The mod sees the handle only then: a model a script holds is always read.
//!
//! What a mod's models hold once read is charged to it while anything holds them (its handle, a world shape that draws
//! it, a list the renderer may still read): at most [`MODELS_BYTES`] a mod, and at most [`MODELS_LOADING`] reads
//! waiting. A failed read's handle is let go at the frame's end.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use content::assets::{game_model, gltf};
use game_sites::MainThread;

use crate::bindings::{HandleType, ModelApi, ModelInfo, Vec3, resolve};
use crate::call::{CallCx, ModId, Promise};
use crate::disk::{Disk, DiskError};
use crate::error::{ApiError, ApiResult, ErrorClass};
use crate::journal::LiveKey;
use crate::value::Handle;

use super::Services;
use super::host::WorldMesh;
use super::slots::Slots;

/// What a mod's models hold together once read, at most (the spec's 64 MB of meshes and textures).
pub const MODELS_BYTES: usize = 64 << 20;
/// A mod's model reads waiting at once, at most.
pub const MODELS_LOADING: usize = 4;
/// Models every mod holds together, at most (handles).
pub const MODELS_MAX: usize = 1024;

/// Each mod's charge: the bytes its models hold, its reads waiting.
#[derive(Debug, Default)]
struct Held {
    bytes: usize,
    loading: usize,
}

type Ledger = Arc<Mutex<BTreeMap<ModId, Held>>>;

fn lock(l: &Ledger) -> std::sync::MutexGuard<'_, BTreeMap<ModId, Held>> {
    l.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A model's bytes charged to its mod, given back when the last holder lets it go.
#[derive(Debug)]
pub struct Charge {
    ledger: Ledger,
    owner: ModId,
    bytes: usize,
}

impl Drop for Charge {
    fn drop(&mut self) {
        if let Some(h) = lock(&self.ledger).get_mut(&self.owner) {
            h.bytes = h.bytes.saturating_sub(self.bytes);
        }
    }
}

/// A read's outcome: the model, or a failed read (its handle let go at the frame's end).
type Outcome = Arc<OnceLock<Option<Arc<WorldMesh>>>>;

struct Slot {
    read: Outcome,
    path: String,
    live: LiveKey,
}

/// What a read reads: a model of the mod's folder, or one of the game's by its name.
enum Source {
    File { root: PathBuf, rel: String },
    Game { name: String },
}

struct Job {
    owner: ModId,
    source: Source,
    handle: Handle,
    read: Outcome,
    promise: Promise,
}

/// The bytes a game model's file may have at most, decoded.
const GAME_FILE_BYTES: usize = 256 << 20;
/// A game texture's bytes at most, decoded.
const GAME_TEXTURE_BYTES: usize = 64 << 20;

/// What `model(path)` names: one of the game's models (`game:<name>`), or a glTF file of the mod's folder.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Game(String),
    File(String),
}

/// The prefix that names one of the game's models in `model(path)`.
const GAME_PREFIX: &str = "game:";

/// What `model(path)` reads, checked: `game:` and a name [`game_name_ok`] takes, or a mod's path to a `.glb` or
/// `.gltf`.
fn asked(path: &str) -> Result<Asked, ApiError> {
    if let Some(name) = path.strip_prefix(GAME_PREFIX) {
        if !game_name_ok(name) {
            return Err(ApiError::argument(format!(
                "{path:.200}: game: and an actor's or a model's name (letters, digits, _ and -, and one . between a \
                 model's project and its fmdb)"
            )));
        }
        return Ok(Asked::Game(name.to_owned()));
    }
    let rel = super::files::path_ok(path, false)?;
    if !is_model(&rel) {
        return Err(ApiError::argument(format!(
            "{rel:.200}: a model is a glTF file, .glb or .gltf (or game: and one of the game's)"
        )));
    }
    Ok(Asked::File(rel))
}

/// Whether a name is one `model("game:<name>")` takes: an actor's or a model's (letters, digits, `_`, `-`, one `.` at
/// most).
fn game_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.')
        && name.matches('.').count() <= 1
        && !name.starts_with('.')
        && !name.ends_with('.')
}

/// An actor's name as its pack's file spells it (`Pack/Actor/<actor>.pack.zs`, found by a name in any case): the
/// spelling its members are named in. `asked` when the path is not one of a pack.
fn actor_in(pack_path: &str, asked: &str) -> String {
    pack_path
        .rsplit(['/', '\\'])
        .next()
        .and_then(|f| f.strip_suffix(".pack.zs"))
        .filter(|a| a.eq_ignore_ascii_case(asked))
        .unwrap_or(asked)
        .to_owned()
}

/// The game's model file of a name, as `content.modelOf` resolves it: an actor's (its ModelInfo, through its
/// ActorParam's `$parent` chain), else `<project>` (`<project>.<project>`) or `<project>.<fmdb>`.
fn game_model_file(name: &str) -> Result<String, ApiError> {
    let read = |rel: &str| host_sys::romfs::case(rel).and_then(|s| host_sys::romfs::read_zs(&s, GAME_FILE_BYTES));
    let exists = |rel: &str| host_sys::romfs::case(rel).is_some();
    // (the pack's own file name gives the actor's spelling in the game, which a differently cased name is found by: its
    //  members are named in that spelling)
    let pack_file =
        (!name.contains('.')).then(|| host_sys::romfs::case(&format!("Pack/Actor/{name}.pack.zs"))).flatten();
    let actor = pack_file.as_deref().map_or_else(|| name.to_owned(), |p| actor_in(p, name));
    let (project, fmdb) = if let Some(pack) = pack_file.and_then(|s| host_sys::romfs::read_zs(&s, GAME_FILE_BYTES)) {
        let (doc, _) = content::pack::component(&pack, &actor, "ModelInfo")
            .map_err(|e| ApiError::argument(format!("the game's {name} has no model ({e})")))?;
        let get = |k: &str| {
            doc.root.as_ref().and_then(|r| r.get(k)).and_then(content::byml::Node::text).filter(|s| !s.is_empty())
        };
        let (Some(project), Some(fmdb)) = (get("ModelProjectName"), get("FmdbName")) else {
            return Err(ApiError::argument(format!("the game's {name} has no model (its ModelInfo names none)")));
        };
        (project.to_owned(), fmdb.to_owned())
    } else {
        let (p, f) = name.split_once('.').unwrap_or((name, name));
        (p.to_owned(), f.to_owned())
    };
    let rel = format!("Model/{project}.{fmdb}.bfres.zs");
    if exists(&rel) {
        return Ok(rel);
    }
    if exists(&format!("Model/{project}.{fmdb}.bfres.mc")) {
        return Err(ApiError::argument(format!(
            "the game's model {project}.{fmdb} is stored in a form this does not read (.bfres.mc)"
        )));
    }
    Err(ApiError::new(
        ErrorClass::NotFound,
        format!("the game has no actor {name} and no model Model/{project}.{fmdb}.bfres.zs"),
    ))
}

/// A game model read whole: the model and what was left out, or why it could not be.
fn read_game(name: &str) -> Result<(gltf::Model, String, Vec<String>), ApiError> {
    let rel = game_model_file(name)?;
    let data = host_sys::romfs::case(&rel)
        .and_then(|s| host_sys::romfs::read_zs(&s, GAME_FILE_BYTES))
        .ok_or_else(|| ApiError::new(ErrorClass::NotFound, format!("{rel} could not be read")))?;
    let mut textures = |tex: &str| {
        host_sys::romfs::case(&format!("Tex/{tex}.bntx.zs"))
            .and_then(|s| host_sys::romfs::read_zs(&s, GAME_TEXTURE_BYTES))
    };
    let limits = game_model::Limits { bytes: MODELS_BYTES, ..game_model::Limits::default() };
    let r = game_model::read(&data, &mut textures, &limits).map_err(|e| ApiError::argument(format!("{rel}: {e}")))?;
    Ok((r.model, rel, r.notes))
}

/// The models' state: the handles, the reader thread's queue (made at the first read), the mods' charges.
pub(crate) struct ModelsService {
    slots: Slots<Slot>,
    reader: Option<Sender<Job>>,
    ledger: Ledger,
}

impl Default for ModelsService {
    fn default() -> Self {
        Self { slots: Slots::new(HandleType::Model, MODELS_MAX), reader: None, ledger: Ledger::default() }
    }
}

/// A model's file name: a `.glb` or a `.gltf`.
fn is_model(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.ends_with(".glb") || lower.ends_with(".gltf")
}

/// A URI of the model's (`textures/hat.png`) as a path of the mod's folder, from the model's own folder.
fn beside(model: &str, uri: &str) -> Result<String, String> {
    let dir = model.rsplit_once('/').map_or("", |(d, _)| d);
    let rel = if dir.is_empty() { uri.to_owned() } else { format!("{dir}/{uri}") };
    super::files::path_ok(&rel, false)
        .map_err(|e| format!("not a file beside the model in the mod's folder ({})", e.message))
}

/// The read itself, on the reader thread.
fn run(disk: &dyn Disk, ledger: &Ledger, j: Job) {
    static NEXT_MESH: AtomicU64 = AtomicU64::new(1);
    let fail = |j: Job, e: ApiError| {
        let _ = j.read.set(None);
        j.promise.reject(e);
    };
    let got: Result<(gltf::Model, String, Vec<String>), ApiError> = match &j.source {
        Source::File { root, rel } => {
            let limits = gltf::Limits::default();
            match disk.read_inside(root, rel, limits.file_bytes) {
                Err(e) => {
                    let class =
                        if matches!(e, DiskError::Missing) { ErrorClass::NotFound } else { ErrorClass::Argument };
                    Err(ApiError::new(class, format!("longshot/gfx model(): {rel}: {e}")))
                }
                Ok(data) => {
                    let mut external = |uri: &str, left: usize| -> Result<Vec<u8>, String> {
                        let r = beside(rel, uri)?;
                        disk.read_inside(root, &r, left).map_err(|e| e.to_string())
                    };
                    gltf::read(&data, &mut external, &limits)
                        .map(|m| (m, rel.clone(), Vec::new()))
                        .map_err(|e| ApiError::argument(format!("longshot/gfx model(): {rel}: {e}")))
                }
            }
        }
        Source::Game { name } => read_game(name)
            .map(|(m, rel, notes)| (m, format!("{GAME_PREFIX}{name} ({rel})"), notes))
            .map_err(|e| ApiError::new(e.class, format!("longshot/gfx model(): {GAME_PREFIX}{name}: {}", e.message))),
    };
    let (model, label, notes) = match got {
        Ok(x) => x,
        Err(e) => return fail(j, e),
    };
    let bytes = model.bytes();
    {
        let mut l = lock(ledger);
        let h = l.entry(j.owner.clone()).or_default();
        if h.bytes + bytes > MODELS_BYTES {
            let why = format!(
                "longshot/gfx model(): {label}: {bytes} bytes once read, and the mod's models hold {} of the \
                 {MODELS_BYTES} they may: release one first",
                h.bytes
            );
            drop(l);
            return fail(j, ApiError::limit(why));
        }
        h.bytes += bytes;
    }
    let charge = Charge { ledger: Arc::clone(ledger), owner: j.owner.clone(), bytes };
    let id = NEXT_MESH.fetch_add(1, Ordering::Relaxed);
    host_sys::log::info(&format!(
        "mod runtime: {}: model {}: {} ({} triangles, {} vertices, {} textures, {bytes} bytes{}{})",
        j.owner,
        j.handle.id,
        label,
        model.triangles(),
        model.vertices.len(),
        model.textures.len(),
        if model.skipped > 0 && notes.is_empty() {
            format!("; {} primitives not triangles, left out", model.skipped)
        } else {
            String::new()
        },
        if notes.is_empty() { String::new() } else { format!("; {}", notes.join("; ")) }
    ));
    let mesh = Arc::new(WorldMesh { id, model, charge: Some(charge) });
    // (held before the Promise settles: the script sees the handle only with its model there)
    let _ = j.read.set(Some(mesh));
    resolve::gfx_model(j.promise, j.handle);
}

impl Services {
    /// A model of the mod's, read and held: `None` while it is read, when it failed, or for a stale handle.
    pub(crate) fn model_mesh(&self, id: &ModId, h: Handle) -> ApiResult<Arc<WorldMesh>> {
        let m = self.models.borrow();
        let s = m.slots.get(id, h).ok_or_else(|| ApiError::stale("model"))?;
        match s.read.get() {
            Some(Some(mesh)) => Ok(Arc::clone(mesh)),
            Some(None) => Err(ApiError::argument(format!("the model {} could not be read", s.path))),
            None => Err(ApiError::argument(format!("the model {} is still being read: await gfx.model", s.path))),
        }
    }

    fn model_drop(&self, id: &ModId, h: Handle) -> Option<LiveKey> {
        self.models.borrow_mut().slots.remove(id, h).map(|s| s.live)
    }

    /// At the frame's end: the handles of failed reads let go.
    pub(crate) fn models_step(&self) {
        let failed: Vec<(Handle, ModId)> = {
            let m = self.models.borrow();
            m.slots
                .iter()
                .filter(|(_, _, s)| matches!(s.read.get(), Some(None)))
                .map(|(h, o, _)| (h, o.clone()))
                .collect()
        };
        for (h, owner) in failed {
            if let Some(k) = self.model_drop(&owner, h) {
                self.live_end(k);
            }
        }
    }

    /// `gfx.model`: the read (a mod's glTF, or with `game:` one of the game's models) handed to the reader thread, the
    /// handle made now and settled with the model.
    pub(crate) fn model_load(&self, cx: &CallCx<'_>, path: &str, promise: Promise) -> ApiResult<()> {
        match asked(path)? {
            Asked::Game(name) => {
                let shown = format!("the game's {name}");
                self.load(cx, Source::Game { name }, shown, promise)
            }
            Asked::File(rel) => {
                let root = self.mod_root(cx.mod_id).ok_or_else(|| ApiError::context("the mod has no folder"))?;
                self.load(cx, Source::File { root, rel: rel.clone() }, rel, promise)
            }
        }
    }

    /// A read handed to the reader thread (made at the first), the handle made now and settled with the model.
    fn load(&self, cx: &CallCx<'_>, source: Source, rel: String, promise: Promise) -> ApiResult<()> {
        let main: &MainThread = cx.main()?;
        let id = cx.mod_id.clone();
        let read = Outcome::default();
        let h = {
            let mut m = self.models.borrow_mut();
            {
                let mut l = lock(&m.ledger);
                let held = l.entry(id.clone()).or_default();
                if held.loading >= MODELS_LOADING {
                    return Err(ApiError::limit(format!(
                        "the mod has {MODELS_LOADING} models being read already: await one first"
                    )));
                }
                held.loading += 1;
            }
            let slot = Slot { read: Arc::clone(&read), path: rel.clone(), live: LiveKey::default() };
            match m.slots.insert(&id, slot) {
                Some(h) => h,
                None => {
                    if let Some(held) = lock(&m.ledger).get_mut(&id) {
                        held.loading = held.loading.saturating_sub(1);
                    }
                    return Err(ApiError::limit("the mods' models are full: release one first"));
                }
            }
        };
        let owner = id.clone();
        let live = self.live_add(main, &id, format!("a model ({rel})"), move |s, _| {
            s.model_drop(&owner, h);
        });
        let mut m = self.models.borrow_mut();
        if let Some(s) = m.slots.get_mut(&id, h) {
            s.live = live;
        }
        if m.reader.is_none() {
            let (tx, rx) = channel::<Job>();
            let disk = Arc::clone(&self.disk);
            let ledger = Arc::clone(&m.ledger);
            let made = std::thread::Builder::new().name("lsmod-models".into()).spawn(move || {
                for j in rx {
                    let owner = j.owner.clone();
                    run(disk.as_ref(), &ledger, j);
                    if let Some(h) = lock(&ledger).get_mut(&owner) {
                        h.loading = h.loading.saturating_sub(1);
                    }
                }
            });
            if made.is_err() {
                let _ = read.set(None);
                if let Some(held) = lock(&m.ledger).get_mut(&id) {
                    held.loading = held.loading.saturating_sub(1);
                }
                return Err(ApiError::host("the models' reader thread could not be made"));
            }
            m.reader = Some(tx);
        }
        let job = Job { owner: id, source, handle: h, read, promise };
        if let Some(tx) = &m.reader
            && let Err(e) = tx.send(job)
        {
            if let Some(held) = lock(&m.ledger).get_mut(&e.0.owner) {
                held.loading = held.loading.saturating_sub(1);
            }
            let _ = e.0.read.set(None);
            e.0.promise.reject(ApiError::host("the models' reader thread is gone"));
        }
        Ok(())
    }
}

impl ModelApi for Services {
    fn info(&self, cx: &mut CallCx<'_>, this: Handle) -> ApiResult<ModelInfo> {
        let mesh = self.model_mesh(cx.mod_id, this)?;
        let m = &mesh.model;
        let v = |p: [f32; 3]| Vec3 { x: f64::from(p[0]), y: f64::from(p[1]), z: f64::from(p[2]) };
        let n = |x: usize| i64::try_from(x).unwrap_or(i64::MAX);
        Ok(ModelInfo {
            triangles: n(m.triangles()),
            vertices: n(m.vertices.len()),
            textures: n(m.textures.len()),
            bytes: n(m.bytes()),
            min: v(m.min),
            max: v(m.max),
        })
    }

    fn release(&self, cx: &mut CallCx<'_>, this: Handle) -> ApiResult<()> {
        if let Some(k) = self.model_drop(cx.mod_id, this) {
            self.live_end(k);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_models_files_are_beside_it_in_the_mods_folder() {
        assert_eq!(beside("models/hat.gltf", "hat.bin").unwrap(), "models/hat.bin");
        assert_eq!(beside("hat.gltf", "tex/a.png").unwrap(), "tex/a.png");
        assert!(beside("models/hat.gltf", "../secret.bin").is_err());
        assert!(beside("models/hat.gltf", "/etc/passwd").is_err());
        assert!(beside("models/hat.gltf", "C:/x.bin").is_err());
        assert!(is_model("a/B.GLB") && is_model("x.gltf") && !is_model("x.obj"));
    }

    #[test]
    fn a_charge_is_given_back_when_its_model_is_let_go() {
        let l = Ledger::default();
        let id = ModId::new("me/mod");
        lock(&l).entry(id.clone()).or_default().bytes = 100;
        let c = Charge { ledger: Arc::clone(&l), owner: id.clone(), bytes: 60 };
        drop(c);
        assert_eq!(lock(&l)[&id].bytes, 40);
    }

    #[test]
    fn a_game_models_name_is_an_actors_or_a_models() {
        for ok in ["Enemy_Octorok", "Octorok", "Land_HrlCity_ShopAnything.Obj_Door_ShopAnything", "A-1"] {
            assert!(game_name_ok(ok), "{ok}");
        }
        for bad in ["", ".", "a.", ".a", "a.b.c", "Model/x", "../x", "a b", "a\\b", &"x".repeat(129)] {
            assert!(!game_name_ok(bad), "{bad}");
        }
    }

    /// `model(path)`: `game:` and a name is one of the game's models; `game:` with none, or with a name that is no
    /// actor's or model's, is ArgumentError at the call; any other path is the mod's glTF, checked as before.
    #[test]
    fn a_model_is_the_games_after_game_and_else_the_mods_gltf() {
        assert_eq!(asked("game:Octorok"), Ok(Asked::Game("Octorok".into())));
        assert_eq!(asked("game:Big.Part"), Ok(Asked::Game("Big.Part".into())));
        assert_eq!(asked("game:Npc_Kokiri_MC_001"), Ok(Asked::Game("Npc_Kokiri_MC_001".into())));
        for bad in ["game:", "game:a.b.c", "game:../x", "game:Model/x", "game:a b", "game:game:x", "game:.x"] {
            let e = asked(bad).unwrap_err();
            assert_eq!(e.class, ErrorClass::Argument, "{bad}");
            assert!(e.message.contains("game:"), "{bad}: {}", e.message);
        }
        assert_eq!(asked(&format!("game:{}", "x".repeat(129))).unwrap_err().class, ErrorClass::Argument);
        // (no prefix: the mod's glTF, its path checked as `longshot/files` checks one)
        assert_eq!(asked("models/hat.glb"), Ok(Asked::File("models/hat.glb".into())));
        assert_eq!(asked("Octorok.gltf"), Ok(Asked::File("Octorok.gltf".into())));
        for bad in ["Octorok", "models/hat.obj", "../hat.glb", "Game:Octorok", "c:/hat.glb"] {
            assert_eq!(asked(bad).unwrap_err().class, ErrorClass::Argument, "{bad}");
        }
    }

    /// A name resolves as `content.modelOf`'s: a model by its project (and fmdb) when the game has its file; none is
    /// NotFound, and one stored as `.bfres.mc` says so.
    #[test]
    fn a_game_models_file_is_found_by_its_name() {
        host_sys::fake::put_romfs("Model/Octorok.Octorok.bfres.zs", b"not read here");
        host_sys::fake::put_romfs("Model/Big.Part.bfres.zs", b"not read here");
        host_sys::fake::put_romfs("Model/Packed.Packed.bfres.mc", b"not read here");
        assert_eq!(game_model_file("Octorok").unwrap(), "Model/Octorok.Octorok.bfres.zs");
        assert_eq!(game_model_file("Big.Part").unwrap(), "Model/Big.Part.bfres.zs");
        assert_eq!(game_model_file("Nothing").unwrap_err().class, ErrorClass::NotFound);
        let packed = game_model_file("Packed").unwrap_err();
        assert_eq!(packed.class, ErrorClass::Argument);
        assert!(packed.message.contains(".bfres.mc"), "{}", packed.message);
        host_sys::fake::remove_romfs("Model/Octorok.Octorok.bfres.zs");
        host_sys::fake::remove_romfs("Model/Big.Part.bfres.zs");
        host_sys::fake::remove_romfs("Model/Packed.Packed.bfres.mc");
    }

    #[test]
    fn an_actor_is_looked_up_in_its_pack_under_the_spelling_the_game_has() {
        assert_eq!(actor_in("Pack/Actor/Npc_Saria.pack.zs", "npc_saria"), "Npc_Saria");
        assert_eq!(actor_in("romfs/Pack/Actor/Npc_Saria.pack.zs", "Npc_Saria"), "Npc_Saria");
        // (a path that is not a pack of that actor leaves the name as asked)
        assert_eq!(actor_in("Pack/Actor/Other.pack.zs", "npc_saria"), "npc_saria");
        assert_eq!(actor_in("nothing", "npc_saria"), "npc_saria");
    }

    #[test]
    fn a_game_file_that_is_no_model_is_refused_saying_why() {
        host_sys::fake::put_romfs("Model/Junk.Junk.bfres.zs", &[0u8; 0x300]);
        let e = read_game("Junk").unwrap_err();
        host_sys::fake::remove_romfs("Model/Junk.Junk.bfres.zs");
        assert_eq!(e.class, ErrorClass::Argument);
        assert!(e.message.contains("Model/Junk.Junk.bfres.zs"), "{}", e.message);
    }
}
