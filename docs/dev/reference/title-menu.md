# The title screen: a mod's entry, logo, video and music

`game.titleMenu`'s additions to Continue taken over (`replaceButton`): one mod's row of its own in the title screen's
list (Continue or New Game, Options), and its logo, video and music in place of the game's. Mod-facing docs:
[the title screen](../../modding/title-menu.md). Code:
[`game-core/src/title_menu/entry.rs`](../../../game/crates/game-core/src/title_menu/entry.rs) (the game side, from the
menu screens' update hook) and [`api/src/services/title_menu.rs`](../../../game/crates/api/src/services/title_menu.rs)
(who holds the row, its presses). Offsets in [`layout/menus.rs`](../../../game/crates/game-core/src/layout/menus.rs),
found on build e0f3ccfa. Continue taken over is [`game-core/src/title_menu.rs`](../../../game/crates/game-core/src/title_menu.rs)
([the title screen: how the game side does it](../../modding/title-menu.md#how-the-game-side-does-it)).

## The list

The title list is a menu screen (vtable `TITLE_LIST_VTABLE`) with four button slots, `Pa_Button_00` to `03`. The game
fills them in order and hides the rest:

| Save on disk | 00 | 01 | 02 | 03 |
|---|---|---|---|---|
| Yes | Continue | New Game | Options | hidden |
| No | New Game | Options | hidden | hidden |

Slot 03 is never used by the game. Each slot's layout pane (looked up by the button's pane name in the screen's
layout) has a flags word whose bit 0 shows it, and a y in the layout's units; the game's rows are 120 apart, downwards,
and the game centres the list again as rows come and go.

The row is shown in the first hidden slot after the game's last row: its shown bit set and its y one step under that
row, each update (before the screen's own, so no frame lays it out hidden). The game's focus then reaches it with up and
down like any other row; a button's state byte reads 3 while it has the focus.

## The label

A row's part layout holds four text boxes (the label's layers), each keeping a pointer to UTF-8 text and its byte count.
The entry's text is written into one of two buffers from the system region (the other may still be drawn), the four
boxes pointed at it, and each box marked to be laid out and drawn again (`prompts::mark_box`). The layout then counts
the glyphs itself.

**Never write a box's glyph counts** (+0xa8): the layout sizes its arrays from the text, and a count written there
overflows them. Writing them crashed the game with an indirect call through a broken pointer; leaving them alone,
labels of any length show.

## Input

While the row has the focus, its buttons go to the mod and not to the game: A, left and right, and with the capture on
B, up and down too. They join the input service's set of buttons taken from the game (`InputService::title_take`,
folded into `consumed()`), so the two never publish over each other; the input service publishes the set each frame,
since a publish lapses after 250 ms. The left stick's sideways counts as left or right. The presses are told to the
row's mod at the acquire phase, from the title menu's step, which runs just before the input's.

## On another build

The screen's vtable is this build's: on another build no screen matches, nothing is shown, and the mod's `setEntry`
still answers true (its `entry().shown` stays false).

## The logo

The logo is a live texture replacement ([texture packs replace at upload](architecture.md#texture-packs-replace-at-upload),
rule 7). When the start is asked for it (`Loader::title_logo_wanted`: a player's mod listing `ui.titlemenu` loads, or a
campaign is installed), `api::textures::start` reads the texture index and makes each language's logo textures live
replacements, unless a texture pack replaces one:

| Texture (in `UI/Layout2Archive/{Title,Common}.Product.100.Nin_Ounce_NVN2.bntx.zs`) | Part | Its image |
|---|---|---|
| `Logo_<lang>_00` (1664x1280) | `Live::Logo` | the mod's PNG, centred and padded to the texture's proportions |
| `Logo_GlowL_<lang>_00`, `Logo_GlowS_<lang>_00` (832x640) | `Live::Mask` | blank while a logo shows |

The glows are masks the layout colours gold and draws over the logo's whole rectangle (one channel read as intensity):
a glow of another shape cannot be made through them, so they are blanked and a logo draws its own glow. `Logo_Text_` and
`Logo_Effect_` did not show at the title and are left as they are.

A live replacement's image is what `set_title_logo` holds now. The live replacements are on only while a logo is set
(none: the renderer draws the game's own), and each logo is a new stamp (`api::textures::title_logo_stamp`) on them, so
to the renderer a new logo is another replacement, as an edited pack image is: `longshot-game`'s
`game_texture_replacements_generation` publishes the list again when the stamp moved, and the renderer's live packs
(`texture_frame`, `pack_resweep`; [architecture](architecture.md)) take it in over the next frames.

## The video and the music

`api::title_media` serves files in place of the title's: `longshot-game`'s `hos_mods_romfs` (every RomFS open of the
host's `nn_fs.c`) asks `title_media::served` before `title_skip` and the layers. One atomic load when nothing is set.

| The title's | RomFS path | Opened by | What is served |
|---|---|---|---|
| video | `Event/Movie/Dm_Title_0005.webm` | `MovieOperateThread`, once, as the title starts its movie (after the mods start) | the mod's WebM as it is (`video_ok`: EBML, DocType `webm`, a `V_AV1` track) |
| music | `Sound/Resource/Stream/Dm_Title_0005.bwav` | the audio thread, beside the movie | the mod's Ogg/WAV made the game's stream (Opus here, `bwav::opus::write`; DSP-ADPCM `bwav::from_sound`), cached in `modcache/title-screen/` |

The game's movie (probed 2026-11-30): WebM, AV1 Main 8-bit 4:2:0 1920x1080, 60/1 CFR, limited range, BT.709 primaries
and matrix, sRGB transfer, no audio, a keyframe every 321 frames, 99.1 s. The host's `nn_video.c` decodes it (dav1d).

**The music.** The title's stream is 6 channels (pans 0 to 5) of Opus, 48 kHz, 98.6 s, not looping; its first 49152
samples (`title_media::MUSIC_PREFETCH`, silent) are a prefetch in `Sound/Resource/Event_Dm_Title_0005.bars.zs`. The
game plays the prefetch from the archive, then the rest from the stream, so a made stream keeps the prefetch's channel
table: `title_media::make_music` encodes the mod's left and right with the game's own libopus (`host_sys::opus`) on
the channels of pan 0 and 1, the others silent, each at its place in the game's file (`bwav::opus::write`), and the
music starts after the silent prefetch. A game whose title stream is DSP-ADPCM gets `bwav::from_sound`'s. The player's
side is docs/modding/title-menu.md#music.
