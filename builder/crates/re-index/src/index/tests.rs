//! Each query over the index of the small synthetic image (no game: crate::testkit).

use super::*;
use crate::testkit::{BUILD_ID, F1, F2, HELLO, VTABLE, fixture, scratch, write_image};

/// The fixture's image written under `name`'s scratch folder and its index made beside it: the scratch folder, the
/// index's root.
fn indexed(name: &str) -> (PathBuf, PathBuf) {
    let d = scratch(&format!("index-{name}"));
    let image_dir = d.join("image");
    write_image(&image_dir);
    let (image, plan) = fixture();
    let digest = image_digest(&image_dir).unwrap();
    let root = d.join("re");
    std::fs::create_dir_all(&root).unwrap();
    let made = make(&image, &plan, &image_dir, &digest, &root).unwrap();
    assert_eq!(made.dir, root.join(&BUILD_ID[..16]));
    assert_eq!(made.build, BUILD_ID);
    (d, root)
}

fn rows(a: &Answer) -> &[Row] {
    match a {
        Answer::Rows(r) => r,
        other => panic!("not rows: {other:?}"),
    }
}

fn get<'a>(row: &'a Row, key: &str) -> &'a Value {
    &row.iter().find(|(k, _)| *k == key).unwrap_or_else(|| panic!("no {key} in {row:?}")).1
}

#[test]
fn an_index_is_made_whole_and_named_current() {
    let (d, root) = indexed("made");
    assert_eq!(std::fs::read_to_string(root.join(CURRENT)).unwrap(), &BUILD_ID[..16]);
    let ix = Index::current(&root).unwrap();
    let meta = ix.meta();
    assert_eq!(meta["re_index"], FORMAT);
    assert_eq!(meta["build"], BUILD_ID);
    assert_eq!(meta["notice"], NOTICE);
    assert_eq!(meta["image_sha256"], image_digest(&d.join("image")).unwrap());
    assert_eq!(meta["counts"]["functions"], 2);
    let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 2, "the index and current, no part left: {left:?}");
    // (made again: replaced)
    let (image, plan) = fixture();
    let digest = image_digest(&d.join("image")).unwrap();
    make(&image, &plan, &d.join("image"), &digest, &root).unwrap();
    assert!(Index::current(&root).is_ok());
    assert!(Index::current(&d).unwrap_err().contains("no index yet"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_function_is_named_by_export_or_address() {
    let (d, root) = indexed("names");
    let ix = Index::current(&root).unwrap();
    assert_eq!(ix.function("nnMain").unwrap(), F2);
    assert_eq!(ix.function("f_80001000").unwrap(), F1);
    assert_eq!(ix.function("0x80001000").unwrap(), F1);
    assert_eq!(ix.function("80001000").unwrap(), F1);
    assert_eq!(ix.function("80001004").unwrap_err(), "80001004: not an entry; it is inside f_80001000");
    assert_eq!(ix.function("80000000").unwrap_err(), "80000000: no function of the lift starts there");
    assert_eq!(ix.function("nothing").unwrap_err(), "nothing: no function or export of that name");
    assert_eq!(ix.name(F2).unwrap(), "nnMain");
    assert_eq!(ix.name(F1).unwrap(), "f_80001000");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn fn_says_what_the_function_does() {
    let (d, root) = indexed("fn");
    let ix = Index::current(&root).unwrap();
    let a = ix.function_info(F1).unwrap();
    let j = a.json();
    assert_eq!(j["function"], "f_80001000");
    assert_eq!(j["instructions"], 10);
    assert_eq!(j["module"], "main");
    assert_eq!(j["runs"], "80001000-80001028");
    assert_eq!(j["callers"], 0);
    assert_eq!(
        j["calls"],
        json!([{"kind": "bl", "target": "nnMain", "slot": null}, {"kind": "vcall", "target": null, "slot": "30"}])
    );
    assert_eq!(j["strings"], json!([{"addr": format!("{HELLO:x}"), "text": "Hello"}]));
    assert_eq!(j["in_tables"], json!([{"table": format!("{VTABLE:x}"), "slot": "0"}]));
    let text = a.text();
    assert!(text.contains(&"function: f_80001000".to_string()), "{text:?}");
    assert!(text.contains(&"  kind=bl target=nnMain".to_string()), "{text:?}");
    assert!(text.contains(&"  kind=vcall slot=30".to_string()), "{text:?}");
    assert_eq!(ix.function_info(F2).unwrap().json()["callers"], 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn callers_and_callees() {
    let (d, root) = indexed("calls");
    let ix = Index::current(&root).unwrap();
    let up = ix.calls(F2, true, 1).unwrap();
    assert_eq!(
        up.json(),
        json!([{"depth": 1, "function": "f_80001000", "from": "nnMain", "pc": "80001008", "kind": "bl"}])
    );
    assert_eq!(up.text(), ["depth=1  function=f_80001000  from=nnMain  pc=80001008  kind=bl"]);
    let down = ix.calls(F1, false, 3).unwrap();
    let r = rows(&down);
    assert_eq!(r.len(), 2, "{r:?}");
    assert_eq!(get(&r[0], "function"), "nnMain");
    assert_eq!(get(&r[1], "kind"), "vcall slot 30");
    assert!(get(&r[1], "function").is_null());
    assert_eq!(ix.calls(F1, true, 2).unwrap().text(), ["(none)"]);
    assert!(rows(&ix.calls(F1, false, 0).unwrap()).is_empty(), "depth 0: nothing");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn xrefs_of_a_string_and_of_a_function() {
    let (d, root) = indexed("xrefs");
    let ix = Index::current(&root).unwrap();
    assert_eq!(ix.xrefs(HELLO).unwrap().json(), json!([{"kind": "addr", "function": "f_80001000", "pc": "80001004"}]));
    assert_eq!(
        ix.xrefs(F2).unwrap().json(),
        json!([
            {"kind": "bl", "function": "f_80001000", "pc": "80001008"},
            {"kind": "pointer", "addr": "80002108", "table": format!("{VTABLE:x}"), "slot": "8"},
        ])
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn strings_by_text_and_by_regex() {
    let (d, root) = indexed("strings");
    let ix = Index::current(&root).unwrap();
    let want = json!([{"addr": format!("{HELLO:x}"), "text": "Hello", "functions": ["f_80001000"]}]);
    assert_eq!(ix.strings("ell", false).unwrap().json(), want);
    assert_eq!(ix.strings("^H.l+o$", true).unwrap().json(), want);
    assert_eq!(ix.strings("^H.l+o$", false).unwrap().json(), json!([]), "not a regex without --regex");
    assert!(ix.strings("(", true).is_err());
    assert_eq!(ix.strings("ell", false).unwrap().text(), ["addr=80002010  text=\"Hello\"  functions=[f_80001000]"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn constants_of_each_kind() {
    let (d, root) = indexed("consts");
    let ix = Index::current(&root).unwrap();
    assert_eq!(
        ix.constants("0x123").unwrap().json(),
        json!([{"function": "f_80001000", "pc": "80001020", "kind": "imm", "bits": "123", "as": "291"}])
    );
    assert_eq!(ix.constants("291").unwrap().json(), ix.constants("0x123").unwrap().json());
    let one = ix.constants("1065353216").unwrap();
    let kinds: Vec<&Value> = rows(&one).iter().map(|r| get(r, "kind")).collect();
    assert_eq!(kinds, [&json!("mov"), &json!("fimm")]);
    assert!(rows(&ix.constants("-1").unwrap()).is_empty());
    assert!(ix.constants("x").is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_vtable_and_a_functions_slots() {
    let (d, root) = indexed("vtable");
    let ix = Index::current(&root).unwrap();
    assert_eq!(
        ix.vtable(VTABLE).unwrap().json(),
        json!([
            {"slot": "0", "addr": "80002100", "function": "f_80001000"},
            {"slot": "8", "addr": "80002108", "function": "nnMain"},
        ])
    );
    assert_eq!(rows(&ix.vtable(VTABLE + 8).unwrap()).len(), 1, "from the address on");
    assert_eq!(ix.vtable(VTABLE - 8).unwrap_err(), "800020f8: no function pointer there");
    assert_eq!(ix.vslot(F2).unwrap().json(), json!([{"table": "80002100", "slot": "8", "vcalls_of_slot": 0}]));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn dis_names_targets_and_strings_and_checks_the_image() {
    let (d, root) = indexed("dis");
    let ix = Index::current(&root).unwrap();
    let Answer::Lines(lines) = ix.disassembly(F1).unwrap() else { panic!("lines") };
    assert_eq!(lines.len(), 10, "{lines:?}");
    assert!(
        lines[1].starts_with("80001004  91004000  add ") && lines[1].ends_with("  ; 80002010 \"Hello\""),
        "{lines:?}"
    );
    assert!(lines[2].ends_with("-> 80001100 <nnMain>"), "{lines:?}");
    // (another image where the index's was: refused)
    let bin = d.join("image/image.bin");
    let mut bytes = std::fs::read(&bin).unwrap();
    bytes[0x1100] ^= 1;
    std::fs::write(&bin, bytes).unwrap();
    assert!(ix.disassembly(F1).unwrap_err().contains("not the image the index was made of"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_facts_folder_without_index_json_is_read_but_has_no_image() {
    let d = scratch("index-bare");
    let (image, plan) = fixture();
    facts::write(&image, &plan, &d).unwrap();
    let ix = Index::open(&d).unwrap();
    assert!(ix.meta().is_null());
    assert_eq!(ix.function("nnMain").unwrap(), F2);
    assert!(ix.disassembly(F1).unwrap_err().contains("names no image"));
    assert!(Index::open(&d.join("nothing")).unwrap_err().contains("no index there"));
    std::fs::write(d.join(META), r#"{"re_index": 99}"#).unwrap();
    assert!(Index::open(&d).unwrap_err().contains("another format"));
    std::fs::write(d.join(META), "{}").unwrap();
    assert!(Index::open(&d).unwrap_err().contains("another format"), "no format: another's");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_damaged_file_is_named() {
    let d = scratch("index-damaged");
    let (image, plan) = fixture();
    facts::write(&image, &plan, &d).unwrap();
    std::fs::write(d.join("calls.tsv"), "80001000\t80001008\tbl\t80001100\t0\nnot a line\n").unwrap();
    let ix = Index::open(&d).unwrap();
    assert_eq!(ix.calls(F2, true, 1).unwrap_err(), "calls.tsv, line 2: not the facts' format: index again");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn addresses_and_numbers() {
    assert_eq!(address("0x80001000").unwrap(), F1);
    assert_eq!(address("f_80001000").unwrap(), F1);
    assert_eq!(address("80001000").unwrap(), F1);
    assert!(address("zz").is_err());
    assert_eq!(number("291").unwrap(), 291);
    assert_eq!(number("0x123").unwrap(), 291);
    assert_eq!(number("-0x10").unwrap(), -16);
    assert!(number("12a").is_err());
}
