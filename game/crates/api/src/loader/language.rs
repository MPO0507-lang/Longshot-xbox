//! A mod's game language's texts (its manifest's `gameLanguages`, docs/modding/i18n.md#game-languages): the files of
//! its folder's `languages/<id>/`, each `<message file>.json` (`ActorMsg/Npc.msbt.json`) a JSON object of texts by
//! label, made into texts patches of the language's base's text archive that change only the labels the game's file
//! has. Applied by the merged-file step, as the mod's own patches, only in a run played in that language.

mod arabic;

use std::path::Path;

use crate::disk::{Disk, EntryKind};

/// The folder of a mod's game languages' texts.
pub const DIR: &str = "languages/";
/// Bytes of one language file, at most.
const FILE_MAX: usize = 8 << 20;
/// Labels one made patch holds, at most (a file of more is several patches: a patch holds at most 10000 ops).
const LABELS: usize = 2000;
/// Bytes of one made patch's texts, at most (a patch file is under 1 MiB).
const BYTES: usize = 600 << 10;
/// Files of one language, at most.
const FILES: usize = 4096;

/// The folder of language `id`'s texts inside its mod's folder.
#[must_use]
pub fn rel(id: &str) -> String {
    format!("{DIR}{id}")
}

/// The game's text archive of the game's language `base` (`en-US`: `Mals/USen.Product.<n>.sarc.zs`, the highest
/// version), `None` when the game has none.
#[must_use]
pub fn target(rom: &dyn content::merge::Rom, base: &str) -> Option<String> {
    let code = content::read::archive_code(base)?;
    let prefix = format!("{code}.Product.");
    rom.game_list("Mals")?
        .into_iter()
        .filter(|(n, is_dir)| !is_dir && n.starts_with(&prefix) && n.ends_with(".sarc.zs") && n.len() < 80)
        .map(|(n, _)| n)
        .max_by_key(|n| (version(&n[prefix.len()..]), n.clone()))
        .map(|n| format!("Mals/{n}"))
}

/// The number of `110.sarc.zs`: its version, for the highest.
fn version(rest: &str) -> u32 {
    rest.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Each file of language `id`'s folder in `root` (its mod's folder) as texts patches of `target`, at `layer`, added to
/// `out` in the files' order; returns why each file left out is (not a JSON object of texts, too large ...).
pub fn patches(
    disk: &dyn Disk,
    root: &Path,
    id: &str,
    target: &str,
    layer: usize,
    out: &mut content::merge::Parts,
) -> Vec<String> {
    let mut files = Vec::new();
    let mut bad = Vec::new();
    walk(disk, &root.join(rel(id)), "", id, 0, &mut files, &mut bad);
    files.sort();
    if files.len() > FILES {
        bad.push(format!("more than {FILES} files: those past it are left out"));
        files.truncate(FILES);
    }
    let before = out.patches.len();
    let mut assets = Vec::new();
    for file in files {
        let name = format!("{}/{file}", rel(id));
        if let Some(rel) = asset(id, &file) {
            assets.push(content::merge::AssetPatch {
                layer,
                rel: rel.to_owned(),
                host: disk.host_path(&root.join(name)),
            });
            continue;
        }
        let text = match disk.read_inside(root, &name, FILE_MAX) {
            Ok(t) => t,
            Err(e) => {
                bad.push(format!("{name}: cannot be read ({e})"));
                continue;
            }
        };
        let member = file.strip_suffix(".json").unwrap_or(&file);
        match made_for(id, target, member, &text) {
            Ok(made) => {
                bad.extend(made.left_out.into_iter().map(|why| format!("{name}: {why}")));
                for (n, text) in made.patches.into_iter().enumerate() {
                    out.patches.push(content::merge::PatchFile {
                        layer,
                        name: format!("{name}#{n}"),
                        host: root.join(&name),
                        text: Some(text),
                    });
                }
            }
            Err(why) => bad.push(format!("{name}: {why}")),
        }
    }
    // A manifest or stray font without any usable messages must not change the base language.
    if out.patches.len() > before {
        for asset in assets {
            let key = content::layers::key(&asset.rel);
            out.assets.retain(|a| a.layer != layer || content::layers::key(&a.rel) != key);
            out.assets.push(asset);
        }
    }
    bad
}

/// A binary patch belonging to this language alone, relative to the mod's languages/<id>/.
#[must_use]
pub fn asset<'a>(id: &str, file: &'a str) -> Option<&'a str> {
    if !id.eq_ignore_ascii_case("ar") {
        return None;
    }
    content::binpatch::target_of(file.strip_prefix("romfs/")?)
}

/// Message replacements and scoped asset patches under `dir`, by their paths from the language's folder (`/` between folders).
fn walk(disk: &dyn Disk, dir: &Path, rel: &str, id: &str, depth: usize, out: &mut Vec<String>, bad: &mut Vec<String>) {
    if depth > 8 || out.len() > FILES {
        return;
    }
    let Some(entries) = disk.list(dir) else { return };
    for e in entries {
        let Some(name) = e.name.filter(|n| !n.starts_with('.')) else { continue };
        let sub = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        match e.kind {
            EntryKind::Dir => walk(disk, &dir.join(&name), &sub, id, depth + 1, out, bad),
            EntryKind::File if name.ends_with(".msbt.json") || asset(id, &sub).is_some() => out.push(sub),
            EntryKind::File => bad.push(format!("{sub}: not a message file's texts (<name>.msbt.json): left out")),
            _ => {}
        }
    }
}

/// What a language file makes: its patch files, and the texts left out because none can hold them.
#[derive(Debug, Default)]
pub struct Made {
    /// The patch files, each a texts patch the patch reader takes.
    pub patches: Vec<Vec<u8>>,
    /// Why each text left out was left out.
    pub left_out: Vec<String>,
}

/// A language file's texts (`{ "<label>": "<text>" }`) as the texts of one patch file or more of `target`'s message
/// file `member`, each `"replace": true`, or why the file is not a language file. Each patch is kept under [`BYTES`]
/// as written (escapes counted); a text the patch reader refuses (too long, a control character) is left out and said,
/// so it never takes the other texts of its patch file with it.
pub fn made(target: &str, member: &str, text: &[u8]) -> Result<Made, String> {
    made_for("", target, member, text)
}

/// As [`made`], with joining applied for the selected language before the game measures its text.
pub fn made_for(id: &str, target: &str, member: &str, text: &[u8]) -> Result<Made, String> {
    let body = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let v: serde_json::Value = serde_json::from_slice(body).map_err(|e| format!("not JSON: {e}"))?;
    let serde_json::Value::Object(o) = v else { return Err("not a JSON object of texts by label".to_owned()) };
    let patch = |ops: Vec<serde_json::Value>| {
        serde_json::to_vec(&serde_json::json!({
            "target": target, "file": member, "replace": true, "texts": ops,
        }))
        .unwrap_or_default()
    };
    // The patch around its texts.
    let around = patch(Vec::new()).len();
    let mut out = Made::default();
    let mut ops: Vec<serde_json::Value> = Vec::new();
    let mut bytes = around;
    for (label, t) in o {
        let Some(t) = t.as_str() else { return Err(format!("\"{label}\" is not a text (a string)")) };
        let joined;
        let t = if id.eq_ignore_ascii_case("ar") {
            joined = arabic::join(t);
            &joined
        } else {
            t
        };
        let op = serde_json::json!({"op": "set", "label": label, "text": t});
        // (a text the patch reader refuses would take its whole patch file with it: each is read alone first)
        let alone = patch(vec![op.clone()]);
        if let Err(e) = content::patch::Patch::parse(&alone) {
            out.left_out.push(format!("\"{label}\": {e}: left out"));
            continue;
        }
        let size = alone.len() - around + 1;
        if !ops.is_empty() && (ops.len() >= LABELS || bytes + size > BYTES) {
            out.patches.push(patch(std::mem::take(&mut ops)));
            bytes = around;
        }
        bytes += size;
        ops.push(op);
    }
    if !ops.is_empty() {
        out.patches.push(patch(ops));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_file_is_replace_patches_of_its_message_file() {
        let got =
            made("Mals/USen.Product.1.sarc.zs", "Msg/A.msbt", br#"{"Old": "retold", "Two": "line\nbreak"}"#).unwrap();
        assert!(got.left_out.is_empty());
        let got = got.patches;
        assert_eq!(got.len(), 1);
        let p = content::patch::Patch::parse(&got[0]).unwrap();
        assert!(p.replace);
        assert_eq!(p.file.as_deref(), Some("Msg/A.msbt"));
        assert_eq!(p.target, "Mals/USen.Product.1.sarc.zs");
        assert_eq!(p.ops.len(), 2);
        assert!(made("t", "m", b"[1]").unwrap_err().contains("not a JSON object"));
        assert!(made("t", "m", br#"{"A": 1}"#).unwrap_err().contains("\"A\" is not a text"));
    }

    #[test]
    fn a_large_file_is_several_patches() {
        let mut o = serde_json::Map::new();
        for i in 0..(LABELS * 2 + 5) {
            o.insert(format!("L{i}"), serde_json::Value::String("x".repeat(40)));
        }
        let got = made("t.sarc.zs", "m.msbt", &serde_json::to_vec(&o).unwrap()).unwrap().patches;
        assert_eq!(got.len(), 3);
        let n: usize = got.iter().map(|m| content::patch::Patch::parse(m).unwrap().ops.len()).sum();
        assert_eq!(n, LABELS * 2 + 5);
        assert!(got.iter().all(|m| m.len() < content::patch::MAX));
    }

    #[test]
    fn escapes_count_and_a_text_the_reader_refuses_is_left_out_alone() {
        // Quotes and backslashes are written twice as long: under BYTES unescaped, over it as written.
        let heavy = "\\\"".repeat(4000);
        let mut o = serde_json::Map::new();
        let many = BYTES / 16000 + 2;
        for i in 0..many {
            o.insert(format!("H{i}"), serde_json::Value::String(heavy.clone()));
        }
        assert!(many * heavy.len() < BYTES && many * heavy.len() * 2 > BYTES);
        o.insert("Huge".into(), serde_json::Value::String("x".repeat(content::patch::MAX)));
        o.insert("Small".into(), serde_json::Value::String("ok".into()));
        let got = made("t.sarc.zs", "m.msbt", &serde_json::to_vec(&o).unwrap()).unwrap();
        assert_eq!(got.left_out.len(), 1);
        assert!(got.left_out[0].contains("\"Huge\""));
        assert!(got.patches.len() > 1);
        for m in &got.patches {
            assert!(m.len() <= BYTES, "{}", m.len());
            content::patch::Patch::parse(m).unwrap();
        }
        let n: usize = got.patches.iter().map(|m| content::patch::Patch::parse(m).unwrap().ops.len()).sum();
        assert_eq!(n, many + 1);
    }

    #[test]
    fn the_chosen_language_alone_supplies_its_font_and_joins_its_text() {
        let disk = crate::disk::MemDisk::new();
        let root = Path::new("mod");
        for id in ["ar", "sv"] {
            let dir = root.join(rel(id));
            disk.put(dir.join("romfs/Font/F.zs.lspatch"), b"patch");
            disk.put(dir.join("Msg/Test.msbt.json"), r#"{"hello":"لا"}"#);
            let mut parts = content::merge::Parts::default();
            let bad = patches(&disk, root, id, "Mals/X.sarc.zs", 2, &mut parts);
            if id == "sv" {
                assert_eq!(bad.len(), 1);
                assert!(parts.assets.is_empty());
                assert_eq!(
                    parts.patches[0].text.as_ref().unwrap(),
                    &made("Mals/X.sarc.zs", "Msg/Test.msbt", r#"{"hello":"لا"}"#.as_bytes()).unwrap().patches[0]
                );
                continue;
            }
            assert!(bad.is_empty());
            assert_eq!(parts.assets.len(), 1);
            assert_eq!(parts.assets[0].host, dir.join("romfs/Font/F.zs.lspatch"));
            assert_eq!(parts.assets[0].rel, "Font/F.zs");
            let patch = std::str::from_utf8(parts.patches[0].text.as_ref().unwrap()).unwrap();
            assert!(patch.contains("ﻻ"));
        }
    }

    #[test]
    fn other_languages_keep_the_original_patch_bytes() {
        let target = "Mals/X.sarc.zs";
        let member = "Msg/Test.msbt";
        for (id, text) in [
            ("en-US", "Press {color:highlight}Start{/color} \u{e001}"),
            ("fr", "Épée à 12 € \u{f28f}"),
            ("ja", "次へ \u{e000}"),
            ("sv", "Läs لا"),
        ] {
            let input = serde_json::to_vec(&serde_json::json!({"A": text})).unwrap();
            let expected = serde_json::to_vec(&serde_json::json!({
                "target": target, "file": member, "replace": true,
                "texts": [{"op": "set", "label": "A", "text": text}]
            }))
            .unwrap();
            let got = made_for(id, target, member, &input).unwrap();
            assert!(got.left_out.is_empty());
            assert_eq!(got.patches, [expected], "{id}");
        }
    }

    #[test]
    fn arabic_assets_alone_cannot_override_the_base() {
        let disk = crate::disk::MemDisk::new();
        let root = Path::new("mod");
        disk.put(root.join("languages/ar/romfs/F.zs.lspatch"), b"patch");
        let mut parts = content::merge::Parts::default();
        assert!(patches(&disk, root, "ar", "Mals/X.sarc.zs", 1, &mut parts).is_empty());
        assert!(parts.is_empty());
    }

    #[test]
    fn only_asset_patches_inside_the_language_romfs_are_assets() {
        assert_eq!(asset("ar", "romfs/Font2/A.zs.lspatch"), Some("Font2/A.zs"));
        assert_eq!(asset("ar", "Font2/A.zs.lspatch"), None);
        assert_eq!(asset("ar", "romfs/A.zs"), None);
    }

    #[test]
    fn the_highest_version_of_the_base_archive() {
        assert_eq!(version("110.sarc.zs"), 110);
        assert_eq!(version("x.sarc.zs"), 0);
    }
}
