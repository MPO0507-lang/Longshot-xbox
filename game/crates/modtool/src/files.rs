//! A mod's shipped files: what its package holds, what the store keeps, and what its content hash is over.
//!
//! What goes in: `mod.toml` at the root, the mod's sources in `src/` (TypeScript as written: the game compiles it as it
//! loads it), a library's declarations (`mod.d.ts`), the npm packages it vendored (`vendor/`), and the mod's other
//! files (its data, assets, README, LICENSE). What stays out: tests (`test/`, `tests/`, and `*.test.ts` files under
//! `src/`), declaration files under `src/`, `node_modules`, dot files and dot folders (`.git` among them), the npm and
//! TypeScript project files, the author's tools' files, an npm package of the author's below the root (a folder with a
//! named `package.json`: it ships as its vendored copy), packages already made, compiled screen effects
//! (`*.glsl.spv`: the game compiles a mod's `.glsl` itself, docs/modding/gfx.md), and a folder with a `mod.toml` of its
//! own below the root: a submod, a mod of its own, checked alone. A campaign (a `[campaign]` in its `mod.toml`,
//! docs/modding/campaigns.md) ships its inline submods too: each `mods/<name>/` with a `mod.toml`, its files as that
//! submod's own would ship (its tests left out), so the campaign's package holds them and the game loads them from it.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Top-level names that are the author's tools, not the mod.
const LEFT_OUT: &[&str] = &[
    "test",
    "tests",
    "node_modules",
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lockb",
    "tsconfig.json",
    "longshot-env.d.ts",
    // (mise's: the tools the author runs)
    "mise.toml",
    "mise.local.toml",
    // (`mod types`' API declarations and other mods' declarations: the author's, not the mod's)
    "types",
    "longshot-lock.json",
    // (made of the player's own game files, which never ship)
    "longshot-components.d.ts",
    "longshot-components.json",
    "longshot-ainb-schema.txt",
    // (`mod init`'s instructions for a coding agent)
    "AGENTS.md",
    "CLAUDE.md",
];

/// The most files a mod may ship, and the deepest folder: what a walk stops at.
pub const FILES_MAX: usize = 50_000;
/// The deepest folder a walk goes into.
pub const DEPTH_MAX: usize = 32;

/// One shipped file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shipped {
    /// Its path in the mod, with `/`.
    pub rel: String,
    /// Where it is on disk.
    pub path: PathBuf,
}

/// Whether the file at `rel` (relative to the mod's folder, with `/`) ships.
#[must_use]
pub fn ships(rel: &str) -> bool {
    let top = rel.split('/').next().unwrap_or_default();
    if rel.split('/').any(|p| p.starts_with('.') || p == "node_modules") || LEFT_OUT.contains(&top) {
        return false;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let lower = name.to_ascii_lowercase();
    if top == "src" && (is_test(name) || is_declarations(name)) {
        return false;
    }
    let tsconfig = !rel.contains('/') && name.starts_with("tsconfig.") && name.ends_with(".json");
    !(tsconfig
        || name.ends_with(".tsbuildinfo")
        || lower.ends_with(".lsmod")
        || lower.ends_with(".skeleton.gltf")
        || lower.ends_with(".glsl.spv"))
}

/// A folder below a mod's root with a `mod.toml` of its own: a submod, which is not this mod's.
fn is_submod(folder: &Path) -> bool {
    folder.join("mod.toml").is_file()
}

/// A folder below a mod's root that is an npm package of the author's (a `package.json` with a name: a workspace's
/// package, the author's own shared code): it reaches the mod through `mod vendor`, as its copy in `vendor/`.
fn is_package(folder: &Path) -> bool {
    std::fs::read_to_string(folder.join("package.json")).is_ok_and(|t| {
        serde_json::from_str::<serde_json::Value>(&t).is_ok_and(|v| v.get("name").is_some_and(serde_json::Value::is_string))
    })
}

/// Whether the mod at `dir` is a campaign: its `mod.toml` has a `[campaign]` table.
fn is_campaign(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("mod.toml")).is_ok_and(|t| {
        t.lines()
            .map(str::trim)
            .any(|l| l == "[campaign]" || l.starts_with("[campaign]") || l.starts_with("[campaign."))
    })
}

/// A campaign's inline submods: each folder of its `mods/` with a `mod.toml` (not a dot or `-`/`_` folder, as the
/// game skips them), by name.
fn inline_submods(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mods = dir.join("mods");
    let Ok(entries) = std::fs::read_dir(&mods) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(&mods, e))?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with(['.', '-', '_'])
            || !entry.file_type().is_ok_and(|k| k.is_dir())
            || !is_submod(&entry.path())
        {
            continue;
        }
        out.push((name, entry.path()));
    }
    out.sort();
    Ok(out)
}

/// `*.test.{js,mjs,cjs,ts,mts,cts,jsx,tsx}`.
fn is_test(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        matches!(ext, "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" | "jsx" | "tsx") && stem.ends_with(".test")
    })
}

/// `*.d.ts`, `*.d.mts`, `*.d.cts`.
fn is_declarations(name: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"].iter().any(|e| name.ends_with(e))
}

/// The folders (`mods/<name>/`, with `/`) of a campaign's inline submods that its shipped files hold, none for a mod
/// that is not a campaign: their files are each submod's own, checked as that mod (its manifest, its anchor).
#[must_use]
pub fn inline_submod_folders(dir: &Path) -> Vec<String> {
    if !is_campaign(dir) {
        return Vec::new();
    }
    inline_submods(dir).unwrap_or_default().into_iter().map(|(name, _)| format!("mods/{name}/")).collect()
}

/// The files of the mod at `dir` that ship, in the order of their paths' bytes. A link, or a name that is not
/// Unicode, is refused: a mod's files are plain files.
pub fn shipped(dir: &Path) -> Result<Vec<Shipped>> {
    let mut out = Vec::new();
    walk(dir, "", 0, &mut out)?;
    if is_campaign(dir) {
        for (name, sub) in inline_submods(dir)? {
            let mut theirs = Vec::new();
            walk(&sub, "", 1, &mut theirs)?;
            out.extend(theirs.into_iter().map(|f| Shipped { rel: format!("mods/{name}/{}", f.rel), path: f.path }));
            if out.len() > FILES_MAX {
                return Err(Error::Failed(format!("{}: more than {FILES_MAX} files", dir.display())));
            }
        }
    }
    out.sort_unstable_by(|a, b| a.rel.as_bytes().cmp(b.rel.as_bytes()));
    Ok(out)
}

fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<Shipped>) -> Result<()> {
    if depth > DEPTH_MAX {
        return Err(Error::Failed(format!("{}: folders deeper than {DEPTH_MAX}", dir.display())));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| Error::io(dir, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::io(dir, e))?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| Error::Failed(format!("{}: a name that is not Unicode: {}", dir.display(), n.display())))?;
        let sub = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let kind = entry.file_type().map_err(|e| Error::io(&path, e))?;
        if kind.is_dir() {
            // (a folder left out whole is not walked: node_modules can be large)
            if sub.split('/').any(|p| p.starts_with('.') || p == "node_modules")
                || (!sub.contains('/') && LEFT_OUT.contains(&sub.as_str()))
                || is_submod(&path)
                || (!sub.starts_with("vendor/") && is_package(&path))
            {
                continue;
            }
            walk(&path, &sub, depth + 1, out)?;
        } else if !ships(&sub) {
            continue;
        } else if kind.is_file() {
            if out.len() >= FILES_MAX {
                return Err(Error::Failed(format!("{}: more than {FILES_MAX} files", dir.display())));
            }
            out.push(Shipped { rel: sub, path });
        } else {
            return Err(Error::Failed(format!("{sub}: a link or a special file (a mod ships plain files)")));
        }
    }
    Ok(())
}

/// A mod's required dependencies that share source, found where a test and `mod check` find the mods beside it: the campaign
/// it is a submod of (its folder, its `mods/`), its own `mods/` (a campaign's submods), and the folders beside its own.
/// Each found: its id, folder and shares.
pub fn shared_dependencies(root: &Path, m: &api::manifest::ModManifest) -> Vec<(String, PathBuf, Vec<String>)> {
    let wanted: Vec<&str> = m.dependencies.iter().filter(|d| d.kind.needs()).map(|d| d.id.as_str()).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut list = |d: &Path| {
        if let Ok(rd) = std::fs::read_dir(d) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            v.sort();
            dirs.extend(v);
        }
    };
    list(&root.join("mods"));
    if let Some(parent) = root.parent() {
        list(parent);
        // (a submod's campaign: two up from mods/<name>)
        if let Some(campaign) = parent.parent() {
            dirs.push(campaign.to_path_buf());
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        let Ok(Some(file)) = api::manifest::file::read(&d, usize::MAX) else { continue };
        let Ok(text) = file.json() else { continue };
        let Ok(lib) = api::manifest::parse(&text, api::manifest::Reader::Player) else { continue };
        if wanted.contains(&lib.id.as_str()) && !lib.shares.is_empty() && !out.iter().any(|(id, _, _)| *id == lib.id) {
            out.push((lib.id.clone(), d, lib.shares.clone()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_campaign_s_inline_library_comes_before_an_installed_copy_beside_it() {
        let s = crate::testing::Scratch::new("shared-inline-first");
        let lib = |dir: &str| {
            s.write(
                &format!("{dir}/mod.toml"),
                "id = \"mooki/story.data\"\nname = \"Data\"\nversion = \"0.1.0\"\napi = \"0.1\"\nruntime = \"js\"\n\
                 shares = [\"src/\"]\n",
            );
        };
        // (an installed copy of the campaign's library, beside the campaign: its folder name sorts first)
        lib("a-copy");
        lib("story/mods/data");
        let campaign = "id = \"mooki/story\"\nname = \"Story\"\nversion = \"0.1.0\"\napi = \"0.1\"\nruntime = \"js\"\n\
                        entry = \"main.ts\"\nsaves = \"separate\"\ndependencies = [\"mooki/story.data\"]\n\n[campaign]\ntitle = \"Story\"\n";
        s.write("story/mod.toml", campaign);
        let read = |dir: &Path| {
            let f = api::manifest::file::read(dir, usize::MAX).unwrap().unwrap();
            api::manifest::parse(&f.json().unwrap(), api::manifest::Reader::Player).unwrap()
        };
        let story = s.path().join("story");
        let found = shared_dependencies(&story, &read(&story));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, story.join("mods/data"), "the campaign's own, inline");
        // (and from another of its submods)
        s.write(
            "story/mods/look/mod.toml",
            "id = \"mooki/story.look\"\nname = \"Look\"\nversion = \"0.1.0\"\napi = \"0.1\"\nruntime = \"js\"\n\
             entry = \"main.ts\"\ndependencies = [\"mooki/story.data\"]\n",
        );
        let look = story.join("mods/look");
        assert_eq!(shared_dependencies(&look, &read(&look))[0].1, story.join("mods/data"));
    }

    #[test]
    fn what_ships() {
        for yes in ["mod.toml", "src/main.ts", "mod.d.ts", "vendor/a@1.0.0/index.js", "assets/x.png", "README.md"] {
            assert!(ships(yes), "{yes}");
        }
        for no in [
            "test/a.test.ts",
            "src/a.test.ts",
            "src/env.d.ts",
            ".git/config",
            "src/.hidden",
            "node_modules/a/index.js",
            "package.json",
            "tsconfig.json",
            "tsconfig.build.json",
            "x.tsbuildinfo",
            "old.LSMOD",
            "link.skeleton.gltf",
            "effects/tone.glsl.spv",
            "types/longshot.d.ts",
            "AGENTS.md",
        ] {
            assert!(!ships(no), "{no}");
        }
        assert!(ships("data/tsconfig.x.json"), "tsconfig.*.json only at the root");
    }

    #[test]
    fn a_submod_is_not_the_mods() {
        let root = std::env::temp_dir().join(format!("modtool-submod-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, text) in [
            ("mod.toml", "id = \"a/campaign\""),
            ("mods/screen/mod.toml", "id = \"a/campaign.screen\""),
            ("mods/screen/src/main.ts", ""),
            ("mods/notes.md", ""),
        ] {
            let f = root.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        let rels: Vec<String> = shipped(&root).unwrap().into_iter().map(|s| s.rel).collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(rels, ["mod.toml", "mods/notes.md"]);
    }

    #[test]
    fn an_npm_package_of_the_author_s_is_not_the_mods() {
        let root = std::env::temp_dir().join(format!("modtool-package-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, text) in [
            ("mod.toml", "id = \"a/mod\""),
            ("src/main.ts", ""),
            ("packages/lib/package.json", "{\"name\": \"@a/lib\", \"version\": \"1.0.0\"}"),
            ("packages/lib/src/x.ts", ""),
            ("packages/notes.md", ""),
            ("data/inner/package.json", "{\"type\": \"module\"}"),
            ("vendor/@a/lib@1.0.0/package.json", "{\"name\": \"@a/lib\"}"),
            ("vendor/@a/lib@1.0.0/dist/x.js", ""),
        ] {
            let f = root.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        let rels: Vec<String> = shipped(&root).unwrap().into_iter().map(|s| s.rel).collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(
            rels,
            [
                "data/inner/package.json",
                "mod.toml",
                "packages/notes.md",
                "src/main.ts",
                "vendor/@a/lib@1.0.0/dist/x.js",
                "vendor/@a/lib@1.0.0/package.json"
            ],
            "a named package's folder is left out, a package.json without a name and vendor/ are not"
        );
    }

    #[test]
    fn a_campaign_ships_its_inline_submods_as_they_would_ship() {
        let root = std::env::temp_dir().join(format!("modtool-campaign-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (rel, text) in [
            ("mod.toml", "id = \"a/campaign\"\n[campaign]\ntitle = \"A\"\n"),
            ("data/x.json", "{}"),
            ("mods/screen/mod.toml", "id = \"a/campaign.screen\""),
            ("mods/screen/src/main.ts", ""),
            ("mods/screen/test/screen.test.ts", ""),
            ("mods/screen/tsconfig.json", "{}"),
            ("mods/_off/mod.toml", "id = \"a/off\""),
            ("mods/notes.md", ""),
        ] {
            let f = root.join(rel);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        let rels: Vec<String> = shipped(&root).unwrap().into_iter().map(|s| s.rel).collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(
            rels,
            ["data/x.json", "mod.toml", "mods/notes.md", "mods/screen/mod.toml", "mods/screen/src/main.ts"]
        );
    }
}
