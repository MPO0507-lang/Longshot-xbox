//! `game.titleMenu` (permission `ui.titlemenu`): the title screen's Continue taken over by a mod, over
//! [`game_core::title_menu`], whose sites note its presses and answer it for a load; the services' frame hands each
//! press to its button's `pressed`.

use game_core::title_menu;
use game_sites::MainThread;

use crate::bindings::{EventId, GameTitleMenuApi, HandleType, TitleButton, TitleMenuButtonApi, TitleMenuPress};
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

/// The game side's key of a handle (never 0: a handle's generation never is).
fn key_of(h: Handle) -> u64 {
    u64::from(h.id) << 32 | u64::from(h.generation)
}

impl Services {
    /// The presses since the last frame, to the button.
    pub(crate) fn title_menu_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        let Some(h) = self.title_menu.get_mut().taken.as_ref().map(|t| t.1) else { return };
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
            if !title_menu::take(key_of(h)) {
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
}

impl TitleMenuButtonApi for Services {
    fn load(&self, cx: &mut CallCx<'_>, button: Handle, slot: i64) -> ApiResult<()> {
        cx.main()?;
        let slot = u32::try_from(slot)
            .ok()
            .filter(|&s| s < crate::save_start::QUEST_SLOTS)
            .ok_or_else(|| ApiError::argument("a save slot is 0 to 49"))?;
        if self.title_menu.borrow().buttons.get(cx.mod_id, button).is_none() {
            return Err(ApiError::context("the button was released"));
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
