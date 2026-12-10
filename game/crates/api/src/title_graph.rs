//! The title graph for a mod that replaces Continue (`game.titleMenu`): with such a mod on, the graph is served with
//! Continue loading the save picked, in place of opening the game's save list
//! ([`content::ainb::title::continue_loads`]). The title skip's change goes first: it leaves no title to replace.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

static ARMED: AtomicBool = AtomicBool::new(false);

/// At `game_init`: whether a mod that loads asks for `ui.titlemenu`.
pub fn arm(on: bool) {
    ARMED.store(on && game_core::title::this_build(), Ordering::Release);
}

/// The file to serve for the game's open of `rel`, when it is the title graph and the change is wanted. `source` finds
/// a mod's copy of it.
pub fn served(rel: &str, source: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    if !ARMED.load(Ordering::Acquire) || content::layers::key(rel) != crate::title_skip::GRAPH {
        return None;
    }
    match change(rel, source()) {
        Ok(file) => {
            host_sys::log::info("title menu: Continue now loads the save picked");
            Some(file)
        }
        Err(why) => {
            host_sys::log::warn(&format!("title menu: {why}: a mod's own save list cannot load a save"));
            None
        }
    }
}

fn change(rel: &str, source: Option<PathBuf>) -> Result<PathBuf, String> {
    let bytes = match source {
        Some(p) => std::fs::read(p).ok(),
        None => host_sys::romfs::read(rel, content::ainb::MAX),
    };
    let mut bytes = bytes.ok_or("the title graph could not be read")?;
    content::ainb::title::continue_loads(&mut bytes)
        .map_err(|why| format!("the title graph was left as it is ({why})"))?;
    let dir = host_sys::paths::dir(host_sys::paths::Dir::Game)
        .map(|g| g.join("modcache").join("title-menu"))
        .ok_or("there is no cache folder for the changed title graph")?;
    let file = dir.join("NormalTitle.module.ainb");
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&file, &bytes))
        .map_err(|_| format!("{} could not be written", file.display()))?;
    Ok(file)
}
