# Tutorial: your first item, with two tiers

From nothing to your own sword in Link's hand: a **Practice Blade** modelled in Blender, given from the debug page,
then upgraded to its second tier, the **Bronze-Edged Blade**. About 20 minutes. What every field means is in
[item.md](item.md); this page only walks one item through.

You need:

- Longshot, with a campaign's folder ready to play: one whose `mod.toml` names this items mod in its `dependencies`
  and that has a `data/` folder. The walk below is written in Flame of Hope's folder (its
  [README](../../../README.md#developing-from-this-folder): `npm install` once); in your own campaign the steps are
  the same, and what is Flame of Hope's is said where it comes up (its map's name, its debug page's title, its own
  items given as examples).
- Blender 4.x on your PATH (`blender --version`).
- The campaign's folder as your working folder: every path below starts there.

## 1. The item's folder

An item is a folder of `data/items/`, named by its id. Ids are lower case words joined by `-`.

```sh
mkdir data/items/practice-blade
```

The items submod finds every `data/items/<id>/item.json` at the start: nothing to register.

## 2. Its looks, made in Blender

Each tier has a look, a `.glb` Blender exports. Write the look as a script, `make.py`, beside the item: the script is
the item's source (run it again after any change, and anyone can rebuild the item from it).

Save this as `data/items/practice-blade/make.py`:

```python
"""The Practice Blade's two looks: tier-1.glb (a plain iron blade) and tier-2.glb (longer, a bronze edge), and
practice-blade.blend, the source. Modelled in Blender's axes (z up), exported as glTF 2.0 (metres, +y up): each origin
at the grip's middle, where the hand holds it, the blade up, its edge across x.
Run: blender -b --factory-startup --python data/items/practice-blade/make.py
"""

import os

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.read_factory_settings(use_empty=True)


def material(name, rgb):
    """A plain colour (the game draws a mod's mesh by its base colours, lit from above)."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*rgb, 1)
    return m


def box(coll, name, size, at, mat):
    """A box of `size` (x, y, z metres) centred at `at`, in `coll`."""
    bpy.ops.mesh.primitive_cube_add(size=1, location=at)
    o = bpy.context.active_object
    o.name = name
    o.scale = size
    bpy.ops.object.transform_apply(scale=True)
    o.data.materials.append(mat)
    for c in o.users_collection:
        c.objects.unlink(o)
    coll.objects.link(o)
    return o


def blade(tier, length, edge):
    """A tier's look: its grip (z -0.07 to 0.07), a guard, the blade from the guard up, in a collection of its own."""
    coll = bpy.data.collections.new(f"tier-{tier}")
    bpy.context.scene.collection.children.link(coll)
    box(coll, f"grip-{tier}", (0.03, 0.03, 0.14), (0, 0, 0), material(f"leather-{tier}", (0.25, 0.12, 0.05)))
    box(coll, f"guard-{tier}", (0.16, 0.04, 0.025), (0, 0, 0.08), material(f"iron-{tier}", (0.35, 0.35, 0.38)))
    box(coll, f"blade-{tier}", (0.05, 0.012, length), (0, 0, 0.09 + length / 2), material(f"edge-{tier}", edge))
    return coll


def export(coll, path):
    """Only `coll`'s objects, to a .glb (+y up)."""
    bpy.ops.object.select_all(action="DESELECT")
    for o in coll.objects:
        o.select_set(True)
    bpy.ops.export_scene.gltf(filepath=path, export_format="GLB", use_selection=True, export_yup=True,
                              export_apply=True)
    print("wrote", path)


for tier, length, edge in [(1, 0.45, (0.7, 0.72, 0.75)), (2, 0.55, (0.8, 0.5, 0.2))]:
    export(blade(tier, length, edge), os.path.join(HERE, f"tier-{tier}.glb"))
# (uncompressed, no .blend1 kept: a mod refuses a Zstandard frame outside romfs/)
bpy.context.preferences.filepaths.save_version = 0
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "practice-blade.blend"), compress=False)
```

Run it:

```sh
blender -b --factory-startup --python data/items/practice-blade/make.py
```

It prints `wrote .../tier-1.glb` and `wrote .../tier-2.glb`, and leaves `practice-blade.blend`: open it in Blender to
see the two blades, one collection a tier.

Three rules the script follows, which every item's look must:

- **The origin is where the hand holds it**, the grip's middle. The game moves its own sword; the tier's mesh is
  drawn at the same place every frame.
- **The blade points up** in Blender (+z), which the export turns into glTF's +y. The item's `mount` (next step)
  turns that onto the game's sword.
- **Save the .blend uncompressed** (`compress=False`): the campaign refuses a compressed file outside `romfs/`.

## 3. The item: `item.json`

Save this as `data/items/practice-blade/item.json`:

```json
{
  "format": "flame.item/1",
  "id": "practice-blade",
  "kind": "weapon",
  "from": "Weapon_Sword_Kokiri",
  "mount": { "pitch": -90 },
  "sheathed": { "mount": { "pitch": -90 }, "hand": "weapon", "within": 0.15 },
  "tiers": [
    {
      "id": "practice-blade-1",
      "name": "Practice Blade",
      "description": "A plain iron blade for learning.",
      "getMessage": "You got the Practice Blade!",
      "mesh": "tier-1.glb"
    },
    {
      "id": "practice-blade-2",
      "name": "Bronze-Edged Blade",
      "description": "Longer, with a bronze edge.",
      "getMessage": "You got the Bronze-Edged Blade!",
      "mesh": "tier-2.glb",
      "stats": { "damage": 1.5 }
    }
  ]
}
```

What it says:

- `from`: the game's item it is built on, the Kokiri Sword. It does what the Kokiri Sword does (child Link swings
  it, it goes in the sword's slot of the pause menu); each tier is an item of its own in the game, with its own name.
- `mount`: how a tier's mesh sits on the game's sword. `pitch: -90` turns the mesh's up onto the game's blade.
  `sheathed` is its place in the scabbard on Link's back, told apart by how far the grip is from his hand (`weapon`
  is his right hand's bone). These are the values of Flame of Hope's Ember Blade: any blade modelled as above takes
  them. Another shape is fitted by eye while the game runs (the export `fitMount`, [item.md](item.md)).
- `tiers`: the upgrade path, first to last. The second has no `upgrade`, so it costs nothing; a real one says its
  price (`"upgrade": { "cost": { "rupees": 100 } }`) and what must have happened first (`requires`).
- No `icon`: the pause menu shows the Kokiri Sword's icon. An icon of its own is a PNG the item names (`icon`),
  rendered from the .blend (Flame of Hope's `data/items/ember-blade/make_icons.py` is one way to render it).

Check it:

```sh
Longshot.exe mod check .
```

It ends `check: <your campaign's id>: no problems` (`magicbean/flame-of-hope` here). The check reads the manifest
and the code; a mistake in `item.json` itself (a field the structure does not have, a file it names that is not
there, a cost that names no item) is said when the game starts, in the game's log, with the file and the field, and
no item is made until it is mended.

## 4. In the game

Start the campaign from its folder (a new game):

```sh
LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"
```

When Link stands in the campaign's first map (Emberfall, in Flame of Hope):

1. Press **Insert** (the system menu), open the **Mods** tab, choose the items mod (**Mapmaking toolbox: Items** here),
   then **Debug**: the items debug page opens. Each of the campaign's items is a section; yours is `practice-blade (weapon, on
   Weapon_Sword_Kokiri)`.
2. Press **Give practice-blade-1**. Its Held cell says Link holds it.
3. Close the menu and draw the sword: Link holds your Practice Blade, the grey blade, and it goes back on his back
   when he puts it away.
4. Open the page again and press **Upgrade practice-blade** (the line beside it says `Next: practice-blade-2`). Draw
   again: the longer bronze-edged blade. The upgrade took tier 1 and gave tier 2, as a forge would in a story.

If Link holds the Kokiri Sword's own look, the tier is not his: see the page's Held cells. If the blade points the
wrong way, the mesh was not modelled blade-up (step 2).

## 5. Next steps

- **Its own icon**: a PNG of the game's icon size (683 pixels a side, a shadow of 411). Flame of Hope's
  `data/items/ember-blade/make_icons.py` renders a tier from the .blend; copy it beside your item and change its names.
- **A price and a condition**: `upgrade` on the second tier (`cost`, `requires`); the debug page says why an upgrade
  is not allowed yet.
- **Effects**: a flame aura, swing trails, a spin attack halo (`effects`, [item.md](item.md)).
- **Where the player gets it**: a chest or a pickup in a map (the pickups submod), a shop's shelf (shops), a quest's
  reward (quests).
- **Change one of the game's own items in place**: a tier with `takes` and the game's actor name changes only what it
  states, in every place the game gives it, while your campaign is played. To rename the game's letter:

  ```json
  { "format": "flame.item/1", "id": "old-letter", "kind": "key", "from": "Item_ZeldaLetter",
    "tiers": [{ "id": "old-letter", "takes": "Item_ZeldaLetter", "name": "Faded Letter" }] }
  ```

  Its pause menu and its get box now say "Faded Letter" (a `getMessage` gives the box a line of its own); its icon,
  look and description stay the game's until you state them ([item.md](item.md), `takes`).

To remove the item, delete its folder: `rm -r data/items/practice-blade`.
