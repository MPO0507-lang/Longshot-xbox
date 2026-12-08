# The title screen

`longshot/title-screen` (permission `ui.title`) lets one mod make the title screen its own: a row of its own in the
game's list, under Continue or New Game and Options, and its own logo and video in place of the game's. Longshot's
`system/campaigns` uses it for the story row and a campaign's own title screen ([campaigns](campaigns.md)); any mod
can, for any title-screen choice. Every function is in [the reference](reference.md).

> **Where this stands.** The row, the logo and the video work in the game. The music does not yet: see
> [Music](#music).

- [One mod at a time](#one-mod-at-a-time)
- [A row of your own](#a-row-of-your-own)
- [Your logo](#your-logo)
- [Your video](#your-video)
- [Music](#music)
- [A campaign's title screen](#a-campaigns-title-screen)
- [Testing](#testing)

## One mod at a time

The title screen is one mod's: the first to set a row, a logo, a video or music holds it until it has removed them all
(`removeEntry`, `resetLogo`, `resetVideo`, `resetMusic`) or stops. Meanwhile another mod's `setEntry`, `setLogo`,
`setVideo` and `setMusic` answer `false`, so two mods never fight over it, and when its holder stops everything goes
back to the game's own.

## A row of your own

`setEntry(label)` shows a row with that text under the game's rows (1 to 60 characters, plain text); calling it again
changes the text in place. While the row has the focus, A, left and right come to your mod as `pressed`, not to the
game. With `setCapture(true)` (a choice being made on the row) B, up and down come too, so the focus stays on it until
your mod ends the choice; the focus moving away (`focusChanged`) turns the capture off. The row shows only while the
title's list does: not while the title is skipped, nor on the file list.

```ts
import titleScreen from "longshot/title-screen";

const modes = ["Normal", "Hard", "Hero"];
let shown = 0;
let choosing = false;
const show = () => titleScreen.setEntry(choosing ? `< ${modes[shown]} >` : modes[shown]);
titleScreen.pressed.on(({ button }) => {
  if (button === "a") {
    choosing = !choosing;
    titleScreen.setCapture(choosing);
  } else if (choosing && (button === "left" || button === "right")) {
    shown = (shown + (button === "left" ? modes.length - 1 : 1)) % modes.length;
  }
  show();
});
titleScreen.focusChanged.on(({ focused }) => { if (!focused) { choosing = false; show(); } });
show();
```

## Your logo

`setLogo("art/logo.png")` shows a PNG of your mod's folder in place of the game's logo from the next frame, in every
language; `resetLogo()` puts the game's back. The image keeps its proportions: it is centred on the logo's place and
padded, never stretched, so make it about the game's logo's shape (1.3 times as wide as high) and at most 4096 pixels a
side. The game's gold glow around its logo is left out while yours shows: draw a glow of your own into the image.

```ts
if (!titleScreen.setLogo("art/logo.png"))
  log.info("the title screen is another mod's, or its logo cannot be swapped in this start");
```

The logo can be swapped only when the game found its textures as it started: it does when a mod of yours that lists
`ui.title` loads, or a campaign is installed. A mod turned on later waits for the next start (`setLogo` answers `false`
until then). Your image is decoded on the player's PC; nothing of the game's logo is in your mod.

## Your video

`setVideo("title/title.webm")` plays a video of your mod's folder in place of the title's, from the next time the title
starts playing it: set before the title shows (in your mod's start, or at its first title frame), it is the title's
from the start. `resetVideo()` puts the game's back, again from the title's next start. The game decodes it as it does
its own movies, so make it what they are:

| | |
|---|---|
| Container | WebM (`.webm`) |
| Video | AV1, 8-bit 4:2:0, 1920x1080, 60 frames a second (constant) |
| Sound | none (the title's music is its own: [Music](#music)) |

`setVideo` checks the file's start and throws `ArgumentError` for another kind (an MP4, a Matroska `.mkv`, VP9). From
an MP4, with FFmpeg:

```sh
ffmpeg -i title.mp4 -an -vf "setpts=N/(60*TB)" -r 60 -pix_fmt yuv420p -c:v libsvtav1 -preset 6 -crf 30 -g 321 title.webm
```

(`setpts` makes a 59.94 fps video 60 without a dropped or doubled frame, 0.1 % faster; with no sound track nothing
drifts. `-crf` is the quality: lower is better and bigger.) The game's own title video is about 99 s; a longer one plays
whole.

## Music

`setMusic("title/title.ogg")` plays an Ogg Vorbis or WAV file in place of the title's music, made the game's own
stream on the player's PC (on a thread of its own, about a second and a half for a few minutes of music, then kept in
the game folder's `modcache/title-screen/`, so the next start makes nothing). Until it is made, the game's music plays.

The title's music in this game is a 6-channel stream of Opus: Longshot encodes your music with the game's own Opus
encoder, your left and right on its channels of pan 0 and 1 (left and right), the others silent. Each channel is put
at the same place in the file as the game's own channel, at the constant bitrate that fills the room between them (the
title's: 64.4 kb/s a channel, the game's own): the title's prefetch (below) keeps the game's channel table, and the
game reads each channel on from the place that table names, in whichever file is served. A channel put anywhere else
is read from the middle of another's packets and plays silent (all but the first: the music came out of the left
only, until this was found). The title plays its first second from a
prefetch in its event's sound archive, which is silence and which a mod's file does not replace, so your music
starts after that second. The stream keeps the game's length, the title movie's (98.6 s): a longer file is cut there
with a half-second fade, a shorter one ends in silence. In a game whose title stream is 1 or 2 channels of
DSP-ADPCM, it is made as [`longshot/content`'s `sound`](content.md#sounds-the-games-music-replaced) makes one.

## A campaign's title screen

A campaign declares its title screen in its `mod.toml`, with no code: `system/campaigns` shows it (`showCampaign`)
while the campaign is the story played.

```toml
[campaign.titleScreen]
logo = "data/title/title-logo.png"
video = "data/title/title.webm"
music = "data/title/title.ogg"
```

Each is a file of the campaign's folder, and each is optional. Changing the story starts the game again, so a
campaign's title screen shows once it is played, not while the story is being picked.

## Testing

The fake game's title screen is `game.titleScreen`: `list(up, focused)` puts the title's list up and the focus on your
row or off it, `label` is your row's text, `logo` the image your mod set (`{ width, height, bytes }`, null for the
game's own), `video` your video's file name and `music` the music asked for (null for the game's). The fake game's logo
can always be swapped, and its music always asked for (it plays nothing).

```ts
"the row shows the mode": async (game, assert) => {
  await game.start();
  game.toTitle();
  game.titleScreen.list(true, true);
  await game.frames(2);
  assert.equal(game.titleScreen.label, "Normal");
},
```

For Longshot's developers: [the title screen module](../dev/reference/title-screen.md) has how the row, the logo, the
video and the music are made.
