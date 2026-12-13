//! No file of the tree names the game's title: docs, comments, identifiers, log lines, tests and strings say "the
//! game", and no path carries it. The title's words are spelled in pieces here so this file does not name them. The
//! exceptions are the few places that must name it, each with its reason (ALLOWED_FILES, NAMED_ENTRIES, allowed_spans).
use regex::Regex;
use repo_checks::{read, root, tracked};

const O: &str = concat!("Ocar", "ina");
const Z: &str = concat!("Zel", "da");

/// Whole files that name it, and why.
const ALLOWED_FILES: [(&str, &str); 12] = [
    ("README.md", "the trademark notice names the game's owner's marks"),
    ("website/src/lib/public-copy.ts", "the website's scrubber: it finds the title in forge text to replace it"),
    ("website/tests/public-copy.test.ts", "the scrubber's tests feed it the title"),
    ("website/tests/publication.test.ts", "the site check's test feeds it the title, to see it rejected"),
    ("builder/crates/game-files/src/title.rs", "the game's own name by title id, for the window's title"),
    ("game/mods/cheats/mod.toml", "the cheats' item and song names, as the game shows them to the player"),
    ("game/mods/cheats/debug.json", "the Debug tools' item and song names, as the game shows them to the player"),
    ("docs/user/images/guide/manifest.json", "the guide shots' sources: each file's path and hash at a past revision"),
    (
        "game/crates/progress/data/catalogue.tsv",
        "the Progress catalogue's tests and effects read and write the game's own flags, by the names the game gives them",
    ),
    (
        "game/crates/progress/strings/en.json",
        "the Progress lines' texts: the game's characters and items, as the game shows them to the player",
    ),
    ("game/crates/progress/strings/fr.json", "the same texts in French"),
    (
        "game/modapi/flag-names.tsv",
        "the game's own flag names (some name the princess), and a save editor's repository in its credits",
    ),
];

const SKIP_DIRS: [&str; 9] =
    [".git", ".jj", "third_party", "node_modules", "target", "work", ".venv", "dist", "__pycache__"];

/// The menu's table keys its texts by the English the mods declare, and three of those labels name the title as the
/// cheats mod names its items. Each such entry — its label and its text — is blanked before the table is scanned;
/// everything else in the table is still checked.
const NAMED_ENTRIES: (&str, [&str; 3]) = (
    "game/mods/menu/strings/",
    [concat!("Ocar", "ina", " of Time"), concat!("Zel", "da", "'s Letter"), concat!("Zel", "da", "'s Lullaby")],
);

/// One top-level property of a JSON object: its decoded key, and the span from its opening quote through the end of
/// its value.
struct Property {
    key: String,
    start: usize,
    end: usize,
}

/// The top-level properties of a JSON object, read by tokens: a key's escapes are decoded, and a value is taken whole
/// (a string's escapes respected, an object's or array's brackets counted).
fn properties(text: &str) -> Vec<Property> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    skip_ws(b, &mut i);
    if b.get(i) != Some(&b'{') {
        return out;
    }
    i += 1;
    loop {
        skip_ws(b, &mut i);
        if b.get(i) != Some(&b'"') {
            break;
        }
        let start = i;
        let key_end = string_end(text, i);
        let key = serde_json::from_str::<String>(&text[i..key_end]).unwrap_or_default();
        i = key_end;
        skip_ws(b, &mut i);
        if b.get(i) != Some(&b':') {
            break;
        }
        i += 1;
        skip_ws(b, &mut i);
        let end = value_end(text, i);
        out.push(Property { key, start, end });
        i = end;
        skip_ws(b, &mut i);
        if b.get(i) == Some(&b',') {
            i += 1;
            continue;
        }
        break;
    }
    out
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

/// The byte just past the string literal opening at `at`, its escapes read.
fn string_end(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    let mut i = at + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

/// The byte just past the value starting at `at`, a nested object or array taken whole.
fn value_end(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    match b.get(at) {
        Some(b'"') => string_end(text, at),
        Some(b'{') | Some(b'[') => {
            let mut depth = 0usize;
            let mut i = at;
            while i < b.len() {
                match b[i] {
                    b'"' => {
                        i = string_end(text, i);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return i + 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            b.len()
        }
        _ => {
            let mut i = at;
            while i < b.len() && b[i] != b',' && b[i] != b'}' && b[i] != b']' && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            i
        }
    }
}

/// The text with those entries blanked, lines kept so the number a hit reports still holds. The properties are walked
/// as tokens and their keys decoded first, so a longer key that ends in one of them, a formatter's spacing or an
/// escaped quote cannot hide an entry from the scan or blank a neighbour.
fn without_named_entries(rel: &str, text: &str) -> String {
    let (folder, names) = NAMED_ENTRIES;
    if !rel.starts_with(folder) {
        return text.to_owned();
    }
    let Ok(table) = serde_json::from_str::<serde_json::Value>(text) else { return text.to_owned() };
    if !table.is_object() {
        return text.to_owned();
    }
    let mut out = text.as_bytes().to_vec();
    for p in properties(text) {
        if !names.contains(&p.key.as_str()) {
            continue;
        }
        let end = p.end.min(out.len());
        for b in &mut out[p.start..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// Spans allowed anywhere: names that are not ours to change.
fn allowed_spans() -> Regex {
    let z = Z.to_lowercase();
    Regex::new(
        &[
            r"o{2}t-save-backups".to_owned(), // (the old save script's backup folder, on players' disks)
            r"o{2}t-recomp".to_owned(),       // (an upstream project's name)
            r"O{2}T-SW2SE".to_owned(),        // (a save editor's repository, credited for flag names)
            r"o{2}t-gather-fix".to_owned(),   // (a contributor's fork's branch)
            format!(r"{z}-o{{2}}t-oz"),       // (RenoDX's mod for the game: its folder in RenoDX's repository)
            format!(r"{z}-totk"),             // (another port's folder, TOTKPort)
            format!(r"{z}o{{2}}tr"),          // (a reviewer's handle)
            r"EvilO{2}T".to_owned(),          // (a contributor's handle)
            format!(r"NV_USen_Custom_{Z}\w*"), // (the game's voice files' names)
            format!(r"Item_\w*{Z}\w*"),       // (the game's item keys)
            format!(r"{z}sLullaby"),          // (the song's name in the Mod API)
            format!(r"{Z}'s Lullaby"),        // (that song as the game names it)
            format!(r"{Z} \(Outfits\)"),      // (a mod's own name, in a contributed pipeline list's settings)
            r"GONE\((?:HOS|RX_VK)_O{2}T\w*".to_owned(), // (switches gone: kept so a player who still sets one is told)
            r"`HOS_O{2}T_[A-Z_*]*`".to_owned(), // (those switches in switches.md's list of the gone ones)
        ]
        .join("|"),
    )
    .unwrap()
}

struct Title {
    words: Regex,
    initials: Regex,
    allowed: Regex,
}

impl Title {
    fn new() -> Title {
        Title {
            words: Regex::new(&format!(r"(?i:{O}\s+of\s+time)|(?i:{Z})")).unwrap(),
            initials: Regex::new(r"o{2}t|O{2}T|O[o]t|O[o]T").unwrap(),
            allowed: allowed_spans(),
        }
    }

    /// "file:line: text" of each naming of the title in `text` (the initials as a word or an identifier's part: no
    /// letter or digit before, no lower-case letter or digit after).
    fn hits(&self, rel: &str, text: &str) -> Vec<String> {
        let text = self.allowed.replace_all(text, "");
        let b = text.as_bytes();
        let mut at: Vec<(usize, &str)> = self.words.find_iter(&text).map(|m| (m.start(), m.as_str())).collect();
        for m in self.initials.find_iter(&text) {
            let before = m.start().checked_sub(1).map(|i| b[i]);
            let after = b.get(m.end()).copied();
            if !before.is_some_and(|c| c.is_ascii_alphanumeric())
                && !after.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            {
                at.push((m.start(), m.as_str()));
            }
        }
        at.sort();
        at.into_iter().map(|(i, s)| format!("{rel}:{}: {s}", text[..i].matches('\n').count() + 1)).collect()
    }
}

#[test]
fn pattern() {
    let t = Title::new();
    let named = [
        format!("{O} of Time"),
        format!("{O}  of  time"),
        Z.to_owned(),
        Z.to_uppercase(),
        concat!("o", "ot_state").into(),
        concat!("hos_", "o", "ot_x").into(),
        concat!("HOS_", "O", "OT_X").into(),
        concat!("O", "otGame").into(),
        concat!("O", "oT's").into(),
        concat!("crates/", "o", "ot/src").into(),
        concat!("control: o", "ot").into(),
    ];
    for text in named {
        assert!(!t.hits("x", &text).is_empty(), "{text}");
    }
    for text in [
        "root",
        "boot_save",
        "foot",
        "Hookshot",
        "shoot",
        "Boot",
        "BOOT_X",
        "ocarina",
        "the game",
        concat!("EvilO", "OT"),
        concat!("o", "ot-save-backups"),
    ] {
        assert!(t.hits("x", text).is_empty(), "{text}");
    }
}

#[test]
fn no_file_names_the_title() {
    let t = Title::new();
    let files: Vec<String> = tracked().into_iter().filter(|f| !f.split('/').any(|c| SKIP_DIRS.contains(&c))).collect();
    assert!(files.len() > 1000);
    let mut found = Vec::new();
    for rel in &files {
        found.extend(t.hits(rel, rel));
        if ALLOWED_FILES.iter().any(|(f, _)| f == rel) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root().join(rel)) else { continue };
        found.extend(t.hits(rel, &without_named_entries(rel, &text)));
    }
    assert!(
        found.is_empty(),
        "say \"the game\" (or name the game's things neutrally), or add an exception with its reason:\n{}",
        found.join("\n")
    );
}

#[test]
fn allowed_files_exist() {
    let missing: Vec<&str> = ALLOWED_FILES.iter().map(|(f, _)| *f).filter(|f| !root().join(f).is_file()).collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn named_entries_exist() {
    let (folder, names) = NAMED_ENTRIES;
    let tables: Vec<String> = tracked().into_iter().filter(|f| f.starts_with(folder)).collect();
    assert_eq!(tables.len(), 13, "the menu's tables: {tables:?}");
    for table in &tables {
        let text = read(table);
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{table}: {e}"));
        let entries = parsed.as_object().unwrap_or_else(|| panic!("{table}: not an object"));
        for name in names {
            assert!(entries.contains_key(name), "{table} has no {name} entry");
        }
    }
}

/// The exception follows the tokens, not a spelling: another spacing, or an escaped quote in the value, still leaves
/// the entry out of the scan, and a neighbour that names the title is still found.
#[test]
fn the_exception_keeps_its_formatting_out_of_it() {
    let rel = "game/mods/menu/strings/xx.json";
    let t = Title::new();
    let letter = format!("\"{Z}'s Letter\"");
    let tight = format!("{{{letter}:\"x\",\"Neighbour\":\"{Z}\"}}");
    let masked = without_named_entries(rel, &tight);
    assert!(!t.hits(rel, &masked).is_empty(), "{masked}");
    let escaped = format!("{{{letter} : \"say \\\"{Z}\\\"\", \"Neighbour\": \"the game\"}}");
    assert!(t.hits(rel, &without_named_entries(rel, &escaped)).is_empty());
    let elsewhere = format!("{{{letter}: \"{Z}\"}}");
    assert_eq!(without_named_entries("docs/x.md", &elsewhere), elsewhere);
}

/// F12: the exception is the table's own top-level entry, not a label seen anywhere in the text. The tables do hold
/// these labels, so a mask that searched the text for the quoted label found a second spelling of it under another
/// property as well, blanked that one, and hid a hit; only the top-level entry is blanked here.
#[test]
fn the_exception_is_the_tables_own_entry() {
    let rel = "game/mods/menu/strings/xx.json";
    let t = Title::new();
    let twice = format!("{{\"{Z}'s Letter\": \"the {Z} of the story\", \"Note\": {{\"{Z}'s Letter\": \"{Z}\"}}}}");
    let masked = without_named_entries(rel, &twice);
    assert!(!t.hits(rel, &masked).is_empty(), "{twice} -> {masked}");
}

/// F12: an entry is blanked whole, whatever its value is. A value that is an object or an array is still the entry's,
/// so the scan must not report the title from inside it. This fails with the mask that blanked only a value opening
/// with a quote: that one left these in the scan.
#[test]
fn the_exception_takes_its_value_whole() {
    let rel = "game/mods/menu/strings/xx.json";
    let t = Title::new();
    let object = format!("{{\"Note\": \"none\", \"{Z}'s Letter\": {{\"x\": \"{Z}\"}}}}");
    assert!(t.hits(rel, &without_named_entries(rel, &object)).is_empty(), "{object}");
    let array = format!("{{\"{Z}'s Letter\": [\"{Z}\"]}}");
    assert!(t.hits(rel, &without_named_entries(rel, &array)).is_empty(), "{array}");
}
