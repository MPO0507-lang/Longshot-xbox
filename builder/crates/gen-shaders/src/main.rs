//! `gen-shaders`: Longshot's own shaders compiled, or checked (the `gen_shaders` library; `mise run shaders`).

use gen_shaders::Set;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: gen-shaders [all|fsr3|host|builtin|mods] [--check] [--pinned] [--glslang <exe>]
                   [--spirv-val <exe>] [--root <tree>] [--out <folder>]

  all (the default)  every set, then gen/shaders/STAMP; nothing is written when STAMP says the outputs are current
  --check            compile twice and compare, writing nothing (so not with --out, which would do nothing)
  --glslang          glslang's program (default: the PATH's glslangValidator, then glslang)
  --pinned           without --glslang: only the version tools.lock pins (LONGSHOT_GLSLANG, the tree's
                     toolchain/glslang, the PATH's); none: exit status 3
  --spirv-val        with --check: validate each FSR 3.1 module with it
  --root             the tree (default: the current folder)
  --out              the tree read as it is, everything written under this folder instead: its own STAMP and lock, and
                     nothing made or changed in the tree. For a tree that cannot be written (a read-only checkout): the
                     folder is apart from the tree's gen, gpu/vk/shaders and gpu/vk/host_shaders (its target/ will do)
                     and belongs to that tree (gen/shaders/OWNER says which), and a build of
                     the game from the tree still needs the shaders in the tree itself. A folder is asked whether it can
                     hold a file: a tree whose folders answer yes but whose files are marked read-only (Windows) is not
                     found this way, and its run fails where it fails without --out";

/// `--pinned`'s exit status when there is none.
const NO_PINNED: u8 = 3;

fn main() -> ExitCode {
    let (mut sets, mut check, mut only_pinned) = (Set::ALL.to_vec(), false, false);
    let (mut glslang, mut spirv_val, mut root, mut out) = (None, None, PathBuf::from("."), None);
    // (an argument that is not UTF-8 is a usage error, not a panic: a path on this system can hold bytes that no
    //  string of this program can spell)
    let mut args = std::env::args_os().skip(1).map(|arg| {
        arg.into_string().unwrap_or_else(|bad| usage(&format!("{}: not a UTF-8 argument", bad.to_string_lossy())))
    });
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage(&format!("{arg} needs a value")));
        match arg.as_str() {
            "all" => sets = Set::ALL.to_vec(),
            "--check" => check = true,
            "--pinned" => only_pinned = true,
            "--glslang" => glslang = Some(value()),
            "--spirv-val" => spirv_val = Some(value()),
            "--root" => root = value().into(),
            "--out" => out = Some(PathBuf::from(value())),
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            name => match Set::ALL.into_iter().find(|s| s.name() == name) {
                Some(set) => sets = vec![set],
                None => usage(&format!("{name}: no such set or option")),
            },
        }
    }
    let program = |name: &str| gen_shaders::on_path(name).unwrap_or_else(|| usage(&format!("no program {name}")));
    // (said here, before a glslang is looked for: a flag conflict is a usage error, not a toolchain failure)
    if check && out.is_some() {
        usage("--check writes nothing, so it takes no --out folder");
    }
    let glslang = match (glslang, only_pinned) {
        (Some(name), _) => program(&name),
        (None, true) => match gen_shaders::pinned(&root) {
            Some(g) => g,
            None => {
                let version = gen_shaders::pinned_version(&root).unwrap_or_else(|| "in tools.lock".into());
                eprintln!("gen-shaders: no glslang {version} (mise run tools)");
                return ExitCode::from(NO_PINNED);
            }
        },
        (None, false) => gen_shaders::any_glslang()
            .unwrap_or_else(|| usage("glslang not found; pass --glslang with its executable path")),
    };
    match run(&root, out.as_deref(), &glslang, &sets, check, spirv_val.map(|v| program(&v)).as_deref()) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("gen-shaders: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    root: &Path,
    out: Option<&Path>,
    glslang: &Path,
    sets: &[Set],
    check: bool,
    spirv_val: Option<&Path>,
) -> Result<String, String> {
    if check {
        // (`--check` and `--out` together is refused by `main` before a glslang is even looked for)
        let n = gen_shaders::check(root, glslang, sets, spirv_val)?;
        return Ok(format!("{n} shaders compile, the same bytes twice"));
    }
    // (`--out`: the tree read as it is, and the outputs, STAMP and lock kept under a folder of the caller's)
    let (n, to) = match out {
        Some(out) => (gen_shaders::make_into(out, root, glslang, sets)?, Some(out)),
        None => (gen_shaders::make(root, glslang, sets)?, None),
    };
    let to = to.map_or_else(String::new, |t| format!(" under {}", t.display()));
    Ok(match n {
        0 => format!("gen/shaders: current (STAMP){to}"),
        n => format!("wrote {n} shaders{to}"),
    })
}

fn usage(why: &str) -> ! {
    eprintln!("gen-shaders: {why}\n{USAGE}");
    std::process::exit(2)
}
