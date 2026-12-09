//! Events asked for by name (`game.playEvent`): one of the game's events, or a mod's (an EventSetting row a content
//! patch added), started the way the game's own flows start one (`OneShotEventMemberRequestEventByEventName`): the
//! same event request a teleport sends ([`crate::travel::send_request`]), with the event's name and its starter actor,
//! and no arguments. A minigame's host speaking to Link as a round is won, a scene's talk, an item-get after a puzzle.
//!
//! An ask comes from the API's thread and waits in a short queue; Link's update ([`crate::debug::player_update`], on
//! the game's thread that updates him, where the teleport's request is made) sends one at a time, while no event plays
//! and no map loads. The starter is Link unless the ask names an actor (by its address and serial, checked again when
//! it is sent: one gone by then is refused). What came of each ask is kept by its [`Ticket`] ([`state`]).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use guest::GuestCtx;
use host_sys::log;

use crate::actors::ActorRef;
use crate::flags::GameData;
use crate::layout::actors as actor_layout;
use crate::layout::travel as layout;

/// An event's name, at most this long (the request's buffer holds 80 bytes with its nul).
pub const NAME_MAX: usize = 79;
/// Asks waiting at once (every mod together).
pub const WAITING_MAX: usize = 8;
/// Outcomes kept for their askers.
const DONE_KEPT: usize = 32;

/// An ask's number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ticket(pub i32);

/// Why an asked event was not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// This build lacks one of the calls the request needs.
    #[error("this game build cannot send an event request")]
    NoRequest,
    /// The starter actor named is gone (removed, being deleted, another actor in its place).
    #[error("its starter actor is gone")]
    StarterGone,
    /// The request's arg could not be built (the name does not fit its buffer).
    #[error("the game's event request could not be built")]
    NotBuilt,
    /// The game's event manager answered 0: no event of that name, or one it would not start now.
    #[error("the game's event manager did not take it (no event of that name, or none it starts now)")]
    NotTaken,
}

/// What came of an ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Sent, and the event manager took it: the event starts.
    Started,
    /// Not started, and why.
    Refused(Refusal),
}

/// Where an ask is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for Link's update in play, out of an event and a load.
    Waiting,
    /// Taken, and what came of it.
    Done(Outcome),
    /// Cancelled, or no such ticket (or its outcome dropped, [`DONE_KEPT`] later).
    Gone,
}

#[derive(Debug, Clone)]
struct Ask {
    ticket: i32,
    name: String,
    starter: Option<ActorRef>,
}

struct Queue {
    next: i32,
    waiting: VecDeque<Ask>,
    done: VecDeque<(i32, Outcome)>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue { next: 0, waiting: VecDeque::new(), done: VecDeque::new() });
/// Whether an ask waits: Link's every update reads this one word, not the lock.
static ASKED: AtomicBool = AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `name` can be an event's: 1 to [`NAME_MAX`] bytes of ASCII letters, digits and `_` (the game's events and
/// EventSetting rows are named so: `Dm_SY_BancChangeGo`, a mod's `Mbf5939a7_Talk_diver`).
#[must_use]
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= NAME_MAX && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Asks for the event `name`, its starter `starter` (`None`: Link): sent at Link's next update in play, out of an
/// event and a load. `None` for a name that cannot be an event's, or when [`WAITING_MAX`] asks wait already.
pub fn ask(name: &str, starter: Option<ActorRef>) -> Option<Ticket> {
    if !valid_name(name) {
        return None;
    }
    let mut q = lock();
    if q.waiting.len() >= WAITING_MAX {
        return None;
    }
    q.next = q.next.wrapping_add(1).max(1);
    let ticket = q.next;
    q.waiting.push_back(Ask { ticket, name: name.to_owned(), starter });
    ASKED.store(true, Ordering::Release);
    Some(Ticket(ticket))
}

/// Where an ask is.
#[must_use]
pub fn state(t: Ticket) -> State {
    let q = lock();
    if let Some((_, o)) = q.done.iter().find(|(d, _)| *d == t.0) {
        return State::Done(*o);
    }
    if q.waiting.iter().any(|a| a.ticket == t.0) { State::Waiting } else { State::Gone }
}

/// Drops an ask not sent yet (its asker gave up waiting, or stopped), and forgets its outcome.
pub fn cancel(t: Ticket) {
    let mut q = lock();
    q.waiting.retain(|a| a.ticket != t.0);
    q.done.retain(|(d, _)| *d != t.0);
    if q.waiting.is_empty() {
        ASKED.store(false, Ordering::Release);
    }
}

/// Every ask dropped, waiting or done: the fake game's, at a new game (the queue is the process's, and a test's game
/// must not find the asks the test before left waiting).
pub fn fake_reset() {
    let mut q = lock();
    q.waiting.clear();
    q.done.clear();
    ASKED.store(false, Ordering::Release);
}

/// The asks waiting, oldest first: each its name and its starter (`None`: Link). For the fake game (`events`).
#[must_use]
pub fn waiting() -> Vec<(String, Option<ActorRef>)> {
    lock().waiting.iter().map(|a| (a.name.clone(), a.starter)).collect()
}

/// Every ask waiting taken, with `outcome`, as Link's update would take them one a frame: the fake game's
/// (`playEvents`), whose Link has no update. Answers how many.
pub fn finish_waiting(outcome: Outcome) -> usize {
    let mut q = lock();
    let taken: Vec<i32> = q.waiting.drain(..).map(|a| a.ticket).collect();
    ASKED.store(false, Ordering::Release);
    for t in &taken {
        finish(&mut q, *t, outcome);
    }
    taken.len()
}

fn finish(q: &mut Queue, ticket: i32, outcome: Outcome) {
    if q.done.len() >= DONE_KEPT {
        q.done.pop_front();
    }
    q.done.push_back((ticket, outcome));
}

/// Whether the starter named is still that actor: a game actor there, its serial the one asked with, not being
/// deleted.
pub(crate) fn starter_here(r: ActorRef) -> bool {
    crate::actors::is_game_actor(r.address)
        && actor_layout::SERIAL.read(r.address) == Some(r.serial)
        && actor_layout::STATE
            .read(r.address)
            .is_some_and(|s| !(actor_layout::STATE_TEARDOWN_FIRST..=actor_layout::STATE_TEARDOWN_LAST).contains(&s))
}

/// What Link's update does with the asks: while one waits and the game can start an event (its event manager there,
/// none playing, no map loading), the oldest one sent; one a frame. `link` is his actor (a starter by default).
pub(crate) fn link_update(g: &mut GuestCtx<'_>, link: u64) {
    if !ASKED.load(Ordering::Acquire) {
        return;
    }
    if crate::travel::event_playing()
        || GameData::current().and_then(|m| m.bool(layout::SEQ_IS_LOADING_BANC)) == Some(true)
    {
        return;
    }
    let Some(events) = crate::travel::event_manager() else { return };
    let Some(a) = ({
        let mut q = lock();
        let a = q.waiting.pop_front();
        if q.waiting.is_empty() {
            ASKED.store(false, Ordering::Release);
        }
        a
    }) else {
        return;
    };
    let outcome = send(g, events, link, &a);
    log::info(&format!(
        "events: {} ({}): {}",
        a.name,
        if a.starter.is_some() { "an actor's" } else { "Link's" },
        match outcome {
            Outcome::Started => "started".to_owned(),
            Outcome::Refused(why) => format!("not started: {why}"),
        }
    ));
    finish(&mut lock(), a.ticket, outcome);
}

fn send(g: &mut GuestCtx<'_>, events: u64, link: u64, a: &Ask) -> Outcome {
    if !crate::call::travel::has_event_request() {
        return Outcome::Refused(Refusal::NoRequest);
    }
    let starter = match a.starter {
        Some(r) if !starter_here(r) => return Outcome::Refused(Refusal::StarterGone),
        Some(r) => r.address,
        None => link,
    };
    match crate::travel::send_request(g, events, &a.name, Some(starter), |_| true) {
        None => Outcome::Refused(Refusal::NotBuilt),
        Some(0) => Outcome::Refused(Refusal::NotTaken),
        Some(_) => Outcome::Started,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // (one test: the queue is the process's)
    #[test]
    fn asks_wait_in_order_are_refused_past_the_limit_and_cancel() {
        assert!(valid_name("Dm_SY_BancChangeGo"));
        assert!(valid_name("Mbf5939a7_Talk_diver"));
        assert!(!valid_name(""));
        assert!(!valid_name("a-b"), "letters, digits and _ only");
        assert!(!valid_name(&"a".repeat(NAME_MAX + 1)));
        assert_eq!(ask("no good", None), None);

        let first = ask("Mb_Won", None).expect("asked");
        assert_eq!(state(first), State::Waiting);
        let rest: Vec<Ticket> = (1..WAITING_MAX).map(|_| ask("Mb_Other", None).expect("room")).collect();
        assert_eq!(ask("Mb_OneTooMany", None), None, "past the limit");
        {
            let mut q = lock();
            let a = q.waiting.pop_front().expect("the oldest");
            assert_eq!((a.ticket, a.name.as_str()), (first.0, "Mb_Won"), "oldest first");
            finish(&mut q, a.ticket, Outcome::Refused(Refusal::NotTaken));
        }
        assert_eq!(state(first), State::Done(Outcome::Refused(Refusal::NotTaken)));
        for t in &rest {
            cancel(*t);
            assert_eq!(state(*t), State::Gone);
        }
        assert!(!ASKED.load(Ordering::Acquire), "nothing waits");
        cancel(first);
        assert_eq!(state(first), State::Gone, "its outcome forgotten");

        // (a new fake game: what the game before it left waiting, and its outcomes, are not its own)
        let left = ask("Mb_LeftWaiting", None).expect("asked");
        let done = ask("Mb_Done", None).expect("asked");
        finish(&mut lock(), done.0, Outcome::Started);
        fake_reset();
        assert!(waiting().is_empty() && !ASKED.load(Ordering::Acquire), "nothing waits in the new game");
        assert_eq!((state(left), state(done)), (State::Gone, State::Gone));
    }

    #[test]
    fn a_starter_not_a_game_actor_is_gone() {
        host_sys::fake::reset();
        assert!(!starter_here(ActorRef { address: 0x1000, serial: 3 }));
        assert!(!starter_here(ActorRef { address: 0, serial: 0 }));
    }
}
