//! `game.titleMenu`'s entry and look (permission `ui.titlemenu`): an entry of a mod's own in the title screen's list, and
//! the presses it gets. The list shows it and says whether it has the focus (`game_core::title_menu`, from the menu screens' update);
//! this side holds whose entry it is, its label and its capture, keeps the entry's buttons from the game through the
//! input service's set (`InputService::title_take`, so the two never publish over each other), and hands the presses
//! and the focus's changes to the entry's mod at the acquire phase, before the input's step.
//!
//! One mod holds the title screen: the first to set an entry, a logo, a video or music, until it has removed them all or
//! stops. The logo is a live texture replacement (`crate::textures`' [`set_title_logo`](crate::textures::set_title_logo)):
//! the renderer draws the image the holder set in place of the game's logo textures. The video and music are files
//! served at the title's own when it opens them ([`crate::title_media`]).

use game_sites::MainThread;

use crate::bindings::{TitleEntryButton, TitleEntryFocus, TitleEntryPress};
use crate::call::{CallCx, ModId};
use crate::error::{ApiError, ApiResult};
use crate::script::ScriptHost;
use crate::value::ToValue;

use crate::services::Services;

/// The API's button bits (`input.pad`'s order): A, B, the d-pad's left, up, right and down.
const A: u32 = 1 << 0;
const B: u32 = 1 << 1;
const LEFT: u32 = 1 << 12;
const UP: u32 = 1 << 13;
const RIGHT: u32 = 1 << 14;
const DOWN: u32 = 1 << 15;
/// How far the left stick goes sideways to count as left or right.
const STICK: f32 = 0.6;
/// The longest label, in characters.
pub(super) const LABEL_CHARS: usize = 60;
/// The presses an entry hears, in the order they are told.
const BUTTONS: [(u32, TitleEntryButton); 6] = [
    (A, TitleEntryButton::A),
    (B, TitleEntryButton::B),
    (LEFT, TitleEntryButton::Left),
    (RIGHT, TitleEntryButton::Right),
    (UP, TitleEntryButton::Up),
    (DOWN, TitleEntryButton::Down),
];

/// The longest side of a logo, in pixels.
const LOGO_SIDE: u32 = 4096;
/// The largest logo file read, in bytes.
pub(super) const LOGO_FILE_MAX: usize = 64 << 20;

/// The title screen's holder, its entry and logo, and what the step saw last.
#[derive(Debug, Default)]
pub(crate) struct TitleScreenService {
    /// The mod that holds the title screen.
    pub(super) holder: Option<ModId>,
    /// Its entry (whose it is, and its label).
    pub(super) entry: Option<(ModId, String)>,
    /// It set a logo.
    pub(super) logo: bool,
    /// It set a video.
    pub(super) video: bool,
    /// It set music.
    pub(super) music: bool,
    /// B, up and down come to the mod too.
    pub(super) capture: bool,
    /// It had the focus at the last step.
    pub(super) focused: bool,
    /// The buttons held at the last step (the left stick's sideways as left or right).
    pub(super) held: u32,
}

/// The buttons the entry keeps from the game while it has the focus.
fn taken(capture: bool) -> u32 {
    A | LEFT | RIGHT | if capture { B | UP | DOWN } else { 0 }
}

/// The player's buttons now, the left stick's sideways as left or right; `None` until the game read the controller.
fn buttons_now() -> Option<u32> {
    match game_core::pad::last() {
        game_core::pad::PadRead::Read(p) => {
            let x = p.stick[0];
            Some(p.buttons & 0xffff | if x < -STICK { LEFT } else { 0 } | if x > STICK { RIGHT } else { 0 })
        }
        game_core::pad::PadRead::NotYet | game_core::pad::PadRead::Torn => None,
    }
}

impl Services {
    /// The input service watches the controller while a mod has an entry.
    pub(crate) fn title_screen_wants_pad(&self) -> bool {
        self.title_screen.borrow().entry.is_some()
    }

    /// The acquire phase's step, before the input's: the entry's buttons kept from the game while it has the focus,
    /// then its focus's change and its presses told to its mod.
    pub(crate) fn title_screen_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        let t = self.title_screen.get_mut();
        let Some((owner, _)) = t.entry.clone() else {
            self.input.get_mut().title_take = 0;
            return;
        };
        let focused = game_core::title_menu::entry::focused();
        let focus_moved = focused != t.focused;
        if focus_moved {
            t.focused = focused;
            // (the focus lost: the choice the capture held is over)
            if !focused {
                t.capture = false;
            }
        }
        let take = if focused { taken(t.capture) } else { 0 };
        let now = buttons_now().unwrap_or(t.held);
        let pressed = if focus_moved { 0 } else { now & !t.held };
        t.held = now;
        self.input.get_mut().title_take = take;
        if focus_moved && let Some(n) = crate::services::event_number("game.titleMenu.entryFocusChanged") {
            scripts.fire(main, self, n, &TitleEntryFocus { focused }.to_value(), Some(&owner));
        }
        if pressed & take == 0 {
            return;
        }
        let Some(n) = crate::services::event_number("game.titleMenu.entryPressed") else { return };
        for (bit, button) in BUTTONS {
            // (a press told while the entry is still this mod's: a listener may have removed it)
            let still = self.title_screen.borrow().entry.as_ref().is_some_and(|(o, _)| *o == owner);
            if pressed & take & bit != 0 && still {
                scripts.fire(main, self, n, &TitleEntryPress { button }.to_value(), Some(&owner));
            }
        }
    }

    /// A mod stopped: the title screen it held given back (its entry removed, the game's logo again).
    pub(crate) fn title_screen_gone(&self, id: &ModId) {
        let mut t = self.title_screen.borrow_mut();
        if t.holder.as_ref() == Some(id) {
            if t.logo {
                crate::textures::set_title_logo(None);
            }
            if t.video {
                crate::title_media::set_video(None);
            }
            if t.music {
                crate::title_media::set_music(None);
            }
            *t = TitleScreenService::default();
            game_core::title_menu::entry::set_entry(None);
        }
    }
}

impl TitleScreenService {
    /// Whether `id` may change the title screen (it holds it, or no one does).
    pub(super) fn may(&self, id: &ModId) -> bool {
        self.holder.as_ref().is_none_or(|h| h == id)
    }

    /// The holder let go once it has none of an entry, a logo, a video and music.
    pub(super) fn settle(&mut self) {
        if self.entry.is_none() && !self.logo && !self.video && !self.music {
            self.holder = None;
        }
    }
}

impl Services {
    /// `png` (named `what` in the log and errors) checked and shown in place of the game's logo, the title screen
    /// held by the caller.
    pub(super) fn title_logo_show(&self, cx: &CallCx<'_>, what: &str, png: Vec<u8>) -> ApiResult<bool> {
        // (the header alone here: a whole decode is ~20 ms of a frame's CPU for a logo, past a script's budget; the
        // renderer's decode thread decodes it, and a file whose data then fails leaves the game's logo, with a warning)
        if let Err(e) = content::assets::png::header(&png, LOGO_SIDE) {
            return Err(ApiError::argument(format!("{what}: not a PNG the game takes ({e})")));
        }
        let mut t = self.title_screen.borrow_mut();
        t.holder = Some(cx.mod_id.clone());
        t.logo = true;
        if crate::textures::set_title_logo(Some(png)) {
            host_sys::log::info(&format!("title screen: {}'s logo ({what}) in place of the game's", cx.mod_id));
        }
        Ok(true)
    }

    /// `file` (named `what` in the log and errors, a host path) checked to be a WebM of AV1 and served as the title's
    /// video from its next start, the title screen held by the caller.
    pub(super) fn title_video_show(&self, cx: &CallCx<'_>, what: &str, file: std::path::PathBuf) -> ApiResult<bool> {
        let head = crate::title_media::head_of(&file, crate::title_media::VIDEO_HEAD)
            .map_err(|e| ApiError::argument(format!("{what}: {e}")))?;
        crate::title_media::video_ok(&head).map_err(|e| ApiError::argument(format!("{what}: {e}")))?;
        let mut t = self.title_screen.borrow_mut();
        t.holder = Some(cx.mod_id.clone());
        t.video = true;
        if crate::title_media::set_video(Some(file)) {
            host_sys::log::info(&format!(
                "title screen: {}'s video ({what}) is the title's from its next start",
                cx.mod_id
            ));
        }
        Ok(true)
    }

    /// `file` (named `what` in the log, a host path) made the title's music on its own thread, the title screen held
    /// by the caller: true (the making says in the log how it went).
    pub(super) fn title_music_play(&self, cx: &CallCx<'_>, what: &str, file: std::path::PathBuf) -> bool {
        let mut t = self.title_screen.borrow_mut();
        t.holder = Some(cx.mod_id.clone());
        t.music = true;
        crate::title_media::set_music(Some((format!("{}'s {what}", cx.mod_id), file)));
        true
    }
}
