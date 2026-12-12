//! `game.skipPrompt`: the game's skip prompt over a mod's cutscene, shown and answered with the game's own buttons
//! (`game_core::skip_prompt`: the screen, the controller's input). Prompts are counted here, all mods together; while
//! one is open, each frame reads the player's buttons as the player holds them (before any mod's filter: a scene keeps
//! the controller from the game) and steps the controller's input: the top face button shows the prompt, Plus while
//! it shows skips. A skip fires every open prompt's `skipped` and closes them; the last prompt closed takes the screen
//! away.

use game_core::skip_prompt::{Prompt, Step};
use game_sites::MainThread;

use crate::bindings::{EventId, GameMode, HandleType, SkipPromptApi, SkipPromptEvent};
use crate::call::{CallCx, ModId};
use crate::error::{ApiError, ApiResult};
use crate::journal::LiveKey;
use crate::script::ScriptHost;
use crate::value::{Handle, ToValue};

use super::Services;
use super::slots::Slots;

/// Prompts open at once, all mods together.
pub const PROMPTS_MAX: usize = 8;

/// The player's buttons the prompt answers (the API's order, `PadButton`): the top face button, Plus.
const SHOW_BUTTON: u32 = 1 << 2;
const SKIP_BUTTON: u32 = 1 << 8;

pub(crate) struct SkipPrompts {
    open: Slots<LiveKey>,
    input: Prompt,
    /// The screen shown by this (to be taken away when the prompts close).
    shown: bool,
}

impl Default for SkipPrompts {
    fn default() -> Self {
        Self { open: Slots::new(HandleType::SkipPrompt, PROMPTS_MAX), input: Prompt::default(), shown: false }
    }
}

/// The player's buttons now, before any mod's filter (none read yet: none down).
fn player_buttons() -> u32 {
    match game_core::pad::last() {
        game_core::pad::PadRead::Read(p) => p.buttons,
        _ => 0,
    }
}

impl Services {
    /// `game.skipPrompt`.
    pub(crate) fn skip_prompt_open(&self, cx: &CallCx<'_>) -> ApiResult<Handle> {
        let main = cx.main()?;
        if !game_core::skip_prompt::available() {
            return Err(ApiError::not_available("game.skipPrompt"));
        }
        if self.game_mode() != GameMode::Play {
            return Err(ApiError::context("a skip prompt is opened in play (over the mod's scene)"));
        }
        let id = cx.mod_id.clone();
        let h = {
            let mut s = self.skip_prompts.borrow_mut();
            if s.open.iter().count() == 0 {
                // (the buttons down as the first prompt opens are held, not pressed)
                let b = player_buttons();
                s.input.reset(b & SHOW_BUTTON != 0, b & SKIP_BUTTON != 0);
            }
            let Some(h) = s.open.insert(&id, LiveKey::default()) else {
                return Err(ApiError::limit(format!(
                    "{PROMPTS_MAX} skip prompts are open at once, all mods together: close one first"
                )));
            };
            h
        };
        let owner = id.clone();
        let key =
            self.live_add(main, &id, "the game's skip prompt over a scene (game.skipPrompt)".into(), move |s, _| {
                s.skip_prompt_give(&owner, h);
            });
        if let Some(k) = self.skip_prompts.borrow_mut().open.get_mut(&id, h) {
            *k = key;
        }
        Ok(h)
    }

    /// Whether a prompt is open (the player's buttons are watched while one is).
    pub(crate) fn skip_prompts_open(&mut self) -> bool {
        self.skip_prompts.get_mut().open.iter().next().is_some()
    }

    fn skip_prompt_give(&self, id: &ModId, h: Handle) -> Option<LiveKey> {
        self.skip_prompts.borrow_mut().open.remove(id, h)
    }

    /// Once a frame, in the acquire phase (the game's own thread): the controller's input stepped while a prompt is
    /// open, the screen shown or taken away, and a skip told to every open prompt; with none open, the screen this
    /// showed taken away.
    pub(crate) fn skip_prompt_step(&mut self, main: &MainThread, dt: f64, scripts: &mut dyn ScriptHost) {
        let open: Vec<(ModId, Handle)> =
            self.skip_prompts.borrow().open.iter().map(|(h, id, _)| (id.clone(), h)).collect();
        let playing = self.game_mode() == GameMode::Play;
        if open.is_empty() || !playing {
            let mut s = self.skip_prompts.borrow_mut();
            if s.shown {
                s.shown = false;
                drop(s);
                game_core::skip_prompt::hide(&mut game_core::call::OwnThread);
            }
            return;
        }
        let b = player_buttons();
        let step = self.skip_prompts.borrow_mut().input.step(b & SHOW_BUTTON != 0, b & SKIP_BUTTON != 0, dt);
        match step {
            Step::Stay => {}
            Step::Show => {
                let shown = game_core::skip_prompt::show(&mut game_core::call::OwnThread);
                if !shown {
                    host_sys::log::warn("mods: the game's skip prompt is not there to show (its screen not found)");
                }
                self.skip_prompts.borrow_mut().shown = shown;
            }
            Step::Hide | Step::Skipped => {
                self.skip_prompts.borrow_mut().shown = false;
                game_core::skip_prompt::hide(&mut game_core::call::OwnThread);
            }
        }
        if step == Step::Skipped {
            let frame = self.frame_no();
            host_sys::log::info(&format!(
                "mods: the player skipped the scene of {} (the game's skip prompt)",
                open.iter().map(|(id, _)| id.to_string()).collect::<Vec<_>>().join(", ")
            ));
            for (id, h) in &open {
                scripts.fire_handle(
                    main,
                    self,
                    EventId::SkipPromptSkipped as u16,
                    *h,
                    &SkipPromptEvent { frame }.to_value(),
                );
                if let Some(key) = self.skip_prompt_give(id, *h) {
                    self.live_end(key);
                }
            }
        }
    }
}

impl SkipPromptApi for Services {
    fn close(&self, cx: &mut CallCx<'_>, this: Handle) -> ApiResult<()> {
        cx.main()?;
        if let Some(key) = self.skip_prompt_give(cx.mod_id, this) {
            self.live_end(key);
        }
        Ok(())
    }
}
