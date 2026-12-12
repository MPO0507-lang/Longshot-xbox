//! `game.titleMenu` (permission `ui.titlemenu`): the title screen's Continue taken over by a mod, over
//! [`game_core::title_menu`], whose sites note its presses and answer it for a load; the services' frame hands each
//! press to its button's `pressed`, and gives the button back when the player takes the permission away. And a mod's
//! own entry in the title's list, its logo, video and music ([`entry`]).

pub(crate) mod entry;

use game_core::title_menu;
use game_sites::MainThread;

use crate::bindings::{
    EventId, GameMode, GameTitleMenuApi, HandleType, Permission, TitleButton, TitleEntry, TitleMenuButtonApi,
    TitleMenuPress,
};
use crate::call::{CallCx, ModId};
use crate::error::{ApiError, ApiResult};
use crate::journal::LiveKey;
use crate::script::ScriptHost;
use crate::value::{Handle, ToValue};

use super::Services;
use super::slots::Slots;

/// The button taken over: one, Continue.
pub(crate) struct TitleMenuService {
    buttons: Slots<LiveKey>,
    taken: Option<(ModId, Handle)>,
}

impl Default for TitleMenuService {
    fn default() -> Self {
        Self { buttons: Slots::new(HandleType::TitleMenuButton, 1), taken: None }
    }
}

/// [`game_core::title_menu::Route`].
fn route(graph: &[u8]) -> Option<(usize, u32)> {
    content::ainb::title::continue_route(graph).ok()
}

/// The game side's key of a handle (never 0: a handle's generation never is).
fn key_of(h: Handle) -> u64 {
    u64::from(h.id) << 32 | u64::from(h.generation)
}

impl Services {
    /// The button given back when its mod no longer holds the permission: called each frame, and as soon as the
    /// player's switches are applied.
    pub(crate) fn title_menu_check(&mut self) {
        let Some((id, h)) = self.title_menu.get_mut().taken.clone() else { return };
        if !self.perms.borrow().has(id.as_str(), Permission::UiTitlemenu.name())
            && let Some(live) = self.title_button_give(&id, h)
        {
            self.live_end(live);
        }
    }

    /// The player switched `permission` of `id` off in the Mods tab: the button goes back there and then, before the
    /// switch is applied to the running mod at the next frame, so no load asked for is answered in between.
    pub(crate) fn title_menu_revoked(&mut self, id: &str, permission: &str) {
        if permission != Permission::UiTitlemenu.name() {
            return;
        }
        let Some((owner, h)) = self.title_menu.get_mut().taken.clone() else { return };
        if owner.as_str() == id
            && let Some(live) = self.title_button_give(&owner, h)
        {
            self.live_end(live);
        }
    }

    /// A load asked for goes on, and the presses since the last frame go to the button.
    pub(crate) fn title_menu_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        self.title_menu_check();
        let Some(h) = self.title_menu.get_mut().taken.as_ref().map(|t| t.1) else { return };
        if self.game_mode() == GameMode::Title {
            title_menu::step(&mut game_core::call::OwnThread);
        } else {
            title_menu::forget();
        }
        let frame = self.frame_no();
        for _ in 0..title_menu::presses(key_of(h)) {
            let payload = TitleMenuPress { frame }.to_value();
            scripts.fire_handle(main, self, EventId::TitleMenuButtonPressed as u16, h, &payload);
        }
    }

    /// The button given back: its live effect's key, if it was the mod's.
    fn title_button_give(&self, id: &ModId, h: Handle) -> Option<LiveKey> {
        let mut t = self.title_menu.borrow_mut();
        let live = t.buttons.remove(id, h)?;
        t.taken = None;
        title_menu::release(key_of(h));
        Some(live)
    }
}

impl GameTitleMenuApi for Services {
    fn replace_button(&self, cx: &mut CallCx<'_>, _button: TitleButton) -> ApiResult<Handle> {
        let main = cx.main()?;
        let id = cx.mod_id.clone();
        let taken = || ApiError::limit("the title screen's Continue is taken already");
        let h = {
            let mut t = self.title_menu.borrow_mut();
            let h = t.buttons.insert(&id, LiveKey::default()).ok_or_else(taken)?;
            if !title_menu::take(title_menu::Owner { key: key_of(h), route }) {
                t.buttons.remove(&id, h);
                return Err(taken());
            }
            t.taken = Some((id.clone(), h));
            h
        };
        let owner = id.clone();
        let live = self.live_add(main, &id, "the title screen's Continue (game.titleMenu)".into(), move |s, _| {
            s.title_button_give(&owner, h);
        });
        if let Some(k) = self.title_menu.borrow_mut().buttons.get_mut(&id, h) {
            *k = live;
        }
        Ok(h)
    }

    // ---- a mod's own entry, logo, video and music (entry) ----

    fn set_entry(&self, cx: &mut CallCx<'_>, label: &str) -> ApiResult<bool> {
        let n = label.chars().count();
        if n == 0 || n > entry::LABEL_CHARS || label.chars().any(char::is_control) {
            return Err(ApiError::argument("label: 1 to 60 characters, with no control characters"));
        }
        let mut t = self.title_screen.borrow_mut();
        if !t.may(cx.mod_id) {
            return Ok(false);
        }
        t.holder = Some(cx.mod_id.clone());
        if t.entry.as_ref().is_none_or(|(_, l)| l != label) {
            t.entry = Some((cx.mod_id.clone(), label.to_owned()));
            game_core::title_menu::entry::set_entry(Some(label));
        }
        Ok(true)
    }

    fn remove_entry(&self, cx: &mut CallCx<'_>) -> ApiResult<()> {
        let mut t = self.title_screen.borrow_mut();
        if t.entry.as_ref().is_some_and(|(o, _)| o == cx.mod_id) {
            t.entry = None;
            t.capture = false;
            t.focused = false;
            t.held = 0;
            game_core::title_menu::entry::set_entry(None);
            t.settle();
        }
        Ok(())
    }

    fn set_logo(&self, cx: &mut CallCx<'_>, image: &str) -> ApiResult<bool> {
        if !self.title_screen.borrow().may(cx.mod_id) || !crate::textures::title_logo_swappable() {
            return Ok(false);
        }
        let png = self.files_now(cx, image)?;
        self.title_logo_show(cx, image, png)
    }

    fn show_campaign(&self, cx: &mut CallCx<'_>, campaign: &str) -> ApiResult<bool> {
        if !self.holds(cx.mod_id, "mods.host") {
            return Err(ApiError::permission("mods.host"));
        }
        if !self.title_screen.borrow().may(cx.mod_id) {
            return Ok(false);
        }
        let Some(files) = crate::title_media::campaign(campaign).filter(crate::title_media::CampaignFiles::any) else {
            return Ok(false);
        };
        let mut any = false;
        let said = |part: &str, e: &dyn std::fmt::Display| {
            host_sys::log::warn(&format!("title screen: {campaign}'s {part} is not shown: {e}"));
        };
        if let Some(path) = &files.logo {
            if !crate::textures::title_logo_swappable() {
                said("logo", &"this start cannot swap the logo");
            } else {
                match self.disk.read(path, entry::LOGO_FILE_MAX) {
                    Ok(png) => match self.title_logo_show(cx, &format!("{campaign}'s logo"), png) {
                        Ok(shown) => any |= shown,
                        Err(e) => said("logo", &e),
                    },
                    Err(e) => said("logo", &format!("{}: {e}", path.display())),
                }
            }
        }
        if let Some(path) = &files.video {
            match self.title_video_show(cx, &format!("{campaign}'s video"), path.clone()) {
                Ok(shown) => any |= shown,
                Err(e) => said("video", &e),
            }
        }
        if let Some(path) = &files.music {
            match crate::title_media::music_replaceable() {
                Ok(()) => any |= self.title_music_play(cx, &format!("{campaign}'s music"), path.clone()),
                Err(e) => said("music", &e),
            }
        }
        Ok(any)
    }

    fn set_capture(&self, cx: &mut CallCx<'_>, capture: bool) -> ApiResult<()> {
        let mut t = self.title_screen.borrow_mut();
        if t.entry.as_ref().is_some_and(|(o, _)| o == cx.mod_id) {
            // (only while it has the focus: the capture is for a choice made on it)
            t.capture = capture && t.focused;
        }
        Ok(())
    }

    fn reset_logo(&self, cx: &mut CallCx<'_>) -> ApiResult<()> {
        let mut t = self.title_screen.borrow_mut();
        if t.logo && t.holder.as_ref() == Some(cx.mod_id) {
            t.logo = false;
            crate::textures::set_title_logo(None);
            t.settle();
        }
        Ok(())
    }

    fn set_video(&self, cx: &mut CallCx<'_>, video: &str) -> ApiResult<bool> {
        if !self.title_screen.borrow().may(cx.mod_id) {
            return Ok(false);
        }
        let file = self.files_host_file(cx, video)?;
        self.title_video_show(cx, video, file)
    }

    fn reset_video(&self, cx: &mut CallCx<'_>) -> ApiResult<()> {
        let mut t = self.title_screen.borrow_mut();
        if t.video && t.holder.as_ref() == Some(cx.mod_id) {
            t.video = false;
            if crate::title_media::set_video(None) {
                host_sys::log::info(&format!("title screen: {} put the game's video back", cx.mod_id));
            }
            t.settle();
        }
        Ok(())
    }

    fn set_music(&self, cx: &mut CallCx<'_>, music: &str) -> ApiResult<bool> {
        if !self.title_screen.borrow().may(cx.mod_id) {
            return Ok(false);
        }
        let lower = music.to_ascii_lowercase();
        if !lower.ends_with(".ogg") && !lower.ends_with(".wav") {
            return Err(ApiError::argument(format!(
                "{music}: the title's music is an Ogg Vorbis (.ogg) or WAV (.wav) file"
            )));
        }
        let file = self.files_host_file(cx, music)?;
        if let Err(e) = crate::title_media::music_replaceable() {
            host_sys::log::warn(&format!("title screen: {}'s music ({music}) is not played: {e}", cx.mod_id));
            return Ok(false);
        }
        Ok(self.title_music_play(cx, music, file))
    }

    fn reset_music(&self, cx: &mut CallCx<'_>) -> ApiResult<()> {
        let mut t = self.title_screen.borrow_mut();
        if t.music && t.holder.as_ref() == Some(cx.mod_id) {
            t.music = false;
            crate::title_media::set_music(None);
            host_sys::log::info(&format!("title screen: {} put the game's music back", cx.mod_id));
            t.settle();
        }
        Ok(())
    }

    fn entry(&self, cx: &mut CallCx<'_>) -> ApiResult<Option<TitleEntry>> {
        let t = self.title_screen.borrow();
        Ok(t.entry.as_ref().filter(|(o, _)| o == cx.mod_id).map(|(_, label)| TitleEntry {
            label: label.clone(),
            shown: game_core::title_menu::entry::shown(),
            focused: t.focused,
            capture: t.capture,
        }))
    }
}

impl TitleMenuButtonApi for Services {
    fn load(&self, cx: &mut CallCx<'_>, button: Handle, slot: i64) -> ApiResult<()> {
        cx.main()?;
        let slot = u32::try_from(slot)
            .ok()
            .filter(|&s| s < crate::save_start::QUEST_SLOTS)
            .ok_or_else(|| ApiError::argument("a save slot is 0 to 49"))?;
        if self.title_menu.borrow().buttons.get(cx.mod_id, button).is_none() {
            return Err(ApiError::stale("title menu button"));
        }
        if !self.perms.borrow().has(cx.mod_id.as_str(), Permission::UiTitlemenu.name()) {
            return Err(ApiError::permission(Permission::UiTitlemenu.name()));
        }
        if self.game_mode() != GameMode::Title {
            return Err(ApiError::context("a save is loaded from the title screen"));
        }
        if !title_menu::load(slot) {
            return Err(ApiError::context("a save is loaded after the player has chosen the button on the title"));
        }
        Ok(())
    }

    fn release(&self, cx: &mut CallCx<'_>, button: Handle) -> ApiResult<()> {
        cx.main()?;
        if let Some(live) = self.title_button_give(cx.mod_id, button) {
            self.live_end(live);
        }
        Ok(())
    }
}
