//! What the game, its loader and a package's reader would say of a mod, and what a repository's review would, read
//! without running anything of it (spec 13, 15.4): `mod check`'s rules beside the compile, and what `mod pack` checks
//! first. The port of the old mod tools' `lib/lint.js`:
//!
//! - the manifest, by the game's own reader (`api::manifest`: the multiplayer rule among its refusals, a mod with
//!   `state.write` or `items.grant` left `"local"`), and a release's own rules (a licence; the owner `local` is for
//!   mods never published);
//! - the permissions the source uses (its imports of `longshot/*` and the members it calls: [`crate::scan`]) against
//!   the ones `mod.toml` declares: one used and not declared is an error (the call throws `PermissionError` in the
//!   game), one declared and never seen used a warning (the player is asked for it for nothing);
//! - API modules this version has, `mod:<id>` imports against `"dependencies"`, and the origins written in the source
//!   against `"net"`;
//! - the mod's own data: a JSON import (its `with { type: "json" }`, the file there, JSON, shipped) and each
//!   `longshot/files` call with a literal path (the path's rules, the file or folder there, shipped, UTF-8 or JSON);
//! - files of the game's own formats outside `romfs/`, which a package never carries (spec 12.5), and in `romfs/`,
//!   which a review holds for a person's approval;
//! - `mod data`'s output anywhere in the folder ([`crate::gamedata`]);
//! - budget hints (spec 7.5): scripts past the 2 MB a package's script may be, every-frame callbacks, an
//!   `actors.list()` with no filter, a loop that cannot end.
//!
//! An `.anim.bfres` outside `romfs/` that `mod anim` makes again byte for byte from the glTF beside it is the author's
//! own ([`crate::anim::authored`]), not a game file.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::OnceLock;

use api::bindings as b;
use api::bindings::Permission;
use api::manifest::{DepKind, ManifestPermission, ModManifest, permission};

use crate::files::Shipped;
use crate::moddir::{self, ModDir};
use crate::report::{Report, Severity};
use crate::scan::{Imported, Scan};

/// A package's scripts at most (spec 13).
pub(crate) const SCRIPT_BYTES: u64 = 2 << 20;

/// Permissions the source cannot be seen to use: asked for at run time, or the engine's (never "declared and unused").
const UNSEEN: &[&str] = &[
    "romfs.read",
    "save.flags",
    "content.read",
    "content.patch",
    "gfx.world",
    "gfx.textures",
    "gfx.shader",
    "audio",
    "memory.read",
    "memory.write",
    "hooks.unsafe",
    "exefs",
    "net.lan",
    // (system/discord's exports check it: a call into another mod)
    "discord.status",
];

/// The members of the modules written in JavaScript, which say their permissions in their own declarations rather
/// than in the schema's namespaces.
const JS_MEMBERS: &[(&str, &[(&str, &str)])] = &[
    // (useGame reads its selector again at each update of longshot/game, which needs state.read)
    (
        "longshot/ui",
        &[
            ("hideGameHud", "camera.write"),
            ("notify", "ui.hud"),
            ("project", "state.read"),
            ("showActionPrompt", "ui.hud"),
            ("useGame", "state.read"),
        ],
    ),
    ("longshot/net", &[("connect", "net"), ("fetch", "net")]),
];

/// A `mount()` of a root needs its surface's permission (`api::services::ui`'s).
const UI_SURFACES: &[(&str, &str)] = &[
    ("Hud", "ui.hud"),
    ("World", "gfx.world"),
    ("Window", "ui.window"),
    ("SettingsPage", "ui.settings"),
    ("DebugPage", "ui.settings"),
];

/// The game's own formats by their first bytes: a package never carries one outside `romfs/`.
const MAGICS: &[(&[u8], &str)] = &[
    (b"SARC", "a SARC archive"),
    (b"Yaz0", "a Yaz0-compressed file"),
    (b"BNTX", "a BNTX texture"),
    (b"FRES", "a BFRES model"),
    (b"BY\0", "a BYML file"),
    (b"YB\0", "a BYML file"),
    (b"MsgStdBn", "an MSBT text file"),
    (b"AAMP", "an AAMP file"),
    (b"NSO0", "an NSO executable"),
    (b"NRO0", "an NRO executable"),
    (b"\x28\xb5\x2f\xfd", "a Zstandard frame"),
    (b"Gfx2", "a GTX texture"),
    (b"FFNT", "a BFFNT font"),
    (b"FLYT", "a BFLYT layout"),
    (b"FLAN", "a BFLAN animation"),
    (b"BWAV", "a BWAV sound"),
    (b"BARS", "a BARS sound archive"),
    (b"EFTB", "an effect archive"),
    (b"PTCL", "an effect archive"),
];

/// The game's own formats by their extension.
const GAME_EXTS: &[&str] = &[
    "zs",
    "sarc",
    "szs",
    "pack",
    "bfres",
    "bntx",
    "byml",
    "bgyml",
    "msbt",
    "aamp",
    "bars",
    "bwav",
    "bfstm",
    "bflyt",
    "bflan",
    "bffnt",
    "bfsha",
    "nso",
    "nro",
    "npdm",
    "bin",
    "rsizetable",
];

/// What the API's members need, from the schema's bindings: each function's, event's and filter's path to its
/// permission (`None`: none), each module's path prefix, and each handle method's permission.
struct Members {
    paths: HashMap<&'static str, Option<&'static str>>,
    prefixes: HashMap<&'static str, &'static str>,
    handle_methods: Vec<(&'static str, &'static str)>,
}

/// A member's permission's name, `None` for none (the schema's `"none"`).
fn needs(p: Option<b::Permission>) -> Option<&'static str> {
    p.map(b::Permission::name).filter(|n| *n != "none")
}

fn members() -> &'static Members {
    static M: OnceLock<Members> = OnceLock::new();
    M.get_or_init(|| {
        let mut paths = HashMap::new();
        let mut handle_methods = Vec::new();
        for f in &b::FUNCTIONS {
            if f.namespace.is_some() {
                paths.insert(f.path, needs(f.permission));
            }
            if let (Some(_), Some(p)) = (f.method, needs(f.permission)) {
                handle_methods.push((f.name, p));
            }
        }
        for e in &b::EVENTS {
            if e.namespace.is_some() {
                paths.insert(e.path, needs(e.permission));
            }
        }
        for f in &b::FILTERS {
            paths.insert(f.path, needs(Some(f.permission)));
        }
        let prefixes = b::MODULES
            .iter()
            .filter_map(|m| Some((m.name, if m.name == "longshot" { "" } else { m.namespace?.name() })))
            .collect();
        Members { paths, prefixes, handle_methods }
    })
}

/// The member at `path` the schema knows, its longest known prefix (`game.update.on` is `game.update`'s), and its
/// permission.
fn member(path: &str) -> Option<(String, Option<&'static str>)> {
    let m = members();
    let parts: Vec<&str> = path.split('.').collect();
    (1..=parts.len()).rev().find_map(|k| {
        let p = parts[..k].join(".");
        m.paths.get(p.as_str()).map(|perm| (p, *perm))
    })
}

/// Whether the API has that module (and it is not kept for a later version).
#[must_use]
pub(crate) fn api_module(name: &str) -> bool {
    b::MODULES.iter().any(|m| m.name == name && !m.reserved)
}

/// The modules lint reads: the mod's shipped scripts, but what it vendored and, in a campaign, its inline submods'
/// (`inline`: their folders), each checked as its own mod, with its own manifest.
fn sources<'a>(shipped: &'a [Shipped], inline: &'a [String]) -> impl Iterator<Item = &'a Shipped> {
    shipped.iter().filter(|f| {
        is_module(&f.rel) && !f.rel.starts_with("vendor/") && !inline.iter().any(|d| f.rel.starts_with(d.as_str()))
    })
}

/// Whether a file is a module the game loads: `.js`, `.mjs`, `.ts`, `.tsx` or `.mts` (no declarations).
#[must_use]
pub(crate) fn is_module(rel: &str) -> bool {
    script::modules::is_ts(rel) || rel.ends_with(".js") || rel.ends_with(".mjs")
}

/// What a read of the mod's own file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Text,
    Bytes,
    Json,
    Folder,
}

/// Why a read of `rel` (as written in the source, relative to the mod's folder) fails in the game or in its package,
/// or `None`.
fn data_problem(dir: &Path, rel: &str, kind: Read, shipped: &BTreeSet<&str>) -> Option<String> {
    if rel == ".." || rel.starts_with("../") {
        return Some("outside the mod's folder".into());
    }
    let rel = match api::services::files::path_ok(rel, kind == Read::Folder) {
        Ok(r) => r,
        Err(e) => return Some(e.message),
    };
    let path = dir.join(&rel);
    let meta = std::fs::symlink_metadata(&path).ok();
    if kind == Read::Folder {
        return (!rel.is_empty() && !meta.is_some_and(|m| m.is_dir()))
            .then(|| format!("{rel}: no such folder in the mod's folder"));
    }
    match meta {
        None => return Some(format!("{rel}: no such file in the mod's folder")),
        Some(m) if m.is_dir() => return Some(format!("{rel} is a folder, not a file")),
        Some(m) if !m.is_file() => return Some(format!("{rel}: a link or a special file")),
        Some(m) if m.len() > api::services::files::FILES_MAX as u64 => {
            return Some(format!(
                "{rel} is {} bytes, more than the {} a read of a mod's file takes",
                m.len(),
                api::services::files::FILES_MAX
            ));
        }
        Some(_) => {}
    }
    if !shipped.contains(rel.as_str()) {
        return Some(format!(
            "{rel}: a package leaves it out (tests, types, node_modules, the npm and TypeScript files), so the read \
             fails there: move it to a folder of its own, data/"
        ));
    }
    if kind == Read::Bytes {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let Ok(text) = std::str::from_utf8(&bytes) else { return Some(format!("{rel} is not UTF-8 text")) };
    if kind == Read::Json
        && let Err(e) = serde_json::from_str::<serde_json::Value>(text)
    {
        return Some(format!("{rel}: not JSON ({e})"));
    }
    None
}

/// The game format a file is, by its first bytes or its extension, or `None`.
fn game_format(rel: &str, path: &Path) -> Option<String> {
    use std::io::Read as _;
    let mut head = [0u8; 8];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let head = &head[..n];
    if let Some((_, what)) = MAGICS.iter().find(|(magic, _)| head.starts_with(magic)) {
        return Some((*what).to_owned());
    }
    let ext = rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    GAME_EXTS.contains(&ext.as_str()).then(|| format!("a file of the game's kind (.{ext})"))
}

/// A permission's uses: where each is (`src/main.ts:3 player.set`).
type Uses = BTreeMap<String, Vec<String>>;

/// The mod's findings, added to `report`. `shipped` is what its package holds.
pub(crate) fn lint(m: &ModDir, shipped: &[Shipped], report: &mut Report) {
    let manifest = match &m.manifest {
        Ok(man) => man,
        Err(e) => {
            report.error("manifest", Some(m.file_name()), moddir::refusal(e));
            package(m, shipped, report);
            return;
        }
    };
    if manifest.license.as_deref().is_none_or(|l| l.trim().is_empty()) {
        report.warning(
            "manifest.license",
            Some(m.file_name()),
            "no \"license\": a repository takes no release without one (an OSI-listed licence; a mod built into the \
             game, a GPL-compatible one)",
        );
    }
    if manifest.id.starts_with("local/") {
        report.add(
            Severity::Hint,
            "manifest.local",
            Some(m.file_name()),
            "the owner \"local\" is for mods never published: a release goes out under your own name",
        );
    }
    sources_lint(m, manifest, shipped, report);
    package(m, shipped, report);
}

/// The permissions a module's calls of the API need (into `used`, each place `rel:line path`), the handle methods it
/// calls, and its frame uses. `ctx`: the report and the check of a read of the mod's own files, for the mod's own
/// modules (none for another mod's shared source, whose places are its own to check).
#[allow(clippy::type_complexity)]
fn note_uses(
    scan: &Scan,
    rel: &str,
    declared: &BTreeSet<&str>,
    used: &mut Uses,
    handle_used: &mut BTreeSet<&'static str>,
    frame_uses: &mut usize,
    mut ctx: Option<(&mut Report, &dyn Fn(&str, Read) -> Option<String>)>,
) {
    if scan.bindings.iter().any(|b| b.specifier.starts_with("longshot")) {
        for (name, perm) in &members().handle_methods {
            if scan.calls_method(name) {
                handle_used.insert(*perm);
            }
        }
    }
    for u in scan.uses() {
        let bind = &scan.bindings[u.binding];
        let line = scan.pos(u.at);
        let uses_perm = |path: &str, perm: &str, used: &mut Uses| {
            used.entry(perm.to_owned()).or_default().push(format!("{rel}:{} {path}", line.line));
        };
        if let Some(prefix) = members().prefixes.get(bind.specifier.as_str()) {
            let mut parts: Vec<&str> = Vec::new();
            if !prefix.is_empty() {
                parts.push(prefix);
            }
            if let Imported::Name(n) = &bind.imported {
                parts.push(n);
            }
            parts.extend(u.members.iter().map(String::as_str));
            let Some((path, perm)) = member(&parts.join(".")) else { continue };
            if let Some(perm) = perm {
                uses_perm(&path, perm, used);
            }
            if path == "game.frame" {
                *frame_uses += 1;
            }
            if path == "actors.list"
                && u.called_empty
                && let Some((report, _)) = ctx.as_mut()
            {
                report.at(
                    Severity::Hint,
                    "budget.list",
                    rel,
                    line,
                    "actors.list() with no filter makes an object of every actor: a query ({ typePrefix: \
                     \"Enemy_\", near: { position, within: 25 }, limit: 32 }) is applied before anything reaches \
                     the script (spec 7.5)",
                );
            }
            if let (Some(func), Some(lit)) = (path.strip_prefix("files."), &u.first_literal) {
                let kind = match func {
                    "exists" | "size" => None,
                    "list" => Some(Read::Folder),
                    f if f.starts_with("json") => Some(Read::Json),
                    f if f.starts_with("text") => Some(Read::Text),
                    _ => Some(Read::Bytes),
                };
                if let Some((report, files_ok)) = ctx.as_mut()
                    && let Some(p) = kind.and_then(|k| files_ok(lit, k))
                {
                    report.at(Severity::Error, "files.path", rel, line, format!("files.{func}({lit:?}): {p}"));
                }
            }
        } else if let Some((_, js)) = JS_MEMBERS.iter().find(|(name, _)| *name == bind.specifier) {
            let name = match &bind.imported {
                Imported::Name(n) => Some(n.as_str()),
                Imported::Default | Imported::Namespace => u.members.first().map(String::as_str),
            };
            let Some(name) = name else { continue };
            let short = bind.specifier.trim_start_matches("longshot/");
            if let Some((_, perm)) = js.iter().find(|(n, _)| *n == name) {
                uses_perm(&format!("{short}.{name}"), perm, used);
            }
            if bind.specifier == "longshot/ui" {
                if let Some((_, perm)) = UI_SURFACES.iter().find(|(n, _)| *n == name) {
                    // (a Window is also a debug page's root, mounted on "debug" with ui.settings: the source's
                    //  mount options are not read here, so a mod that asks ui.settings alone has its Window so)
                    let perm: &str = if name == "Window" && !declared.contains(perm) && declared.contains("ui.settings")
                    {
                        "ui.settings"
                    } else {
                        perm
                    };
                    uses_perm(&format!("ui.mount({name})"), perm, used);
                }
                if name == "useFrame" {
                    *frame_uses += 1;
                }
            }
        }
    }
}

/// The mod's own modules its entry and content module import, followed through their relative imports (a library's
/// shared files among them run as its own too). Empty for a mod that shares nothing.
fn reached_from_own(m: &ModDir, manifest: &ModManifest, shipped: &[Shipped], inline: &[String]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    if manifest.shares.is_empty() {
        return seen;
    }
    let names: BTreeSet<&str> = sources(shipped, inline).map(|f| f.rel.as_str()).collect();
    let mut todo: Vec<String> = [&manifest.entry, &manifest.content].into_iter().flatten().cloned().collect();
    while let Some(rel) = todo.pop() {
        if !seen.insert(rel.clone()) {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(m.dir.join(&rel)) else { continue };
        let Ok(scan) = Scan::read(&src, &rel) else { continue };
        for imp in &scan.imports {
            let spec = imp.specifier.as_str();
            if (spec.starts_with("./") || spec.starts_with("../"))
                && let Ok(path) = script::modules::resolve_relative(&format!("/{rel}"), spec)
            {
                todo.push(script::modules::find_module(path.trim_start_matches('/'), |f| names.contains(f)));
            }
        }
    }
    seen
}

/// Another mod's shared source the mod imports (`mod:<id>/<path>`), and what that imports in turn: its API uses are the
/// mod's, as it runs it. The libraries are found beside the mod (`files::shared_dependencies`); one not found is not
/// followed.
fn follow_shared(
    m: &ModDir,
    manifest: &ModManifest,
    mut todo: Vec<(String, String)>,
    declared: &BTreeSet<&str>,
    used: &mut Uses,
    handle_used: &mut BTreeSet<&'static str>,
    frame_uses: &mut usize,
) {
    if todo.is_empty() {
        return;
    }
    let libs = crate::files::shared_dependencies(&m.dir, manifest);
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    while let Some((id, path)) = todo.pop() {
        let Some((_, dir, shares)) = libs.iter().find(|(l, _, _)| *l == id) else { continue };
        let found = script::modules::find_module(&path, |f| dir.join(f).is_file());
        if !api::manifest::shared(shares, &found) || !seen.insert((id.clone(), found.clone())) {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(dir.join(&found)) else { continue };
        let Ok(scan) = Scan::read(&src, &found) else { continue };
        note_uses(&scan, &format!("mod:{id}/{found}"), declared, used, handle_used, frame_uses, None);
        for imp in &scan.imports {
            let spec = imp.specifier.as_str();
            if let Some((other, p)) = script::modules::shared_spec(spec) {
                todo.push((other.to_owned(), p.to_owned()));
            } else if (spec.starts_with("./") || spec.starts_with("../"))
                && let Ok(p) = script::modules::resolve_relative(&format!("/{found}"), spec)
            {
                todo.push((id.clone(), p.trim_start_matches('/').to_owned()));
            }
        }
    }
}

/// The source's findings: imports, permissions, data reads, budgets.
fn sources_lint(m: &ModDir, manifest: &ModManifest, shipped: &[Shipped], report: &mut Report) {
    let names: BTreeSet<String> = manifest.all_permissions().map(|(p, _)| p.to_string()).collect();
    let declared: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let has_net =
        manifest.all_permissions().any(|(p, _)| p.is_origin() || *p == Permission::NetAny || *p == Permission::NetLan)
            || !manifest.net.is_empty();
    let mut origins: BTreeSet<String> =
        manifest.net.iter().filter_map(|o| permission::origin_of(o)).map(|o| o.0).collect();
    for (p, _) in manifest.all_permissions() {
        match p {
            ManifestPermission::Net(o) => {
                origins.insert(o.clone());
            }
            p if *p == Permission::NetAny => {
                origins.insert("*".into());
            }
            ManifestPermission::Plain(_) => {}
        }
    }
    let deps: HashMap<&str, DepKind> = manifest.dependencies.iter().map(|d| (d.id.as_str(), d.kind)).collect();
    let shipped_names: BTreeSet<&str> = shipped.iter().map(|f| f.rel.as_str()).collect();
    let mut used = Uses::new();
    let mut handle_used = BTreeSet::new();
    let mut frame_uses = 0usize;
    let mut read_any = false;
    let inline = crate::files::inline_submod_folders(&m.dir);
    // (a library's shared files run as its importers' code, with their permissions: unless its own entry or content
    // module imports one, what they use is its importers' to declare)
    let reached = reached_from_own(m, manifest, shipped, &inline);
    let lib_only = |rel: &str| api::manifest::shared(&manifest.shares, rel) && !reached.contains(rel);
    let mut shared_used = Uses::new();
    let mut shared_handles = BTreeSet::new();
    // (another mod's shared source the mod imports: its uses are the mod's)
    let mut follow: Vec<(String, String)> = Vec::new();
    for f in sources(shipped, &inline) {
        let Ok(src) = std::fs::read_to_string(&f.path) else { continue };
        // (a module that does not parse is the compile's to say)
        let Ok(scan) = Scan::read(&src, &f.rel) else { continue };
        read_any = true;
        let rel = f.rel.as_str();
        for imp in &scan.imports {
            let at = scan.pos(imp.at);
            let spec = imp.specifier.as_str();
            if imp.type_only {
                continue;
            }
            if (imp.json || spec.ends_with(".json")) && (spec.starts_with("./") || spec.starts_with("../")) {
                if !imp.json {
                    report.at(
                        Severity::Error,
                        "import.json",
                        rel,
                        at,
                        format!(
                            "imports \"{spec}\" without with {{ type: \"json\" }}, which the game refuses: import t \
                             from \"{spec}\" with {{ type: \"json\" }}"
                        ),
                    );
                } else {
                    let target = script::modules::resolve_relative(&format!("/{rel}"), spec)
                        .map(|p| p.trim_start_matches('/').to_owned());
                    let problem = match target {
                        Ok(t) => data_problem(&m.dir, &t, Read::Json, &shipped_names),
                        Err(why) => Some(why),
                    };
                    if let Some(p) = problem {
                        report.at(Severity::Error, "import.json", rel, at, format!("imports \"{spec}\": {p}"));
                    }
                }
            }
            if !imp.json
                && (spec.starts_with("./") || spec.starts_with("../"))
                && let Ok(path) = script::modules::resolve_relative(&format!("/{rel}"), spec)
            {
                let found = script::modules::find_module(path.trim_start_matches('/'), |f| shipped_names.contains(f));
                if api::manifest::shared(&manifest.shares, rel) && !api::manifest::shared(&manifest.shares, &found) {
                    report.at(
                        Severity::Error,
                        "import.shared",
                        rel,
                        at,
                        format!(
                            "a shared file imports \"{spec}\" ({found}), which \"shares\" does not list: the game \
                             refuses it where an importer runs it"
                        ),
                    );
                }
                if let Some(ts) = script::modules::ts_form(spec, &found) {
                    report.at(
                        Severity::Warning,
                        "import.extension",
                        rel,
                        at,
                        format!("imports \"{spec}\", which loads {found}: name the file as it is, \"{ts}\""),
                    );
                }
            }
            if (spec == "longshot" || spec.starts_with("longshot/")) && !api_module(spec) {
                report.at(
                    Severity::Error,
                    "import.api",
                    rel,
                    at,
                    format!("imports \"{spec}\", which API {} does not have", b::API_VERSION),
                );
            }
            // (`mod:<id>` its exports, `mod:<id>/<path>` its shared source: either way a dependency)
            let shared = script::modules::shared_spec(spec);
            if let Some(id) = shared.map(|(id, _)| id).or_else(|| spec.strip_prefix("mod:")) {
                match deps.get(id) {
                    None => report.at(
                        Severity::Error,
                        "import.dependency",
                        rel,
                        at,
                        format!(
                            "imports \"{spec}\", which \"dependencies\" does not name: the game does not link it (add \
                             \"{id}\" to \"dependencies\")"
                        ),
                    ),
                    Some(DepKind::Incompatible) => report.at(
                        Severity::Error,
                        "import.dependency",
                        rel,
                        at,
                        format!("imports \"{spec}\", which \"dependencies\" names as incompatible (!)"),
                    ),
                    Some(k) if !k.needs() && shared.is_some() => report.at(
                        Severity::Error,
                        "import.optional",
                        rel,
                        at,
                        format!(
                            "imports \"{spec}\", shared source of an optional dependency: the game imports another \
                             mod's source only from a required one"
                        ),
                    ),
                    Some(k) if !k.needs() => report.at(
                        Severity::Warning,
                        "import.optional",
                        rel,
                        at,
                        format!(
                            "a static import of \"{spec}\", an optional dependency: the mod does not start without \
                             it. load(\"{id}\") of longshot/mods takes an optional one"
                        ),
                    ),
                    Some(_) => {}
                }
            }
        }
        let own_only = !lib_only(rel);
        let files_ok = |lit: &str, k: Read| -> Option<String> {
            // (an anchored mod reads its files from its campaign's folder, which the checker does not have)
            if manifest.anchor.is_none() { data_problem(&m.dir, lit, k, &shipped_names) } else { None }
        };
        let (into, handles) =
            if own_only { (&mut used, &mut handle_used) } else { (&mut shared_used, &mut shared_handles) };
        note_uses(&scan, rel, &declared, into, handles, &mut frame_uses, Some((&mut *report, &files_ok)));
        if own_only {
            for imp in &scan.imports {
                if let Some((id, path)) = script::modules::shared_spec(&imp.specifier) {
                    follow.push((id.to_owned(), path.to_owned()));
                }
            }
        }
        for at in scan.endless_loops() {
            report.at(
                Severity::Hint,
                "budget.loop",
                rel,
                scan.pos(at),
                "a loop with no end condition: a callback has 5 ms of CPU time, then it is interrupted and counted as \
                 a fault (3 in a minute stop the mod)",
            );
        }
        for (url, at) in scan.urls() {
            match permission::origin_of(&url) {
                None if url.starts_with("ws:") || url.starts_with("http:") => report.at(
                    Severity::Warning,
                    "net.insecure",
                    rel,
                    scan.pos(at),
                    format!("\"{url}\": the game reaches only https:// and wss:// (spec 9.4)"),
                ),
                Some((origin, _)) if has_net && !origins.contains("*") && !origins.contains(&origin) => report.at(
                    Severity::Warning,
                    "net.origin",
                    rel,
                    scan.pos(at),
                    format!("\"{url}\": its origin {origin} is not in \"net\""),
                ),
                _ => {}
            }
        }
    }
    follow_shared(m, manifest, follow, &declared, &mut used, &mut handle_used, &mut frame_uses);
    for (perm, wheres) in &shared_used {
        if used.contains_key(perm) || declared.contains(perm.as_str()) {
            continue;
        }
        let mut places = wheres.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        if wheres.len() > 3 {
            places.push_str(&format!(", and {} more", wheres.len() - 3));
        }
        report.add(
            Severity::Hint,
            "permission.shared",
            None,
            format!("its shared source uses {perm} ({places}): a mod that imports it declares it, as it runs it"),
        );
    }
    if frame_uses > 0 {
        report.add(
            Severity::Hint,
            "budget.frame",
            None,
            format!(
                "the mod runs code on every frame ({frame_uses} frame or useFrame use{}): one mod's script has 2 ms a \
                 frame before it is warned (8 ms, a fault); update, a timer (every) or useGame do less",
                if frame_uses > 1 { "s" } else { "" }
            ),
        );
    }
    for (perm, wheres) in &used {
        // (a hooks tier is held by itself or a tier above it)
        let tiers = Permission::by_name(perm).map_or(&[][..], permission::held_by);
        let ok = if perm == "net" {
            has_net
        } else if tiers.is_empty() {
            declared.contains(perm.as_str())
        } else {
            tiers.iter().any(|p| declared.contains(p.name()))
        };
        if ok {
            continue;
        }
        let what = if perm == "net" {
            "the network (a net:<origin> permission and a \"net\" entry)".to_owned()
        } else {
            perm.clone()
        };
        let mut places = wheres.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        if wheres.len() > 3 {
            places.push_str(&format!(", and {} more", wheres.len() - 3));
        }
        report.error(
            "permission.undeclared",
            None,
            format!(
                "the code uses {what}, which mod.toml does not declare: {places} (the call throws PermissionError in \
                 the game). Add it to \"permissions\", or to \"optionalPermissions\" and request() it"
            ),
        );
    }
    if read_any {
        for (perm, optional) in manifest.all_permissions() {
            let perm = perm.to_string();
            let perm = perm.as_str();
            if optional
                || UNSEEN.contains(&perm)
                || perm.starts_with("net:")
                || perm.starts_with("memory.")
                || used.contains_key(perm)
                || handle_used.contains(perm)
            {
                continue;
            }
            report.warning(
                "permission.unused",
                Some(m.file_name()),
                format!(
                    "declares {perm}, which the code does not seem to use: the player is asked for it before the mod \
                     starts (the check follows imports of longshot/* and the members called on them)"
                ),
            );
        }
    }
}

/// What a package of the mod would hold: the game's own files, the scripts' size, and `mod data`'s output anywhere.
fn package(m: &ModDir, shipped: &[Shipped], report: &mut Report) {
    let mut script_bytes = 0u64;
    for f in shipped {
        if is_module(&f.rel) {
            script_bytes = script_bytes.saturating_add(std::fs::metadata(&f.path).map_or(0, |md| md.len()));
        }
        let Some(kind) = game_format(&f.rel, &f.path) else { continue };
        // (an animation of the author's: mod anim's of the glTF beside it, made again byte for byte)
        if crate::anim::authored(&f.path).is_some() {
            continue;
        }
        if f.rel.starts_with("romfs/") {
            report.warning(
                "package.romfs",
                Some(&f.rel),
                format!(
                    "{kind} in romfs/: a repository's review holds a release with replacement game files for a \
                     person's approval; a file copied or edited from the game must never be shared (spec 12.5, 15.4)"
                ),
            );
        } else {
            report.error(
                "package.game_file",
                Some(&f.rel),
                format!(
                    "{kind}, outside romfs/: a package carries scripts, typed patches, text and authored assets, never \
                     the game's own files or anything made from them (spec 12.5){}",
                    if f.rel.to_ascii_lowercase().ends_with(".anim.bfres") {
                        "; an animation of your own is kept with the glTF mod anim made it of, beside it under the same \
                         name, so mod check can make it again and see it is yours"
                    } else {
                        ""
                    }
                ),
            );
        }
    }
    for rel in crate::gamedata::files(&m.dir) {
        report.error("game_data", Some(&rel), crate::gamedata::PROBLEM);
    }
    let mb = |n: u64| format!("{:.1}", n as f64 / f64::from(1u32 << 20));
    if script_bytes > SCRIPT_BYTES {
        report.error(
            "budget.size",
            None,
            format!("the package's scripts are {} MB: a mod's script is at most 2 MB (spec 13)", mb(script_bytes)),
        );
    } else if script_bytes > SCRIPT_BYTES / 2 {
        report.add(
            Severity::Hint,
            "budget.size",
            None,
            format!("the package's scripts are {} MB, past half the 2 MB a mod may have", mb(script_bytes)),
        );
    }
}

/// A made-up mod for the tests: `mooki/test-mod` 1.0.0, its entry `main.js`, with `manifest`'s fields over those and
/// the files given.
#[cfg(test)]
pub(crate) fn test_mod(name: &str, manifest: serde_json::Value, files: &[(&str, &str)]) -> crate::testing::Scratch {
    let s = crate::testing::Scratch::new(name);
    let mut m = serde_json::json!({
        "id": "mooki/test-mod", "name": "Test Mod", "version": "1.0.0", "license": "MIT", "api": "0.1",
        "runtime": "js", "entry": "main.js", "game": {"builds": ["*"]}, "permissions": [],
    });
    if let (Some(base), serde_json::Value::Object(more)) = (m.as_object_mut(), manifest) {
        base.extend(more);
        base.retain(|_, v| !v.is_null());
    }
    s.write("mod.toml", toml::to_string(&m).expect("TOML"));
    if !files.iter().any(|(n, _)| *n == "main.js") {
        s.write("main.js", "");
    }
    for (n, text) in files {
        s.write(n, text);
    }
    s
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::report::Finding;

    /// The mod's findings, each as `<severity> <file>:<line>: <text>`.
    fn lint_of(dir: &Path) -> Vec<String> {
        let m = ModDir::open(dir).expect("a mod");
        let shipped = crate::files::shipped(dir).expect("its files");
        let mut r = Report::default();
        lint(&m, &shipped, &mut r);
        r.findings.iter().map(said).collect()
    }

    fn said(f: &Finding) -> String {
        let sev = match f.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Hint => "hint",
        };
        let line = f.line.map(|l| format!(":{l}")).unwrap_or_default();
        format!("{sev} {}{line}: {}", f.file.as_deref().unwrap_or("-"), f.text)
    }

    fn has(all: &[String], pieces: &[&str]) -> bool {
        all.iter().any(|l| pieces.iter().all(|p| l.contains(p)))
    }

    #[test]
    fn shared_source_s_permissions_are_its_importers() {
        let s = crate::testing::Scratch::new("lint-shared");
        let toml_of = |j: serde_json::Value| toml::to_string(&j).expect("TOML");
        s.write(
            "lib/mod.toml",
            toml_of(json!({"id": "mooki/lib", "name": "Lib", "version": "1.0.0", "license": "MIT", "api": "0.1",
                "runtime": "js", "shares": ["src/give.ts", "src/n.ts"], "multiplayer": "all", "game": {"builds": ["*"]}})),
        );
        s.write(
            "lib/src/give.ts",
            "import items from \"longshot/items\";\nimport { n } from \"./n.ts\";\nexport const give = (i: string) => items.grant(i, { count: n });\n",
        );
        s.write(
            "lib/src/n.ts",
            "import { save } from \"longshot/storage\";\nexport const n = 1; save.set(\"n\", 1);\n",
        );
        let app = |dir: &str, perms: serde_json::Value| {
            s.write(
                &format!("{dir}/mod.toml"),
                toml_of(json!({"id": format!("mooki/{dir}"), "name": "App", "version": "1.0.0", "license": "MIT",
                    "api": "0.1", "runtime": "js", "entry": "main.ts", "permissions": perms, "multiplayer": "all",
                    "dependencies": ["mooki/lib >= 1.0.0"], "game": {"builds": ["*"]}})),
            );
            s.write(
                &format!("{dir}/main.ts"),
                "import { give } from \"mod:mooki/lib/src/give.ts\";\ngive(\"Item_Bomb\");\n",
            );
        };
        // (a shared file imports only shared files)
        s.write("lib/mod.toml", toml_of(json!({"id": "mooki/lib", "name": "Lib", "version": "1.0.0", "license": "MIT",
            "api": "0.1", "runtime": "js", "shares": ["src/give.ts"], "multiplayer": "all", "game": {"builds": ["*"]}})));
        let l = lint_of(&s.path().join("lib"));
        assert!(
            has(&l, &["error", "src/give.ts", "imports \"./n.ts\" (src/n.ts), which \"shares\" does not list"]),
            "{l:#?}"
        );
        s.write(
            "lib/mod.toml",
            toml_of(json!({"id": "mooki/lib", "name": "Lib", "version": "1.0.0", "license": "MIT",
            "api": "0.1", "runtime": "js", "shares": ["src/"], "multiplayer": "all", "game": {"builds": ["*"]}})),
        );
        // (the library: its shared code's permissions are a hint, its importers' to declare)
        let l = lint_of(&s.path().join("lib"));
        assert!(!l.iter().any(|x| x.starts_with("error")), "{l:#?}");
        assert!(has(&l, &["hint", "its shared source uses items.grant", "src/give.ts:3"]), "{l:#?}");
        // (an importer runs it: what it uses is the importer's, through its relative imports too)
        app("bare", json!([]));
        let l = lint_of(&s.path().join("bare"));
        assert!(has(&l, &["error", "uses items.grant", "mod:mooki/lib/src/give.ts:3"]), "{l:#?}");
        assert!(has(&l, &["error", "uses storage", "mod:mooki/lib/src/n.ts"]), "{l:#?}");
        app("full", json!(["items.grant", "storage"]));
        let l = lint_of(&s.path().join("full"));
        assert!(!l.iter().any(|x| x.starts_with("error") || x.contains("does not seem to use")), "{l:#?}");
    }

    #[test]
    fn a_permission_used_and_not_declared_is_an_error_one_declared_and_unused_a_warning() {
        let s = test_mod(
            "lint-perms",
            json!({"permissions": ["storage"], "multiplayer": "all"}),
            &[(
                "main.js",
                "import player from \"longshot/player\";\nimport { flags, update } from \"longshot/game\";\n\
                 update.on(() => { if (flags.get(\"X\")) player.set({ life: 4 }); });\n",
            )],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["error", "uses state.write", "main.js:3 player.set"]), "{l:#?}");
        assert!(has(&l, &["error", "uses state.read", "game.update"]), "{l:#?}");
        assert!(has(&l, &["warning mod.toml", "declares storage, which the code does not seem to use"]), "{l:#?}");
    }

    #[test]
    fn a_typescript_file_imported_by_an_older_form_is_a_warning_naming_its_ts_form() {
        let s = test_mod(
            "lint-ts-form",
            json!({"entry": "main.ts"}),
            &[
                (
                    "main.ts",
                    "import { a } from \"./a.js\";\nimport { b } from \"./b\";\nimport { c } from \"./c.ts\";\n",
                ),
                ("a.ts", "export const a = 1;\n"),
                ("b.tsx", "export const b = 1;\n"),
                ("c.ts", "export const c = 1;\n"),
            ],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["warning main.ts:1", "\"./a.js\"", "\"./a.ts\""]), "{l:#?}");
        assert!(has(&l, &["warning main.ts:2", "\"./b\"", "\"./b.tsx\""]), "{l:#?}");
        assert!(!has(&l, &["./c.ts"]), "{l:#?}");
    }

    #[test]
    fn the_multiplayer_rule_is_the_loaders_refusal() {
        for extra in
            [json!({"permissions": ["state.write"]}), json!({"permissions": ["items.grant"], "multiplayer": "local"})]
        {
            let s = test_mod("lint-mp", extra, &[]);
            let l = lint_of(s.path());
            assert!(has(&l, &["error mod.toml", "multiplayer"]), "{l:#?}");
        }
    }

    #[test]
    fn an_unknown_api_module_and_a_mod_import_without_its_dependency() {
        let s = test_mod(
            "lint-imports",
            json!({}),
            &[("main.js", "import x from \"longshot/nothing\";\nimport { count } from \"mod:mooki/item-names\";\n")],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["error main.js:1", "\"longshot/nothing\", which API"]), "{l:#?}");
        assert!(
            has(&l, &["error main.js:2", "\"mod:mooki/item-names\", which \"dependencies\" does not name"]),
            "{l:#?}"
        );
        let ok = test_mod(
            "lint-imports-ok",
            json!({"dependencies": ["mooki/item-names >= 1.0.0"]}),
            &[("main.js", "import { count } from \"mod:mooki/item-names\";\n")],
        );
        let l = lint_of(ok.path());
        assert!(!l.iter().any(|x| x.starts_with("error")), "{l:#?}");
    }

    #[test]
    fn ui_surfaces_and_the_network_need_their_permissions() {
        let s = test_mod(
            "lint-ui",
            json!({}),
            &[(
                "main.js",
                "import { Hud, Text, h, mount } from \"longshot/ui\";\nimport net from \"longshot/net\";\n\
                 mount(h(Hud, {}, h(Text, {}, \"hi\")));\nnet.connect(\"wss://tracker.example.org/ws\");\n",
            )],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["error", "uses ui.hud"]), "{l:#?}");
        assert!(has(&l, &["error", "uses the network"]), "{l:#?}");
        let ok = test_mod(
            "lint-ui-ok",
            json!({"permissions": ["ui.hud"], "net": ["wss://tracker.example.org"]}),
            &[(
                "main.js",
                "import { Hud, h, mount } from \"longshot/ui\";\nimport net from \"longshot/net\";\n\
                 mount(h(Hud, {}));\nnet.connect(\"wss://other.example.org/ws\");\n",
            )],
        );
        let l = lint_of(ok.path());
        assert!(!l.iter().any(|x| x.starts_with("error")), "{l:#?}");
        assert!(has(&l, &["warning main.js:4", "wss://other.example.org is not in \"net\""]), "{l:#?}");
    }

    #[test]
    fn budget_hints() {
        let s = test_mod(
            "lint-budget",
            json!({"permissions": ["actors.read"]}),
            &[(
                "main.js",
                "import { frame } from \"longshot/game\";\nimport { list } from \"longshot/actors\";\n\
                 frame.on(() => { const all = list(); for (;;) { break; } });\n",
            )],
        );
        let l = lint_of(s.path());
        assert!(!l.iter().any(|x| x.starts_with("error")), "{l:#?}");
        assert!(has(&l, &["hint", "every frame"]), "{l:#?}");
        assert!(has(&l, &["hint main.js:3", "actors.list() with no filter"]), "{l:#?}");
        assert!(has(&l, &["hint main.js:3", "a loop with no end condition"]), "{l:#?}");
        let big = format!("// x\n{}", "x".repeat(2 * 1024 * 1024 + 10));
        let s = test_mod("lint-big", json!({}), &[("main.js", &big)]);
        assert!(has(&lint_of(s.path()), &["error", "at most 2 MB"]));
    }

    #[test]
    fn the_games_own_files_are_refused_outside_romfs_and_held_for_approval_in_it() {
        let s = test_mod(
            "lint-game-files",
            json!({}),
            &[("data/thing.dat", "SARC\0\0\0\0"), ("romfs/Pack/A.pack.zs", "x")],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["error data/thing.dat", "a SARC archive, outside romfs/"]), "{l:#?}");
        assert!(has(&l, &["warning romfs/Pack/A.pack.zs", "in romfs/: a repository's review holds"]), "{l:#?}");
    }

    #[test]
    fn an_animation_of_the_authors_is_kept_with_its_gltf() {
        let ex = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/modding/examples/puffed-cucco/anims");
        let gltf = std::fs::read_to_string(ex.join("puff.gltf")).expect("the glTF");
        let anim = std::fs::read(ex.join("puff.anim.bfres")).expect("its file");
        let s = test_mod("lint-anim", json!({}), &[("anims/puff.gltf", &gltf)]);
        s.write("anims/puff.anim.bfres", &anim);
        let l = lint_of(s.path());
        assert!(!has(&l, &["anims/puff.anim.bfres"]), "{l:#?}");
        // (one byte of its curves changed: not what its glTF makes, so it may be the game's)
        let mut changed = anim.clone();
        let at = changed.len() - 9;
        changed[at] ^= 0x40;
        s.write("anims/puff.anim.bfres", &changed);
        assert!(has(&lint_of(s.path()), &["error anims/puff.anim.bfres", "a BFRES model, outside romfs/"]));
        // (and with no glTF beside it, the error says to keep it)
        std::fs::remove_file(s.path().join("anims/puff.gltf")).expect("removed");
        s.write("anims/puff.anim.bfres", &anim);
        assert!(has(&lint_of(s.path()), &["error anims/puff.anim.bfres", "kept with the glTF mod anim made it of"]));
    }

    #[test]
    fn comments_and_strings_are_not_code() {
        let s = test_mod(
            "lint-comments",
            json!({"permissions": ["state.read"]}),
            &[(
                "main.js",
                "import player from \"longshot/player\";\nconst t = `${player.state().life} \"x\"`;\n// player.set()\n\
                 const u = \"player.set(1)\";\n",
            )],
        );
        let l = lint_of(s.path());
        assert!(!l.iter().any(|x| x.starts_with("error") || x.contains("does not seem to use")), "{l:#?}");
    }

    #[test]
    fn an_anchored_mod_checks_no_files_in_its_own_folder() {
        let s = test_mod(
            "lint-anchor",
            json!({"anchor": "data"}),
            &[("main.js", "\nimport files from \"longshot/files\";\nfiles.json(\"data/not-in-this-mod.json\");\n")],
        );
        let l = lint_of(s.path());
        assert!(!has(&l, &["files.path"]), "{l:#?}");
    }

    #[test]
    fn a_campaign_leaves_its_inline_submods_code_to_their_own_check() {
        let s = test_mod(
            "lint-campaign",
            json!({"permissions": ["state.read"], "saves": "separate"}),
            &[
                ("main.js", "import player from \"longshot/player\";\nplayer.state();\n"),
                (
                    "mods/screen/mod.toml",
                    "id = \"mooki/test-mod.screen\"\nname = \"Screen\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\n\
                     api = \"0.1\"\nruntime = \"js\"\nentry = \"main.js\"\nanchor = \"data\"\npermissions = []\n\
                     [game]\nbuilds = [\"*\"]\n",
                ),
                ("mods/screen/main.js", "import files from \"longshot/files\";\nfiles.json(\"main-screen.json\");\n"),
            ],
        );
        let mut toml = std::fs::read_to_string(s.path().join("mod.toml")).expect("its manifest");
        toml.push_str("\n[campaign]\ntitle = \"A\"\n");
        s.write("mod.toml", toml);
        let l = lint_of(s.path());
        assert!(!has(&l, &["files.path"]), "the submod's anchored read is its own check's: {l:#?}");
        assert!(!l.iter().any(|x| x.starts_with("error")), "{l:#?}");
    }

    #[test]
    fn a_json_import_and_a_literal_path_are_checked_as_the_game_reads_them() {
        let s = test_mod(
            "lint-data",
            json!({}),
            &[
                (
                    "main.js",
                    "\nimport files from \"longshot/files\";\n\
                     import good from \"./data/good.json\" with { type: \"json\" };\n\
                     import bad from \"./data/bad.json\" with { type: \"json\" };\n\
                     import gone from \"./data/gone.json\" with { type: \"json\" };\n\
                     import bare from \"./data/good.json\";\n\
                     files.text(\"data/note.txt\");\n\
                     files.json(\"data/bad.json\");\n\
                     files.bytes(\"data/none.dat\");\n\
                     files.text(\"../up.txt\");\n\
                     files.text(\"test/fixture.txt\");\n\
                     files.exists(\"data/maybe.json\");\n",
                ),
                ("data/good.json", "{}"),
                ("data/bad.json", "{,}"),
                ("data/note.txt", "x"),
                ("test/fixture.txt", "x"),
            ],
        );
        let l = lint_of(s.path());
        assert!(has(&l, &["error main.js:4", "data/bad.json", "not JSON"]), "{l:#?}");
        assert!(has(&l, &["error main.js:5", "data/gone.json", "no such file"]), "{l:#?}");
        assert!(has(&l, &["error main.js:6", "with { type: \"json\" }"]), "{l:#?}");
        assert!(has(&l, &["error main.js:8", "files.json(\"data/bad.json\")", "not JSON"]), "{l:#?}");
        assert!(has(&l, &["error main.js:9", "data/none.dat", "no such file"]), "{l:#?}");
        assert!(has(&l, &["error main.js:10", "../up.txt"]), "{l:#?}");
        assert!(has(&l, &["error main.js:11", "test/fixture.txt", "a package leaves it out"]), "{l:#?}");
        for n in [3, 7, 12] {
            assert!(!has(&l, &[format!("main.js:{n}:").as_str()]), "line {n}: {l:#?}");
        }
    }

    #[test]
    fn the_owner_local_and_a_missing_licence() {
        let s = test_mod("lint-local", json!({"id": "local/x", "license": null}), &[]);
        let l = lint_of(s.path());
        assert!(has(&l, &["hint mod.toml", "\"local\" is for mods never published"]), "{l:#?}");
        assert!(has(&l, &["warning mod.toml", "no \"license\""]), "{l:#?}");
    }
}
