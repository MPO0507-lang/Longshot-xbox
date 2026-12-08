# First-person view (`system/first-person`)

A script system mod: the view from Link's head. It is a cheat, the Cheats tab's **First-person view** row (shown while
Enable cheats is on), and a library other mods call:

```toml
dependencies = ["system/first-person >= 1.0.0"]
```

```ts
import { disable, enable, isEnabled } from "mod:system/first-person";

await enable();    // on, in play, while this mod's request (or another's, or the player's row) stands
await disable();   // this mod's request taken back
```

The view is on while any request stands. A mod's request goes when it calls `disable()` or stops. The view goes
during a map load and comes back on the next map. It takes the camera's claim only while it is on, so while another
mod holds the camera (a photo mode) the requests wait.

How it works is [docs/modding/camera.md](../../../docs/modding/camera.md#following-an-actor-or-a-bone)'s recipe:
- a hidden Deku Stick (`Weapon_DekuStick`, an equipment actor the game binds to Link itself) is bound to his `Head`
  bone. The recipe's pot broke there in the game and showed its Pick Up prompt; when the anchor goes anyway, the view
  is made again with a new one;
- a `camera.override` follows that actor and looks with the right stick, with `near` 0.2 so the inside of the head
  is not drawn;
- `drivePlayerFacing` turns the game's camera with the view, so the left stick walks Link where the view looks;
- a filter keeps the right stick from the game's own camera.

What it cannot do yet (the spec's 9.10):
- the view is a frame behind the head bone;
- Link's head cannot be hidden alone, so `near` stands in for that;
- the game's own camera moments that do not go through the override (its aiming view, cutscenes) are not followed.
