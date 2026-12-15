//! `longshot/world` (world.c, worldstate.c, travel.c) and `player.setAge`: rays cast by the physics step, the
//! destinations and travel through the host's own map change, and the world's story state by Longshot's names.
//!
//! A ray is asked into game-core's slots and settled at a later frame's world step with its hit (or null: no world to ask,
//! or not cast in [`RAY_FRAMES`] frames). A travel or an age switch goes into the host's one queue of map changes and
//! is settled by ticket once taken (or given up after [`TRAVEL_WAIT_FRAMES`]). With nothing asked, a frame costs a
//! load.

use game_sites::MainThread;

use crate::bindings::{GameMode, Permission, RayKind, RayOptions, Vec3, WorldApi, resolve};
use crate::call::{CallCx, ModId, Promise};
use crate::error::{ApiError, ApiResult, ErrorClass};
use crate::journal::{FlagKind, Write};
use crate::value::Json;

use super::Services;

/// Rays a mod may ask in one frame.
pub const RAYS_A_FRAME: usize = 64;
/// Frames a ray waits for a step before it settles null.
pub const RAY_FRAMES: i64 = 4;
/// Frames an ask of travel waits to be taken (30 s at 60) before it is cancelled.
pub const TRAVEL_WAIT_FRAMES: i64 = 1800;
/// Frames a travel the event manager answered 0 to is waited on: the game sends it once more 1.5 s after the request, and
/// that resend is not the ticket's, so a load that comes in this time is the travel taken.
const RESEND_FRAMES: i64 = 240;
/// Asks of travel waiting at once (all mods).
pub const TRAVELS: usize = 8;

/// One part of the world's state: a few of the game's own saved switches, by their names' hashes, and the value
/// each has when the part is on. The fake game has the same table (`lib/services.js` `WORLD_STATES`).
struct WorldState {
    name: &'static str,
    flags: &'static [(u32, bool)],
}

const STATES: [WorldState; 13] = [
    // (the two blockers of the forest's exit, off)
    WorldState { name: "openForest", flags: &[(0xe5dc_5674, false), (0xf0fd_e374, false)] },
    WorldState { name: "openDoorOfTime", flags: &[(0x727c_2cbd, true)] },
    WorldState { name: "kakarikoGate", flags: &[(0x1989_8d14, true)] },
    WorldState { name: "gerudoCard", flags: &[(0x0e62_64c7, true)] },
    WorldState { name: "ganonCastleGate", flags: &[(0x8f89_5a5c, true)] },
    WorldState { name: "trialForest", flags: &[(0x6c72_86ee, true)] },
    WorldState { name: "trialFire", flags: &[(0x5be5_ac4d, true)] },
    WorldState { name: "trialWater", flags: &[(0x0942_ae9c, true)] },
    WorldState { name: "trialShadow", flags: &[(0xba2e_06e0, true)] },
    WorldState { name: "trialSpirit", flags: &[(0xbe1b_a489, true)] },
    WorldState { name: "trialLight", flags: &[(0x444d_4c74, true)] },
    WorldState { name: "trialsCleared", flags: &[(0x36aa_dc2d, true)] },
    WorldState { name: "ganonBossKey", flags: &[(0x2fd5_9293, true)] },
];

struct Ray {
    owner: ModId,
    promise: Promise,
    slot: usize,
    frame: i64,
    /// What was asked: its settle, a list or one hit, a ray's hits or a shape's.
    cast: Cast,
    /// The asker holds `actors.read`: its hits name their actors.
    keys: bool,
}

/// One of the world's casts: the function's resolver, and how its answer is given.
#[derive(Clone, Copy)]
struct Cast {
    settle: fn(Promise, Json),
    /// Every hit, as a list (`rayAll`, the `All`s, the overlaps).
    list: bool,
    /// A shape's: its hits are ShapeHits (with `center`).
    shape: bool,
}

/// The largest radius or half extent of a shape, in metres.
const SHAPE_MAX: f64 = 50.0;
/// The largest height of a capsule, in metres.
const HEIGHT_MAX: f64 = 100.0;

struct Travel {
    promise: Promise,
    /// `world.travel`'s or `player.setAge`'s resolver.
    settle: fn(Promise, Json),
    ticket: game_core::travel::Ticket,
    frames: i64,
}

/// The world service's state.
#[derive(Default)]
pub(crate) struct WorldService {
    rays: Vec<Ray>,
    travels: Vec<Travel>,
    /// Link and the mods' exits.
    exit: ExitLatch,
    /// The travels to mods' entrances asked for and not yet taken (or not).
    arrivals: Vec<ArrivalAsk>,
    /// The entrance of a mod's Link was last taken to.
    pub(super) arrived: Option<Arrived>,
}

/// Frames before an exit whose travel was not taken is asked for again, Link still in it (2 s at 60).
const EXIT_AGAIN: i64 = 120;

/// Link and the mods' exits: an exit's travel is asked for once each time he steps into one, and again (after
/// [`EXIT_AGAIN`]) while he stays in it when that travel was not taken.
#[derive(Debug, Default)]
struct ExitLatch {
    /// He is in an exit whose travel was asked for, or he arrived inside one: none is asked for until he is out of every
    /// exit.
    held: bool,
    /// The frame before which no exit is asked for (the last one's travel was not taken).
    again_at: i64,
}

impl ExitLatch {
    /// A frame in play, Link in an exit or not: whether its travel is asked for now.
    fn frame(&mut self, inside: bool, frame: i64) -> bool {
        if !inside {
            self.held = false;
            return false;
        }
        if self.held || frame < self.again_at {
            return false;
        }
        self.held = true;
        true
    }

    /// A map loads: wherever Link arrives, inside an exit too (an entrance placed in one), it is not taken until he has
    /// stepped out of it.
    fn loading(&mut self) {
        self.held = true;
    }

    /// The exit's travel was not taken (refused, or Link was not in play long enough): asked for again in a while.
    fn not_taken(&mut self, frame: i64) {
        self.held = false;
        self.again_at = frame + EXIT_AGAIN;
    }
}

/// Where a travel to a mod's entrance goes: its map, and the entrance's flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Arrived {
    pub(super) map: String,
    pub(super) flag: Option<String>,
}

/// A travel to a mod's entrance asked for, until it is taken or not.
struct ArrivalAsk {
    ticket: game_core::travel::Ticket,
    /// The flags it changed: each one's hash, the value it had and the value it was given (put back when not taken).
    undo: Vec<(u32, bool, bool)>,
    to: Arrived,
    /// The entrance with its mod's name, kept with the save once Link is there.
    name: String,
    /// The map asked for is the one Link was in: no load comes between.
    here: bool,
    /// An exit's.
    exit: bool,
    frames: i64,
    /// Frames waited for the game's own resend of a travel its event manager answered 0 to.
    resent: i64,
}

/// What came of a travel's ticket: `None` while it waits; taken; or not, with why (`None`: a later ask replaced it).
fn taken(state: &game_core::travel::TicketState) -> Option<Result<(), Option<String>>> {
    use game_core::travel::{Outcome, TicketState};
    match state {
        TicketState::Waiting => None,
        TicketState::Done(Outcome::Sent { accepted: true, .. } | Outcome::AlreadyThatAge) => Some(Ok(())),
        TicketState::Done(Outcome::Sent { accepted: false, .. }) => {
            Some(Err(Some("the game's event manager did not take the request".to_owned())))
        }
        TicketState::Done(Outcome::Refused(why)) => Some(Err(Some(why.to_string()))),
        TicketState::Gone => Some(Err(None)),
    }
}

/// The flags of a map's entrances (`flags`, the target's left out) that a travel into it clears: every one, in a map Link
/// is not in. In his own (`here`), the entrance he stands at keeps its flag, or the travel is refused: the one he was last
/// taken to (`arrived`); when that is not known (he came by the game's own way, or a save loaded), every flag set now
/// (`set`) stays, and from that travel on it is known.
fn flags_cleared(
    flags: Vec<String>,
    map: &str,
    here: Option<&str>,
    arrived: Option<&Arrived>,
    set: impl Fn(&str) -> bool,
) -> Vec<String> {
    if here != Some(map) {
        return flags;
    }
    match arrived.filter(|a| a.map == map) {
        Some(a) => flags.into_iter().filter(|f| a.flag.as_deref() != Some(f.as_str())).collect(),
        None => flags.into_iter().filter(|f| !set(f)).collect(),
    }
}

fn find_state(name: &str) -> ApiResult<&'static WorldState> {
    STATES.iter().find(|s| s.name == name).ok_or_else(|| {
        let shown: String = name.chars().take(60).collect();
        ApiError::new(
            ErrorClass::UnknownName,
            format!("{shown:?} is no part of the world's state the host knows (world.states() lists them)"),
        )
    })
}

fn travel_json(done: bool, map: Option<&str>, why: Option<&str>) -> Json {
    let v = serde_json::json!({ "done": done, "map": map, "why": why });
    Json::from_value(&v).unwrap_or_else(|_| Json::null())
}

fn v3(v: &[f32; 3]) -> serde_json::Value {
    serde_json::json!({ "x": v[0], "y": v[1], "z": v[2] })
}

/// One hit as a RayHit: its kind, and its actor's key when the asker may read the actors (`keys`, the listed actors'
/// keys by their bodies' handles).
fn hit_value(h: &game_core::rays::Hit, keys: Option<&[(u64, String)]>, shape: bool) -> Option<serde_json::Value> {
    let fin = |v: &[f32; 3]| v.iter().all(|c| c.is_finite());
    if !fin(&h.position) || !fin(&h.normal) || !fin(&h.center) || !h.distance.is_finite() {
        return None;
    }
    let kind = RayKind::ALL.get(h.kind as usize).map(|k| k.name());
    let actor = keys.and_then(|k| k.iter().find(|(handle, _)| h.body != 0 && *handle == h.body)).map(|(_, key)| key);
    let mut v = serde_json::json!({
        "hit": true,
        "position": v3(&h.position),
        "normal": v3(&h.normal),
        "distance": h.distance.max(0.0),
        "kind": kind,
        "actorKey": actor,
        "inside": h.inside,
    });
    if shape {
        v["center"] = v3(&h.center);
    }
    Some(v)
}

/// A single cast's answer (`ray`, a shape's cast): its nearest hit, a miss (the end, the whole length), or null (not
/// cast, unreadable).
fn ray_json(a: &game_core::rays::Answer, keys: Option<&[(u64, String)]>, shape: bool) -> Json {
    let v = match a.hit {
        None => return Json::null(),
        Some(true) => match a.hits().first().and_then(|h| hit_value(h, keys, shape)) {
            Some(v) => v,
            None => return Json::null(),
        },
        Some(false) => {
            if !a.position.iter().all(|c| c.is_finite()) || !a.distance.is_finite() {
                return Json::null();
            }
            let mut v = serde_json::json!({
                "hit": false, "position": v3(&a.position), "normal": null, "distance": a.distance.max(0.0),
                "kind": null, "actorKey": null, "inside": false,
            });
            if shape {
                v["center"] = v3(&a.position);
            }
            v
        }
    };
    Json::from_value(&v).unwrap_or_else(|_| Json::null())
}

/// A list's answer (`rayAll`, the `All`s, the overlaps): its hits, nearest first (none: an empty list), or null (not
/// cast).
fn ray_all_json(a: &game_core::rays::Answer, keys: Option<&[(u64, String)]>, shape: bool) -> Json {
    if a.hit.is_none() {
        return Json::null();
    }
    let list: Vec<serde_json::Value> = a.hits().iter().filter_map(|h| hit_value(h, keys, shape)).collect();
    Json::from_value(&serde_json::Value::Array(list)).unwrap_or_else(|_| Json::null())
}

/// The listed actors' bodies' handles, each with the actor's key (`actors.list`'s), for the hits' `actorKey`.
fn actor_keys(main: &MainThread) -> Vec<(u64, String)> {
    (0..game_core::actors::count(main))
        .filter_map(|i| game_core::actors::at(main, i))
        .flat_map(|a| {
            let key = format!("{}.{}", a.handle.id, a.handle.generation);
            game_core::rays::actor_handles(a.address).into_iter().map(move |h| (h, key.clone()))
        })
        .collect()
}

impl Services {
    fn travel_queue(
        &self,
        cx: &CallCx<'_>,
        ticket: Option<game_core::travel::Ticket>,
        age: bool,
        settle: fn(Promise, Json),
        promise: Promise,
    ) {
        let mut w = self.world.borrow_mut();
        let Some(ticket) = ticket.filter(|t| t.0 > 0) else {
            settle(promise, travel_json(false, None, Some("the game has no such destination")));
            return;
        };
        if w.travels.len() >= TRAVELS {
            settle(promise, travel_json(false, None, Some("too many travels waiting")));
            return;
        }
        w.travels.push(Travel { promise, settle, ticket, frames: 0 });
        host_sys::log::info(&format!(
            "travel: {} asked for {} (ticket {})",
            cx.mod_id,
            if age { "an age switch" } else { "a map change" },
            ticket.0
        ));
    }

    /// `player.setAge`.
    pub(crate) fn travel_age(&self, cx: &CallCx<'_>, age: &str, promise: Promise) -> ApiResult<()> {
        let adult = match age {
            "adult" => true,
            "child" => false,
            other => {
                let shown: String = other.chars().take(40).collect();
                return Err(ApiError::argument(format!("an age is \"child\" or \"adult\", not {shown:?}")));
            }
        };
        self.travel_queue(cx, Some(game_core::travel::ask_age(adult)), true, resolve::player_set_age, promise);
        Ok(())
    }

    /// A travel to a mod's entrance asked for: its flag set, and the flags of the map's other entrances cleared
    /// ([`flags_cleared`]: in the map Link is in, the entrance he stands at keeps its own). What it changed is put back
    /// when the travel is not taken ([`Services::arrivals_settle`]). `name`: the entrance with its mod's, kept with the
    /// save once the travel is taken. Why not, when it cannot be asked for.
    pub(crate) fn arrival_ask(
        &self,
        name: &str,
        a: &content::plan::Arrival,
        exit: bool,
    ) -> Result<game_core::travel::Ticket, &'static str> {
        let mgr = game_core::flags::GameData::current().ok_or("no save is loaded")?;
        let child = game_core::travel::situation().is_none_or(|s| s.child);
        let map = a.maps[usize::from(!child)].as_deref().ok_or("the entrance has no map for Link's age")?;
        let to = game_core::travel::place(map, &a.start, &a.boot).ok_or("the entrance's names are too long")?;
        let had = |flag: &str| {
            let h = super::game::flag_hash(flag);
            mgr.bool(h).map(|v| (h, v))
        };
        let mut undo = Vec::new();
        let mut set = |(h, was): (u32, bool), v: bool| {
            let done = mgr.set_bool(h, v).is_ok();
            if done && was != v {
                undo.push((h, was, v));
            }
            done
        };
        // (the target's first: without it there is nothing to ask, and nothing is changed)
        if let Some(f) = &a.flag
            && !had(f).is_some_and(|h| set(h, true))
        {
            return Err("the game has no flag of the entrance's (its content was not added)");
        }
        let here = game_core::travel::current_map();
        let arrived = self.world.borrow().arrived.clone();
        let all = self.content_arrival_flags(map, a.flag.as_deref());
        let is_set = |f: &str| had(f).is_some_and(|(_, v)| v);
        for f in flags_cleared(all, map, here.as_deref(), arrived.as_ref(), is_set) {
            if let Some(h) = had(&f) {
                set(h, false);
            }
        }
        let ticket = game_core::travel::ask_place(to);
        let mut w = self.world.borrow_mut();
        if w.arrivals.len() >= TRAVELS {
            w.arrivals.remove(0);
        }
        let to = Arrived { map: map.to_owned(), flag: a.flag.clone() };
        let (name, here) = (name.to_owned(), here.as_deref() == Some(map));
        w.arrivals.push(ArrivalAsk { ticket, undo, to, name, here, exit, frames: 0, resent: 0 });
        Ok(ticket)
    }

    /// The travels to entrances asked for, as they are taken or not: one taken is where Link arrives; one not taken has
    /// the flags it changed put back (each still as it left it), and an exit's is asked for again while he stays in it.
    fn arrivals_settle(&self, main: &MainThread) {
        if self.world.borrow().arrivals.is_empty() {
            return;
        }
        let asks = std::mem::take(&mut self.world.borrow_mut().arrivals);
        let frame = self.frame_no();
        let loading = self.game_mode() == GameMode::Loading;
        for mut a in asks {
            let state = game_core::travel::ticket_state(a.ticket);
            let declined = matches!(
                state,
                game_core::travel::TicketState::Done(game_core::travel::Outcome::Sent { accepted: false, .. })
            );
            let result = if declined && loading {
                // (the game's resend was taken: Link is loading the map)
                Some(Ok(()))
            } else if declined && a.resent < RESEND_FRAMES {
                a.resent += 1;
                self.world.borrow_mut().arrivals.push(a);
                continue;
            } else {
                taken(&state)
            };
            let why = match result {
                None if a.frames < TRAVEL_WAIT_FRAMES => {
                    a.frames += 1;
                    self.world.borrow_mut().arrivals.push(a);
                    continue;
                }
                None => {
                    game_core::travel::cancel(a.ticket);
                    "not taken: Link was not in play (a menu, an event, a load) for 30 s".to_owned()
                }
                Some(Ok(())) => {
                    self.arrival_asked(main, a.name, &a.to.map, a.here);
                    self.world.borrow_mut().arrived = Some(a.to);
                    continue;
                }
                // (a later ask replaced it: the flags are that one's now)
                Some(Err(None)) => continue,
                Some(Err(Some(why))) => why,
            };
            if let Some(mgr) = game_core::flags::GameData::current() {
                for (h, was, given) in a.undo {
                    if mgr.bool(h) == Some(given) {
                        let _ = mgr.set_bool(h, was);
                    }
                }
            }
            if a.exit {
                self.world.borrow_mut().exit.not_taken(frame);
                let to = a.to.map;
                host_sys::log::warn(&format!("travel: an exit's travel to {to} was not taken: {why}; asked again"));
            }
        }
    }

    /// The mods' exits: Link in one of them is taken to its entrance.
    fn exits_step(&self) {
        let mode = self.game_mode();
        if mode == GameMode::Loading {
            self.world.borrow_mut().exit.loading();
        }
        if mode != GameMode::Play {
            return;
        }
        let exits = self.content_exits();
        if exits.is_empty() {
            return;
        }
        let (Some(map), p) = (game_core::travel::current_map(), game_core::player::read()) else { return };
        let Some(at) = p.pos.filter(|_| p.present) else { return };
        let at = at.map(f64::from);
        let inside = exits.into_iter().find(|(_, e)| e.maps.iter().flatten().any(|m| *m == map) && e.holds_link(at));
        let frame = self.frame_no();
        if !self.world.borrow_mut().exit.frame(inside.is_some(), frame) {
            return;
        }
        let Some((id, exit)) = inside else { return };
        let asked = match self.content_arrival(&id, &exit.to) {
            Some(a) => self.arrival_ask(&Self::arrival_name(&id, &exit.to), &a, true).map(|_| ()),
            None => Err("no such entrance (its mod is off, or has none of that id)"),
        };
        match asked {
            Ok(()) => host_sys::log::info(&format!("travel: {id}: an exit in {map} to {}", exit.to)),
            Err(why) => host_sys::log::warn(&format!("travel: {id}: an exit in {map} to {}: {why}", exit.to)),
        }
    }

    /// The world's frame (after `update`, before the Promises settle): the rays answered or given up, and the travels
    /// taken settled.
    pub(crate) fn world_step(&mut self, main: &MainThread) {
        self.arrivals_settle(main);
        self.arrivals_step(main);
        self.adventure_step(main);
        self.exits_step();
        let running = !self.running.get_mut().is_empty();
        let frame = self.frame_no();
        let w = self.world.get_mut();
        if !w.rays.is_empty() {
            let rays = std::mem::take(&mut w.rays);
            // (the actors' keys by their bodies: read once a frame, when an answer that names them came)
            let mut keys: Option<Vec<(u64, String)>> = None;
            for r in rays {
                let (settle, c) = (r.cast.settle, r.cast);
                if let Some(a) = game_core::rays::take(main, r.slot) {
                    let named = r.keys && a.hits().iter().any(|h| h.body != 0);
                    let keys = named.then(|| keys.get_or_insert_with(|| actor_keys(main)).as_slice());
                    let v = if c.list { ray_all_json(&a, keys, c.shape) } else { ray_json(&a, keys, c.shape) };
                    settle(r.promise, v);
                } else if !running || frame - r.frame >= RAY_FRAMES {
                    game_core::rays::cancel(main, r.slot);
                    settle(r.promise, Json::null());
                } else {
                    w.rays.push(r);
                }
            }
            if w.rays.is_empty() {
                game_core::rays::idle(main);
            }
        }
        let travels = std::mem::take(&mut w.travels);
        for mut t in travels {
            use game_core::travel::{Outcome, TicketState};
            match game_core::travel::ticket_state(t.ticket) {
                TicketState::Waiting => {
                    t.frames += 1;
                    if t.frames < TRAVEL_WAIT_FRAMES {
                        w.travels.push(t);
                        continue;
                    }
                    game_core::travel::cancel(t.ticket);
                    let why = "not taken: Link was not in play (a menu, an event, a load) for 30 s";
                    (t.settle)(t.promise, travel_json(false, None, Some(why)));
                }
                TicketState::Done(Outcome::Sent { map, accepted }) => {
                    let why = (!accepted).then_some("the game's event manager did not take the request");
                    (t.settle)(t.promise, travel_json(true, Some(&map), why));
                }
                TicketState::Done(Outcome::AlreadyThatAge) => {
                    (t.settle)(t.promise, travel_json(true, None, None));
                }
                TicketState::Done(Outcome::Refused(why)) => {
                    (t.settle)(t.promise, travel_json(false, None, Some(&why.to_string())));
                }
                TicketState::Gone => {
                    let why = "replaced by a later travel (a mod's, the Debug tab's or the control bridge's)";
                    (t.settle)(t.promise, travel_json(false, None, Some(why)));
                }
            }
        }
    }

    /// A stopped mod's rays let go.
    pub(crate) fn world_gone(&self, main: &MainThread, id: &ModId) {
        let mut w = self.world.borrow_mut();
        w.rays.retain(|r| {
            if &r.owner == id {
                game_core::rays::cancel(main, r.slot);
                false
            } else {
                true
            }
        });
    }
}

impl Services {
    /// The rays and the shapes: the kinds the options leave on (all but Link by default), the ignored actor's group, the
    /// ask handed to the game side (a shape's, swept or put at `from`).
    #[allow(clippy::too_many_arguments, reason = "each of the world's casts says its own")]
    fn cast_ask(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        options: &RayOptions,
        promise: Promise,
        cast: Cast,
        shape: Option<game_core::rays::Shape>,
        overlap: bool,
    ) -> ApiResult<()> {
        use game_core::rays::Kind;
        let main = cx.main()?;
        let frame = self.frame_no();
        let mut w = self.world.borrow_mut();
        let mine = w.rays.iter().filter(|r| &r.owner == cx.mod_id && r.frame == frame).count();
        if mine >= RAYS_A_FRAME {
            return Err(ApiError::limit(format!(
                "{mine} rays in one frame already: at most {RAYS_A_FRAME} a frame a mod"
            )));
        }
        let on = [
            (options.ground, true, Kind::Ground),
            (options.objects, true, Kind::Object),
            (options.characters, true, Kind::Character),
            (options.water, true, Kind::Water),
            (options.player, false, Kind::Player),
        ];
        let kinds = on.iter().filter(|(v, d, _)| v.unwrap_or(*d)).fold(0u8, |m, (_, _, k)| m | k.bit());
        // (an actor's key, "id.generation": its bodies' group, as the actor is now; a key of no listed actor, none)
        let group = options.ignore.as_deref().and_then(|key| {
            let (id, generation) = key.split_once('.')?;
            let handle = game_core::actors::Handle { id: id.parse().ok()?, generation: generation.parse().ok()? };
            game_core::rays::actor_group(game_core::actors::find(main, handle)?.address)
        });
        let ask = game_core::rays::Ask {
            from: [from.x as f32, from.y as f32, from.z as f32],
            to: [to.x as f32, to.y as f32, to.z as f32],
            kinds,
            group,
            all: cast.list,
            shape,
            overlap,
        };
        let slot = game_core::rays::ask(main, &ask).ok_or_else(|| {
            ApiError::limit(format!(
                "the game has {} rays waiting already, every mod's together",
                game_core::rays::RAYS
            ))
        })?;
        let keys = self.holds_p(cx.mod_id, Permission::ActorsRead);
        w.rays.push(Ray { owner: cx.mod_id.clone(), promise, slot, frame, cast, keys });
        Ok(())
    }
}

/// A shape's radius: more than 0, at most [`SHAPE_MAX`].
fn radius_of(radius: f64) -> ApiResult<f32> {
    let converted = radius as f32;
    if !(radius > 0.0 && radius <= SHAPE_MAX && converted.is_finite() && converted > 0.0) {
        return Err(ApiError::argument(format!(
            "a shape's radius is more than 0 and at most {SHAPE_MAX} m, not {radius}"
        )));
    }
    Ok(converted)
}

/// An upright capsule of `radius` and whole `height` (one of twice the radius or less: a sphere).
fn capsule_of(radius: f64, height: f64) -> ApiResult<game_core::rays::Shape> {
    let r = radius_of(radius)?;
    if !(height.is_finite() && (0.0..=HEIGHT_MAX).contains(&height)) {
        return Err(ApiError::argument(format!("a capsule's height is 0 to {HEIGHT_MAX} m, not {height}")));
    }
    let half_height = (height / 2.0 - radius).max(0.0) as f32;
    Ok(if half_height > 0.0 {
        game_core::rays::Shape::Capsule { radius: r, half_height }
    } else {
        game_core::rays::Shape::Sphere { radius: r }
    })
}

/// A box of half extents along the world's axes, each more than 0, at most [`SHAPE_MAX`].
fn box_of(half: &Vec3) -> ApiResult<game_core::rays::Shape> {
    let h = [half.x, half.y, half.z];
    let converted = h.map(|v| v as f32);
    if !h.iter().all(|v| *v > 0.0 && *v <= SHAPE_MAX) || !converted.iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err(ApiError::argument(format!("a box's half extents are each more than 0 and at most {SHAPE_MAX} m")));
    }
    Ok(game_core::rays::Shape::Box { half: converted })
}

/// A function's cast: its resolver, a list or one hit, a shape's or a ray's.
const fn cast(settle: fn(Promise, Json), list: bool, shape: bool) -> Cast {
    Cast { settle, list, shape }
}

impl WorldApi for Services {
    fn ray(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        self.cast_ask(cx, from, to, options, promise, cast(resolve::world_ray, false, false), None, false)
    }

    fn ray_all(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        self.cast_ask(cx, from, to, options, promise, cast(resolve::world_ray_all, true, false), None, false)
    }

    fn sphere_cast(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        radius: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = game_core::rays::Shape::Sphere { radius: radius_of(radius)? };
        self.cast_ask(cx, from, to, options, promise, cast(resolve::world_sphere_cast, false, true), Some(shape), false)
    }

    fn sphere_cast_all(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        radius: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = game_core::rays::Shape::Sphere { radius: radius_of(radius)? };
        self.cast_ask(
            cx,
            from,
            to,
            options,
            promise,
            cast(resolve::world_sphere_cast_all, true, true),
            Some(shape),
            false,
        )
    }

    fn capsule_cast(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        radius: f64,
        height: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = capsule_of(radius, height)?;
        self.cast_ask(
            cx,
            from,
            to,
            options,
            promise,
            cast(resolve::world_capsule_cast, false, true),
            Some(shape),
            false,
        )
    }

    fn capsule_cast_all(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        radius: f64,
        height: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = capsule_of(radius, height)?;
        self.cast_ask(
            cx,
            from,
            to,
            options,
            promise,
            cast(resolve::world_capsule_cast_all, true, true),
            Some(shape),
            false,
        )
    }

    fn box_cast(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        half_extents: &Vec3,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = box_of(half_extents)?;
        self.cast_ask(cx, from, to, options, promise, cast(resolve::world_box_cast, false, true), Some(shape), false)
    }

    fn box_cast_all(
        &self,
        cx: &mut CallCx<'_>,
        from: &Vec3,
        to: &Vec3,
        half_extents: &Vec3,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = box_of(half_extents)?;
        self.cast_ask(cx, from, to, options, promise, cast(resolve::world_box_cast_all, true, true), Some(shape), false)
    }

    fn overlap_sphere(
        &self,
        cx: &mut CallCx<'_>,
        center: &Vec3,
        radius: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = game_core::rays::Shape::Sphere { radius: radius_of(radius)? };
        self.cast_ask(
            cx,
            center,
            center,
            options,
            promise,
            cast(resolve::world_overlap_sphere, true, true),
            Some(shape),
            true,
        )
    }

    fn overlap_capsule(
        &self,
        cx: &mut CallCx<'_>,
        center: &Vec3,
        radius: f64,
        height: f64,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = capsule_of(radius, height)?;
        self.cast_ask(
            cx,
            center,
            center,
            options,
            promise,
            cast(resolve::world_overlap_capsule, true, true),
            Some(shape),
            true,
        )
    }

    fn overlap_box(
        &self,
        cx: &mut CallCx<'_>,
        center: &Vec3,
        half_extents: &Vec3,
        options: &RayOptions,
        promise: Promise,
    ) -> ApiResult<()> {
        let shape = box_of(half_extents)?;
        self.cast_ask(
            cx,
            center,
            center,
            options,
            promise,
            cast(resolve::world_overlap_box, true, true),
            Some(shape),
            true,
        )
    }

    fn destinations(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        let list: Vec<serde_json::Value> = (0..)
            .map_while(|i| {
                Some((game_core::travel::DESTINATIONS.get(i)?.name, game_core::travel::destination_maps(i)?))
            })
            .map(|(name, (child, adult))| serde_json::json!({ "name": name, "child": child, "adult": adult }))
            .collect();
        Json::from_value(&serde_json::Value::Array(list))
    }

    fn travel(&self, cx: &mut CallCx<'_>, map: &str, promise: Promise) -> ApiResult<()> {
        // (a destination's own name first: two share a map, Hyrule Field and its Market side)
        let by_name = game_core::travel::DESTINATIONS.iter().position(|d| d.name == map);
        let index = by_name.or_else(|| {
            (0..)
                .map_while(|i| game_core::travel::destination_maps(i).map(|m| (i, m)))
                .find(|(_, (c, a))| *c == Some(map) || *a == Some(map))
                .map(|(i, _)| i)
        });
        let Some(i) = index else {
            let shown: String = map.chars().take(80).collect();
            return Err(ApiError::new(
                ErrorClass::UnknownName,
                format!("{shown:?} is no destination's name or map (world.destinations() lists them)"),
            ));
        };
        self.travel_queue(cx, game_core::travel::ask_teleport(i), false, resolve::world_travel, promise);
        Ok(())
    }

    fn travel_to(&self, cx: &mut CallCx<'_>, entrance: &str, promise: Promise) -> ApiResult<()> {
        let Some(a) = self.content_arrival(cx.mod_id, entrance) else {
            let shown: String = entrance.chars().take(80).collect();
            return Err(ApiError::argument(format!(
                "{shown:?} is no entrance of a mod's (content.entrance): \":Id\" of this one's, \"owner/name:Id\" another's"
            )));
        };
        match self.arrival_ask(&Self::arrival_name(cx.mod_id, entrance), &a, false) {
            Ok(ticket) => self.travel_queue(cx, Some(ticket), false, resolve::world_travel_to, promise),
            Err(why) => resolve::world_travel_to(promise, travel_json(false, None, Some(why))),
        }
        Ok(())
    }

    fn states(&self, _cx: &mut CallCx<'_>) -> ApiResult<Vec<String>> {
        Ok(STATES.iter().map(|s| s.name.to_owned()).collect())
    }

    fn state(&self, _cx: &mut CallCx<'_>, name: &str) -> ApiResult<Option<bool>> {
        let s = find_state(name)?;
        let Some(mgr) = game_core::flags::GameData::current() else { return Ok(None) };
        let mut on = true;
        for (h, want) in s.flags {
            let Some(v) = mgr.bool(*h) else { return Ok(None) };
            on &= v == *want;
        }
        Ok(Some(on))
    }

    fn set_state(&self, cx: &mut CallCx<'_>, name: &str, value: bool) -> ApiResult<bool> {
        let main = cx.main()?;
        let s = find_state(name)?;
        let Some(mgr) = game_core::flags::GameData::current() else { return Ok(false) };
        if self.game_mode() != GameMode::Play || game_core::state::loading(mgr) == Some(true) {
            return Ok(false);
        }
        for (h, _) in s.flags {
            if mgr.bool(*h).is_none() {
                host_sys::log::warn(&format!("world: {}: the game has no flag {h:08x}: {} not set", cx.mod_id, s.name));
                return Ok(false);
            }
        }
        for (h, on) in s.flags {
            let was = mgr.bool(*h).unwrap_or(false);
            let to = if value { *on } else { !*on };
            if mgr.set_bool_queued(&mut game_core::call::OwnThread, *h, to).is_ok() {
                self.journal.borrow_mut().write(
                    main,
                    cx.mod_id,
                    Write::Flag {
                        hash: *h,
                        kind: FlagKind::Bool,
                        name: s.name.to_owned(),
                        before: i64::from(was),
                        after: i64::from(to),
                    },
                );
            }
        }
        host_sys::log::info(&format!("world: {} set {} {}", cx.mod_id, s.name, if value { "on" } else { "off" }));
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exit_is_asked_once_as_he_steps_in_and_again_when_not_taken() {
        let mut l = ExitLatch::default();
        assert!(!l.frame(false, 1), "outside");
        assert!(l.frame(true, 2), "stepped in: asked");
        assert!(!l.frame(true, 3), "still in: not again");
        l.not_taken(3);
        assert!(!l.frame(true, 3 + EXIT_AGAIN - 1), "refused: not at once");
        assert!(l.frame(true, 3 + EXIT_AGAIN), "refused, still in: asked again");
        assert!(!l.frame(false, 200));
        assert!(l.frame(true, 201), "out and in again: asked");
        l.loading();
        assert!(!l.frame(true, 300), "arrived inside one: not taken");
        assert!(!l.frame(false, 301));
        assert!(l.frame(true, 302), "stepped out and in");
    }

    #[test]
    fn a_tickets_outcome_says_taken_or_why_not() {
        use game_core::travel::{Outcome, Refusal, TicketState};
        assert_eq!(taken(&TicketState::Waiting), None);
        let sent = |accepted| TicketState::Done(Outcome::Sent { map: "M".to_owned(), accepted });
        assert_eq!(taken(&sent(true)), Some(Ok(())));
        assert!(matches!(taken(&sent(false)), Some(Err(Some(_)))));
        assert_eq!(
            taken(&TicketState::Done(Outcome::Refused(Refusal::Loading))),
            Some(Err(Some(Refusal::Loading.to_string())))
        );
        assert_eq!(taken(&TicketState::Gone), Some(Err(None)), "replaced: nothing to put back");
    }

    #[test]
    fn a_travel_clears_the_maps_other_entrances_but_the_one_he_stands_at() {
        let flags = || vec!["m.ArriveA".to_owned(), "m.ArriveB".to_owned(), "m.ArriveC".to_owned()];
        let none = |_: &str| false;
        assert_eq!(flags_cleared(flags(), "Cave", Some("Field"), None, none), flags(), "another map: all");
        let at_b = Arrived { map: "Cave".to_owned(), flag: Some("m.ArriveB".to_owned()) };
        assert_eq!(
            flags_cleared(flags(), "Cave", Some("Cave"), Some(&at_b), none),
            ["m.ArriveA", "m.ArriveC"],
            "his map: all but the one he came by"
        );
        let always = Arrived { map: "Cave".to_owned(), flag: None };
        assert_eq!(
            flags_cleared(flags(), "Cave", Some("Cave"), Some(&always), none),
            flags(),
            "came by one of no flag"
        );
        let elsewhere = Arrived { map: "Field".to_owned(), flag: Some("m.ArriveB".to_owned()) };
        let set = |f: &str| f == "m.ArriveC";
        assert_eq!(
            flags_cleared(flags(), "Cave", Some("Cave"), Some(&elsewhere), set),
            ["m.ArriveA", "m.ArriveB"],
            "not known: those set stay"
        );
        // (travels within the map one after another: at most the target's and the one he stands at stay set)
        let mut on: Vec<String> = Vec::new();
        let mut arrived: Option<Arrived> = None;
        for to in ["m.ArriveA", "m.ArriveB", "m.ArriveC", "m.ArriveA", "m.ArriveB"] {
            let others: Vec<String> = flags().into_iter().filter(|f| f != to).collect();
            let set = |f: &str| on.iter().any(|o| o == f);
            let cleared = flags_cleared(others, "Cave", Some("Cave"), arrived.as_ref(), set);
            on.retain(|f| !cleared.contains(f));
            if !on.iter().any(|f| f == to) {
                on.push(to.to_owned());
            }
            arrived = Some(Arrived { map: "Cave".to_owned(), flag: Some(to.to_owned()) });
            assert!(on.len() <= 2, "{on:?}");
        }
    }

    #[test]
    fn the_states_are_named_once_and_travel_answers_are_records() {
        let mut names: Vec<_> = STATES.iter().map(|s| s.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), STATES.len());
        assert!(find_state("trialFire").is_ok());
        assert_eq!(find_state("nope").err().map(|e| e.class), Some(ErrorClass::UnknownName));
        assert_eq!(travel_json(false, None, Some("x")).as_str(), r#"{"done":false,"map":null,"why":"x"}"#);
    }

    #[test]
    fn a_rays_answers_as_ray_hits() {
        use game_core::rays::{Answer, Hit, Kind};
        assert_eq!(ray_json(&Answer::default(), None, false).as_str(), "null", "no world");
        assert_eq!(ray_all_json(&Answer::default(), None, false).as_str(), "null");
        let miss = Answer { hit: Some(false), position: [0.0, 1.0, 0.0], distance: 3.0, ..Answer::default() };
        let v: serde_json::Value = serde_json::from_str(ray_json(&miss, None, false).as_str()).unwrap();
        assert_eq!((v["hit"].as_bool(), v["normal"].is_null(), v["kind"].is_null()), (Some(false), true, true));
        assert_eq!(ray_all_json(&miss, None, false).as_str(), "[]");
        let keese = Hit {
            position: [0.0, 8.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            distance: 2.0,
            kind: Kind::Character,
            body: 5,
            inside: false,
            center: [0.0, 8.0, 0.0],
        };
        let ground = Hit {
            position: [0.0, 6.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            distance: 4.0,
            kind: Kind::Ground,
            body: 9,
            inside: false,
            center: [0.0, 6.0, 0.0],
        };
        let a = Answer {
            hit: Some(true),
            position: keese.position,
            normal: keese.normal,
            distance: 2.0,
            kind: Kind::Character,
            body: 5,
            inside: false,
            center: keese.position,
            more: vec![ground],
        };
        let keys = [(5u64, "12.3".to_owned())];
        let v: serde_json::Value = serde_json::from_str(ray_json(&a, Some(&keys), false).as_str()).unwrap();
        assert_eq!(
            (v["kind"].as_str(), v["actorKey"].as_str(), v["inside"].as_bool()),
            (Some("character"), Some("12.3"), Some(false))
        );
        let v: serde_json::Value = serde_json::from_str(ray_json(&a, None, false).as_str()).unwrap();
        assert!(v["actorKey"].is_null(), "no actors.read: no key");
        let v: serde_json::Value = serde_json::from_str(ray_all_json(&a, Some(&keys), false).as_str()).unwrap();
        let kinds: Vec<&str> = v.as_array().unwrap().iter().filter_map(|h| h["kind"].as_str()).collect();
        assert_eq!(kinds, ["character", "ground"]);
        assert!(v[1]["actorKey"].is_null(), "the ground is no actor's");
        assert!(v[0].get("center").is_none(), "a ray's hit has no centre");
        // (a shape's: its centre, and a miss's at the sweep's end)
        let v: serde_json::Value = serde_json::from_str(ray_json(&a, None, true).as_str()).unwrap();
        assert_eq!(v["center"]["y"].as_f64(), Some(8.0));
        let v: serde_json::Value = serde_json::from_str(ray_json(&miss, None, true).as_str()).unwrap();
        assert_eq!(v["center"]["y"].as_f64(), Some(1.0));
    }

    #[test]
    fn a_shapes_size_is_checked_and_a_short_capsule_is_a_sphere() {
        use game_core::rays::Shape;
        assert_eq!(radius_of(0.5).unwrap(), 0.5);
        for bad in [0.0, -1.0, 1e-100, 50.5, f64::NAN] {
            assert!(radius_of(bad).is_err(), "{bad}");
        }
        assert_eq!(capsule_of(0.3, 1.6).unwrap(), Shape::Capsule { radius: 0.3, half_height: 0.5 });
        assert_eq!(capsule_of(0.5, 0.8).unwrap(), Shape::Sphere { radius: 0.5 }, "twice the radius or less");
        assert!(capsule_of(0.5, 101.0).is_err());
        let v = |x, y, z| Vec3 { x, y, z };
        assert_eq!(box_of(&v(1.0, 2.0, 0.5)).unwrap(), Shape::Box { half: [1.0, 2.0, 0.5] });
        assert!(box_of(&v(1.0, 0.0, 1.0)).is_err());
        assert!(box_of(&v(1e-100, 1.0, 1.0)).is_err());
        assert!(box_of(&v(1.0, 1e-100, 1.0)).is_err());
        assert!(box_of(&v(1.0, 1.0, 1e-100)).is_err());
    }
}
