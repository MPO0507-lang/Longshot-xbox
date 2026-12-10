# The title screen

A mod can take over the title screen's **Continue**, to show a save list of its own and load the save the player picks
there. The button looks like the game's; the player chooses it with a controller or the mouse.

```ts
import { titleMenu } from "longshot/game";
import { saves } from "longshot/storage";

const button = titleMenu.replaceButton("continueGame");

button.pressed.on(() => {
  // Show your own menu here, for example a Window of longshot/ui with a row for each of these
  const files = saves.slots(); // [{ slot: 0, savedAt: 1767225600 }, ...]
  const newest = files.reduce((a, b) => (b.savedAt > a.savedAt ? b : a));
  button.load(newest.slot);
});
```

It needs the permissions `ui.titlemenu` ("Can replace the title screen's Continue and choose which of your saves it
loads") and, for `saves.slots()`, `state.read`.

- **Take the button as the mod starts.** The title is changed as the game starts, when a mod the player has granted
  `ui.titlemenu` is on. A player who grants it in the game gets the change at the next start.
- **While such a mod is on, Continue never opens the game's own save list**, even once the button is released: it loads
  the save the list would have opened on.
- **One mod at a time** has the button: a second `replaceButton` throws `LimitError`.
- **Your menu.** Pressing the button does nothing in the game: the title stays under whatever the mod shows. A
  [`Window`](ui.md#windows-and-the-games-input) mounted with `focus: true` takes the controller while it is open.
- **`load(slot)` works after a press**, from the menu that press opened. Before one it throws `ContextError`. A slot
  with no save the game can load is left, with a line in the log.
- **`saves.slots()`** lists the Normal Quest's slots that hold a save, in the saves the game plays with, numbered as
  the game counts them (0 to 49 with the Save slots mod). Past the first six a slot's number is not its folder's: slot 6
  is the folder `slot_12`. Master Quest saves are not listed yet.
- **Only slots 0 to 12 load for now**: the game has room for 13 saves' pictures and treats the rest as unloadable, in
  its own list too ([#3509](https://git.magicbean.dev/MagicBeanDev/Longshot/issues/3509)). `load` leaves a slot past
  them, with a line in the log.
- `longshot.has("game.titleMenu")` is false in a game build whose hook sites for it are not placed.

Copying, erasing and starting a new game from a mod's menu are not here yet.

## How the game side does it

`game/crates/game-core/src/title_menu.rs`. The title waits for a button, then a selector on the button's name goes on:

- On a press, the name is changed to one the selector does not know, so the title waits again.
- For a load, the slot is picked as the save list's card picks it, and the wait is answered with Continue. The title
  graph is served with Continue leading to the saved-game load (`content::ainb::title::continue_loads`).
