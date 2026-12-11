//! Resolve with the same versions, API and features as a game, including a release not yet installed.
use super::*;
use crate::handle::resolve::longshot_release;
use api::loader::resolve::{self, Input, ListEntry};
use serde::Deserialize;

#[derive(Deserialize)]
struct Info {
    version: String,
    api: String,
    features: Vec<String>,
    game_build: Option<String>,
}

pub(super) fn current(cx: &BuilderCx<'_>, version: Option<&str>) -> Value {
    let local = cx.version_dir.as_deref().and_then(|dir| {
        let record =
            fs::read(dir.join("version.json")).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        record
            .as_ref()
            .and_then(|r| r["version"].as_str())
            .map(str::to_owned)
            .or_else(|| longshot_release(dir).map(|v| v.to_string()))
    });
    let features = api::services::features::present(
        true,
        api::services::host::Drawn { prompts: true, effects: true, world: true, models: true, programs: true },
    );
    json!({"version":version.or(local.as_deref()).unwrap_or("main"),"api":api::bindings::API_VERSION,"features":features,"game_build":game_files::checks::SUPPORTED_BUILD})
}
pub(super) fn number(s: &str) -> Option<Version> {
    Version::parse(s.trim_start_matches('v'), false)
}

fn reports(a: &Args) -> Result<Vec<Info>> {
    a.values("--version-info").map(|path| serde_json::from_slice(&read(Path::new(path))?).map_err(failed)).collect()
}

fn resolve_list(info: &Info, list: &[ListEntry<'_>], mods: &[ModManifest]) -> Result<Vec<(String, String)>> {
    let api = info.api.split_once('.').ok_or_else(|| failed("expected major.minor"))?;
    let features: Vec<_> = info.features.iter().map(String::as_str).collect();
    let installed: Vec<_> = mods.iter().collect();
    let version = number(&info.version);
    // No release number for a source build. Omit just the Longshot constraints,
    // so dependants of an otherwise compatible mod are not reported as broken.
    let mut unnumbered;
    let installed = if version.is_none() {
        unnumbered = mods.to_vec();
        for m in &mut unnumbered {
            m.dependencies.retain(|d| !d.is_longshot());
        }
        unnumbered.iter().collect()
    } else {
        installed
    };
    let input = Input {
        installed: &installed,
        list,
        longshot: version.unwrap_or(Version::new(65535, 65535, 65535)),
        api: (api.0.parse().map_err(failed)?, api.1.parse().map_err(failed)?),
        game_build: info.game_build.as_deref(),
        features: Some(&features),
    };
    Ok(resolve::resolve(&input)
        .off
        .into_iter()
        .map(|o| {
            (
                o.id.clone(),
                format!("{}: {} {}", o.id, o.reason.text(), o.other.unwrap_or_default()).trim_end().to_owned(),
            )
        })
        .collect())
}

pub(super) fn validate(cx: &BuilderCx<'_>, m: &Manifest, mods: &[ModManifest], a: &Args) -> Result<()> {
    let mut infos = reports(a)?;
    let range = format::range(&m.longshot)?;
    infos.retain(|i| number(&i.version).is_none_or(|v| range.takes(v)));
    // The index may have no release records yet. Only the index fallback asks the
    // checking builder about its own API. A file can target a different installation.
    if infos.is_empty() && a.value("--mod-dir").is_some() && a.value("--version-info").is_none() {
        infos.push(serde_json::from_value(current(cx, None)).map_err(failed)?);
    }
    let rows: Vec<_> =
        m.mods.iter().map(|p| ListEntry { id: &p.id, version: Some(&p.version), enabled: p.on }).collect();
    let installed: Vec<_> = mods.iter().collect();
    if let Some(off) = resolve::resolve_set(&installed, &rows).off.first() {
        return Err(failed(format!("{}: {} {}", off.id, off.reason.text(), off.other.as_deref().unwrap_or(""))));
    }
    for info in infos {
        if let Some((_, reason)) = resolve_list(&info, &rows, mods)?.first() {
            return Err(failed(format!("{}: {reason}", info.version)));
        }
    }
    Ok(())
}

pub(super) fn check(cx: &BuilderCx<'_>, p: &Package, a: &Args) -> Result<()> {
    let mut mods = Vec::new();
    for pin in &p.manifest.mods {
        let m = if let Some(m) = p.bundled.get(&pin.id) {
            m.clone()
        } else if let Some(root) = a.value("--mod-dir") {
            let path = Path::new(root).join(&pin.id).join(&pin.version).join("mod.toml");
            api::manifest::parse_toml(&read(&path)?, api::manifest::Reader::Player).map_err(failed)?
        } else {
            let e = Entry::new(&pin.id, &pin.pin(), pin.on);
            let Ok(files) = profile::files_of(cx, Path::new(""), &e) else { continue };
            profile::manifest_of(&files)?
        };
        if m.id != pin.id || m.version.to_string() != pin.version {
            return Err(failed(format!("{} does not match its pin", pin.id)));
        }
        p.validate_member(&m)?;
        mods.push(m);
    }
    if mods.len() == p.manifest.mods.len() {
        validate(cx, &p.manifest, &mods, a)?;
    }
    Ok(())
}

pub(super) fn fits(cx: &BuilderCx<'_>, dir: &Path, a: &Args, words: &[String]) -> Result<Value> {
    let profile = Profile::read(dir)?;
    let mut mods = Vec::new();
    let mut names = Vec::new();
    for e in profile.mods().iter().filter(|e| e.on()) {
        names.push(e.id());
        if let Ok(m) = profile::files_of(cx, dir, e).and_then(|f| profile::manifest_of(&f)) {
            mods.push(m)
        }
    }
    let list: Vec<_> = names.iter().map(|n| ListEntry { id: n, enabled: true, version: None }).collect();
    let path = dir.join("release/modpack.toml");
    let range = if parent(dir).is_some() && path.is_file() {
        Some(Manifest::parse(&read(&path)?, false)?.longshot)
    } else {
        None
    };
    let infos = reports(a)?;
    let local: Info = serde_json::from_value(current(cx, None)).map_err(failed)?;
    let mut versions: Vec<_> =
        a.values("--versions").flat_map(|v| v.split(',')).chain(words.iter().map(String::as_str)).collect();
    if versions.is_empty() {
        versions.extend(infos.iter().map(|i| i.version.as_str()));
    }
    if versions.is_empty() {
        versions.push(&local.version);
    }
    let mut results = Vec::new();
    for v in versions {
        let info =
            infos.iter().find(|i| i.version == v || number(v).is_some() && number(&i.version) == number(v)).or_else(
                || (v == local.version || number(v).is_some() && number(v) == number(&local.version)).then_some(&local),
            );
        let mut reason = String::new();
        let mut fits = true;
        if let (Some(s), Some(n)) = (&range, number(v))
            && !format::range(s)?.takes(n)
        {
            fits = false;
            reason = format!("Needs Longshot {s}");
        } else if let Some(i) = info {
            if let Some((_, why)) = resolve_list(i, &list, &mods)?.first() {
                fits = false;
                reason = why.clone();
            }
        } else if number(v).is_none() {
            reason = "Cannot be checked until built".into();
        }
        results.push(json!({"version":v,"fits":fits,"reason":reason}));
    }
    Ok(json!({"versions":results}))
}
