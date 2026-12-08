//! `mod bodies --out FOLDER ACTOR...`: the static bodies of the game's actors as the content stage bakes them into a
//! mod's map's compound ([`content::phive::shapes`]), each written as `<ACTOR>.obj` in the actor's space, so a map's
//! author sees in Blender where a game actor placed in their map collides (the campaign's `tools/bodies.py` draws
//! them over the map's objects). Only what the player bumps into is written (a tree's canopy, which hits only the
//! camera, is not). An actor of no such body (a box, a pot, a chest: they make their own; an anchor: none) has no file
//! and is said to have none.
//!
//! Read from the player's own game, as `mod data` reads it ([`super::data::open_romfs`]): each file carries
//! `mod data`'s notice ([`gamedata::NOTICE`]), `mod check` and `mod pack` refuse a mod's folder that holds one, and
//! `--out` is refused inside a mod's folder.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::args::Args;
use crate::cx::BuilderCx;
use crate::error::{Error, Result};
use crate::gamedata;
use crate::out::Out;

/// Actors named at most in one run.
const ACTORS_MAX: usize = 512;

/// Runs `mod bodies`.
pub(crate) fn run(args: &[OsString], cx: &BuilderCx<'_>, out: &mut Out) -> Result<()> {
    let a = Args::parse("bodies", args, &[], &["--out"])?;
    let Some(folder) = a.value("--out") else {
        return Err(Error::Usage("mod bodies --out FOLDER ACTOR...: the folder the bodies are written to".to_owned()));
    };
    if a.plain.is_empty() || a.plain.len() > ACTORS_MAX {
        return Err(Error::Usage(format!("mod bodies --out FOLDER ACTOR...: 1 to {ACTORS_MAX} of the game's actors")));
    }
    let name_ok = |n: &str| (1..=128).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if let Some(bad) = a.plain.iter().find(|n| !name_ok(n)) {
        return Err(Error::Usage(format!("mod bodies: {bad} is not a name of the game's")));
    }
    let folder = std::path::absolute(folder).unwrap_or_else(|_| PathBuf::from(folder));
    if let Some(m) = folder.ancestors().find(|d| api::manifest::file::has(d)) {
        return Err(Error::Failed(format!(
            "--out {}: inside the mod {}: {}",
            folder.display(),
            m.display(),
            gamedata::PROBLEM
        )));
    }
    std::fs::create_dir_all(&folder).map_err(|e| Error::Failed(format!("{}: {e}", folder.display())))?;
    let romfs = super::data::open_romfs(cx)?;
    // (the decoder keeps its state between files: one read at a time)
    let decoder = std::cell::RefCell::new(super::data::decoder(romfs.as_ref())?);
    let read = |rel: &str| -> Option<Vec<u8>> {
        let raw = romfs.read(rel).ok()?;
        decoder.borrow_mut().unpack(&raw, rel).ok()
    };
    let mut result = Map::new();
    for actor in &a.plain {
        let bodies = bodies_of(actor, &read).map_err(|why| Error::Failed(format!("{actor}: {why}")))?;
        // (what Link bumps into: a tree's canopy, for one, hits only the camera)
        let quads: Vec<content::phive::shapes::Quad> =
            bodies.iter().filter(|b| b.surface.hits_player()).flat_map(|b| b.quads.iter().copied()).collect();
        if quads.is_empty() {
            out.line(format!("{actor}: no static body the player bumps into (it makes its own, or has none)"));
            result.insert(actor.clone(), json!({"quads": 0}));
            continue;
        }
        let file = folder.join(format!("{actor}.obj"));
        super::pack::write_whole(&file, obj(actor, &quads).as_bytes())?;
        out.line(format!("{actor}: {} quads, {}", quads.len(), file.display()));
        result.insert(actor.clone(), json!({"quads": quads.len(), "file": file.display().to_string()}));
    }
    out.line("your own game's shapes, for you alone: never commit or share the files");
    out.result(Value::Object(result));
    Ok(())
}

/// An actor's static bodies, as the loader reads them for a map ([`api`]'s stage): its pack's Physics component.
fn bodies_of(
    actor: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> std::result::Result<Vec<content::phive::shapes::Body>, String> {
    let Some(pack) = read(&format!("Pack/Actor/{actor}.pack.zs")) else {
        return Err("the game has no such actor".to_owned());
    };
    drop(pack);
    content::phive::shapes::actor_bodies(actor, read)
}

/// The quads as a Wavefront OBJ (y up, as the game's), `mod data`'s notice first; a triangle a face of three.
fn obj(actor: &str, quads: &[content::phive::shapes::Quad]) -> String {
    let mut s = format!("# {}\n# the static body of {actor}, as a mod's map bakes it\no {actor}\n", gamedata::NOTICE);
    for q in quads {
        for p in q {
            let _ = writeln!(s, "v {:.4} {:.4} {:.4}", p[0], p[1], p[2]);
        }
    }
    for (k, q) in quads.iter().enumerate() {
        let i = 4 * k + 1;
        if q[2] == q[3] {
            let _ = writeln!(s, "f {} {} {}", i, i + 1, i + 2);
        } else {
            let _ = writeln!(s, "f {} {} {} {}", i, i + 1, i + 2, i + 3);
        }
    }
    s
}
