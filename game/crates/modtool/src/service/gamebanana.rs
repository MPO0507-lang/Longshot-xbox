//! The `gamebanana*` ops: GameBanana turned on or off, browsed and searched, a mod's page, a file installed, and the
//! profile's GameBanana mods' updates ([`crate::gamebanana`] reads the site).
//!
//! An install downloads the file (at most [`DOWNLOAD_MAX`], tried again after a dropped connection, cancellable),
//! then finds the mods in it, as `mod add` and `mod import` would from the player's disk:
//!
//! - an `.lsmod` is one mod;
//! - an archive (a ZIP, RAR or 7z, read by its bytes) is unpacked ([`crate::unpack`]), and in it, four folders deep,
//!   each folder with `mod.toml` and each `.lsmod` file is a Longshot mod; when it has none, its mods in the emulators'
//!   layout are ([`crate::import::find`]), each converted as `mod import` converts one, one at the archive's root
//!   named after the GameBanana mod.
//!
//! Each is added to the profile's own `mods/` as `mod add` or `mod import` adds it (a mod of the profile's same id only
//! with `replace`), and its entry in `profile.json` gets the key `"gamebanana"` ([`Origin`]): which GameBanana mod and
//! file it came from. A mod added again from the player's own disk loses it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{Env, ScratchDir, add_file, import_found, present_hash};
use crate::download::DOWNLOAD_MAX;
use crate::gamebanana::{self as gb, Details, Origin, Switch};
use crate::net::Watch;
use crate::ops::{GamebananaInstall, GamebananaMod, GamebananaSearch, GamebananaSwitch, OpError, PathArgs};
use crate::profile::{self, Profile};
use crate::sources;

/// How deep in an unpacked file its Longshot mods are looked for (as an emulator mod is: `import::DEPTH`).
const DEPTH: usize = crate::import::DEPTH;

fn switch_of(env: &Env<'_, '_>) -> Switch {
    Switch::of(&env.cx.cache_dir)
}

/// `gamebanana`: `{on}`, turned on or off first when asked.
pub(crate) fn switch(a: &GamebananaSwitch, env: &Env<'_, '_>) -> Result<Value, OpError> {
    let s = switch_of(env);
    if let Some(on) = a.on {
        s.set(on)?;
    }
    Ok(json!({"on": s.on()}))
}

fn watched<T>(env: &Env<'_, '_>, text: &str, f: impl FnOnce(&Watch<'_>) -> T) -> T {
    let progress = |done, total| env.progress(text, done, total);
    let watch = Watch { cancelled: env.cancelled, progress: &progress };
    f(&watch)
}

/// `gamebanana_search`: a page of the browse list or of a search ([`gb::search`]).
pub(crate) fn search(a: &GamebananaSearch, env: &Env<'_, '_>) -> Result<Value, OpError> {
    switch_of(env).require()?;
    watched(env, "reading GameBanana", |w| gb::search(&*env.net, &a.text, a.sort, a.page, w))
}

fn page(env: &Env<'_, '_>, id: u64) -> Result<Details, OpError> {
    watched(env, "reading GameBanana", |w| gb::details(&*env.net, id, w))
}

/// `gamebanana_details`: the mod's page ([`Details::json`]), and which of the profile's mods came from it.
pub(crate) fn details(a: &GamebananaMod, env: &Env<'_, '_>) -> Result<Value, OpError> {
    switch_of(env).require()?;
    let d = page(env, a.mod_id)?;
    let mut v = d.json();
    let installed: Vec<Value> = env
        .profile_dir()
        .ok()
        .and_then(|dir| Profile::read(&dir).ok())
        .map(|p| {
            p.mods()
                .iter()
                .filter_map(|e| {
                    Origin::of_entry(e).filter(|o| o.mod_id == d.id).map(|o| json!({"id": e.id(), "file": o.file}))
                })
                .collect()
        })
        .unwrap_or_default();
    v["installed"] = json!(installed);
    Ok(v)
}

/// What a file holds: one mod of it.
#[derive(Debug, Clone)]
enum Found {
    /// An `.lsmod`.
    Package(PathBuf),
    /// A folder with `mod.toml`.
    Folder(PathBuf),
    /// A mod in the emulators' layout, and the name it is given (none: its folder's).
    Emulator(PathBuf, Option<String>),
}

impl Found {
    fn kind(&self) -> &'static str {
        match self {
            Found::Package(_) => "package",
            Found::Folder(_) => "folder",
            Found::Emulator(..) => "import",
        }
    }
}

/// The mods the downloaded file `path` (named `name` on GameBanana) holds, unpacked into `scratch` when it is an
/// archive; `root_name` names one in the emulators' layout at its root.
fn contents(
    path: &Path,
    name: &str,
    root_name: &str,
    scratch: &Path,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<Found>, OpError> {
    let lsmod = name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("lsmod"));
    if lsmod {
        return Ok(vec![Found::Package(path.to_path_buf())]);
    }
    if crate::unpack::Format::of(path).is_none() {
        return Err(OpError::refused(format!("{name}: not a ZIP, RAR, 7z or .lsmod: no mod Longshot reads")));
    }
    let dir = crate::unpack::unpack(path, &scratch.join("unpacked"), cancelled)?;
    let mut found = Vec::new();
    longshot_mods(&dir, 0, &mut found);
    if !found.is_empty() {
        return Ok(found);
    }
    let emus = crate::import::find(&dir).map_err(|_| {
        OpError::new("not_found", format!("{name}: no mod Longshot reads (no mod.toml, .lsmod, romfs or exefs)"))
    })?;
    Ok(emus
        .into_iter()
        .map(|p| {
            let named = (p == dir).then(|| root_name.to_owned());
            Found::Emulator(p, named)
        })
        .collect())
}

/// The Longshot mods in `dir`, `depth` deep from the file's root: `dir` itself when it has `mod.toml` (nothing in it
/// looked at then), else each `.lsmod` in it and those of its folders (links and dot folders never looked in).
fn longshot_mods(dir: &Path, depth: usize, out: &mut Vec<Found>) {
    if dir.join(api::manifest::file::NAME).is_file() {
        out.push(Found::Folder(dir.to_path_buf()));
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(t) = e.file_type() else { continue };
        if name.starts_with('.') || t.is_symlink() {
            continue;
        }
        if t.is_file() && name.rsplit_once('.').is_some_and(|(s, x)| !s.is_empty() && x.eq_ignore_ascii_case("lsmod")) {
            out.push(Found::Package(e.path()));
        } else if t.is_dir() && depth < DEPTH {
            longshot_mods(&e.path(), depth + 1, out);
        }
    }
}

/// The id of a mod found (a package's and a folder's read from their manifest, an emulator mod's made from its name).
fn id_of(f: &Found, scratch: &Path, n: usize, cancelled: &dyn Fn() -> bool) -> Result<sources::ModBundle, OpError> {
    match f {
        Found::Package(p) => sources::read_package_file(
            p,
            &scratch.join(format!("read{n}")),
            &sources::download_limits(),
            Some(DOWNLOAD_MAX),
            cancelled,
        ),
        Found::Folder(p) => sources::read_folder(p, Some(DOWNLOAD_MAX), cancelled),
        Found::Emulator(..) => unreachable!("an emulator mod is converted, not read"),
    }
}

/// One mod found with its id: a Longshot mod's bundle read, or an emulator mod's id.
struct Item {
    found: Found,
    id: String,
    bundle: Option<sources::ModBundle>,
}

fn items(found: Vec<Found>, scratch: &Path, cancelled: &dyn Fn() -> bool) -> Result<Vec<Item>, OpError> {
    let mut out = Vec::with_capacity(found.len());
    for (n, f) in found.into_iter().enumerate() {
        let (id, bundle) = match &f {
            Found::Emulator(p, name) => (crate::import::id_of(p, name.as_deref()), None),
            other => {
                let b = id_of(other, scratch, n, cancelled)?;
                (b.id.clone(), Some(b))
            }
        };
        out.push(Item { found: f, id, bundle });
    }
    Ok(out)
}

/// The file `file` of the GameBanana mod `d` downloaded into `scratch` and its mods found (only `only` when given).
fn fetch(
    env: &Env<'_, '_>,
    d: &Details,
    file: &gb::File,
    root_name: &str,
    scratch: &Path,
    only: Option<&str>,
) -> Result<(Vec<Item>, crate::download::Downloaded), OpError> {
    if !file.installable() {
        return Err(OpError::refused(format!("{}: not a ZIP, RAR, 7z or .lsmod: no mod Longshot reads", file.name)));
    }
    let got = env.with_fetcher_in(&format!("downloading {}", file.name), scratch.join("download"), |f| {
        f.net.download(&gb::download_url(file.id), DOWNLOAD_MAX, &f.scratch, f.watch).map_err(sources::net_error)
    })?;
    env.check()?;
    let found = contents(&got.path, &file.name, root_name, scratch, env.cancelled)?;
    let mut all = items(found, scratch, env.cancelled)?;
    if let Some(id) = only {
        let ids: Vec<String> = all.iter().map(|i| i.id.clone()).collect();
        all.retain(|i| i.id == id);
        if all.is_empty() {
            return Err(OpError::new(
                "not_found",
                format!("{} (file {} of {}) holds no mod {id}: it holds {}", file.name, file.id, d.id, ids.join(", ")),
            ));
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(twice) = all.iter().find(|i| !seen.insert(i.id.clone())) {
        return Err(OpError::refused(format!(
            "{} holds the mod {} twice: install one with its id (--mod)",
            file.name, twice.id
        )));
    }
    // (the download kept while its mods are read from it: an .lsmod is added from the downloaded file itself)
    Ok((all, got))
}

/// `gamebanana_install`: the file downloaded and its mods installed, each with its origin; with `plan`, what it holds
/// and what each would do.
pub(crate) fn install(a: &GamebananaInstall, env: &Env<'_, '_>) -> Result<Value, OpError> {
    switch_of(env).require()?;
    let d = page(env, a.mod_id)?;
    let file = d.file(a.file)?.clone();
    let scratch = ScratchDir::new(env.place().scratch())?;
    let (items, _download) = fetch(env, &d, &file, &d.name, scratch.path(), a.id.as_deref())?;
    let dir = env.profile_dir()?;
    let mut out = Vec::new();
    for it in &items {
        env.check()?;
        let path = match &it.found {
            Found::Package(p) | Found::Folder(p) | Found::Emulator(p, _) => p.to_string_lossy().into_owned(),
        };
        let mut r = match &it.found {
            Found::Package(_) | Found::Folder(_) => {
                add_file(&PathArgs { path, plan: a.plan, replace: a.replace, name: None }, env)?
            }
            Found::Emulator(p, name) => {
                let present = present_hash(env, &dir, &it.id).is_some();
                if a.plan {
                    json!({"id": it.id, "replaces": present, "code": crate::import::convert(p, name.as_deref())?.exefs})
                } else {
                    if present && !a.replace {
                        return Err(OpError::refused(format!(
                            "{} is in the profile already: install it with --replace (its grants go unless its files \
                             are the same)",
                            it.id
                        )));
                    }
                    let mut done = import_found(env, std::slice::from_ref(p), |_| name.clone())?;
                    done.as_array_mut().and_then(|a| a.pop()).unwrap_or(Value::Null)
                }
            }
        };
        r["kind"] = json!(it.found.kind());
        if let Some(b) = &it.bundle {
            r["name"] = json!(b.name);
        }
        if !a.plan {
            let origin = Origin {
                mod_id: d.id,
                file: file.id,
                file_name: file.name.clone(),
                version: file.version.clone(),
                name: d.name.clone(),
                named: match &it.found {
                    Found::Emulator(_, n) => n.clone(),
                    _ => None,
                },
            };
            let v = serde_json::to_value(&origin).unwrap_or(Value::Null);
            profile::edit(&dir, |p| {
                if let Some(e) = p.entry_mut(&it.id) {
                    e.set_value(gb::KEY, Some(&v));
                }
                Ok(())
            })?;
            r["gamebanana"] = v;
        }
        out.push(r);
    }
    drop(scratch);
    Ok(json!({"mod": d.id, "name": d.name, "file": file.json(), "plan": a.plan, "mods": out}))
}

/// `gamebanana_updates`: each mod of the profile from GameBanana whose mod there has files newer than the one it
/// came from (`files`, newest first), or no longer offers it (`gone`); `error` when its page could not be read.
pub(crate) fn updates(env: &Env<'_, '_>) -> Result<Value, OpError> {
    switch_of(env).require()?;
    let p = Profile::read(&env.profile_dir()?)?;
    let mut out = Vec::new();
    for e in p.mods() {
        let Some(o) = Origin::of_entry(e) else { continue };
        env.check()?;
        let row = match page(env, o.mod_id) {
            Ok(d) => {
                let mut newer: Vec<&gb::File> =
                    d.files.iter().filter(|f| !f.archived && f.id > o.file && f.installable()).collect();
                newer.sort_by_key(|f| std::cmp::Reverse(f.id));
                let gone = d.file(o.file).is_err();
                if newer.is_empty() && !gone {
                    continue;
                }
                json!({"id": e.id(), "gamebanana": o, "files": newer.iter().map(|f| f.json()).collect::<Vec<_>>(),
                       "gone": gone})
            }
            Err(err) if err.code == "cancelled" => return Err(err),
            Err(err) if err.code == "not_found" => json!({"id": e.id(), "gamebanana": o, "files": [], "gone": true}),
            Err(err) => json!({"id": e.id(), "gamebanana": o, "files": [], "gone": false, "error": err.text}),
        };
        out.push(row);
    }
    Ok(Value::Array(out))
}

/// The files of the mod `id` that the GameBanana pin `(mod_id, file, named)` names, checked to be `sha256`: a folder
/// of the builder's cache (`<cache>/mods/gamebanana/<sha256>/`, kept from an earlier fetch when it still holds them),
/// downloaded and found as an install finds it, written there only when its content hash is `sha256`. `not_found`
/// when GameBanana no longer offers the file, or it holds no mod `id`; `hash_mismatch` when its mod is other files.
pub(crate) fn pinned_files(
    env: &Env<'_, '_>,
    id: &str,
    sha256: &str,
    (mod_id, file_id, named): (u64, u64, Option<&str>),
) -> Result<PathBuf, OpError> {
    let dir = env.cx.cache_dir.join("mods").join("gamebanana").join(sha256);
    // (kept from an earlier fetch: its files the pin's, and the mod the pin names)
    let holds = |d: &Path| {
        let id_ok = std::fs::read(d.join(api::manifest::file::NAME))
            .ok()
            .and_then(|b| api::manifest::parse_toml(&b, api::manifest::Reader::Player).ok())
            .is_some_and(|m| m.id == id);
        id_ok
            && mod_store::FolderFiles::open_with(d, crate::files::ships)
                .is_ok_and(|f| mod_store::ModFiles::hash(&f) == sha256)
    };
    if holds(&dir) {
        return Ok(dir);
    }
    switch_of(env).require()?;
    let d = page(env, mod_id)?;
    let file = d.file(file_id)?.clone();
    let scratch = ScratchDir::new(env.place().scratch())?;
    let (mut items, _download) = fetch(env, &d, &file, named.unwrap_or(&d.name), scratch.path(), Some(id))?;
    let it = items.remove(0);
    let mismatch = |got: &str| {
        OpError::new(
            "hash_mismatch",
            format!(
                "{id} in {} (file {file_id} of GameBanana's {mod_id}) has the content hash {got}, not {sha256}",
                file.name
            ),
        )
    };
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| OpError::new("failed", format!("{}: {e}", parent.display())))?;
    }
    match (&it.found, it.bundle) {
        (Found::Emulator(p, name), _) => {
            let c = crate::import::convert(p, name.as_deref())?;
            let tmp = build_core::fsx::temporary(&dir);
            let got = c.write(&tmp)?;
            if got != sha256 {
                let _ = build_core::fsx::remove_tree(&tmp);
                return Err(mismatch(&got));
            }
            let _ = build_core::fsx::remove_tree(&dir);
            build_core::fsx::rename(&tmp, &dir)
                .map_err(|e| OpError::new("failed", format!("{}: {e}", dir.display())))?;
        }
        (_, Some(b)) => {
            if b.sha256 != sha256 {
                return Err(mismatch(&b.sha256));
            }
            super::write_files(&b.files, &dir, sha256)?;
        }
        (_, None) => unreachable!("a Longshot mod is read"),
    }
    drop(scratch);
    Ok(dir)
}

#[cfg(test)]
#[path = "gamebanana_tests.rs"]
mod tests;
