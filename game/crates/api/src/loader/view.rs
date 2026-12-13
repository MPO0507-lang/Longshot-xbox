//! The content stage's ordered view (docs/dev/reference/content.md#the-ordered-view): what a content module's sync
//! reads (`read.placementsSync`, `rowSync`, `mapParamSync`) read. A file as the merge would serve it if only the mods
//! above the module in the list were on: the top whole copy of it among their layers (a layer's `romfs/` over its
//! `romfslite/` over its content stage's `romfs/`; an asset patch where the layer has no whole copy, applied to the
//! game's own file), else the game's own, then those layers' typed patches of it (their `patches/` and their content
//! stages' `patches/`, by layer and then by path) through the merge's applier ([`content::merge::apply_patches`]). Never
//! the module's own layer or a later one's, so nothing a module declares feeds back into what it reads.
//!
//! The view is made lazily, file by file: the last few files made are kept ([`RECENT`]), a table's index for the
//! module's run. Every file it serves is noted with a hash of its inputs, not of its bytes ([`StageView::identity`]):
//! the game file's size, each layer copy's path, size and last write, and the text of each patch of it, each with its
//! mod. A file looked for and not there is noted by its folder's listing, once for every file looked for in it (a map
//! looked for in each of `Banc/`'s folders notes each folder, not each map in each), and a folder listed (`Banc/`,
//! `RSDB/`) by its listing. The stage keeps those with the module's plan ([`content::plan::Content::reads`]) and takes
//! the plan at a later start only while every one hashes the same ([`StageView::changed`]), which reads no game file.
//!
//! Not in the view: an emulator mod's `romfs_ext/` (IPS patches and stubs), and member files, archives several mods
//! ship whole and new packs, which change archives only (the sync reads read none).

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use content::merge::{Rom, is_zs};
use content::patch::{Patch, PatchUse};
use content::plan::Read;
use content::read::Table;

use super::LayerSource;
use super::stage::{SEED, mix, mix_str};
use crate::disk::{Disk, EntryKind};
use crate::error::ErrorClass;
use crate::services::host::{ReadJob, StageReader};
use crate::services::served::{self, Failure, Served};

/// How deep a path is looked for in a mod's folder, at most.
const DEPTH: usize = 16;

/// How many of the files made last are kept, so a module that reads a file again soon (a map's two files, read for two
/// filters) does not make it again. Not every file of the run: a module that reads every map would hold them all.
const RECENT: usize = 8;

/// A folder's entries: each name and kind, by name.
type Listing = Vec<(String, EntryKind)>;

/// A file made, by key (`None`: none served, or it cannot be read).
type Made = (String, Option<Rc<Vec<u8>>>);

/// One layer above the module, as the view reads it.
struct Above {
    /// Its mod.
    id: String,
    /// Its RomFS folders, the one whose copy of a path wins last: its content stage's `romfs/`, its `romfslite/`, its
    /// `romfs/` (as `build_layers` adds them).
    roots: Vec<PathBuf>,
    /// Its patch folders and their names in the mod's folder: its content stage's, then its own.
    patches: Vec<(PathBuf, &'static str)>,
}

/// A typed patch of a layer above, read.
struct PatchRead {
    /// Its layer, from 1 (the first above in the list).
    layer: usize,
    /// Its path in the mod's folder, which orders a layer's patches.
    name: String,
    /// Its target's key.
    key: String,
    text: Vec<u8>,
    patch: Patch,
}

/// What a layer above serves at a path.
enum Top {
    /// Its whole copy.
    Copy(usize, PathBuf),
    /// Its asset patch of the game's own file.
    Asset(usize, PathBuf),
}

impl Top {
    fn layer(&self) -> usize {
        match self {
            Top::Copy(l, _) | Top::Asset(l, _) => *l,
        }
    }
}

/// The game's files with the changes of the layers above one module (see the module's doc).
pub(super) struct StageView {
    rom: Arc<dyn Rom>,
    disk: Arc<dyn Disk>,
    above: Vec<Above>,
    /// Every patch of the layers above, read at the first need.
    patches: RefCell<Option<Rc<Vec<PatchRead>>>>,
    /// The folders listed, by host path.
    lists: RefCell<BTreeMap<PathBuf, Option<Listing>>>,
    /// The files made last, by key, the latest last (at most [`RECENT`]).
    recent: RefCell<VecDeque<Made>>,
    /// The tables indexed, by key.
    tables: RefCell<BTreeMap<String, Option<Rc<Table>>>>,
    /// What was read, by key: the path as first named, and its inputs' hash.
    reads: RefCell<BTreeMap<String, (String, u64)>>,
}

impl StageView {
    /// The view of the game with the layers of `sources` over it (the rows above the module, in the list's order).
    pub(super) fn new(rom: Arc<dyn Rom>, disk: Arc<dyn Disk>, sources: &[LayerSource]) -> StageView {
        let above = sources
            .iter()
            .map(|s| {
                let mut roots = Vec::new();
                let mut patches = Vec::new();
                if let Some(out) = &s.content {
                    roots.push(out.join("romfs"));
                    patches.push((out.join("patches"), "content/patches"));
                }
                if let Some(base) = &s.base {
                    roots.push(base.join("romfslite"));
                    roots.push(base.join("romfs"));
                    patches.push((base.join("patches"), "patches"));
                }
                Above { id: s.id.clone(), roots, patches }
            })
            .collect();
        StageView {
            rom,
            disk,
            above,
            patches: RefCell::default(),
            lists: RefCell::default(),
            recent: RefCell::default(),
            tables: RefCell::default(),
            reads: RefCell::default(),
        }
    }

    /// What the module read, by path: what its plan keeps.
    pub(super) fn take_reads(&self) -> Vec<Read> {
        std::mem::take(&mut *self.reads.borrow_mut())
            .into_values()
            .map(|(target, view)| Read { target, view })
            .collect()
    }

    /// The first file of `reads` (a kept plan's) that would read otherwise now; `None` when each reads the same.
    pub(super) fn changed<'r>(&self, reads: &'r [Read]) -> Option<&'r str> {
        reads.iter().find(|r| self.identity(&r.target) != r.view).map(|r| r.target.as_str())
    }

    /// A folder's entries (cached): each name and kind, `None` when it is no folder.
    fn list(&self, dir: &Path) -> Option<Listing> {
        if let Some(l) = self.lists.borrow().get(dir) {
            return l.clone();
        }
        let l = self.disk.list(dir).map(|mut entries| {
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            entries.into_iter().filter_map(|e| Some((e.name?, e.kind))).collect::<Vec<_>>()
        });
        self.lists.borrow_mut().insert(dir.to_owned(), l.clone());
        l
    }

    /// A RomFS path in a mod's folder `root`, each part in any case (as the layers key it; of two spellings, the
    /// last by name): its host path and kind.
    fn find(&self, root: &Path, rel: &str) -> Option<(PathBuf, EntryKind)> {
        let mut at = root.to_owned();
        let mut kind = EntryKind::Dir;
        for (n, part) in rel.split(['/', '\\']).filter(|p| !p.is_empty()).enumerate() {
            if n >= DEPTH || kind != EntryKind::Dir {
                return None;
            }
            let (name, k) = self.list(&at)?.into_iter().rfind(|(name, _)| name.eq_ignore_ascii_case(part))?;
            at.push(name);
            kind = k;
        }
        Some((at, kind))
    }

    /// What each layer above serves at `rel`, the nearest the module first: a layer's whole copy, else its asset
    /// patch.
    fn tops(&self, rel: &str) -> Vec<Top> {
        let asset = format!("{rel}{}", content::binpatch::EXTENSION);
        let mut out = Vec::new();
        for (i, a) in self.above.iter().enumerate().rev() {
            let file = |rel: &str| {
                a.roots.iter().rev().find_map(|r| self.find(r, rel).filter(|(_, k)| *k == EntryKind::File)).map(|f| f.0)
            };
            if let Some(p) = file(rel) {
                out.push(Top::Copy(i + 1, p));
            } else if let Some(p) = file(&asset) {
                out.push(Top::Asset(i + 1, p));
            }
        }
        out
    }

    /// Every patch of the layers above, read once.
    fn patches(&self) -> Rc<Vec<PatchRead>> {
        if let Some(p) = self.patches.borrow().as_ref() {
            return Rc::clone(p);
        }
        let mut out = Vec::new();
        for (i, a) in self.above.iter().enumerate() {
            let mut files = Vec::new();
            for (dir, name) in &a.patches {
                if self.disk.kind(dir) == Some(EntryKind::Dir) {
                    super::add_patches(self.disk.as_ref(), dir, name, i + 1, 0, &mut files);
                }
            }
            for f in files {
                // (as the merge reads them: one that cannot be read or is no patch is left out)
                let Some(text) = self.rom.host(&f.host, false).filter(|t| t.len() < content::patch::MAX) else {
                    continue;
                };
                let Ok(patch) = Patch::parse(&text) else { continue };
                let key = content::layers::key(&patch.target);
                out.push(PatchRead { layer: i + 1, name: f.name, key, text, patch });
            }
        }
        let out = Rc::new(out);
        *self.patches.borrow_mut() = Some(Rc::clone(&out));
        out
    }

    /// A host file's size and last write, or its bytes' hash where the last write is not known.
    fn stamp(&self, h: u64, path: &Path) -> u64 {
        let h = mix_str(h, &path.to_string_lossy());
        match self.disk.meta(path) {
            Some((size, at)) if at != 0 => mix(mix(h, &size.to_le_bytes()), &at.to_le_bytes()),
            _ => self.rom.host(&self.disk.host_path(path), false).map_or(h, |d| mix(h, &d)),
        }
    }

    /// The hash of what `rel` is read from in this view: the game file's size, each layer copy and asset patch above
    /// (its mod, path, size and last write) and each patch of it (its mod, name and text). A folder (`rel` ends in
    /// `/`): its listing, each entry's name and whether it is a folder.
    pub(super) fn identity(&self, rel: &str) -> u64 {
        let key = content::layers::key(rel);
        let mut h = mix_str(mix_str(SEED, "longshot content view 2"), &key);
        if let Some(dir) = rel.strip_suffix('/') {
            return match self.entries(dir) {
                Some(list) => {
                    list.iter().fold(mix_str(h, "folder"), |h, (n, is_dir)| mix_str(mix(h, &[u8::from(*is_dir)]), n))
                }
                None => mix_str(h, "no folder"),
            };
        }
        for t in self.tops(rel) {
            let (word, l, p) = match &t {
                Top::Copy(l, p) => ("copy", *l, p),
                Top::Asset(l, p) => ("asset", *l, p),
            };
            h = self.stamp(mix_str(mix_str(h, word), &self.above[l - 1].id), p);
        }
        h = match self.rom.game_size(rel) {
            Some(n) => mix(mix_str(h, "game"), &n.to_le_bytes()),
            None => mix_str(h, "no game file"),
        };
        for p in self.patches().iter().filter(|p| p.key == key) {
            h = mix(mix_str(mix_str(h, &self.above[p.layer - 1].id), &p.name), &p.text);
        }
        h
    }

    /// `rel` noted as read.
    fn note(&self, rel: &str) {
        let key = content::layers::key(rel);
        if self.reads.borrow().contains_key(&key) {
            return;
        }
        let view = self.identity(rel);
        self.reads.borrow_mut().insert(key, (rel.to_owned(), view));
    }

    /// The entries of the game's `dir` and those the layers above add to it, in that order: each name (of two
    /// spellings, the first) and whether it is a folder. `None` when neither the game nor a layer has the folder.
    fn entries(&self, dir: &str) -> Option<Vec<(String, bool)>> {
        let mut out = self.rom.game_list(dir);
        for a in &self.above {
            for root in &a.roots {
                let Some((path, EntryKind::Dir)) = self.find(root, dir) else { continue };
                let out = out.get_or_insert_with(Vec::new);
                for (name, kind) in self.list(&path).unwrap_or_default() {
                    if !out.iter().any(|(o, _)| o.eq_ignore_ascii_case(&name)) {
                        out.push((name, kind == EntryKind::Dir));
                    }
                }
            }
        }
        out
    }

    /// The folders of `dir` ([`StageView::entries`]).
    fn folders(&self, dir: &str) -> Option<Vec<String>> {
        Some(self.entries(dir)?.into_iter().filter(|(_, is_dir)| *is_dir).map(|(n, _)| n).collect())
    }

    /// `rel` as this view serves it, decompressed: made, or one of the [`RECENT`] made last.
    fn made(&self, rel: &str) -> Option<Rc<Vec<u8>>> {
        let key = content::layers::key(rel);
        {
            let mut recent = self.recent.borrow_mut();
            if let Some(at) = recent.iter().position(|(k, _)| *k == key) {
                let kept = recent.remove(at).expect("found");
                let f = kept.1.clone();
                recent.push_back(kept);
                return f;
            }
        }
        let zs = is_zs(rel);
        let mut base = None;
        let mut from = 0;
        for t in self.tops(rel) {
            match &t {
                Top::Copy(_, p) => base = self.rom.host(&self.disk.host_path(p), zs),
                Top::Asset(l, p) => match self.asset(rel, p) {
                    Ok(made) => base = Some(made),
                    Err(why) => {
                        // (as the merge leaves it: the layers below serve the path)
                        host_sys::log::warn(&format!(
                            "mods: content.read: {}'s asset patch of {rel} is not applied: {why}",
                            self.above[l - 1].id
                        ));
                        continue;
                    }
                },
            }
            from = t.layer();
            break;
        }
        let base = if from == 0 { self.rom.game(rel) } else { base };
        let made = base.map(|base| {
            // (the patches of the layer that serves the file and of those below it: a copy lower in the list wins over
            // the patches above it, as in the merge)
            let patches = self.patches();
            let mut kept: Vec<&PatchRead> = patches.iter().filter(|p| p.key == key && p.layer >= from).collect();
            kept.sort_by(|a, b| (a.layer, &a.name).cmp(&(b.layer, &b.name)));
            let uses: Vec<PatchUse<'_>> = kept
                .iter()
                .map(|p| PatchUse { patch: &p.patch, layer: i32::try_from(p.layer).unwrap_or(i32::MAX) })
                .collect();
            let made = if uses.is_empty() { None } else { content::merge::apply_patches(&base, &uses) };
            Rc::new(made.unwrap_or(base))
        });
        let mut recent = self.recent.borrow_mut();
        if recent.len() >= RECENT {
            recent.pop_front();
        }
        recent.push_back((key, made.clone()));
        made
    }

    /// An asset patch applied to the game's own file, as the merge applies it.
    fn asset(&self, rel: &str, patch: &Path) -> Result<Vec<u8>, String> {
        let patch = self.rom.host(&self.disk.host_path(patch), false).ok_or("it cannot be read")?;
        let head = content::binpatch::head(&patch).map_err(|e| e.to_string())?;
        let original = self.rom.game_original(rel).ok_or_else(|| format!("the game has no {rel}"))?;
        head.check(&original).map_err(|e| e.to_string())?;
        content::binpatch::apply(&original, &patch).map_err(|e| e.to_string())
    }

    /// The tables (`RSDB/`) of the game and of the layers above (a newer version of a table a mod ships), as the game's
    /// reader lists the layers'. The listing is noted: a version put in later runs the module again.
    fn table_files(&self) -> Vec<String> {
        self.note("RSDB/");
        self.entries("RSDB")
            .unwrap_or_default()
            .into_iter()
            .filter(|(n, is_dir)| !is_dir && n.ends_with(".rstbl.byml.zs"))
            .map(|(n, _)| format!("RSDB/{n}"))
            .collect()
    }

    /// A row of a table, the table indexed at its first read and kept.
    fn row(&self, table: &str, key: &str) -> Result<Option<String>, Failure> {
        let rel = served::table_file(&self.table_files(), table)?;
        let k = content::layers::key(&rel);
        let kept = self.tables.borrow().get(&k).cloned();
        let t = match kept {
            Some(t) => t,
            None => {
                // (the index holds the bytes: out of the files made last, so they are not copied)
                self.note(&rel);
                let data = self.made(&rel);
                self.recent.borrow_mut().retain(|(at, _)| *at != k);
                let t = data.map(Rc::unwrap_or_clone).and_then(|data| match Table::new(data) {
                    Ok(t) => Some(Rc::new(t)),
                    Err(e) => {
                        host_sys::log::warn(&format!("mods: content.read: {rel}: {e} (its reads are null)"));
                        None
                    }
                });
                self.tables.borrow_mut().insert(k, t.clone());
                t
            }
        };
        let Some(t) = t else { return Ok(None) };
        Ok(t.row(key.as_bytes()).unwrap_or_else(|e| {
            let key: String = key.chars().take(80).collect();
            host_sys::log::warn(&format!("mods: content.read: {rel}'s row {key}: {e}"));
            None
        }))
    }
}

impl Served for StageView {
    fn file(&self, rel: &str) -> Option<Rc<Vec<u8>>> {
        self.note(rel);
        self.made(rel)
    }

    fn exists(&self, rel: &str) -> bool {
        let found = !self.tops(rel).is_empty() || self.rom.game_size(rel).is_some();
        // (one not there: its folder's listing, which a file put there later changes, noted once for every file looked
        // for in it. A typed patch alone makes no file, as in the merge)
        match rel.rsplit_once(['/', '\\']) {
            Some((dir, _)) if !found && !dir.is_empty() => self.note(&format!("{dir}/")),
            _ => self.note(rel),
        }
        found
    }

    fn banc_folders(&self) -> Result<Vec<String>, String> {
        self.note("Banc/");
        self.folders("Banc").ok_or_else(|| "the game's Banc/ folder cannot be listed".to_owned())
    }
}

impl StageReader for StageView {
    fn read(&self, job: &ReadJob) -> Result<Option<String>, Failure> {
        match job {
            ReadJob::Row { table, key } => self.row(table, key),
            ReadJob::Placements { map, param, actor, whole } => {
                served::placements(self, map, param.as_deref(), actor.as_deref(), *whole)
            }
            ReadJob::MapParam { page } => served::map_param(self, page),
            _ => Err((ErrorClass::NotAvailable, "the content stage reads placements, rows and map pages only".into())),
        }
    }
}
