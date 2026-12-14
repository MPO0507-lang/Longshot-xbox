//! `content.talk`: a conversation as data. Its checks, and what is made of it: an event flow of the mod's own
//! ([`crate::flow`]), the message file its texts are in, the rows that name its events, and what the character's schedule
//! says happens when Link talks to it or comes near (`EventEntry`).
//!
//! What the game does is read from its own 240 talks: an `OnPlayerTalk` of a schedule names an event setting, a row of
//! `EventSetting`, which names a flow's entry point; the flow starts with the sub-flow `InitTalk` (they turn to each
//! other, the camera goes to them) and shows each text with the action `EventTalk`. The row of `GameAnalyzedEventInfo`
//! lists every flow the entry point reaches through its sub-flows, which is what the game's 2,037 rows hold, each one.

use std::collections::VecDeque;

use super::declare::{cond_flag_ok, kit_names, names_a_word, own_actor};
use super::outputs::{Game, OutputError, json_str};
use super::{Content, Decl, ID, Kind, cut, str_field};
use crate::flow::{Actor, Event, Flow, NONE, Params, Value};
use crate::json::Json;

type R<T = ()> = Result<T, String>;

macro_rules! bail {
    ($($t:tt)*) => { return Err(format!($($t)*)) };
}

/// Nodes of one conversation, at most.
const NODES: usize = 256;
/// Choices of one text, at most: the game's message box has four.
const CHOICES: usize = 4;
/// The seconds a near text stays, when left out (the game's 180 frames).
const NEAR_SECONDS: f64 = 6.0;

/// A node's verbs: each node has one.
const VERBS: [&str; 9] = ["say", "if", "set", "add", "give", "take", "rupees", "play", "wait"];
/// A sub-flow of the game's, as a node.
const CALL: &str = "call";

/// The mod's talk of an actor of its own, if it has one.
pub(super) fn talk_of<'c>(c: &'c Content, actor: &str) -> Option<&'c Decl> {
    c.decls.iter().find(|e| e.kind == Kind::Talk && str_field(&e.json, "actor") == Some(actor))
}

/// The message file a talk's texts are in.
pub(super) fn message_file(e: &Decl) -> String {
    format!("EventFlowMsg/{}.msbt", e.name)
}

fn nodes(d: &Json) -> &[(String, Json)] {
    d.get("nodes").and_then(Json::as_object).unwrap_or_default()
}

fn choices(node: &Json) -> &[Json] {
    node.get("choices").and_then(Json::as_array).unwrap_or_default()
}

/// The animations a talk names, its texts' (`animation`) and its `play` nodes', each once, in the nodes' order.
pub(super) fn clips(d: &Json) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for (_, node) in nodes(d) {
        for key in ["animation", "play"] {
            if let Some(name) = str_field(node, key).filter(|n| !out.contains(n)) {
                out.push(name);
            }
        }
    }
    out
}

/// Whether a node says a near text (`near: { say }`).
fn near(d: &Json) -> Option<&Json> {
    d.get("near")
}

// ---- the checks

fn only(d: &Json, known: &[&str], what: &str) -> R {
    for (k, _) in d.as_object().unwrap_or_default() {
        if !known.contains(&k.as_str()) {
            bail!("{what} has \"{}\", which is not one of {}", cut(k, 40), known.join(", "));
        }
    }
    Ok(())
}

/// Where a node goes on (`next`, a choice's `to`, `then`, `else`): a node of the talk, or none.
fn goes(d: &Json, from: &Json, key: &str, what: &str) -> R {
    let Some(v) = from.get(key).filter(|v| **v != Json::Null) else { return Ok(()) };
    let Some(to) = v.as_str() else { bail!("{what}: \"{key}\" is a node's id, or left out (it ends there)") };
    if !nodes(d).iter().any(|(id, _)| id == to) {
        bail!("{what}: \"{key}\" names no node of the talk: \"{}\"", cut(to, 40));
    }
    Ok(())
}

/// The most params a call has, and the longest text one holds (in bytes).
const PARAMS: usize = 16;
const PARAM_TEXT: usize = 255;

/// A whole number of `lo` to `hi`.
fn whole(v: Option<&Json>, lo: f64, hi: f64) -> Option<f64> {
    v?.as_f64().filter(|n| n.fract() == 0.0 && (lo..=hi).contains(n))
}

/// An actor's game name, the game's or one of this mod's.
fn actor_named(c: &Content, v: Option<&Json>, what: &str) -> R {
    let Some(name) = v.and_then(Json::as_str).filter(|n| super::declare::game_name_ok(n)) else {
        bail!("{what} is an actor's game name (Item_..., Obj_Rupee_...), or one this mod's item() gave");
    };
    if names_a_word(name) && own_actor(c, name).is_none() {
        bail!("{what} \"{}\" is another mod's: a talk gives and takes the game's and this mod's own", cut(name, 63));
    }
    if let Some(own) = own_actor(c, name)
        && own.kind != Kind::Item
    {
        bail!("{what} \"{}\" is an actor of this mod's, not an item(): a talk gives, takes and asks for items", cut(name, 63));
    }
    Ok(())
}

fn condition_ok(c: &Content, v: &Json, what: &str) -> R {
    let Some(m) = v.as_object() else {
        bail!(
            "{what}: \"if\" is one of {{ flag }}, {{ has, count }}, {{ rupees }}, {{ hours }}, {{ child }}, {{ chance }}"
        )
    };
    only(v, &["flag", "has", "count", "rupees", "hours", "child", "chance"], "a condition")?;
    let asked: Vec<&str> =
        ["flag", "has", "rupees", "hours", "child", "chance"].into_iter().filter(|k| v.get(k).is_some()).collect();
    if asked.len() != 1 || (v.get("count").is_some() && asked[0] != "has") || m.is_empty() {
        bail!(
            "{what}: \"if\" asks one thing: {{ flag }}, {{ has, count }}, {{ rupees }}, {{ hours }}, {{ child }} or {{ chance }}"
        );
    }
    match asked[0] {
        "flag" => cond_flag_ok(c, v.get("flag"), what)?,
        "has" => {
            actor_named(c, v.get("has"), &format!("{what}: \"has\""))?;
            if v.get("count").is_some() && whole(v.get("count"), 1.0, 999.0).is_none() {
                bail!("{what}: \"count\" is a whole number from 1 to 999");
            }
        }
        "rupees" => {
            if whole(v.get("rupees"), 1.0, 999.0).is_none() {
                bail!("{what}: \"rupees\" is a whole number from 1 to 999");
            }
        }
        "hours" => {
            let h = v.get("hours").and_then(Json::as_array).unwrap_or_default();
            if h.len() != 2 || h.iter().any(|x| whole(Some(x), 0.0, 23.0).is_none()) {
                bail!("{what}: \"hours\" is [from, to], whole hours of the game's clock, 0 to 23: [8, 20]");
            }
        }
        key => {
            if v.get(key) != Some(&Json::Bool(true)) {
                bail!("{what}: \"{key}\" is true (\"then\" and \"else\" are the two ways)");
            }
        }
    }
    Ok(())
}

fn say_ok(d: &Json, node: &Json, what: &str, localized: &dyn Fn(Option<&Json>, &str) -> R) -> R {
    only(node, &["say", "animation", "choices", "next"], what)?;
    localized(node.get("say"), &format!("{what}'s text"))?;
    if node.get("animation").is_some_and(|a| !a.as_str().is_some_and(super::declare::game_name_ok)) {
        bail!("{what}: \"animation\" is the actor's own name for what it does (letters, digits and _)");
    }
    if let Some(list) = node.get("choices") {
        if list.as_array().is_none_or(|l| !(2..=CHOICES).contains(&l.len())) {
            bail!("{what}: \"choices\" is a list of 2 to {CHOICES}: {{ text, to }}");
        }
        if node.get("next").is_some() {
            bail!("{what} goes on by its choices: it has no \"next\"");
        }
        for (k, ch) in choices(node).iter().enumerate() {
            let what = format!("{what}'s choice {}", k + 1);
            if ch.as_object().is_none() || ch.get("text").is_none() {
                bail!("{what} is {{ text, to }}");
            }
            only(ch, &["text", "to"], &what)?;
            localized(ch.get("text"), &format!("{what}'s text"))?;
            goes(d, ch, "to", &what)?;
        }
    }
    goes(d, node, "next", what)
}

/// One node.
fn node_ok(c: &Content, d: &Json, id: &str, node: &Json, localized: &dyn Fn(Option<&Json>, &str) -> R) -> R {
    let what = format!("a talk's node \"{id}\"");
    let verbs: Vec<&str> = VERBS.into_iter().chain([CALL]).filter(|v| node.get(v).is_some()).collect();
    let [verb] = verbs[..] else {
        bail!("{what} does one thing: {} or {CALL}", VERBS.join(", "));
    };
    if verb == "say" {
        return say_ok(d, node, &what, localized);
    }
    if verb == "if" {
        only(node, &["if", "then", "else"], &what)?;
        condition_ok(c, node.get("if").unwrap_or(&Json::Null), &what)?;
        goes(d, node, "then", &what)?;
        return goes(d, node, "else", &what);
    }
    let more: &[&str] = match verb {
        "set" => &["value"],
        "add" => &["value"],
        "take" => &["count"],
        "play" => &["finish"],
        _ => &[],
    };
    only(node, &[&[verb, "next"][..], more].concat(), &what)?;
    match verb {
        "set" => {
            cond_flag_ok(c, node.get("set"), &what)?;
            if node.get("value").is_some_and(|v| v.as_bool().is_none()) {
                bail!("{what}: \"value\" is true (when left out) or false");
            }
        }
        "add" => {
            let name = node.get("add").and_then(Json::as_str).unwrap_or_default();
            if !super::declare::flag_ref_ok(name) {
                bail!("{what}: \"add\" names an int flag: the game's by its name, or a content flag (\":Id\")");
            }
            if let Some(id) = name.strip_prefix(':')
                && !c
                    .decls
                    .iter()
                    .any(|e| e.kind == Kind::Flag && e.id == id && str_field(&e.json, "kind") == Some("int"))
            {
                bail!("{what}: \"{name}\" is no int flag of this mod's, declared before it");
            }
            if whole(node.get("value"), -9999.0, 9999.0).is_none() {
                bail!("{what}: \"value\" is what is added: a whole number from -9999 to 9999");
            }
        }
        "give" => actor_named(c, node.get("give"), &format!("{what}: \"give\""))?,
        "take" => {
            actor_named(c, node.get("take"), &format!("{what}: \"take\""))?;
            if node.get("count").is_some() && whole(node.get("count"), 1.0, 999.0).is_none() {
                bail!("{what}: \"count\" is a whole number from 1 to 999");
            }
        }
        "rupees" => {
            if whole(node.get("rupees"), -999.0, 999.0).is_none_or(|n| n == 0.0) {
                bail!("{what}: \"rupees\" is how many it gives (above 0) or takes (below 0), to 999");
            }
        }
        "play" => {
            if !node.get("play").and_then(Json::as_str).is_some_and(super::declare::game_name_ok) {
                bail!("{what}: \"play\" is the actor's own name for what it does (letters, digits and _)");
            }
            if node.get("finish").is_some_and(|v| v.as_bool().is_none()) {
                bail!("{what}: \"finish\" is true (it goes on when that is done) or false");
            }
        }
        "wait" => {
            if !node.get("wait").and_then(Json::as_f64).is_some_and(|n| (0.0..=60.0).contains(&n)) {
                bail!("{what}: \"wait\" is seconds, 0 to 60");
            }
        }
        _ => {
            let call = node.get(CALL).unwrap_or(&Json::Null);
            only(call, &["flow", "entry", "params"], &format!("{what}'s call"))?;
            for key in ["flow", "entry"] {
                if !str_field(call, key).is_some_and(super::declare::game_name_ok) {
                    bail!("{what}: \"call\" is {{ flow, entry, params }}: a flow of the game's and its entry point");
                }
            }
            if call.get("params").is_some_and(|p| *p != Json::Null && p.as_object().is_none()) {
                bail!("{what}: \"params\" is an object of bools, numbers and texts by name: {{ \"Count\": 3 }}");
            }
            let params = call.get("params").and_then(Json::as_object).unwrap_or_default();
            // (as the flow writes them: a whole number an int of 32 bits, another a float, a text as it is)
            let fits = |v: &Json| match v {
                Json::Bool(_) => true,
                Json::Number(n) if n.fract() == 0.0 => (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n),
                Json::Number(n) => n.is_finite() && n.abs() <= f64::from(f32::MAX),
                Json::String(t) => t.len() <= PARAM_TEXT,
                _ => false,
            };
            if params.len() > PARAMS || params.iter().any(|(k, v)| k.is_empty() || k.len() > 64 || !fits(v)) {
                bail!(
                    "{what}: \"params\" holds at most {PARAMS} bools, numbers and texts by name: names of 1 to 64 bytes, \
                     whole numbers in 32 bits ({} to {}), texts up to {PARAM_TEXT} bytes",
                    i32::MIN,
                    i32::MAX
                );
            }
        }
    }
    goes(d, node, "next", &what)
}

/// A talk (`{ id, actor, start, nodes, near }`): its name, the mod's word and its id.
pub(super) fn talk_ok(c: &Content, d: &Json, localized: &dyn Fn(Option<&Json>, &str) -> R) -> R<String> {
    only(d, &["id", "actor", "start", "nodes", "near", "greet"], "a talk")?;
    let id = str_field(d, "id").unwrap_or_default();
    let own = str_field(d, "actor").and_then(|a| own_actor(c, a)).filter(|e| e.kind == Kind::Actor);
    let Some(own) = own else {
        bail!("a talk's \"actor\" is one this mod's actor() gave, declared before it (a copy of a character's)");
    };
    if str_field(&own.json, "from").is_some_and(names_a_word) {
        bail!("a talk's actor {} copies a mod's actor: its schedule is made of a game actor's", own.name);
    }
    if kit_names(&own.json, "AISchedule") {
        bail!("a talk's actor {} changes its AISchedule component itself: the talk or its own changes", own.name);
    }
    if talk_of(c, &own.name).is_some() {
        bail!("{} has a talk already: one an actor", own.name);
    }
    let list = nodes(d);
    if list.is_empty() || list.len() > NODES || d.get("nodes").and_then(Json::as_object).is_none() {
        bail!("a talk's \"nodes\" is an object of 1 to {NODES} nodes by their ids: {{ hello: {{ say, next }} }}");
    }
    for (id, node) in list {
        if !super::id_ok(id) {
            bail!("a talk's node id \"{}\" is a letter, then letters and digits, at most {ID}", cut(id, 40));
        }
        if node.as_object().is_none() {
            bail!("a talk's node \"{id}\" is an object: {{ say, next }}");
        }
        node_ok(c, d, id, node, localized)?;
    }
    let Some(start) = str_field(d, "start") else { bail!("a talk's \"start\" is the node it starts with") };
    if !list.iter().any(|(id, _)| id == start) {
        bail!("a talk's \"start\" names no node of it: \"{}\"", cut(start, 40));
    }
    if d.get("greet").is_some_and(|g| g.as_bool().is_none()) {
        bail!("a talk's \"greet\" is true (they turn to each other, when left out) or false");
    }
    if let Some(n) = near(d) {
        if n.as_object().is_none() || n.get("say").is_none() {
            bail!("a talk's \"near\" is {{ say, distance, seconds }}");
        }
        only(n, &["say", "distance", "seconds"], "a talk's near")?;
        localized(n.get("say"), "a talk's near text")?;
        for (key, hi) in [("distance", 100.0), ("seconds", 60.0)] {
            if n.get(key).is_some_and(|v| !v.as_f64().is_some_and(|x| x > 0.0 && x <= hi)) {
                bail!("a talk's near: \"{key}\" is a number above 0, to {hi}");
            }
        }
    }
    if let Some(id) = endless(d) {
        bail!("a talk's node \"{id}\" comes back to itself with no choice on the way: it would never end");
    }
    if let Some(id) = never_ends(d, start) {
        bail!("a talk's node \"{id}\" has no way out: every way on from it comes back round (leave one \"next\", \"to\", \"then\" or \"else\" out, to end there)");
    }
    let name = format!("{}_{id}", c.word);
    let file = format!("EventFlowMsg/{name}.msbt");
    if c.decls.iter().any(|e| e.kind == Kind::Messages && e.name == file) {
        bail!("the message file {file} is this mod's already: a talk of another id");
    }
    // (the game's files are found by a name without regard to case: two talks \"Chat\" and \"chat\" would share one)
    if c.decls.iter().any(|e| e.kind == Kind::Talk && e.name.eq_ignore_ascii_case(&name)) {
        bail!("a talk of this mod's has an id that is this one's but for its case: \"{}\"", cut(id, 40));
    }
    Ok(name)
}

/// A node reachable from `start` from which no way leads to an end, if there is one. A way ends where a node leaves its
/// `next`, a choice's `to`, `then` or `else` out; the nodes that can reach one are found by working back from them.
fn never_ends<'a>(d: &'a Json, start: &str) -> Option<&'a str> {
    let list = nodes(d);
    let outs = |node: &Json| -> Vec<Option<String>> {
        let get = |from: &Json, key: &str| from.get(key).and_then(Json::as_str).map(str::to_owned);
        if node.get("if").is_some() {
            return vec![get(node, "then"), get(node, "else")];
        }
        if node.get("choices").is_some() {
            return choices(node).iter().map(|ch| get(ch, "to")).collect();
        }
        vec![get(node, "next")]
    };
    let ways: Vec<(&str, Vec<Option<String>>)> = list.iter().map(|(id, n)| (id.as_str(), outs(n))).collect();
    let mut can_end: Vec<&str> = Vec::new();
    loop {
        let before = can_end.len();
        for (id, out) in &ways {
            if !can_end.contains(id) && out.iter().any(|w| w.as_deref().is_none_or(|to| can_end.contains(&to))) {
                can_end.push(id);
            }
        }
        if can_end.len() == before {
            break;
        }
    }
    let mut open = vec![start];
    let mut seen: Vec<&str> = Vec::new();
    while let Some(at) = open.pop() {
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        let Some((id, out)) = ways.iter().find(|(id, _)| *id == at) else { continue };
        if !can_end.contains(id) {
            return Some(id);
        }
        open.extend(out.iter().flatten().map(String::as_str));
    }
    None
}

/// A node a talk would never end at, if there is one: one that leads back to itself by `next` alone, or over nodes that
/// show no text (a check with nothing said between would spin).
fn endless(d: &Json) -> Option<&str> {
    let list = nodes(d);
    for (id, _) in list {
        let mut at = id.as_str();
        for _ in 0..list.len() {
            let Some((_, node)) = list.iter().find(|(k, _)| k == at) else { break };
            let Some(to) = str_field(node, "next") else { break };
            if to == id {
                return Some(id);
            }
            at = to;
        }
    }
    let silent = |id: &str| list.iter().find(|(k, n)| k == id && n.get("say").is_none() && n.get("wait").is_none());
    for (id, _) in list {
        let mut open: VecDeque<&str> = VecDeque::from([id.as_str()]);
        let mut seen: Vec<&str> = Vec::new();
        while let Some(at) = open.pop_front() {
            let Some((_, node)) = silent(at) else { continue };
            for key in ["next", "then", "else"] {
                let Some(to) = str_field(node, key) else { continue };
                if to == id {
                    return Some(id);
                }
                if !seen.contains(&to) {
                    seen.push(to);
                    open.push_back(to);
                }
            }
        }
    }
    None
}

// ---- what is made

/// A talk's texts: each label of its message file, and its text.
pub(super) fn texts(e: &Decl) -> Vec<(String, &Json)> {
    let mut out = Vec::new();
    let mut choice = 0;
    for (id, node) in nodes(&e.json) {
        if let Some(t) = node.get("say") {
            out.push((id.clone(), t));
        }
        for ch in choices(node) {
            choice += 1;
            if let Some(t) = ch.get("text") {
                out.push((format!("{choice:04}"), t));
            }
        }
    }
    if let Some(t) = near(&e.json).and_then(|n| n.get("say")) {
        out.push((NEAR_LABEL.to_owned(), t));
    }
    out
}

/// The near text's label (no node's: theirs have no `_`).
const NEAR_LABEL: &str = "Near_01";

fn int(k: &str, n: f64) -> (String, Value) {
    (k.to_owned(), Value::Int(n as i32))
}
fn flag(k: &str, b: bool) -> (String, Value) {
    (k.to_owned(), Value::Bool(b))
}
fn text(k: &str, s: &str) -> (String, Value) {
    (k.to_owned(), Value::Text(s.to_owned()))
}

/// The flow's actors as they come to be needed.
struct Cast {
    actors: Vec<Actor>,
}

impl Cast {
    fn actor(&mut self, name: &str) -> usize {
        if let Some(i) = self.actors.iter().position(|a| a.name == name) {
            return i;
        }
        // (as the game's own flows have each: what it is bound to, and "not used" for its animations)
        let mut params: Params = vec![int("EventMemberCreateMethod", 0.0)];
        params.extend(["IsBindNearestActor", "IsGrounding", "IsWorld"].map(|k| flag(k, false)));
        params.extend(["UseEventModelAnime", "UseEventAS"].map(|k| text(k, "使用しない")));
        match name {
            "Npc_EventStarter" => params.push(int("ExceptionalBindType", 1.0)),
            "Player_Event" => {
                params.push(int("ExceptionalBindType", 4.0));
                params.push(text("BindTargetActorNameComponent", "Player"));
                for k in ["Weapon", "Shield", "Bow"] {
                    params.push(text(&format!("EquipmentUser_{k}"), ""));
                    params.push(int(&format!("EquipmentUser_{k}_EquipmentState"), 0.0));
                }
                params.extend(["Head", "Upper", "Lower"].map(|k| text(&format!("EquipmentUser_Armor{k}"), "")));
            }
            _ => {}
        }
        self.actors.push(Actor { name: name.to_owned(), actions: Vec::new(), queries: Vec::new(), params });
        self.actors.len() - 1
    }
    fn verb(&mut self, actor: &str, verb: &str, query: bool) -> (u16, u16) {
        let i = self.actor(actor);
        let list = if query { &mut self.actors[i].queries } else { &mut self.actors[i].actions };
        let k = list.iter().position(|v| v == verb).unwrap_or_else(|| {
            list.push(verb.to_owned());
            list.len() - 1
        });
        (u16_of(i), u16_of(k))
    }
    fn action(&mut self, actor: &str, action: &str, params: Params, next: u16) -> Event {
        let (actor, action) = self.verb(actor, action, false);
        Event::Action { actor, action, params: Some(params), next }
    }
    /// A query and its ways, those that go nowhere left out.
    fn switch(&mut self, actor: &str, query: &str, params: Option<Params>, ways: &[u16]) -> Event {
        let (actor, query) = self.verb(actor, query, true);
        let cases = (0u32..).zip(ways.iter().copied()).filter(|(_, to)| *to != NONE).collect();
        Event::Switch { actor, query, params, cases }
    }
}

fn u16_of(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(NONE)
}

/// The params of a text, as the game's flows give them.
fn talk_params(message: &str, animation: &str, choice: usize, choices: usize) -> Params {
    let label = |k: usize| if k <= choices { (choice + k) as f64 } else { 0.0 };
    let mut p = vec![text("MessageId", message), flag("IsWaitEnd", true), flag("IsCloseDialog", true)];
    p.push(int("EndDialogOption", 0.0));
    p.push(text("ASName", animation));
    p.extend(["IsAnimeDriven", "IsPlayASAllSlot"].map(|k| flag(k, false)));
    p.push(int("ChoiceNumber", choices as f64));
    p.extend((1..=4).map(|k| int(&format!("ChoiceLabel{k}"), label(k))));
    p.extend(["ChoiceDefaultNo", "ChoiceCancelNo"].map(|k| int(k, 0.0)));
    p.extend(
        ["IsNotBecomeSpeaker", "ChangeMstxtForActor", "IsAnonymous", "NotPlayLipSyncAnim", "IsOverrideStyle"]
            .map(|k| flag(k, false)),
    );
    p.push(int("OverrideStyle", 0.0));
    p.push(flag("IsNotOpenIfSkipedMostRecent", false));
    p.push(int("MaintainPerformanceState", 0.0));
    p
}

/// The flow of a talk.
pub(super) fn flow(c: &Content, e: &Decl) -> Flow {
    let d = &e.json;
    let list = nodes(d);
    let mut cast = Cast { actors: Vec::new() };
    cast.actor("Npc_EventStarter");
    // (the greeting first, then each node's events in order: a text with choices is two)
    let size = |n: &Json| if choices(n).is_empty() { 1 } else { 2 };
    let first = list
        .iter()
        .scan(1usize, |at, (id, n)| {
            let here = *at;
            *at += size(n);
            Some((id.as_str(), u16_of(here)))
        })
        .collect::<Vec<_>>();
    let to = |from: &Json, key: &str| {
        let id = str_field(from, key).unwrap_or_default();
        first.iter().find(|(k, _)| *k == id).map_or(NONE, |(_, at)| *at)
    };
    let start = to(d, "start");
    let turn = if d.get("greet") == Some(&Json::Bool(false)) { 0.0 } else { 4.0 };
    let mut events = vec![Event::SubFlow {
        flow: "InitTalk".to_owned(),
        entry: "InitTalk".to_owned(),
        params: Some(vec![int("Arg_Turn", turn), int("Arg_Greeting", 4.0)]),
        next: start,
    }];
    let file = message_file(e);
    let file = file.trim_end_matches(".msbt");
    let game_flag = |s: &str| crate::evfl::flag_name(&c.mod_id, s).unwrap_or_default();
    let count = |n: &Json| n.get("count").and_then(Json::as_f64).unwrap_or(1.0);
    let mut choice = 0;
    for (id, node) in list {
        let next = to(node, "next");
        let here = events.len();
        if node.get("say").is_some() {
            let ch = choices(node);
            let params = talk_params(
                &format!("{file}:{id}"),
                str_field(node, "animation").unwrap_or_default(),
                choice,
                ch.len(),
            );
            let after = if ch.is_empty() { next } else { u16_of(here + 1) };
            events.push(cast.action("Npc_EventStarter", "EventTalk", params, after));
            if !ch.is_empty() {
                let ways: Vec<u16> = ch.iter().map(|x| to(x, "to")).collect();
                let query = format!("EventQueryTalkChoice{}", ch.len());
                events.push(cast.switch("GameSystemActor", &query, None, &ways));
            }
            choice += ch.len();
        } else if let Some(cond) = node.get("if") {
            // (every one of these queries answers 0 for yes and 1 for no, as a flag's does)
            let ways = [to(node, "then"), to(node, "else")];
            let name = str_field(cond, "flag").or_else(|| str_field(cond, "has")).unwrap_or_default();
            let n = |k: &str| cond.get(k).and_then(Json::as_f64).unwrap_or(0.0);
            events.push(if cond.get("flag").is_some() {
                let p = vec![int("Index", -1.0), text("GameDataName", &game_flag(name))];
                cast.switch("GameDataActor", "EventQueryIsGameDataBool", Some(p), &ways)
            } else if cond.get("has").is_some() {
                let p = vec![text("Actor", name), int("Num", count(cond))];
                cast.switch("PouchSystemActor", "EventQueryIsExistInPouch", Some(p), &ways)
            } else if cond.get("rupees").is_some() {
                cast.switch("PouchSystemActor", "EventQueryHasRuppe", Some(vec![int("Value", n("rupees"))]), &ways)
            } else if let Some(h) = cond.get("hours").and_then(Json::as_array) {
                let at = |k: usize| h.get(k).and_then(Json::as_f64).unwrap_or(0.0);
                let p = vec![int("StartTime", at(0)), int("EndTme", at(1))];
                cast.switch(
                    "EventWorldManagerController",
                    "EventQueryIsCurrentTimeInSpecifiedTimeRange",
                    Some(p),
                    &ways,
                )
            } else if cond.get("child").is_some() {
                cast.switch("Player_Event", "EventQueryPlayerIsChild", None, &ways)
            } else {
                cast.switch("GameSystemActor", "EventQueryRandomChoice2", None, &ways)
            });
        } else if let Some(name) = str_field(node, "set") {
            let value = node.get("value").and_then(Json::as_bool).unwrap_or(true);
            let p = vec![int("Index", -1.0), text("GameDataName", &game_flag(name)), flag("Value", value)];
            events.push(cast.action("GameDataActor", "EventTriggerSetGameDataBool", p, next));
        } else if let Some(name) = str_field(node, "add") {
            let value = node.get("value").and_then(Json::as_f64).unwrap_or(0.0);
            let p = vec![int("Index", -1.0), text("GameDataName", &game_flag(name)), int("Value", value)];
            events.push(cast.action("GameDataActor", "EventTriggerAddOrSubGameDataInt", p, next));
        } else if let Some(item) = str_field(node, "give") {
            events.push(Event::SubFlow {
                flow: "Dm_SY_GetInEvent".to_owned(),
                entry: "GetInEvent".to_owned(),
                params: Some(vec![text("ActorName", item)]),
                next,
            });
        } else if let Some(item) = str_field(node, "take") {
            let p = vec![
                int("Num", -count(node)),
                flag("IsSetMessageTargetActorName", true),
                flag("IsEquipDIrect", false),
                text("Actor", item),
                flag("IsGetEvent", false),
            ];
            events.push(cast.action("PouchSystemActor", "EventTriggerAddOrRemovePouchContent", p, next));
        } else if let Some(n) = node.get("rupees").and_then(Json::as_f64) {
            events.push(cast.action("PouchSystemActor", "EventTriggerIncreaseRupee", vec![int("Value", n)], next));
        } else if let Some(name) = str_field(node, "play") {
            let p = vec![
                text("ASName", name),
                flag("IsWaitEnd", node.get("finish").and_then(Json::as_bool).unwrap_or(false)),
                text("Partial", ""),
                flag("IsAllSlot", false),
                ("ForceFadeInFrame".to_owned(), Value::Float(-1.0)),
                flag("IsAnimeDriven", false),
            ];
            events.push(cast.action("Npc_EventStarter", "EventPlayAS", p, next));
        } else if let Some(seconds) = node.get("wait").and_then(Json::as_f64) {
            // (the game's frames, 60 to a second: a wait of 2 at 30 lasted about 1 s in the game)
            let p = vec![flag("IsWaitEnd", true), int("Frames", (seconds * 60.0).round())];
            events.push(cast.action("EventSystemActor", "EventWait", p, next));
        } else {
            let call = node.get(CALL).unwrap_or(&Json::Null);
            let params: Params = call
                .get("params")
                .and_then(Json::as_object)
                .unwrap_or_default()
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        Json::Bool(b) => Value::Bool(*b),
                        Json::Number(n) if n.fract() == 0.0 => Value::Int(*n as i32),
                        Json::Number(n) => Value::Float(*n as f32),
                        _ => Value::Text(v.as_str().unwrap_or_default().to_owned()),
                    };
                    (k.clone(), v)
                })
                .collect();
            events.push(Event::SubFlow {
                flow: str_field(call, "flow").unwrap_or_default().to_owned(),
                entry: str_field(call, "entry").unwrap_or_default().to_owned(),
                params: (!params.is_empty()).then_some(params),
                next,
            });
        }
    }
    let mut entries = vec![("Talk".to_owned(), 0)];
    if let Some(n) = near(d) {
        let seconds = n.get("seconds").and_then(Json::as_f64).unwrap_or(NEAR_SECONDS);
        let mut p = vec![flag("IsChallenge", false), int("DisplayFrame", (seconds * 30.0).round())];
        p.extend(
            ["IsIgnoreDisplayKeepDepth", "IsDisplayInTerror", "NotOverriddenByInterestBalloon"].map(|k| flag(k, false)),
        );
        p.push(text("MessageID", &format!("{file}:{NEAR_LABEL}")));
        entries.push(("Near".to_owned(), u16_of(events.len())));
        events.push(cast.action("Npc_EventStarter", "EventTriggerBalloonMessage", p, NONE));
    }
    Flow { name: e.name.clone(), actors: cast.actors, events, entries }
}

/// The event settings of a talk: each one's row, its entry point and the list of its setting's components.
fn settings(e: &Decl) -> Vec<(String, &'static str, &'static str)> {
    let mut out = vec![(format!("{}_T", e.name), "Talk", "NPCTalkNoPause")];
    if near(&e.json).is_some() {
        out.push((format!("{}_N", e.name), "Near", "NPCNear"));
    }
    out
}

/// The flows an entry point reaches through its sub-flows, by name, each once: the mod's own flow, then the game's.
fn reached(g: &Game<'_>, name: &str, own: &[u8], entry: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut files: Vec<(String, Option<Vec<u8>>)> = vec![(name.to_owned(), Some(own.to_vec()))];
    let mut open = vec![(name.to_owned(), entry.to_owned(), false)];
    while let Some((flow, entry, direct)) = open.pop() {
        if !files.iter().any(|(f, _)| *f == flow) {
            let bytes = g.files.and_then(|f| f.file(&format!("Event/EventFlow/{flow}.bfevfl.zs")));
            files.push((flow.clone(), bytes));
        }
        let bytes = files.iter().find(|(f, _)| *f == flow).and_then(|(_, b)| b.as_deref());
        let reads = g.files.is_some_and(|f| f.reads_files());
        // (each call the talk's own flow makes is checked, though another way may have reached its entry first; a
        // flow of the game's own that its files do not have is passed over, one the talk names is not)
        if direct && reads {
            if flow == name {
                return Err(format!("the talk calls its own flow {flow}: a call is a flow of the game's"));
            }
            let Some(bytes) = bytes else { return Err(format!("the game has no event flow {flow}")) };
            if crate::evfl::sub_flows(bytes, &entry).is_none() {
                return Err(format!("the game's event flow {flow} has no entry point {entry}"));
            }
        }
        if seen.iter().any(|(f, x)| *f == flow && *x == entry) {
            continue;
        }
        seen.push((flow.clone(), entry.clone()));
        let Some(bytes) = bytes else { continue };
        for (f, x) in crate::evfl::sub_flows(bytes, &entry).unwrap_or_default() {
            let f = if f.is_empty() { flow.clone() } else { f };
            if f != name && !out.contains(&f) {
                out.push(f.clone());
            }
            open.push((f, x, flow == name));
        }
    }
    out.sort();
    Ok(out)
}

/// The rows of a talk's event settings: the ops of the two tables' patches.
pub(super) fn rows(g: &Game<'_>, e: &Decl, bytes: &[u8]) -> Result<(Vec<String>, Vec<String>), OutputError> {
    const PARTS: &str = "Work/Event/EventSetting/EventSettingComponent";
    let fail = |why| OutputError::Talk { talk: e.name.clone(), why };
    let (mut setting, mut info) = (Vec::new(), Vec::new());
    for (row, entry, list) in settings(e) {
        setting.push(format!(
            "{{\"op\": \"add\", \"key\": \"{row}\", \"value\": {{\"EntryPointName\": \"{entry}\", \"EventBaseSetting\": \
             \"{PARTS}/GameEventBaseSetting/StarterPos.game__event__GameEventBaseSetting.gyml\", \
             \"EventSettingComponentList\": \
             \"Work/Event/EventSetting/EventSettingComponentList/{list}.engine__event__EventSettingComponentList.gyml\", \
             \"EventSoundSetting\": \"Work/Event/GameEventSoundSetting/Default.game__event__GameEventSoundSetting.gyml\", \
             \"EventXLinkSetting\": {{\"ELinkUserName\": \"\", \"IsCreateELink\": false, \"IsCreateSLink\": false, \
             \"SLinkUserName\": \"\"}}, \"ExtraResources\": {{\"CameraAnimation\": \"\", \"EventAS\": [], \
             \"EventModelAnimations\": []}}, \"FlowchartFileName\": \"Work/Event/EventFlow/{}.evfc\"}}}}",
            e.name
        ));
        let flows = reached(g, &e.name, bytes, entry).map_err(fail)?;
        let subs = if flows.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = flows.iter().map(|f| json_str(f.as_bytes())).collect();
            format!(", \"SubFlowList\": [{}]", names.join(", "))
        };
        let zero = "{\"X\": 0.0, \"Y\": 0.0, \"Z\": 0.0}";
        info.push(format!(
            "{{\"op\": \"add\", \"key\": \"{row}\", \"value\": {{\"FixedTerrainCalcCenterInfo\": {{\"CalcCenter\": {zero}, \
             \"FinishFrame\": -1.0, \"IsEnable\": false}}, \"RecordedCameraInfoLastFrame\": {{\"CameraAt\": {zero}, \
             \"CameraPos\": {zero}, \"CameraUp\": {{\"X\": 0.0, \"Y\": 1.0, \"Z\": 0.0}}, \"Frame\": 0.0}}{subs}}}}}"
        ));
    }
    Ok((setting, info))
}

/// What the character's schedule says happens by a talk: the JSON of an `EventEntry`.
pub(super) fn event_entry(e: &Decl) -> String {
    let mut out = Vec::new();
    for (row, entry, _) in settings(e) {
        let kind = if entry == "Talk" { "OnPlayerTalk" } else { "OnNearPlayer" };
        let distance = near(&e.json).filter(|_| entry == "Near").and_then(|n| n.get("distance")).and_then(Json::as_f64);
        let distance = distance.map(|d| format!("\"Distance\": {d:?}, ")).unwrap_or_default();
        out.push(format!(
            "{{\"$parent\": \"Work/AISchedule/{kind}/{kind}Base.game__aischedule__{kind}.gyml\", \"$type\": \
             \"game__aischedule__{kind}\", {distance}\"EventName\": \
             \"Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml\"}}"
        ));
    }
    format!("[{}]", out.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::outputs::GameFiles;

    fn talker() -> (Content, String) {
        let mut c = Content::new("a/b", "");
        let name = c.declare("actor", br#"{"id": "Guard", "from": "Npc_Villager", "name": "Guard"}"#).unwrap();
        c.declare("flag", br#"{"id": "Met", "kind": "bool"}"#).unwrap();
        c.declare("flag", br#"{"id": "Times", "kind": "int"}"#).unwrap();
        (c, name)
    }

    const NODES: &str = r#""start": "met", "nodes": {
        "met": {"if": {"flag": ":Met"}, "then": "again", "else": "hello"},
        "hello": {"say": {"en": "Hello!", "fr": "Bonjour !"}, "animation": "Act_Wave", "next": "remember"},
        "remember": {"set": ":Met", "next": "ask"},
        "ask": {"say": "Buy a bottle?", "choices": [{"text": "Yes", "to": "rich"}, {"text": "No"}]},
        "rich": {"if": {"rupees": 20}, "then": "pay"},
        "pay": {"rupees": -20, "next": "give"},
        "give": {"give": "Item_Bottle", "next": "count"},
        "count": {"add": ":Times", "value": 1, "next": "pause"},
        "pause": {"wait": 0.5, "next": "wave"},
        "wave": {"play": "Act_Wave", "finish": true, "next": "camera"},
        "camera": {"call": {"flow": "Common_Camera_Pln", "entry": "CameraDoF_Default", "params": {"A": 1, "B": "x"}}},
        "again": {"say": "You again.", "next": "night"},
        "night": {"if": {"hours": [20, 6]}, "then": "ask"}}"#;

    #[test]
    fn a_conversation_is_a_flow_its_texts_and_its_rows() {
        let (mut c, name) = talker();
        let def = format!(
            r#"{{"id": "Chat", "actor": "{name}", {NODES}, "near": {{"say": "Psst!", "distance": 8, "seconds": 2}}}}"#
        );
        let talk = c.declare("talk", def.as_bytes()).unwrap();
        assert_eq!(talk, format!("{}_Chat", c.word));
        let e = talk_of(&c, &name).unwrap();
        let f = flow(&c, e);
        assert_eq!(f.events.len(), 1 + 13 + 1 + 1, "the greeting, the nodes, the choices' switch, the near text");
        assert_eq!(f.entries, [("Talk".to_owned(), 0), ("Near".to_owned(), 15)]);
        let Event::SubFlow { flow: of, next: 1, .. } = &f.events[0] else { panic!("{:?}", f.events[0]) };
        assert_eq!(of, "InitTalk");
        // the first text's message, and its end: the node that remembers
        let Event::Action { params: Some(p), next: 3, .. } = &f.events[2] else { panic!("{:?}", f.events[2]) };
        assert_eq!(p[0], ("MessageId".to_owned(), Value::Text(format!("EventFlowMsg/{talk}:hello"))));
        assert!(p.contains(&("ASName".to_owned(), Value::Text("Act_Wave".to_owned()))));
        // the choices: their labels, then a switch; the one that ends is no case
        let Event::Action { params: Some(p), next: 5, .. } = &f.events[4] else { panic!("{:?}", f.events[4]) };
        for (k, v) in [("ChoiceNumber", 2), ("ChoiceLabel1", 1), ("ChoiceLabel2", 2), ("ChoiceLabel3", 0)] {
            assert!(p.contains(&(k.to_owned(), Value::Int(v))), "{k}");
        }
        let Event::Switch { cases, .. } = &f.events[5] else { panic!("{:?}", f.events[5]) };
        assert_eq!(cases, &[(0, 6)]);
        let Event::Switch { params: Some(p), cases, .. } = &f.events[1] else { panic!("{:?}", f.events[1]) };
        assert_eq!(cases, &[(0, 13), (1, 2)]);
        assert_eq!(p[1].1, Value::Text(format!("{}.Met", c.word)));
        let labels: Vec<String> = texts(e).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, ["hello", "ask", "0001", "0002", "again", "Near_01"]);
        // its file reads, and the rows name what it reaches
        let bytes = crate::flow::write(&f);
        let (setting, info) = rows(&Game::default(), e, &bytes).unwrap();
        assert_eq!((setting.len(), info.len()), (2, 2));
        assert!(
            setting[1].contains("\"EntryPointName\": \"Near\"") && setting[1].contains("NPCNear"),
            "{}",
            setting[1]
        );
        let subs = "\"SubFlowList\": [\"Common_Camera_Pln\", \"Dm_SY_GetInEvent\", \"InitTalk\"]";
        assert!(info[0].contains(subs), "{}", info[0]);
        assert!(!info[1].contains("SubFlowList"), "{}", info[1]);
        let entry = event_entry(e);
        assert!(
            entry.contains(&format!("EventSetting/{talk}_T.engine")) && entry.contains("\"Distance\": 8.0"),
            "{entry}"
        );
        for ops in [&setting, &info] {
            let patch = format!("{{\"target\": \"t\", \"rows\": [{}]}}", ops.join(","));
            crate::patch::Patch::parse(patch.as_bytes()).expect("the rows are a patch");
        }
    }

    #[test]
    fn a_loop_with_a_way_out_is_a_talk() {
        let (mut c, name) = talker();
        let def = format!(
            r#"{{"id": "Chat", "actor": "{name}", "start": "a", "nodes": {{
                "a": {{"say": "x", "choices": [{{"text": "again", "to": "b"}}, {{"text": "bye"}}]}},
                "b": {{"say": "y", "next": "a"}}}}}}"#
        );
        c.declare("talk", def.as_bytes()).unwrap();
    }

    #[test]
    fn a_mod_actor_is_no_item_to_give_or_ask_for() {
        let (mut c, name) = talker();
        for verb in [format!(r#""give": "{name}""#), format!(r#""take": "{name}""#)] {
            let def = format!(r#"{{"id": "Chat", "actor": "{name}", "start": "a", "nodes": {{"a": {{{verb}}}}}}}"#);
            let said = c.declare("talk", def.as_bytes()).unwrap_err().to_string();
            assert!(said.contains("is an actor of this mod's, not an item()"), "{said}");
        }
    }

    #[test]
    fn talk_ids_that_differ_by_case_or_a_messages_file_of_a_talk_are_refused() {
        let (mut c, name) = talker();
        let other = c.declare("actor", br#"{"id": "Smith", "from": "Npc_Villager", "name": "Smith"}"#).unwrap();
        let def = |id: &str, actor: &str| {
            format!(r#"{{"id": "{id}", "actor": "{actor}", "start": "a", "nodes": {{"a": {{"say": "x"}}}}}}"#)
        };
        let talk = c.declare("talk", def("Chat", &name).as_bytes()).unwrap();
        let said = c.declare("talk", def("chat", &other).as_bytes()).unwrap_err().to_string();
        assert!(said.contains("but for its case"), "{said}");
        // (a message file of the talk's own name, declared after the talk, is the talk's: refused as the other way is)
        let leaf = talk.strip_prefix(&format!("{}_", c.word)).unwrap();
        let file = format!(r#"{{"file": "EventFlowMsg/{leaf}.msbt", "labels": {{"hello": "Hi"}}}}"#);
        let said = c.declare("messages", file.as_bytes()).unwrap_err().to_string();
        assert!(said.contains("is a talk's of this mod's"), "{said}");
    }

    struct Flows(Vec<(String, Vec<u8>)>);
    impl GameFiles for Flows {
        fn model_of(&self, name: &str) -> Result<crate::plan::outputs::GameModel, String> {
            Err(format!("no model {name}"))
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            self.0.iter().find(|(n, _)| path == format!("Event/EventFlow/{n}.bfevfl.zs")).map(|(_, b)| b.clone())
        }
        fn schedule_of(&self, actor: &str) -> Result<crate::plan::outputs::GameSchedule, String> {
            Err(format!("no schedule {actor}"))
        }
        fn animations_of(&self, actor: &str) -> Result<Vec<String>, String> {
            Err(format!("no animations {actor}"))
        }
        fn plays(&self, _: &[String], _: &[&str]) -> bool {
            false
        }
    }

    /// A call whose flow the game has but whose entry point it lacks, or that names the talk's own flow, is refused.
    #[test]
    fn a_call_names_a_flow_and_an_entry_the_game_has() {
        let sub = |flow: &str, entry: &str| Flow {
            name: "Own".to_owned(),
            actors: Vec::new(),
            events: vec![Event::SubFlow {
                flow: flow.to_owned(),
                entry: entry.to_owned(),
                params: None,
                next: NONE,
            }],
            entries: vec![("Talk".to_owned(), 0)],
        };
        let theirs = crate::flow::write(&Flow {
            name: "Theirs".to_owned(),
            actors: Vec::new(),
            events: vec![Event::SubFlow {
                flow: "Other".to_owned(),
                entry: "Real".to_owned(),
                params: None,
                next: NONE,
            }],
            entries: vec![("Real".to_owned(), 0)],
        });
        let game = Flows(vec![("Theirs".to_owned(), theirs)]);
        let g = Game { files: Some(&game), ..Game::default() };
        let run = |flow: &str, entry: &str| reached(&g, "Own", &crate::flow::write(&sub(flow, entry)), "Talk");
        assert_eq!(run("Theirs", "Real").unwrap(), ["Other", "Theirs"]);
        let said = run("Theirs", "Fake").unwrap_err();
        assert!(said.contains("has no entry point Fake"), "{said}");
        assert!(run("Nowhere", "Real").unwrap_err().contains("has no event flow Nowhere"));
        assert!(run("Own", "Talk").unwrap_err().contains("its own flow"));
    }

    #[test]
    fn a_wait_is_counted_at_the_games_60_frames_a_second() {
        // (a wait of 2 lasted about 1 s in the game at 60 frames a second: the event's Frames are the game's frames)
        let (mut c, name) = talker();
        let def = format!(r#"{{"id": "Chat", "actor": "{name}", {NODES}}}"#);
        c.declare("talk", def.as_bytes()).unwrap();
        let f = flow(&c, talk_of(&c, &name).unwrap());
        let frames: Vec<&Value> = f
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Action { params: Some(p), .. } => p.iter().find(|(k, _)| k == "Frames").map(|(_, v)| v),
                _ => None,
            })
            .collect();
        assert_eq!(frames, [&Value::Int(30)], "the node \"pause\" waits 0.5 s");
    }

    #[test]
    fn what_a_talk_refuses() {
        let (mut c, name) = talker();
        let cases = [
            (r#""start": "a", "nodes": {}"#, "an object of 1 to 256 nodes"),
            (r#""start": "b", "nodes": {"a": {"say": "x"}}"#, "\"start\" names no node"),
            (r#""start": "a", "nodes": {"a": {"say": "x", "next": "b"}}"#, "\"next\" names no node"),
            (r#""start": "a", "nodes": {"a": {"say": "x", "wait": 1}}"#, "does one thing"),
            (r#""start": "a", "nodes": {"a": {"say": "x", "choices": [{"text": "y"}]}}"#, "a list of 2 to 4"),
            (r#""start": "a", "nodes": {"a": {"if": {"flag": ":No"}}}"#, "is no bool flag of this mod's"),
            (r#""start": "a", "nodes": {"a": {"if": {"flag": "F", "child": true}}}"#, "asks one thing"),
            (r#""start": "a", "nodes": {"a": {"give": "Item_M00000000_X"}}"#, "is another mod's"),
            (r#""start": "a", "nodes": {"a": {"rupees": 0}}"#, "how many it gives"),
            (r#""start": "a", "nodes": {"a": {"say": "x", "next": "a"}}"#, "comes back to itself"),
            (
                r#""start": "a", "nodes": {"a": {"say": "x", "next": "b"}, "b": {"if": {"chance": true}, "then": "a", "else": "a"}}"#,
                "has no way out",
            ),
            (
                r#""start": "a", "nodes": {"a": {"say": "x", "choices": [{"text": "p", "to": "a"}, {"text": "q", "to": "b"}]}, "b": {"say": "y", "next": "a"}}"#,
                "has no way out",
            ),
            (
                r#""start": "a", "nodes": {"a": {"call": {"flow": "F", "entry": "E", "params": [1]}}}"#,
                "is an object of bools, numbers and texts",
            ),
            (
                r#""start": "a", "nodes": {"a": {"if": {"chance": true}, "then": "b"}, "b": {"set": ":Met", "next": "a"}}"#,
                "comes back to itself",
            ),
            (r#""start": "a", "nodes": {"a_b": {"say": "x"}}"#, "a letter, then letters and digits"),
            (
                r#""start": "a", "nodes": {"a": {"if": {"hours": [20, 24]}}}"#,
                "whole hours of the game's clock, 0 to 23",
            ),
            (
                r#""start": "a", "nodes": {"a": {"call": {"flow": "F", "entry": "E", "params": {"A": 2147483648}}}}"#,
                "whole numbers in 32 bits",
            ),
            (
                r#""start": "a", "nodes": {"a": {"call": {"flow": "F", "entry": "E", "params": {"A": -2147483649}}}}"#,
                "whole numbers in 32 bits",
            ),
            (
                r#""start": "a", "nodes": {"a": {"call": {"flow": "F", "entry": "E", "params": {"": 1}}}}"#,
                "names of 1 to 64 bytes",
            ),
        ];
        let many: Vec<String> = (0..=PARAMS).map(|k| format!(r#""P{k}": {k}"#)).collect();
        let long = "x".repeat(PARAM_TEXT + 1);
        for params in [many.join(", "), format!(r#""T": "{long}""#)] {
            let def = format!(
                r#"{{"id": "Chat", "actor": "{name}", "start": "a", "nodes": {{"a": {{"call": {{"flow": "F", "entry": "E", "params": {{{params}}}}}}}}}}}"#
            );
            let said = c.declare("talk", def.as_bytes()).unwrap_err().to_string();
            assert!(said.contains("holds at most 16 bools, numbers and texts"), "{def}: {said}");
        }
        let edge: Vec<String> = (0..PARAMS)
            .map(|k| format!(r#""P{k}": {}"#, if k == 0 { i64::from(i32::MIN) } else { i64::from(i32::MAX) }))
            .collect();
        let (mut edges, name2) = talker();
        let def = format!(
            r#"{{"id": "Edge", "actor": "{name2}", "start": "a", "nodes": {{"a": {{"if": {{"hours": [23, 0]}}, "then": "b"}},
                "b": {{"call": {{"flow": "F", "entry": "E", "params": {{{}, "T": "{}"}}}}}}}}}}"#,
            edge[..PARAMS - 1].join(", "),
            "x".repeat(PARAM_TEXT)
        );
        edges.declare("talk", def.as_bytes()).expect("16 params at the edges, and hours 23 to 0");
        for (def, why) in cases {
            let def = format!(r#"{{"id": "Chat", "actor": "{name}", {def}}}"#);
            let said = c.declare("talk", def.as_bytes()).unwrap_err().to_string();
            assert!(said.contains(why), "{def}: {said}");
        }
        let game = r#"{"id": "Chat", "actor": "Npc_Villager", "start": "a", "nodes": {"a": {"say": "x"}}}"#;
        let said = c.declare("talk", game.as_bytes()).unwrap_err().to_string();
        assert!(said.contains("is one this mod's actor() gave"), "{said}");
        let fine = format!(
            r#"{{"id": "Chat", "actor": "{name}", "start": "a", "nodes": {{
                "a": {{"say": "x", "choices": [{{"text": "more", "to": "a"}}, {{"text": "enough"}}]}}}}}}"#
        );
        c.declare("talk", fine.as_bytes()).expect("a text that comes round again by a choice");
        let again = fine.replace("Chat", "Other");
        assert!(c.declare("talk", again.as_bytes()).unwrap_err().to_string().contains("has a talk already"));
    }
}
