//! Hot reload's rebuild of the RomFS layers while the game runs (the C's `hos_mods_hot` and `hot_layers` in
//! `host/mods.c`; docs/modding/dev.md, "Files, content and patches"). The watch ([`crate::watch`]) hands the
//! folders whose served files changed (a mod's `romfs/`, `patches/`, or anything of one with a content module) to
//! [`Loader::hot_layers`] at the frame's end:
//!
//! 1. a changed mod with a content module has its stage run again ([`LayersHost::stage`], `Loader::content_stage_one`):
//!    its plan is taken from the cache when its scripts are the same, and its outputs are made again only where they
//!    changed; its declarations replace its old ones in the runtime's services;
//! 2. every layer is added again into a new table beside the live one ([`content::layers::Layers::rebuild`]) and the
//!    merged-file step run over it, as at the start: what is the same is found made in `modcache/`;
//! 3. each path whose served file differs ([`content::layers::Builder::changes`]) is served anew from its next load,
//!    unless it needs a larger entry in the resource size table than the table the game read at the start (it reads it
//!    once): that path keeps its old file until the next start ([`content::layers::Builder::keep`]);
//! 4. a content module staged anew that read a path held back (it read the new file, the old one stays served), or whose
//!    outputs changed where a path is held back that they may serve (a file of its outputs' folders, old or new, or a
//!    file merged of several layers), is put back to its outputs and declarations from before, and so is every one
//!    below it that read: the layers are built again without their new outputs ([`Restaged`]), so what is served and
//!    what is declared agree; their new content applies at the next start. A module that read more files than a plan
//!    keeps (`content::plan::READS`) counts as having read every one;
//! 5. the new table is published, and when a path served anew was opened by the game since it started, the change is
//!    noted as one that may need a restart to show ([`crate::services::restart_note`]).
//!
//! A mod of data alone switched, added or removed while the game runs ([`Loader::hot_files`]) rebuilds them the same
//! way, all or nothing: one whose files the size table has no room for is not served at all until the next start. A
//! path whose served file left, with only a larger one under it, is served as the game's own until then. A switch
//! that changes a file a content module below the mod read waits for the next start ([`Wait::Reads`]): a mod turned on
//! is not served, and a mod turned off stays served (the layers stay as they are, other switches waiting with it),
//! since that module's declarations were made of the file as it was; a module that read more files than a plan keeps
//! counts as having read every one, so every switch above it waits. No module is run again for a switch.
//!
//! Otherwise the layers are the start's order and switches: once the Mods tab moved a mod, or switched one that waits
//! for a start (the menu's restart question), a change waits for the next start. The game's parts (its layers, RomFS, size table and content stage)
//! are given by the game side ([`Loader::set_layers_host`]); without them a change waits for the next start too.
//!
//! The build, the size table's check and the publish run on a thread of their own (`lsmod-layers`,
//! [`LayersHost::threaded`]), as they take long enough to be felt as a hitch. The main thread takes what they read of
//! the rows ([`Job`]), runs a changed content module's stage itself, and takes in the outcome at a later frame's
//! [`Loader::rebuild_poll`]. One rebuild runs at a time: what changes meanwhile is looked at once it is in.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use super::view::{PassPatches, StageView};
use super::{LayerSource, Loader, NO_ROOM, SharedArchives, build_layers, log, same_path};
use crate::call::ModId;
use crate::disk::Disk;
use crate::services::Services;

/// Lines of paths changed the log names, a rebuild.
const HOT_LINES: usize = 16;

/// Why a switched mod's files wait for the next start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// A file of it needs a larger entry in the resource size table than the game read.
    NoRoom,
    /// The layers are the start's while the list's order or a waiting switch differs: applies once it does not.
    Held,
    /// The layers could not be built.
    Failed,
    /// A switch made with it changes a file a content module below read: what the module declared was made of the
    /// file as it was.
    Reads,
}

impl Wait {
    pub(super) fn note(self) -> &'static str {
        match self {
            Wait::NoRoom => NO_ROOM,
            Wait::Held => "Applies at the next start: the mods' order or switches changed since this one.",
            Wait::Failed => "Applies at the next start: the game's files could not be built again (the log says why).",
            Wait::Reads => {
                "Applies at the next start: a switch changes a game file a content module read (the log says which)."
            }
        }
    }
}

/// A path held back and the file it would have served: that file's path, size and time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Held {
    key: String,
    file: Option<(PathBuf, u64, u64)>,
}

/// What a rebuild is for, which says what it does with a path it cannot serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rebuild {
    /// A mod's files edited: the path keeps its old file.
    Edit,
    /// Mods added: nothing is published when a path would be held that was not, or another file of it.
    Whole,
    /// Mods left: a path newly held was theirs, and is the game's own.
    Leaving,
}

/// A content module staged anew for an edit, and what it was before: put back to that when what it read, or what it
/// made, is not what the layers serve (`Inputs::put_back`).
struct Restaged {
    id: String,
    /// The paths its module read (its plan's, as staged now).
    reads: Vec<String>,
    /// Its module read more files than a plan keeps: it counts as having read every one.
    reads_all: bool,
    /// Its outputs' folder as staged now, `None` when its stage failed (nothing of its content served any more).
    new_out: Option<PathBuf>,
    /// Its outputs' folder and declarations from before.
    old_out: Option<PathBuf>,
    old: Option<content::plan::Content>,
    /// Why it was put back (empty: the rebuild failed, as the log said), `None` while it was not.
    back: Option<String>,
}

/// Whether a read of `read` (a key; a folder's listing ends in `/`) read the held path `held` (a key): the file, or the
/// folder it is in.
fn read_held(read: &str, held: &str) -> bool {
    read == held || read.strip_suffix('/').is_some_and(|dir| held.rsplit_once('/').is_some_and(|(d, _)| d == dir))
}

/// What a rebuild of the layers while the game runs needs of the game (`longshot-game`'s).
pub trait LayersHost: Send + Sync {
    /// The layers the game's opens read.
    fn layers(&self) -> &content::layers::Layers;
    /// The player's game and the host's files.
    fn rom(&self) -> &dyn content::merge::Rom;
    /// [`LayersHost::rom`], shared: what the content stage's view reads (the check of a switch against what a content
    /// module read).
    fn stage_rom(&self) -> Arc<dyn content::merge::Rom>;
    /// The host's sizes, for the resource size table's check.
    fn sizes(&self) -> Option<&dyn content::restbl::SizeHost>;
    /// The content stage run again for the mod `id` (`Loader::content_stage_one`, on services of the stage's own):
    /// whether its content was added.
    fn stage(&self, loader: &mut Loader, id: &str) -> bool;
    /// Whether a rebuild runs on a thread of its own (the game's): else where it is asked, as the tests' hosts do.
    fn threaded(&self) -> bool {
        false
    }
}

/// What a rebuild reads, owned: taken on the main thread.
struct Inputs {
    host: Arc<dyn LayersHost>,
    disk: Arc<dyn Disk>,
    cache_dir: PathBuf,
    sources: Vec<LayerSource>,
    start_sizes: Option<Option<Vec<u8>>>,
}

/// What the layers serve, which a rebuild starts from and leaves changed.
#[derive(Default)]
struct Serving {
    from: Vec<String>,
    held: Vec<Held>,
    reverted: Vec<String>,
    /// The archives served as one of several mods' copies: a held path's stay what they were.
    archives: SharedArchives,
}

/// What a job is for.
enum What {
    /// Mods' files edited: the changed content modules' declarations, the session's once the new layers are published,
    /// and the modules staged anew.
    Edit { names: String, declared: Vec<(ModId, Option<content::plan::Content>)>, readers: Vec<Restaged> },
    /// The switched mods whose files are to be served are `want`, no longer what the layers serve.
    Switched { want: Vec<String> },
}

/// A rebuild's work, all it does off the main thread.
struct Job {
    inputs: Inputs,
    serving: Serving,
    what: What,
}

/// What came of a job, for the main thread to take in.
#[derive(Default)]
struct Done {
    serving: Serving,
    /// Paths served anew, of every rebuild the job made.
    served: usize,
    /// Of them, those the game had opened, and the first's name.
    loaded: u32,
    first: Option<String>,
    /// Mods that wait for the next start, and why.
    defer: Vec<(String, Wait)>,
    /// An edit's paths served anew, `None` when nothing was rebuilt.
    edit: Option<usize>,
    declared: Vec<(ModId, Option<content::plan::Content>)>,
    /// The modules staged anew put back to what they were.
    put_back: Vec<Restaged>,
    ms: i64,
}

/// A job under way on its thread.
pub(super) struct Running {
    thread: JoinHandle<Done>,
    /// The switched mods with files when it started, and those it was to add (said to wait, should it die).
    wanted: Vec<String>,
    added: Vec<String>,
    /// The main thread's time so far.
    main_ns: i64,
}

impl std::fmt::Debug for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Running").field("wanted", &self.wanted).finish_non_exhaustive()
    }
}

impl Job {
    fn run(self) -> Done {
        let t0 = host_sys::time::now_ns();
        let Job { inputs, mut serving, what } = self;
        let mut done = Done::default();
        match what {
            What::Edit { names, mut declared, mut readers } => {
                done.edit = inputs.rebuild(&mut serving, &mut done, &names, Rebuild::Edit, &mut readers).ok();
                if done.edit.is_some() {
                    declared.retain(|(m, _)| !readers.iter().any(|r| r.back.is_some() && r.id == m.as_str()));
                    done.declared = declared;
                    readers.retain(|r| r.back.is_some());
                } else {
                    // (nothing published: every module staged for it is what it was, as its declarations are)
                    for r in &mut readers {
                        r.back.get_or_insert_with(String::new);
                    }
                }
                done.put_back = readers;
            }
            What::Switched { want } => inputs.switch(&mut serving, &mut done, &want),
        }
        done.serving = serving;
        done.ms = (host_sys::time::now_ns() - t0) / 1_000_000;
        done
    }
}

impl Inputs {
    /// The layers built again for the switched mods `want`: at once for all of it, and else without what left and then
    /// with each that came by itself, all or nothing: one with a file the running game has no room for stays out whole.
    fn switch(&self, serving: &mut Serving, done: &mut Done, want: &[String]) {
        let added: Vec<String> = want.iter().filter(|id| !serving.from.contains(id)).cloned().collect();
        let kept: Vec<String> = serving.from.iter().filter(|id| want.contains(id)).cloned().collect();
        let removed = kept.len() != serving.from.len();
        let before = serving.from.clone();
        if added.len() + usize::from(removed) > 1 {
            serving.from = want.to_vec();
            if self.rebuild(serving, done, "mods switched", Rebuild::Whole, &mut []).is_ok() {
                return;
            }
        }
        serving.from = kept;
        let left = if removed {
            self.rebuild(serving, done, "mods switched off", Rebuild::Leaving, &mut []).map(|_| ())
        } else {
            Ok(())
        };
        match left {
            Ok(()) => {
                for id in added {
                    serving.from.push(id.clone());
                    if let Err(why) = self.rebuild(serving, done, &id, Rebuild::Whole, &mut []) {
                        serving.from.pop();
                        done.defer.push((id, why));
                    }
                }
            }
            Err(why) => {
                serving.from = before;
                done.defer.extend(added.into_iter().map(|id| (id, why)));
            }
        }
    }

    fn rebuild(
        &self,
        serving: &mut Serving,
        done: &mut Done,
        names: &str,
        mode: Rebuild,
        readers: &mut [Restaged],
    ) -> Result<usize, Wait> {
        let t0 = host_sys::time::now_ns();
        let host = self.host.as_ref();
        let disk = self.disk.as_ref();
        let mut sources = self.sources.clone();
        // (built again while a module staged anew is put back: at most once for each)
        let (mut b, changes, held, mut archives) = loop {
            let mut b = match host.layers().rebuild() {
                Ok(b) => b,
                Err(e) => {
                    log(&format!(
                        "mods: hot reload: {names}: files changed, and the layers cannot be rebuilt now ({e}): they \
                         apply at the next start"
                    ));
                    return Err(Wait::Failed);
                }
            };
            let (.., archives) =
                build_layers(disk, &self.cache_dir, &sources, Some(&serving.from), &mut b, Some(host.rom()));
            let changes = b.changes();
            let held: Vec<Held> = self
                .held_back(&b, &changes)
                .into_iter()
                .map(|key| {
                    let file = b.find(&key).and_then(|e| {
                        let made = e.made().map(|m| (m.to_owned(), 0, 0));
                        made.or_else(|| e.top().map(|t| (t.host.clone(), t.size, t.mtime)))
                    });
                    Held { key, file }
                })
                .collect();
            if !Inputs::put_back(readers, &held, &changes, &mut sources) {
                break (b, changes, held, archives);
            }
        };
        if mode == Rebuild::Whole
            && let Some(h) = held.iter().find(|h| !serving.held.contains(h))
        {
            log(&format!(
                "mods: {names}: {} needs a larger entry in the resource size table than the game read at the start: \
                 nothing of it is served until the next start",
                h.key
            ));
            return Err(Wait::NoRoom);
        }
        // (a path keeps the file served before, unless that file is gone or its mod just left: then the game's own. The
        // archive made of several mods' copies there, if any, goes with the file served)
        let mut reverted = Vec::new();
        for Held { key, .. } in &held {
            let was = changes.iter().find(|c| c.key == *key).and_then(|c| c.was.as_deref());
            let gone = was.is_some_and(|p| disk.kind(p).is_none());
            let left = mode == Rebuild::Leaving && was.is_some() && !serving.held.iter().any(|h| h.key == *key);
            archives.remove(key);
            if gone || left || serving.reverted.contains(key) {
                b.drop_to_game(key);
                reverted.push(key.clone());
            } else {
                b.keep(key);
                if let Some(copies) = serving.archives.get(key) {
                    archives.insert(key.clone(), copies.clone());
                }
            }
        }
        let mut served = 0usize;
        let mut lines = 0;
        for c in &changes {
            if held.iter().any(|h| h.key == c.key) {
                if lines < HOT_LINES {
                    let what = if reverted.contains(&c.key) { "the game's own file is" } else { "its old bytes are" };
                    log(&format!(
                        "mods: hot reload: {} changed, and needs a larger entry in the resource size table than the game \
                         read at the start: {what} served until the next start",
                        c.rel
                    ));
                }
                lines += 1;
                continue;
            }
            // (noted: a path served anew that the game had opened)
            if host.layers().opened(&c.key) || c.whole_folder {
                done.loaded += 1;
                done.first.get_or_insert_with(|| c.rel.clone());
            }
            if lines < HOT_LINES {
                let what = if c.now.is_some() && !c.is_dir { "served anew" } else { "the game's own file" };
                log(&format!("mods: hot reload: {} changed: {what} from its next load", c.rel));
            }
            lines += 1;
            served += 1;
        }
        if lines > HOT_LINES {
            log(&format!("mods: hot reload: and {} more paths changed", lines - HOT_LINES));
        }
        b.publish();
        let held_count = held.len();
        serving.held = held;
        serving.reverted = reverted;
        serving.archives = archives;
        done.served += served;
        log(&format!(
            "mods: hot reload: {names}: rebuilt while the game runs, {served} paths served anew from their next load, \
             {} held to the next start, {} ms",
            held_count,
            (host_sys::time::now_ns() - t0) / 1_000_000
        ));
        Ok(served)
    }

    /// The modules staged anew whose new outputs do not agree with what the layers serve, put back to their outputs
    /// from before in `sources` (their declarations, the session's, stay): one that read a path `held` back (it read
    /// the new file, the old one stays served); one whose outputs changed, and a held path may be one of them, old or
    /// new (its file in either outputs' folder, or a file merged of several layers, whose parts are not told apart
    /// here): the path keeps its old file, which its old declarations name; and, below one put back, each that read
    /// anything (it may have read that one's new outputs). A module that read more files than a plan keeps counts as
    /// having read every one. Whether one was put back now (the layers are built again).
    fn put_back(
        readers: &mut [Restaged],
        held: &[Held],
        changes: &[content::layers::Change],
        sources: &mut [LayerSource],
    ) -> bool {
        // (the host files of a held path: served before, and now)
        let held_files: Vec<(&str, Option<&Path>, Option<&Path>)> = held
            .iter()
            .map(|h| {
                let c = changes.iter().find(|c| c.key == h.key);
                (h.key.as_str(), c.and_then(|c| c.was.as_deref()), c.and_then(|c| c.now.as_deref()))
            })
            .collect();
        // (the folders a mod's own file is in: its folder, its outputs' as served and as staged now or before. A file in
        // none is made of several layers)
        let mut folders: Vec<PathBuf> =
            sources.iter().flat_map(|s| [s.base.clone(), s.content.clone()]).flatten().collect();
        folders.extend(readers.iter().flat_map(|r| [r.old_out.clone(), r.new_out.clone()]).flatten());
        let mut any = false;
        let mut above: Option<String> = None;
        for r in readers.iter_mut() {
            if r.back.is_none() {
                let held_read = if r.reads_all {
                    held.first().map(|h| h.key.clone())
                } else {
                    r.reads
                        .iter()
                        .find(|t| {
                            let k = content::layers::key(t);
                            held.iter().any(|h| read_held(&k, &h.key))
                        })
                        .cloned()
                };
                // (its outputs changed, and a held file is of them, or merged of layers it may be among)
                let outs: Vec<&Path> = [&r.old_out, &r.new_out].into_iter().flatten().map(PathBuf::as_path).collect();
                let held_out = (r.new_out != r.old_out)
                    .then(|| {
                        held_files.iter().find(|(_, was, now)| {
                            [was, now].into_iter().flatten().any(|f| {
                                outs.iter().any(|o| f.starts_with(o)) || !folders.iter().any(|d| f.starts_with(d))
                            })
                        })
                    })
                    .flatten();
                let why = match (held_read, held_out, &above) {
                    (Some(t), ..) if r.reads_all => {
                        Some(format!("its module read more files than a plan keeps, and {t} is held to the next start"))
                    }
                    (Some(t), ..) => Some(format!("{t}, which its module read, is held to the next start")),
                    (None, Some((k, ..)), _) => {
                        Some(format!("{k}, which its outputs may serve, is held to the next start"))
                    }
                    (None, None, Some(a)) if !r.reads.is_empty() || r.reads_all => {
                        Some(format!("its module read the game's files, and {a} above it waits for the next start"))
                    }
                    _ => None,
                };
                let Some(why) = why else { continue };
                if let Some(s) = sources.iter_mut().find(|s| s.id == r.id) {
                    s.content.clone_from(&r.old_out);
                }
                r.back = Some(why);
                any = true;
            }
            above.get_or_insert_with(|| r.id.clone());
        }
        any
    }

    /// The changed paths that need a larger entry in the resource size table than the one the game read at the start
    /// (the C's `hot_fits`): the table fitted to the new layers ([`content::restbl::fit`]) against the start's, entry
    /// by entry. None when the start fitted no table (no size table read: nothing to hold to). When the tables cannot
    /// be read or fitted, every changed file (said in the log): the check fails closed.
    fn held_back(&self, b: &content::layers::Builder<'_>, changes: &[content::layers::Change]) -> Vec<String> {
        let files = || changes.iter().filter(|c| c.now.is_some() && !c.is_dir);
        let Some(start) = &self.start_sizes else { return Vec::new() };
        let all = |why: &str| {
            log(&format!(
                "mods: hot reload: the resource size table cannot be checked ({why}): every changed file is held to the \
                 next start"
            ));
            files().map(|c| c.key.clone()).collect()
        };
        let Some(sizes) = self.host.sizes() else { return all("the host has no sizes") };
        let fit = match content::restbl::fit(b.table(), sizes) {
            Ok(Some(fit)) => fit,
            Ok(None) => return Vec::new(), // (the layers serve no file: nothing to hold)
            Err(e) => return all(&format!("it cannot be fitted: {e}")),
        };
        // (nothing raised over the game's table: every file fits what the start served, which is at least it)
        let Some(table) = fit.table.as_deref() else { return Vec::new() };
        let Ok(new) = content::restbl::Restbl::parse(table) else { return all("the fitted table does not parse") };
        let start = match start {
            Some(t) => content::restbl::Restbl::parse(t).ok(),
            None => sizes
                .game_table()
                .and_then(|rel| sizes.game_zs(&rel))
                .and_then(|raw| content::restbl::Restbl::parse(&raw).ok()),
        };
        let Some(start) = start else { return all("the start's table cannot be read") };
        files()
            .filter(|c| {
                let k = content::restbl::key(&c.rel);
                new.get(k).is_some_and(|n| start.get(k).is_none_or(|s| n > s))
            })
            .map(|c| c.key.clone())
            .collect()
    }
}

impl Loader {
    /// What hot reload's rebuild of the layers needs of the game: set before [`Loader::start`] (`game_init`'s).
    pub fn set_layers_host(&mut self, host: Box<dyn LayersHost>) {
        self.layers_host = Some(Arc::from(host));
    }

    /// The layers rebuilt for a change in the folders `roots` (see the module's doc). With a host that rebuilds where
    /// asked, how many paths are served anew. `None` when nothing was rebuilt (it waits for the next start, said in
    /// the log), and when the rebuild runs, or waits to run, off the game's thread.
    pub fn hot_layers(&mut self, services: &mut Services, roots: &[PathBuf]) -> Option<usize> {
        if self.rebuilding.is_some() {
            for root in roots {
                if !self.edits_waiting.contains(root) {
                    self.edits_waiting.push(root.clone());
                }
            }
            return None;
        }
        let t0 = host_sys::time::now_ns();
        let rows: Vec<usize> = (0..self.rows.len())
            .filter(|&i| self.loads(&self.rows[i].id) && roots.iter().any(|r| same_path(&self.rows[i].path, r)))
            .collect();
        let names: Vec<&str> = rows.iter().map(|&i| self.rows[i].id.as_str()).collect();
        let names = if names.is_empty() { "a mod".to_owned() } else { names.join(", ") };
        if self.layers_changed() {
            log(&format!(
                "mods: hot reload: {names}: files changed, but the Mods tab's order or switches changed since the start: \
                 they apply at the next start"
            ));
            if let Some(host) = self.layers_host.clone() {
                self.drop_gone(host.as_ref());
            }
            return None;
        }
        let Some(host) = self.layers_host.clone() else {
            log(&format!("mods: hot reload: {names}: files changed: they apply at the next start"));
            return None;
        };
        // (each changed mod's content module, run again or its plan kept, here: it needs the loader. Its declarations are
        // the session's once the new layers are published, so scripts never look up outputs the old layers do not serve.
        // The content modules below the first changed mod too: one that read a file a change above it touched runs
        // again, the others' plans are kept, a check of what they read; docs/modding/content.md#reading-the-games-data.
        // One pass in the list's order, so each module reads the outputs of the modules above it as staged anew)
        let mut declared = Vec::new();
        let mut readers = Vec::new();
        let first = rows.iter().min().copied().unwrap_or(self.rows.len());
        self.view_pass = Some(Arc::default());
        for i in first..self.rows.len() {
            let id = self.rows[i].id.clone();
            if !self.loads(&id) || !self.manifest(&id).is_some_and(|m| m.content.is_some()) {
                continue;
            }
            let mid = ModId::new(id.as_str());
            let old_out = self.rows[i].content_out.clone();
            let old = self.content_kept.iter().find(|(k, _)| k == &mid).map(|(_, c)| c.clone());
            if host.stage(self, &id) {
                let kept = self.content_kept.iter().find(|(k, _)| k == &mid).map(|(_, c)| c.clone());
                let reads = kept.iter().flat_map(|c| c.reads()).map(|r| r.target.clone()).collect();
                let reads_all = kept.as_ref().is_some_and(content::plan::Content::reads_over);
                let new_out = self.rows[i].content_out.clone();
                readers.push(Restaged { id: id.to_string(), reads, reads_all, new_out, old_out, old, back: None });
                declared.push((mid, kept));
            } else {
                // (its module failed, or its outputs cannot be made: nothing of its content is served any more, unless
                // it is put back: a path its old outputs served is held)
                self.rows[i].content_out = None;
                self.content_kept.retain(|(k, _)| k != &mid);
                let restaged = Restaged {
                    id: id.to_string(),
                    reads: Vec::new(),
                    reads_all: false,
                    new_out: None,
                    old_out,
                    old,
                    back: None,
                };
                readers.push(restaged);
                declared.push((mid, None));
            }
        }
        self.view_pass = None;
        self.run_job(services, host, What::Edit { names, declared, readers }, Vec::new(), t0)
    }

    /// The frame's look, after anything changed: what waited for the layers to be free tried again, the layers built
    /// again when the switched mods with files are others than theirs, and what they still serve noted.
    pub(super) fn files_frame(&mut self, services: &mut Services) {
        if self.layers_host.is_some()
            && self.rows.iter().any(|r| r.deferred == Some(Wait::Held))
            && !self.layers_changed()
        {
            for r in &mut self.rows {
                r.deferred = r.deferred.filter(|w| *w != Wait::Held);
            }
        }
        self.hot_files(services);
        self.note_stale();
    }

    /// The mods still served that are off or gone. Not while a rebuild runs: what they are served is not known yet.
    fn note_stale(&mut self) {
        if self.rebuilding.is_none() {
            let want = self.files_sources();
            self.stale_files = self.files_from.iter().filter(|id| !want.contains(id)).cloned().collect();
        }
    }

    /// A rebuild when the switched mods whose files are to be served are others than the layers' ([`Inputs::switch`]).
    fn hot_files(&mut self, services: &mut Services) {
        if self.rebuilding.is_some() {
            return; // (looked at again once it is in)
        }
        let t0 = host_sys::time::now_ns();
        let want = self.files_sources();
        let added: Vec<String> = want.iter().filter(|id| !self.files_from.contains(id)).cloned().collect();
        if added.is_empty() && self.files_from.iter().all(|id| want.contains(id)) {
            return;
        }
        let host = match self.layers_host.clone() {
            Some(host) if !self.layers_changed() => host,
            host => {
                // (the layers stay as they are, but for files that are gone: `files_from` says what they serve)
                let off: Vec<(String, bool)> = (self.files_from.iter().filter(|id| !want.contains(id)))
                    .map(|id| (id.clone(), self.row(id).is_none_or(|i| self.rows[i].gone)))
                    .collect();
                if let Some(host) = host
                    && off != self.swept
                {
                    self.swept = off;
                    self.drop_gone(host.as_ref());
                }
                for id in &added {
                    self.defer(id, Wait::Held);
                }
                return;
            }
        };
        let Some((want, added)) = self.switch_reads(host.as_ref(), want, added) else { return };
        if added.is_empty() && self.files_from.iter().all(|id| want.contains(id)) {
            return;
        }
        self.run_job(services, host, What::Switched { want }, added, t0);
    }

    /// The switch to `want` (`added` the mods turned on) checked against what the content modules read: a mod turned on
    /// whose files change a file a module below it read waits for the next start ([`Wait::Reads`]); a mod turned off
    /// that does keeps the layers as they are, all of them, until then (`None`: nothing is rebuilt, the restart is
    /// offered), so no module's declarations disagree with the files served. What is left to switch otherwise.
    fn switch_reads(
        &mut self,
        host: &dyn LayersHost,
        mut want: Vec<String>,
        mut added: Vec<String>,
    ) -> Option<(Vec<String>, Vec<String>)> {
        let off: Vec<String> = self.files_from.iter().filter(|id| !want.contains(id)).cloned().collect();
        self.held_for_readers.retain(|id| off.contains(id));
        if let Some((id, reader, rel)) = off.iter().find_map(|id| self.read_below(host, id).map(|(r, t)| (id, r, t))) {
            if !self.held_for_readers.contains(id) {
                log(&format!(
                    "mods: {id}: switched off, and {reader}'s content module below it read {rel}, which it changes: \
                     the game's files stay as they are until the next start"
                ));
                self.held_for_readers.push(id.clone());
            }
            for id in &added {
                if self.row(id).is_some_and(|i| self.rows[i].deferred != Some(Wait::Reads)) {
                    self.defer(id, Wait::Reads);
                }
            }
            return None;
        }
        let waits: Vec<(String, String, String)> =
            added.iter().filter_map(|id| self.read_below(host, id).map(|(r, t)| (id.clone(), r, t))).collect();
        for (id, reader, rel) in waits {
            log(&format!(
                "mods: {id}: switched on, and {reader}'s content module below it read {rel}, which it changes: its \
                 files wait for the next start"
            ));
            self.defer(&id, Wait::Reads);
            want.retain(|w| *w != id);
            added.retain(|a| *a != id);
        }
        Some((want, added))
    }

    /// A content module below the mod `id` in the list that read a file `id`'s files change (a whole copy, an asset or
    /// a typed patch of it, or a new entry of a folder it listed), and what it read: its read set's hashes over the
    /// game with `id`'s layer alone and with none ([`StageView::identity`]: sizes, listings, patch texts, no game file
    /// read). One that read more files than a plan keeps has no read set: it counts as having read every file, so any
    /// mod above it changes what it read. The layers between them are not looked at: a mod between that serves the
    /// path over `id`'s still counts.
    fn read_below(&mut self, host: &dyn LayersHost, id: &str) -> Option<(String, String)> {
        let at = self.row(id)?;
        let below = |m: &ModId| self.row(m.as_str()).is_some_and(|k| k > at) && self.loads(m.as_str());
        if let Some((m, _)) = self.content_kept.iter().find(|(m, c)| c.reads_over() && below(m)) {
            let what = format!("more files than a plan keeps ({})", content::plan::READS);
            return Some((m.as_str().to_owned(), what));
        }
        let readers: Vec<(String, Vec<String>)> = self
            .content_kept
            .iter()
            .filter(|(m, c)| !c.reads().is_empty() && below(m))
            .map(|(m, c)| (m.as_str().to_owned(), c.reads().iter().map(|r| r.target.clone()).collect()))
            .collect();
        if readers.is_empty() {
            return None;
        }
        let source = self.row_source(at)?;
        let (rom, disk, pass) = (host.stage_rom(), Arc::clone(&self.cfg.disk), Arc::new(PassPatches::default()));
        let with = StageView::in_pass(Arc::clone(&rom), Arc::clone(&disk), &[source], Arc::clone(&pass));
        let without = StageView::in_pass(rom, disk, &[], pass);
        readers.into_iter().find_map(|(reader, reads)| {
            reads.into_iter().find(|t| with.identity(t) != without.identity(t)).map(|t| (reader, t))
        })
    }

    /// While the layers are held (the list's order or a waiting switch differs), a file of theirs that is no more (its
    /// mod's folder removed) is served as the game's own, so no open is given a path with nothing there. Only while no
    /// rebuild runs.
    fn drop_gone(&mut self, host: &dyn LayersHost) {
        let t0 = host_sys::time::now_ns();
        let Ok(mut b) = host.layers().rebuild() else { return };
        let disk = &self.cfg.disk;
        let gone = b.drop_gone(|p| disk.kind(p).is_none());
        if gone.is_empty() {
            return;
        }
        b.publish();
        log(&format!(
            "mods: hot reload: {} paths of removed files, or made with them ({} and others): the game's own files are \
             served, {} ms",
            gone.len(),
            gone[0].rel,
            (host_sys::time::now_ns() - t0) / 1_000_000
        ));
        let opened: Vec<&str> =
            gone.iter().filter(|c| host.layers().opened(&c.key) || c.whole_folder).map(|c| c.rel.as_str()).collect();
        if let Some(first) = opened.first() {
            self.restart_note.changed(u32::try_from(opened.len()).unwrap_or(u32::MAX), first);
        }
        for c in gone {
            self.archives.remove(&c.key);
            if !self.reverted.contains(&c.key) {
                self.reverted.push(c.key);
            }
        }
        self.textures_changed |= !self.textures_from.is_empty();
    }

    /// A job made of the loader's state now, and run: on its own thread for a threaded host, else here and taken in at
    /// once (an edit's paths served anew).
    fn run_job(
        &mut self,
        services: &mut Services,
        host: Arc<dyn LayersHost>,
        what: What,
        added: Vec<String>,
        t0: i64,
    ) -> Option<usize> {
        let threaded = host.threaded();
        let job = Job {
            inputs: Inputs {
                host,
                disk: Arc::clone(&self.cfg.disk),
                cache_dir: self.cfg.cache_dir.clone(),
                sources: self.layer_sources(),
                start_sizes: self.start_sizes.clone(),
            },
            serving: Serving {
                from: self.files_from.clone(),
                held: self.held.clone(),
                reverted: self.reverted.clone(),
                archives: self.archives.clone(),
            },
            what,
        };
        if !threaded {
            let done = job.run();
            return self.take_in(services, done);
        }
        let wanted = self.files_sources();
        // (in a slot, so a thread that does not start leaves the job to be run here)
        let slot = Arc::new(Mutex::new(Some(job)));
        let theirs = Arc::clone(&slot);
        let spawned = std::thread::Builder::new().name("lsmod-layers".to_owned()).spawn(move || {
            let job = theirs.lock().unwrap_or_else(PoisonError::into_inner).take();
            job.map(Job::run).unwrap_or_default()
        });
        match spawned {
            Ok(thread) => {
                let main_ns = host_sys::time::now_ns() - t0;
                self.rebuilding = Some(Running { thread, wanted, added, main_ns });
                None
            }
            Err(e) => {
                log(&format!("mods: hot reload: no thread to rebuild on ({e}): rebuilt on the game's"));
                let job = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
                job.and_then(|job| self.take_in(services, job.run()))
            }
        }
    }

    /// Whether a rebuild is under way off the game's thread.
    #[cfg(test)]
    pub(super) fn rebuild_runs(&self) -> bool {
        self.rebuilding.is_some()
    }

    /// Once a frame: a rebuild that ended taken in, and what changed while it ran looked at.
    pub(super) fn rebuild_poll(&mut self, services: &mut Services) {
        if !self.rebuilding.as_ref().is_some_and(|r| r.thread.is_finished()) {
            return;
        }
        let Some(Running { thread, wanted, added, main_ns }) = self.rebuilding.take() else { return };
        let t0 = host_sys::time::now_ns();
        // (switched while it ran: only then looked at again, so what it could not build is not tried over and over)
        let switched = self.files_sources() != wanted;
        match thread.join() {
            Ok(done) => {
                let ms = done.ms;
                self.take_in(services, done);
                log(&format!(
                    "mods: hot reload: rebuilt off the game's thread in {ms} ms, {} ms of work on it",
                    (main_ns + host_sys::time::now_ns() - t0) / 1_000_000
                ));
            }
            // (a build that unwinds: the game's own stops at a panic)
            Err(_) => {
                log("mods: hot reload: the rebuild's thread failed: its changes apply at the next start");
                for id in &added {
                    self.defer(id, Wait::Failed);
                }
            }
        }
        if switched {
            self.hot_files(services);
        }
        if self.rebuilding.is_none() && !self.edits_waiting.is_empty() {
            let roots = std::mem::take(&mut self.edits_waiting);
            self.hot_layers(services, &roots);
        }
        self.note_stale();
    }

    /// A job's outcome taken in: what the layers serve now, the content declarations, the restart note, the mods
    /// that wait. An edit's paths served anew.
    fn take_in(&mut self, services: &mut Services, done: Done) -> Option<usize> {
        let Done { serving, served, loaded, first, defer, edit, declared, put_back, .. } = done;
        // (in the list's order)
        let mut from = serving.from;
        from.sort_by_key(|id| self.row(id).unwrap_or(usize::MAX));
        self.files_from = from;
        self.swept.clear();
        self.held = serving.held;
        self.reverted = serving.reverted;
        self.archives = serving.archives;
        // (a texture pack's numbers are those of the files served: worked out again over the new ones)
        self.textures_changed |= !self.textures_from.is_empty() && served > 0;
        for (mid, kept) in declared {
            match kept {
                Some(c) => services.content_added(&mid, c),
                None => services.content_forget(&mid),
            }
        }
        // (a module staged anew whose outputs are not served: its outputs and declarations from before, the session's)
        for r in put_back {
            let Some(i) = self.row(&r.id) else { continue };
            self.rows[i].content_out = r.old_out;
            let mid = ModId::new(r.id.as_str());
            self.content_kept.retain(|(k, _)| k != &mid);
            if let Some(c) = r.old {
                self.content_kept.push((mid, c));
            }
            if let Some(why) = r.back.filter(|w| !w.is_empty()) {
                log(&format!(
                    "mods: hot reload: {}: content: {why}: what its module staged now applies at the next start",
                    r.id
                ));
            }
        }
        if let Some(rel) = first {
            self.restart_note.changed(loaded, &rel);
        }
        let want = self.files_sources();
        for (id, why) in defer {
            // (one switched off while it ran has nothing that waits)
            if want.contains(&id) {
                self.defer(&id, why);
            }
        }
        self.tab_dirty = true;
        edit
    }

    fn defer(&mut self, id: &str, why: Wait) {
        if let Some(i) = self.row(id) {
            log(&format!("mods: {id}: its files apply at the next start"));
            self.rows[i].deferred = Some(why);
            self.tab_dirty = true;
        }
    }
}
