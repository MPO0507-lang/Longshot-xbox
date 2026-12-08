//! The after-load graph with the map hold (`content::ainb::hold`), for `game.holdMap` ([`crate::services`]'
//! `map_hold`): made when the layers are built with a mod on, from the copy they would serve (a mod's, else the
//! game's), written to `modcache/map-hold/` and served in its place as a made file, so the resource size table is
//! fitted to it (the graph grows by about 1.2 KB; served larger than its size table entry, the game's load of it fails
//! and no title ever starts). With no hold the changed graph goes on as the game's, one update later. A graph of
//! another shape: logged, the layers' copy served, and holds then keep nothing up. The flag it waits on is Longshot's
//! own, added to the game's flag list by a typed patch of the merge ([`flag_patch`], as a mod's content adds its
//! flags). On by default: `LONGSHOT_MAP_HOLD=0` leaves both out.

use std::path::Path;

use content::ainb::hold::{GRAPH, Held, hold_reveal};

/// The graph's RomFS path, as the game opens it.
const REL: &str = "Sequence/AfterChangeBanc.module.ainb";
/// The changed graph's file, in the cache folder.
const MADE: &str = "map-hold/AfterChangeBanc.module.ainb";

/// On by default since a new game (its opening skipped or played), a save loaded and travels went through it
/// (played 2026-12-08); `LONGSHOT_MAP_HOLD=0` leaves it out.
fn off() -> bool {
    std::env::var("LONGSHOT_MAP_HOLD").is_ok_and(|v| v == "0")
}

/// The flags patch that adds the hold's flag ([`content::ainb::hold::FLAG`], a session bool, false) to the game's flag
/// list `target` (`GameData/GameDataList.Product.<n>.byml.zs`), as the merge's patch of layer `layer` (the top mod's,
/// so it is applied over a whole list a mod serves). `cache_dir`: where it is said to be from, in the log.
pub(crate) fn flag_patch(target: &str, layer: usize, cache_dir: &Path) -> Option<content::merge::PatchFile> {
    if off() {
        return None;
    }
    made_flag_patch(target, layer, cache_dir)
}

fn made_flag_patch(target: &str, layer: usize, cache_dir: &Path) -> Option<content::merge::PatchFile> {
    let text = serde_json::to_vec(&serde_json::json!({
        "description": "Longshot: the map hold's flag (game.holdMap)",
        "target": target,
        "flags": [{"op": "add", "name": content::ainb::hold::FLAG, "kind": "bool"}],
    }))
    .ok()?;
    Some(content::merge::PatchFile {
        layer,
        name: "longshot/map-hold-flag.json".to_owned(),
        host: cache_dir.join("map-hold/flag.json"),
        text: Some(text),
    })
}

/// The changed graph made and served in the table being built (after the merged files: it is made of what they
/// serve). `again`: a rebuild (logged only when it changes).
pub(crate) fn layer(b: &mut content::layers::Builder<'_>, rom: &dyn content::merge::Rom, cache_dir: &Path, again: bool) {
    if off() {
        return;
    }
    let made = cache_dir.join(MADE);
    let source = b.find(GRAPH).and_then(|e| e.served().map(Path::to_owned)).filter(|p| *p != made);
    let (bytes, from) = match &source {
        Some(p) => (rom.host(p, false), p.display().to_string()),
        None => (rom.game(REL), "the game's".to_owned()),
    };
    let Some(bytes) = bytes else {
        host_sys::log::warn(&format!("map hold: {REL} ({from}) could not be read: no hold"));
        return;
    };
    let out = match hold_reveal(&bytes) {
        Ok((out, Held::Changed)) => out,
        Ok((_, Held::Already)) => return,
        Err(why) => {
            host_sys::log::warn(&format!("map hold: {REL} ({from}) left as it is ({why}): no hold"));
            return;
        }
    };
    let same = rom.host(&made, false).is_some_and(|b| b == out);
    if !same && !rom.write(&made, &out, false) {
        host_sys::log::warn(&format!("map hold: {} could not be written: no hold", made.display()));
        return;
    }
    b.path(GRAPH, REL);
    b.made(GRAPH, Some(&made));
    if !again || !same {
        host_sys::log::info(&format!(
            "map hold: the after-load graph ({from}, {} bytes) waits on {} before its loading screen goes ({} bytes)",
            bytes.len(),
            content::ainb::hold::FLAG,
            out.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_patch_adds_the_hold_flag_to_the_flag_list() {
        let t = "GameData/GameDataList.Product.110.byml.zs";
        let p = made_flag_patch(t, 3, Path::new("/c")).expect("made");
        assert_eq!((p.layer, p.host.as_path()), (3, Path::new("/c/map-hold/flag.json")));
        let read = content::patch::Patch::parse(p.text.as_deref().unwrap()).expect("a patch");
        assert_eq!(read.target, t);
        assert_eq!(read.kind, content::patch::PatchKind::Flags);
        assert_eq!(read.ops.len(), 1);
        assert_eq!(read.ops[0].flag, Some(content::patch::FlagKind::Bool));
        assert_eq!(read.ops[0].key.as_deref(), Some(content::ainb::hold::FLAG));
    }
}
