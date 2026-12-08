//! `longshot-builder dev romfs`: the game's files read in place through a build's romfs index (the player's .nup,
//! never copied), for working out a format: `ls [prefix]` lists paths with their sizes, `cat <path>` writes one file to
//! stdout, unpacked with the game's zstd dictionaries, `json <path>` a BYML file as JSON, and `derive <path> <out>
//! [patch.json...]` a BYML file with typed patches' ops applied (their `target` is not read), written to `out` on this PC
//! (zstd-packed when `out` ends in `.zs`): for working out a new file of the game's kind in a local experiment, never for
//! a mod's files (no game file ships).

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use build_assets::romfs::Romfs;
use build_assets::zs::Dictionaries;
use build_core::{Error, Result};
use game_files::romfs::Index;

const USAGE: &str = "usage: longshot-builder dev romfs --index <longshot_romfs.idx> ls [prefix]
       longshot-builder dev romfs --index <longshot_romfs.idx> cat <path>
       longshot-builder dev romfs --index <longshot_romfs.idx> json <path>
       longshot-builder dev romfs --index <longshot_romfs.idx> derive <path> <out> [patch.json...]";

/// The index as a [`Romfs`], for the dictionaries' loader.
struct Indexed(Index);

impl Romfs for Indexed {
    fn files(&self) -> Result<Vec<String>> {
        Ok(self.0.entries().iter().map(|e| e.name.clone()).collect())
    }

    fn read(&self, rel: &str) -> Result<Vec<u8>> {
        self.0.read(rel)
    }

    fn fingerprint(&self, rel: &str) -> Result<String> {
        let e = self.0.find(rel).ok_or_else(|| Error::format("romfs", format!("no file {rel}")))?;
        Ok(format!("{} {}", e.offset, e.size))
    }

    fn has(&self, rel: &str) -> bool {
        self.0.find(rel).is_some()
    }
}

fn go(index: PathBuf, cmd: &str, arg: Option<&str>, rest: &[&str]) -> Result<()> {
    let r = Indexed(Index::open(&index)?);
    match cmd {
        "ls" => {
            let prefix = arg.unwrap_or("");
            for e in r.0.entries().iter().filter(|e| e.name.starts_with(prefix)) {
                crate::output::stdout(format_args!("{:>12}  {}", e.size, e.name));
            }
            Ok(())
        }
        "cat" => {
            let path = arg.ok_or_else(|| Error::format("romfs", "cat needs a path"))?;
            let bytes = Dictionaries::load(&r)?.read(&r, path)?;
            std::io::stdout().write_all(&bytes).map_err(|e| Error::format("stdout", e.to_string()))
        }
        "json" => {
            let path = arg.ok_or_else(|| Error::format("romfs", "json needs a path"))?;
            let bytes = Dictionaries::load(&r)?.read(&r, path)?;
            let doc =
                content::byml::Document::read(&bytes).map_err(|e| Error::format("byml", format!("{path}: {e:?}")))?;
            let v = doc.root.as_ref().map_or(serde_json::Value::Null, json);
            crate::output::stdout(format_args!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()));
            Ok(())
        }
        "derive" => {
            let (Some(path), Some(out)) = (arg, rest.first()) else { return Err(Error::format("romfs", USAGE)) };
            let bytes = Dictionaries::load(&r)?.read(&r, path)?;
            let mut doc =
                content::byml::Document::read(&bytes).map_err(|e| Error::format("byml", format!("{path}: {e:?}")))?;
            for file in &rest[1..] {
                let text = std::fs::read(file).map_err(|e| Error::format("patch", format!("{file}: {e}")))?;
                let patch =
                    content::patch::Patch::parse(&text).map_err(|e| Error::format("patch", format!("{file}: {e}")))?;
                let done = content::patch::apply(&mut doc, &[content::patch::PatchUse { patch: &patch, layer: 0 }]);
                for f in &done.failures {
                    crate::output::error(format_args!("{file}: op {} not applied: {}", f.op + 1, f.why));
                }
            }
            let raw = doc.write().map_err(|e| Error::format("byml", format!("{e:?}")))?;
            let data = if out.ends_with(".zs") { build_assets::zs::compress(&raw) } else { raw };
            std::fs::write(out, data).map_err(|e| Error::format("write", format!("{out}: {e}")))
        }
        _ => Err(Error::format("romfs", USAGE)),
    }
}

/// A BYML node as JSON (a hash map's keys in hex, a binary's bytes as their length).
fn json(n: &content::byml::Node) -> serde_json::Value {
    use content::byml::Node;
    use serde_json::{Value, json as j};
    match n {
        Node::String(b) => Value::String(String::from_utf8_lossy(b).into_owned()),
        Node::Binary(b) => j!(format!("<{} bytes>", b.len())),
        Node::Array(a) => Value::Array(a.iter().map(json).collect()),
        Node::Dict(d) => {
            Value::Object(d.iter().map(|(k, v)| (String::from_utf8_lossy(k).into_owned(), json(v))).collect())
        }
        Node::Hash32(h) | Node::Hash64(h) => {
            Value::Object(h.iter().map(|(k, v)| (format!("{k:#x}"), json(v))).collect())
        }
        Node::Bool(b) => j!(b),
        Node::Int(i) => j!(i),
        Node::Float(f) => j!(f),
        Node::UInt(u) => j!(u),
        Node::Int64(i) => j!(i),
        Node::UInt64(u) => j!(u),
        Node::Double(d) => j!(d),
        Node::Null => Value::Null,
    }
}

/// `dev romfs <args>`.
pub fn run(args: &[String]) -> ExitCode {
    let (mut index, mut rest) = (None, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--index" => index = it.next().map(PathBuf::from),
            _ => rest.push(a.as_str()),
        }
    }
    let (Some(index), Some(cmd)) = (index, rest.first()) else {
        crate::output::error(format_args!("{USAGE}"));
        return ExitCode::from(2);
    };
    match go(index, cmd, rest.get(1).copied(), rest.get(2..).unwrap_or(&[])) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::output::error(format_args!("longshot-builder dev romfs: {e}"));
            ExitCode::FAILURE
        }
    }
}
