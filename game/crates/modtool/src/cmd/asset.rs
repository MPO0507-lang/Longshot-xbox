//! `mod asset <extract|diff|edit|status|to-patch> [path...] [--mod DIR] [--force]`: a mod's changed game files as
//! asset patches (`romfs/<game path>.lspatch`, `content::binpatch`; docs/modding/files.md#asset-patches), made from
//! copies of the player's own game files edited in the mod's `extracted-assets/`.
//!
//! - `extract <path>...`: the game's file, decompressed when it is a `.zs`, written to `extracted-assets/<path>` (its
//!   `.zs` left off) to edit: with the mod's patch of it (or its whole copy) applied, when it has one.
//! - `diff [path...]`: each edited file of `extracted-assets/` (or those named) made the patch `romfs/<path>.lspatch`
//!   against the game's file; a file the same as the game's again has its patch removed.
//! - `edit <path>...`: `extracted-assets/<path>` made again from the game's file and the mod's patch (or whole copy).
//! - `status`: every patch and whole game file in the mod's `romfs/`, whether each patch's original is the player's
//!   game's file, and the extracted files whose edits no patch holds yet.
//! - `to-patch <path>...`: a whole game file the mod ships in `romfs/` made a patch, and the whole file removed.
//!
//! A path is the file's path in the RomFS, with or without its `.zs` (`UI/Title.bntx` or `UI/Title.bntx.zs`); a path
//! under `extracted-assets/` or `romfs/` is taken too. The game's files are read where `mod data` reads them.
//!
//! `extracted-assets/` holds the game's data: the mod's `.gitignore` lists it (written here when it does not), and
//! nothing ships it (`crate::files`). No pristine copy is kept: the original is the player's game, read again each
//! time, so it is never stale after a game update (`status` says so for a patch made from the old file).
//!
//! The result (`--output json`): `{"files": [{"path", "action" | "state", ...}]}`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use build_assets::romfs::Romfs;
use build_assets::zs::Decoder;
use content::binpatch;
use serde_json::{Value, json};

use crate::args::Args;
use crate::cx::BuilderCx;
use crate::error::{Error, Result};
use crate::out::Out;

/// The folder of the copies to edit, in the mod's folder.
pub(crate) const EXTRACTED: &str = "extracted-assets";
/// The `.gitignore` line that keeps it out of git.
const IGNORE_LINE: &str = "extracted-assets/";

/// Runs `mod asset`.
pub(crate) fn run(args: &[OsString], cx: &BuilderCx<'_>, out: &mut Out) -> Result<()> {
    let a = Args::parse("asset", args, &["--force"], &["--mod"])?;
    let Some((sub, paths)) = a.plain.split_first() else {
        return Err(Error::Usage("mod asset <extract|diff|edit|status|to-patch> [path...] [--mod DIR]".into()));
    };
    let dir = PathBuf::from(a.value("--mod").unwrap_or("."));
    if !api::manifest::file::has(&dir) && !dir.join("romfs").is_dir() {
        return Err(Error::Failed(format!("{}: not a mod's folder (no mod.toml, no romfs/)", dir.display())));
    }
    let need = |what: &str| {
        if paths.is_empty() {
            Err(Error::Usage(format!("mod asset {what} <path>...: the game files' paths in the RomFS")))
        } else {
            Ok(())
        }
    };
    let game = Game::open(cx)?;
    let m = Mod { dir };
    let rows = match sub.as_str() {
        "extract" => {
            need("extract")?;
            m.ignore_extracted()?;
            each(paths, |p| m.extract(&game, p, a.has("--force"), "extracted"))?
        }
        "edit" => {
            need("edit")?;
            m.ignore_extracted()?;
            each(paths, |p| m.extract(&game, p, a.has("--force"), "rebuilt"))?
        }
        "diff" => {
            let named: Vec<String> = if paths.is_empty() { m.extracted_files()? } else { paths.to_vec() };
            each(&named, |p| m.diff(&game, p))?
        }
        "to-patch" => {
            need("to-patch")?;
            each(paths, |p| m.to_patch(&game, p))?
        }
        "status" | "list" => {
            a.at_most("asset status", 1)?;
            m.status(&game)?
        }
        other => {
            return Err(Error::Usage(format!(
                "mod asset {other}: the subcommands are extract, diff, edit, status and to-patch"
            )));
        }
    };
    for r in &rows {
        let path = r["path"].as_str().unwrap_or_default();
        let what = r["action"].as_str().or(r["state"].as_str()).unwrap_or_default();
        let note = r["note"].as_str().map(|n| format!(" ({n})")).unwrap_or_default();
        out.line(format!("{path}: {what}{note}"));
    }
    if rows.is_empty() {
        out.line("nothing to do: no asset patches, whole game files or edited files");
    }
    out.result(json!({"files": rows}));
    Ok(())
}

/// Each path done in turn: every row, or the first error.
fn each(paths: &[String], mut f: impl FnMut(&str) -> Result<Value>) -> Result<Vec<Value>> {
    paths.iter().map(|p| f(p)).collect()
}

/// The player's game files, and a decoder of their `.zs`.
struct Game {
    romfs: Box<dyn Romfs>,
    decoder: std::cell::RefCell<Decoder>,
}

impl Game {
    fn open(cx: &BuilderCx<'_>) -> Result<Game> {
        let romfs = super::data::open_romfs(cx)?;
        let decoder = super::data::decoder(romfs.as_ref())?;
        Ok(Game { romfs, decoder: std::cell::RefCell::new(decoder) })
    }

    /// The game's path for a path as given: the RomFS path, `.zs` added when the game has it so.
    fn path_of(&self, given: &str) -> Result<String> {
        let mut p = given.replace('\\', "/");
        for prefix in [EXTRACTED, "romfs"] {
            if let Some(rest) = p.strip_prefix(prefix).and_then(|r| r.strip_prefix('/')) {
                p = rest.to_owned();
            }
        }
        if let Some(stem) = p.strip_suffix(binpatch::EXTENSION) {
            p = stem.to_owned();
        }
        if p.is_empty() || p.split('/').any(|c| c.is_empty() || c == "." || c == "..") {
            return Err(Error::Usage(format!("mod asset: {given}: not a path in the RomFS")));
        }
        if self.romfs.has(&p) {
            return Ok(p);
        }
        let zs = format!("{p}.zs");
        if self.romfs.has(&zs) {
            return Ok(zs);
        }
        Err(Error::Failed(format!("{given}: the game has no such file (nor {zs})")))
    }

    /// The game's file, decompressed.
    fn plain(&self, rel: &str) -> Result<Vec<u8>> {
        let raw = self.romfs.read(rel).map_err(|e| Error::Failed(format!("{rel}: {e}")))?;
        self.unpack(&raw, rel)
    }

    fn unpack(&self, raw: &[u8], rel: &str) -> Result<Vec<u8>> {
        if !is_zs(rel) {
            return Ok(raw.to_vec());
        }
        self.decoder.borrow_mut().unpack(raw, rel).map_err(|e| Error::Failed(e.to_string()))
    }
}

fn is_zs(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".zs")
}

/// The extracted copy's path in the RomFS's terms: the game path without its `.zs`.
fn plain_rel(rel: &str) -> &str {
    if is_zs(rel) { &rel[..rel.len() - 3] } else { rel }
}

/// The mod's folder.
struct Mod {
    dir: PathBuf,
}

impl Mod {
    fn patch_path(&self, rel: &str) -> PathBuf {
        self.dir.join("romfs").join(format!("{rel}{}", binpatch::EXTENSION))
    }
    fn whole_path(&self, rel: &str) -> PathBuf {
        self.dir.join("romfs").join(rel)
    }
    fn extracted_path(&self, rel: &str) -> PathBuf {
        self.dir.join(EXTRACTED).join(plain_rel(rel))
    }

    /// `extracted-assets/` in the mod's `.gitignore` (the file made when there is none).
    fn ignore_extracted(&self) -> Result<()> {
        let path = self.dir.join(".gitignore");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if text.lines().any(|l| matches!(l.trim(), "extracted-assets/" | "extracted-assets" | "/extracted-assets/")) {
            return Ok(());
        }
        let mut t = text;
        if !t.is_empty() && !t.ends_with('\n') {
            t.push('\n');
        }
        t.push_str("# mod asset extract's copies of the game's files: the game's data, yours alone\n");
        t.push_str(IGNORE_LINE);
        t.push('\n');
        std::fs::write(&path, t).map_err(|e| Error::io(&path, e))
    }

    /// The file the mod makes of the game's at `rel` (decompressed): its patch applied, else its whole copy, else
    /// `None` (the game's own). An error when its patch is of another version of the game's file.
    fn modded(&self, game: &Game, rel: &str, original: &[u8]) -> Result<Option<Vec<u8>>> {
        let patch = self.patch_path(rel);
        if patch.is_file() {
            let bytes = std::fs::read(&patch).map_err(|e| Error::io(&patch, e))?;
            return binpatch::apply(original, &bytes)
                .map(Some)
                .map_err(|e| Error::Failed(format!("romfs/{rel}{}: {e}", binpatch::EXTENSION)));
        }
        let whole = self.whole_path(rel);
        if whole.is_file() {
            let raw = std::fs::read(&whole).map_err(|e| Error::io(&whole, e))?;
            return game.unpack(&raw, rel).map(Some);
        }
        Ok(None)
    }

    /// `extract` and `edit`: the copy to edit written (`action` the row's word).
    fn extract(&self, game: &Game, given: &str, force: bool, action: &str) -> Result<Value> {
        let rel = game.path_of(given)?;
        let original = game.plain(&rel)?;
        let modded = self.modded(game, &rel, &original)?;
        let target = self.extracted_path(&rel);
        if target.is_file() && !force {
            let now = std::fs::read(&target).map_err(|e| Error::io(&target, e))?;
            if now != *modded.as_deref().unwrap_or(&original) {
                return Err(Error::Failed(format!(
                    "{}: it has edits no patch holds yet: `mod asset diff` saves them, --force writes over them",
                    shown(&self.dir, &target)
                )));
            }
        }
        write(&target, modded.as_deref().unwrap_or(&original))?;
        let from = if modded.is_some() { "the game's file with the mod's changes" } else { "the game's file" };
        Ok(json!({"path": shown(&self.dir, &target), "action": action, "note": from, "game_path": rel}))
    }

    /// Every file under `extracted-assets/`, as paths there.
    fn extracted_files(&self) -> Result<Vec<String>> {
        let root = self.dir.join(EXTRACTED);
        if !root.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        walk(&root, "", &mut out)?;
        out.sort();
        Ok(out.into_iter().map(|p| format!("{EXTRACTED}/{p}")).collect())
    }

    /// `diff`: one extracted file saved as its patch.
    fn diff(&self, game: &Game, given: &str) -> Result<Value> {
        let rel = game.path_of(given)?;
        let target = self.extracted_path(&rel);
        let edited = std::fs::read(&target).map_err(|e| Error::io(&target, e))?;
        let original = game.plain(&rel)?;
        let patch_path = self.patch_path(&rel);
        let shown_patch = shown(&self.dir, &patch_path);
        let whole = self.whole_path(&rel).is_file().then(|| {
            format!("romfs/{rel} ships the whole file too, and it is served: remove it, or `mod asset to-patch`")
        });
        if edited == original {
            if patch_path.is_file() {
                std::fs::remove_file(&patch_path).map_err(|e| Error::io(&patch_path, e))?;
                return Ok(json!({"path": shown_patch, "action": "removed", "note": "the file is the game's again"}));
            }
            return Ok(json!({"path": shown(&self.dir, &target), "action": "unchanged", "note": "the game's file"}));
        }
        let patch = binpatch::make(&original, &edited).map_err(|e| Error::Failed(format!("{rel}: {e}")))?;
        if std::fs::read(&patch_path).is_ok_and(|p| binpatch::apply(&original, &p).is_ok_and(|r| r == edited)) {
            return Ok(json!({"path": shown_patch, "action": "unchanged", "note": whole}));
        }
        write(&patch_path, &patch)?;
        let note = whole.unwrap_or_else(|| format!("{} bytes", patch.len()));
        Ok(json!({"path": shown_patch, "action": "written", "note": note, "bytes": patch.len()}))
    }

    /// `to-patch`: a whole game file of the mod's made a patch.
    fn to_patch(&self, game: &Game, given: &str) -> Result<Value> {
        let rel = game.path_of(given)?;
        let whole = self.whole_path(&rel);
        if !whole.is_file() {
            return Err(Error::Failed(format!("romfs/{rel}: the mod ships no such file")));
        }
        let raw = std::fs::read(&whole).map_err(|e| Error::io(&whole, e))?;
        let edited = game.unpack(&raw, &rel)?;
        let original = game.plain(&rel)?;
        let patch_path = self.patch_path(&rel);
        if edited == original {
            std::fs::remove_file(&whole).map_err(|e| Error::io(&whole, e))?;
            return Ok(json!({"path": format!("romfs/{rel}"), "action": "removed",
                "note": "the game's own file, unchanged: nothing to patch"}));
        }
        let patch = binpatch::make(&original, &edited).map_err(|e| Error::Failed(format!("{rel}: {e}")))?;
        write(&patch_path, &patch)?;
        std::fs::remove_file(&whole).map_err(|e| Error::io(&whole, e))?;
        Ok(json!({"path": shown(&self.dir, &patch_path), "action": "written",
            "note": format!("{} bytes, in the place of the whole file's {}", patch.len(), raw.len()), "bytes": patch.len()}))
    }

    /// `status`: the mod's patches, whole game files and unsaved edits.
    fn status(&self, game: &Game) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        let mut romfs_files = Vec::new();
        let root = self.dir.join("romfs");
        if root.is_dir() {
            walk(&root, "", &mut romfs_files)?;
        }
        romfs_files.sort();
        for f in &romfs_files {
            let shown_f = format!("romfs/{f}");
            if let Some(rel) = f.strip_suffix(binpatch::EXTENSION) {
                let bytes = std::fs::read(root.join(f)).map_err(|e| Error::io(root.join(f), e))?;
                let state = match binpatch::head(&bytes) {
                    Err(e) => json!({"path": shown_f, "state": "damaged", "note": e.to_string()}),
                    Ok(_) if !game.romfs.has(rel) => {
                        json!({"path": shown_f, "state": "no game file", "note": format!("the game has no {rel}")})
                    }
                    Ok(h) if h.fits(&game.plain(rel)?) => json!({"path": shown_f, "state": "patch: matches your game"}),
                    Ok(_) => json!({"path": shown_f, "state": "patch: made from another version of the game's file",
                        "note": "edit it again from this game's file (`mod asset extract`), then `mod asset diff`"}),
                };
                rows.push(state);
            } else if game.romfs.has(f) {
                rows.push(json!({"path": shown_f, "state": "whole game file",
                    "note": format!("`mod asset to-patch {f}` makes it a patch")}));
            }
        }
        for e in self.extracted_files()? {
            let Ok(rel) = game.path_of(&e) else {
                rows.push(json!({"path": e, "state": "no game file"}));
                continue;
            };
            let original = game.plain(&rel)?;
            let target = self.extracted_path(&rel);
            let now = std::fs::read(&target).map_err(|e| Error::io(&target, e))?;
            let saved = match self.modded(game, &rel, &original) {
                Ok(m) => now == *m.as_deref().unwrap_or(&original),
                Err(_) => false,
            };
            rows.push(json!({"path": e, "state": if saved { "saved" } else { "unsaved changes" },
                "note": (!saved).then_some("`mod asset diff` saves them")}));
        }
        Ok(rows)
    }
}

/// A path shown from the mod's folder, with `/`.
fn shown(dir: &Path, p: &Path) -> String {
    p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

/// `data` written at `path`, its folders made.
fn write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, e))?;
    }
    std::fs::write(path, data).map_err(|e| Error::io(path, e))
}

/// The files under `dir` (`rel` its path), links left out.
fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) -> Result<()> {
    for e in std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))? {
        let e = e.map_err(|e| Error::io(dir, e))?;
        let name = e.file_name().to_string_lossy().into_owned();
        let sub = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let kind = e.file_type().map_err(|err| Error::io(e.path(), err))?;
        if kind.is_dir() {
            walk(&e.path(), &sub, out)?;
        } else if kind.is_file() {
            out.push(sub);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::testing::{FakeBuilder, Scratch};

    /// Made-up "game" bytes: a table of rows.
    fn table() -> Vec<u8> {
        (0..20_000u32).flat_map(|i| [b'R', b'o', b'w', (i % 251) as u8]).collect()
    }

    /// A made-up game (one `.zs` file and one plain one) and a mod folder.
    fn setup(name: &str) -> (Scratch, FakeBuilder, std::path::PathBuf) {
        let v = Scratch::new(name);
        v.write("game/romfs/Data/Table.bin.zs", build_assets::zs::compress(&table()));
        v.write("game/romfs/UI/Plain.txt", "plain game text");
        v.write("mod/mod.toml", "id = \"a/b\"\nversion = \"1.0.0\"\n");
        let mut b = FakeBuilder::new(name);
        b.version_dir = Some(v.path().join("game"));
        let m = v.path().join("mod");
        (v, b, m)
    }

    #[test]
    fn extract_edit_diff_and_status() {
        let (_v, b, m) = setup("asset");
        let md = m.to_string_lossy().into_owned();
        let run = |args: &[&str]| {
            let mut all = vec!["asset"];
            all.extend_from_slice(args);
            all.extend_from_slice(&["--mod", &md]);
            let (r, text) = b.run(&all);
            assert!(r.is_ok(), "{args:?}: {text}");
            text
        };
        run(&["extract", "Data/Table.bin", "UI/Plain.txt"]);
        let copy = m.join("extracted-assets/Data/Table.bin");
        assert_eq!(std::fs::read(&copy).unwrap(), table(), "decompressed, its .zs left off");
        assert!(std::fs::read_to_string(m.join(".gitignore")).unwrap().contains("extracted-assets/"));
        assert!(!crate::files::shipped(&m).unwrap().iter().any(|f| f.rel.starts_with("extracted-assets")));

        // (nothing edited: no patch)
        assert!(run(&["diff"]).contains("unchanged"));
        assert!(!m.join("romfs").exists());

        let mut edited = table();
        edited[4000..4004].copy_from_slice(b"MOD!");
        std::fs::write(&copy, &edited).unwrap();
        assert!(run(&["status"]).contains("unsaved changes"));
        assert!(run(&["diff"]).contains("written"));
        let patch = m.join("romfs/Data/Table.bin.zs.lspatch");
        assert!(std::fs::metadata(&patch).unwrap().len() < 300, "a small edit, a small patch");
        let status = run(&["status"]);
        assert!(status.contains("patch: matches your game") && status.contains("saved"), "{status}");
        assert!(run(&["diff"]).contains("unchanged"));

        // (edit: the copy made again from the game and the patch; an unsaved edit is not written over)
        std::fs::write(&copy, b"scribbled").unwrap();
        let (r, _) = b.run(&["asset", "edit", "Data/Table.bin", "--mod", &md]);
        assert!(r.is_err(), "unsaved edits are kept");
        run(&["edit", "Data/Table.bin", "--force"]);
        assert_eq!(std::fs::read(&copy).unwrap(), edited);

        // (the game's own again: the patch removed)
        std::fs::write(&copy, table()).unwrap();
        assert!(run(&["diff", "Data/Table.bin.zs"]).contains("removed"));
        assert!(!patch.exists());
    }

    #[test]
    fn a_whole_file_becomes_a_patch_and_a_game_update_is_seen() {
        let (v, b, m) = setup("asset-to-patch");
        let md = m.to_string_lossy().into_owned();
        let mut edited = table();
        edited[10] = 0;
        v.write("mod/romfs/Data/Table.bin.zs", build_assets::zs::compress(&edited));
        let (r, text) = b.run(&["asset", "status", "--mod", &md]);
        assert!(r.is_ok() && text.contains("whole game file"), "{text}");
        let (r, text) = b.run(&["asset", "to-patch", "romfs/Data/Table.bin.zs", "--mod", &md]);
        assert!(r.is_ok(), "{text}");
        assert!(!m.join("romfs/Data/Table.bin.zs").exists());
        // (extract starts from the mod's changes)
        let (r, _) = b.run(&["asset", "extract", "Data/Table.bin", "--mod", &md]);
        assert!(r.is_ok());
        assert_eq!(std::fs::read(m.join("extracted-assets/Data/Table.bin")).unwrap(), edited);
        // (the game updated: the patch's original is not this game's file)
        let mut updated = table();
        updated[50_000] ^= 1;
        v.write("game/romfs/Data/Table.bin.zs", build_assets::zs::compress(&updated));
        let (r, text) = b.run(&["asset", "status", "--mod", &md]);
        assert!(r.is_ok() && text.contains("another version"), "{text}");
        let (r, text) = b.run(&["asset", "edit", "Data/Table.bin", "--force", "--mod", &md]);
        assert!(r.is_err_and(|e| e.to_string().contains("another version")), "{text}");
        // (paths that are not the game's)
        assert!(b.run(&["asset", "extract", "../x", "--mod", &md]).0.is_err());
        assert!(b.run(&["asset", "extract", "No/Such.bin", "--mod", &md]).0.is_err());
    }
}
