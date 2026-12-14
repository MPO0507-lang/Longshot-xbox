//! Make one of the finish stage's outputs, to check it against another build's:
//!
//! ```text
//! cargo run --release -p build-assets --example assets -- <step> <romfs> <out folder> [work folder]
//! ```
//!
//! `romfs`: a folder of the game's files, or a build's `longshot_romfs.idx`. `step`: `texts`, `pipelines <sources folder>`, `census`, `prompts <repository>` (`PROMPTS_DUMP=<folder>`: every
//! face's layers as PNG too), or `finish <repository>` (all of them, as the driver runs them). The work folder (the cache) defaults to `<out folder>/.work`.
//!
//! The stage pairs of two builds, for the shipped pipeline list (`assets/pipeline_states/README.md`):
//!
//! ```text
//! cargo run --release -p build-assets --example assets -- pairs <romfs or longshot_romfs.idx> <another's> <out .pairs.xz>
//! ```

use build_core::report::{Format, Reporter, Stage};
use std::path::PathBuf;
use std::time::Instant;

/// A romfs read through a build's staged index (`longshot_romfs.idx`: the .nup it names).
struct Indexed(game_files::romfs::Index);

impl build_assets::romfs::Romfs for Indexed {
    fn files(&self) -> build_core::Result<Vec<String>> {
        Ok(self.0.entries().iter().map(|e| e.name.clone()).collect())
    }
    fn read(&self, rel: &str) -> build_core::Result<Vec<u8>> {
        self.0.read(rel)
    }
    fn fingerprint(&self, rel: &str) -> build_core::Result<String> {
        Ok(build_core::key::sha1_hex(&self.0.read(rel)?))
    }
    fn has(&self, rel: &str) -> bool {
        self.0.find(rel).is_some()
    }
}

fn romfs_at(path: &str) -> Box<dyn build_assets::romfs::Romfs> {
    let path = PathBuf::from(path);
    if path.is_file() {
        Box::new(Indexed(game_files::romfs::Index::open(&path).expect("a romfs index")))
    } else {
        Box::new(build_assets::romfs::Folder::new(&path).expect("a romfs folder"))
    }
}

/// `pairs <from> <to> <out>`: the stages `from` and `to` share a place in, both ways, where their keys differ.
fn pairs(args: &[String]) {
    let [from, to, out] = args else { panic!("assets pairs <romfs or index> <romfs or index> <out .pairs.xz>") };
    let (from, to) = (romfs_at(from), romfs_at(to));
    let started = Instant::now();
    let p = build_assets::census::pairs(from.as_ref(), to.as_ref(), build_core::jobs::default_jobs()).expect("pairs");
    let changed: Vec<(u64, u64)> = p.pairs.iter().copied().filter(|(a, b)| a != b).collect();
    let mut xz = Vec::new();
    lzma_rs::xz_compress(&mut &build_assets::pipelines::pairs_bytes(&changed)[..], &mut xz).expect("xz");
    std::fs::write(out, &xz).expect("written");
    println!(
        "{} stages paired ({} the same), {} pairs written; files: {} lined up, {} aligned, {} in one build; {} stages \
         paired twice left out; {:.1} s",
        p.pairs.len(),
        p.pairs.len() - changed.len(),
        changed.len(),
        p.files_paired,
        p.files_aligned,
        p.files_alone,
        p.ambiguous,
        started.elapsed().as_secs_f64()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("pairs") {
        return pairs(&args[1..]);
    }
    let usage = "assets <texts | pipelines <sources> | census | prompts <repository> | finish <repository>> <romfs> <out> [work]";
    let (step, rest) = args.split_first().expect(usage);
    let (extra, rest) = if matches!(step.as_str(), "pipelines" | "finish" | "prompts") {
        let (e, r) = rest.split_first().expect(usage);
        (Some(PathBuf::from(e)), r)
    } else {
        (None, rest)
    };
    let romfs = romfs_at(rest.first().expect(usage));
    let romfs = romfs.as_ref();
    let out = PathBuf::from(rest.get(1).expect(usage));
    let work = rest.get(2).map_or_else(|| out.join(".work"), PathBuf::from);
    let report = Reporter::stdout(Format::Text);
    report.stage(Stage::Finish, step);
    let cache = build_assets::cache::Cache::open(&work);
    let started = Instant::now();
    let result = match step.as_str() {
        "texts" => build_assets::texts::make(romfs, &out.join("texts"), &cache, &report)
            .map(|made| format!("{} languages reworded", made.len())),
        "pipelines" => build_assets::pipelines::ship(&extra.expect(usage), &out, &mut |l| report.log(l))
            .map(|n| format!("{n} pipelines")),
        "census" => build_assets::census::census(romfs, build_core::jobs::default_jobs(), &|f| report.progress(f))
            .and_then(|c| {
                build_core::fsx::write_atomic(&out.join(build_assets::census::FILE), &c.bytes())?;
                for s in &c.skipped {
                    report.log(s.clone());
                }
                Ok(format!("{} programs from {} stages", c.programs.len(), c.stages.len()))
            }),
        "prompts" => {
            let sources = build_assets::prompts::Sources::in_checkout(&extra.expect(usage));
            let options = build_assets::prompts::Options {
                jobs: build_core::jobs::chosen(None, std::env::var("LONGSHOT_JOBS").ok().as_deref()).unwrap_or(1),
                dump: std::env::var_os("PROMPTS_DUMP").map(PathBuf::from),
                ..Default::default()
            };
            build_assets::prompts::make(romfs, &sources, &out.join("prompts"), &cache, &options, &report)
                .map(|m| format!("made {:?}, kept {:?}", m.made, m.kept))
        }
        _ => panic!("{usage}"),
    };
    match result {
        Ok(text) => report.log(format!("{step}: {text} in {:.1} s", started.elapsed().as_secs_f64())),
        Err(e) => {
            report.error(&e);
            std::process::exit(1);
        }
    }
}
