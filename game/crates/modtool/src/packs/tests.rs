use super::*;
use crate::testing::{FakeBuilder, Scratch, toml_of};

fn setup(name: &str) -> (Scratch, FakeBuilder) {
    let s = Scratch::new(name);
    let mut builder = FakeBuilder::new(name);
    s.write("profile/profile.json", r#"{"v":1,"name":"Ordinary","game":"my-copy","version":"v4.3.0","mods":[]}"#);
    builder.profile_dir = Some(s.path().join("profile"));
    builder.output = OutputMode::Json;
    (s, builder)
}
fn run(b: &FakeBuilder, args: &[&str]) -> Value {
    let (r, text) = b.run(args);
    assert!(r.is_ok(), "{args:?}: {text}");
    serde_json::from_str::<Value>(&text).unwrap()["result"].clone()
}

#[test]
fn private_pack_round_trip_and_update_preserve_saves_and_overrides() {
    let (s, mut b) = setup("pack-round-trip");
    let dir = s.path().join("profile");
    let profile = read(&dir.join("profile.json")).unwrap();
    let own = run(&b, &["modpack", "new", "--name", "Race Night"]);
    assert_eq!(own["folder"], "local.race-night");
    let source = resolve(&dir, "local.race-night").unwrap();
    // The builder doing the import is too new for this pack. It can still install it for v4.
    s.write("new/version.json", r#"{"version":"v5.0.0"}"#);
    b.version_dir = Some(s.path().join("new"));
    let mut author = FakeBuilder::new("pack-author");
    author.profile_dir = Some(source.clone());
    author.output = OutputMode::Json;
    s.write("timer/mod.toml",toml_of(r#"{"id":"me/timer","name":"Timer","version":"1.0.0","optionalPermissions":["memory.read"],"dependencies":["longshot < 5.0.0"],"settings":[{"id":"zoom","label":"Zoom","type":"toggle","store":"options"}]}"#));
    run(&author, &["add", s.path().join("timer").to_str().unwrap()]);
    s.write("profile/modpacks/local.race-night/settings/settings.toml", "[\"me/timer\"]\nzoom=true\n");
    let path = s.path().join("race.lsmodpack");
    let filename = path.to_str().unwrap();
    let export = |version: &str| {
        run(
            &b,
            &[
                "modpack",
                "export",
                "local.race-night",
                "--id",
                "me/race",
                "--version",
                version,
                "--out",
                filename,
                "--longshot",
                ">= 4.2.0",
                "--presets",
            ],
        )
    };
    let sent = export("1.0.0");
    assert_eq!(sent["publishable"], false);
    assert_eq!(run(&b, &["modpack", "check", filename])["presets"]["me/timer"]["zoom"], true);
    assert!(b.run(&["modpack", "check", filename, "--check-index"]).0.is_err());
    assert!(content::archive::Archive::open(&path, None).is_err(), "ordinary packages still forbid nested files");
    let preview = run(&b, &["modpack", "plan", filename]);
    assert_eq!(preview["mods"][0]["optional_permissions"], json!(["memory.read"]));
    assert_eq!(preview["mods"][0]["unsafe"], true);
    assert_eq!(preview["update"], false);
    assert_eq!(preview["added"], json!(["me/timer"]));
    assert!(!dir.join("modpacks/me.race").exists());
    assert!(b.run(&["modpack", "install", filename, "--sha256", "stale"]).0.is_err());
    assert!(!dir.join("modpacks/me.race").exists());
    let first = run(&b, &["modpack", "install", filename]);
    assert_eq!(first["origin"]["sha256"], sent["sha256"]);
    assert_eq!(run(&b, &["modpack", "plan", filename])["existing"], json!(["me.race"]));
    let mut player = FakeBuilder::new("pack-player");
    player.profile_dir = Some(dir.join("modpacks/me.race"));
    player.output = OutputMode::Json;
    player.version_dir = b.version_dir.clone();
    assert_eq!(run(&player, &["fits"])["versions"][0]["fits"], false);
    s.write("older/version.json", r#"{"version":"v4.3.0"}"#);
    player.version_dir = Some(s.path().join("older"));
    assert_eq!(run(&player, &["fits"])["versions"][0]["fits"], true);
    let fits = run(&player, &["fits", "--versions", "v4.1.0,v4.2.0,pr-100"]);
    assert_eq!(fits["versions"][0]["fits"], false);
    assert_eq!(fits["versions"][1]["fits"], true);
    assert!(fits["versions"][2]["reason"].as_str().unwrap().contains("built"));
    assert!(b.run(&["modpack", "install", filename]).0.is_err());
    let pack = resolve(&dir, "me.race").unwrap();
    assert!(!pack.join("trust.json").exists());
    let save = s.write("profile/modpacks/me.race/saves/save/0001/slot_01/progress.sav", "fixture");
    s.write("profile/modpacks/me.race/saves/save/.profiles/test/save-work/0001/slot_01/progress.sav", "pending");
    let settings = s.write("profile/modpacks/me.race/settings/settings.toml", "[\"me/timer\"]\nzoom=false\n");
    profile::edit(&pack, |p| {
        p.entry_mut("me/timer").unwrap().set_on(false);
        Ok(())
    })
    .unwrap();
    assert_eq!(run(&b, &["modpack", "plan", filename])["update"], false);
    export("1.1.0");
    assert_eq!(run(&b, &["modpack", "plan", filename])["update"], true);
    assert_eq!(run(&b, &["modpack", "plan", filename, "--copy"])["update"], false);
    assert_eq!(run(&b, &["modpack", "install", filename, "--copy"])["folder"], "me.race-2");
    assert_eq!(run(&b, &["modpack", "plan", filename])["update"], false, "multiple copies need an explicit target");
    assert_eq!(run(&b, &["modpack", "plan", filename, "--pack", "me.race"])["update"], true);
    #[cfg(unix)]
    {
        let unsupported = pack.join("link");
        std::os::unix::fs::symlink(&save, &unsupported).unwrap();
        assert!(b.run(&["modpack", "update", filename, "--pack", "me.race"]).0.is_err());
        assert_eq!(metadata(&pack).unwrap()["origin"]["sha256"], sent["sha256"]);
        assert!(settings.is_file());
        fs::remove_file(unsupported).unwrap();
    }
    let update = run(&b, &["modpack", "update", filename, "--pack", "me.race"]);
    assert_eq!(update["mods"][0]["on"], false);
    assert_eq!(update["saves"], 1);
    assert!(settings.is_file());
    let scopes = ["modstore/global", "modstore/profile/default", "saves/modstore/save/0001/slot_01"];
    for scope in scopes {
        s.write(&format!("profile/modpacks/me.race/{scope}/me~timer+settings.json"), "override");
        s.write(&format!("profile/modpacks/me.race/{scope}/me~timer.json"), "data");
    }
    s.write("profile/modpacks/me.race/mods/extra/my-file", "keep my edits");
    profile::edit(&pack, |p| {
        p.remove("me/timer")?;
        Ok(())
    })
    .unwrap();
    s.write(
        "profile/modpacks/me.race/trust.json",
        r#"{"v":1,"mods":[{"id":"me/timer","from":"old","granted":["memory.read"]}]}"#,
    );
    let reset = run(&b, &["modpack", "reset", "me.race"]);
    assert_eq!(
        read(&Path::new(reset["backup"].as_str().unwrap()).join("mods/extra/my-file")).unwrap(),
        b"keep my edits"
    );
    assert!(!pack.join("mods/extra").exists());
    assert!(profile::Trust::read(&pack).unwrap().granted("me/timer", "old").is_empty());
    for scope in scopes {
        assert!(!pack.join(scope).join("me~timer+settings.json").exists());
        assert_eq!(read(&pack.join(scope).join("me~timer.json")).unwrap(), b"data");
    }
    assert_eq!(reset["mods"][0]["on"], true);
    assert!(!settings.exists());
    assert_eq!(read(&save).unwrap(), b"fixture");
    let mut meta = metadata(&pack).unwrap();
    meta["save_names"] = json!({"slot_01":"Practice"});
    write_json(&pack, &meta).unwrap();
    let fresh = run(&b, &["modpack", "duplicate", "me.race", "--name", "Fresh"]);
    assert!(fresh.get("save_names").is_none());
    let copy = run(&b, &["modpack", "duplicate", "me.race", "--name", "Another", "--with-saves"]);
    assert_eq!(copy["saves"], 1);
    assert_eq!(copy["save_names"], meta["save_names"]);
    assert!(b.run(&["modpack", "remove", "../profile", "--yes"]).0.is_err());
    assert!(b.run(&["modpack", "remove", "me.race"]).0.is_err());
    run(&b, &["modpack", "remove", "me.race", "--yes"]);
    assert!(!pack.exists());
    assert_eq!(profile, read(&dir.join("profile.json")).unwrap());
}

#[test]
fn reject_unknown_fields_duplicate_pins_and_unrelated_tables() {
    let manifest = "v=1\nid='me/a'\nname='A'\nversion='1.0.0'\nlongshot='>= 4'\nsummary=''\ndescription=''\n";
    let pin = format!("[[mods]]\nid='me/timer'\nversion='1.0.0'\nsha256='{}'\n", "a".repeat(64));
    for extra in [
        "unknown=1\n",
        "[[mods]]\nid='me/timer'",
        "[trust]",
        &format!("{pin}{pin}"),
        &format!("{pin}repo='https://example.org/index'"),
    ] {
        assert!(Manifest::parse(format!("{manifest}{extra}").as_bytes(), false).is_err(), "{extra}");
    }
    for id in ["system/video", "lines", "not/listed"] {
        assert!(
            Package::check(
                [
                    ("modpack.toml".into(), format!("{manifest}{pin}").into_bytes()),
                    ("settings.toml".into(), format!("[\"{id}\"]\nspeed=1").into_bytes())
                ]
                .into(),
                false
            )
            .is_err()
        );
    }
}

#[test]
fn failed_staging_leaves_no_install_or_partial_update() {
    let (s, _) = setup("pack-atomic");
    let path = s.path().join("profile/modpacks/local.one");
    let fail = |stage: &Path| {
        fs::write(stage.join("profile.json"), "new").unwrap();
        Err(failed("interrupted"))
    };
    assert!(disk::stage(&path, &[], fail).is_err());
    assert!(!path.exists());
    fs::create_dir(&path).unwrap();
    fs::write(path.join("profile.json"), "old").unwrap();
    assert!(disk::stage(&path, &["profile.json"], fail).is_err());
    assert_eq!(read(&path.join("profile.json")).unwrap(), b"old");
    // The first file has already gone live when the second rename finds no parent.
    assert!(
        disk::stage(&path, &["profile.json", "missing/field"], |stage| {
            fs::write(stage.join("profile.json"), "new").unwrap();
            fs::create_dir(stage.join("missing")).unwrap();
            fs::write(stage.join("missing/field"), "data").unwrap();
            Ok(())
        })
        .is_err()
    );
    assert_eq!(read(&path.join("profile.json")).unwrap(), b"old");
}

#[test]
fn signed_pack_index_rejects_a_changed_list_and_unknown_format() {
    let (sk, key) = repo::tests::keys(7);
    let bytes = serde_json::to_vec(&json!({"v":1,"name":"Example","key":key,"packs":[]})).unwrap();
    let sig = repo::tests::sign(&sk, &bytes);
    assert!(catalog::verified(&bytes, &sig, &key).is_ok());
    let bad = serde_json::to_vec(&json!({"v":2,"name":"Example","key":key,"packs":[]})).unwrap();
    assert!(catalog::verified(&bad, &sig, &key).is_err());
    assert!(catalog::verified(&bad, &repo::tests::sign(&sk, &bad), &key).is_err());
}

#[test]
fn version_record_omits_preview_only_services() {
    let (_, b) = setup("pack-features");
    let info = run(&b, &["version-info"]);
    let names = info["features"].as_array().unwrap();
    assert!(names.iter().any(|f| f == "gfx.world"));
    assert!(!names.iter().any(|f| f == "game.textShown" || f == "camera.override.collide"));
}

#[test]
fn publishing_fields_belong_to_the_export_and_are_checked_before_replacing_a_file() {
    let (s, b) = setup("pack-listing");
    run(&b, &["modpack", "new", "--name", "Draft"]);
    let file = s.path().join("practice.lsmodpack");
    let md = s.write("about.md", "# Practice\n\nTake turns.");
    let args = [
        "modpack",
        "export",
        "local.draft",
        "--name",
        "Practice",
        "--id",
        "me/practice",
        "--version",
        "1.0.0",
        "--description",
        "Take turns",
        "--long-description",
        md.to_str().unwrap(),
        "--out",
        file.to_str().unwrap(),
    ];
    run(&b, &args);
    let row = run(&b, &["modpack", "check", file.to_str().unwrap()]);
    assert_eq!(row["name"], "Practice");
    assert_eq!(row["description"], "Take turns");
    assert_eq!(row["long_description"], "# Practice\n\nTake turns.");
    assert_eq!(run(&b, &["modpack", "list"])["packs"][0]["name"], "Draft");
    let before = read(&file).unwrap();
    for bad in [vec![0xff], vec![b'a'; 65537]] {
        fs::write(&md, bad).unwrap();
        assert!(b.run(&args).0.is_err());
        assert_eq!(read(&file).unwrap(), before);
    }
}
