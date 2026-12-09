# Props

This page is part of the maps submod (`system/campaign-maps`): the props are its data, its tools place
them ([map.md](map.md) is a map's API).

A prop is a decoration or an object of the campaign's own, made in Blender like its items: one folder an asset,
`data/props/<id>/`:

- `make.py` builds it (`blender -b --factory-startup --python data/props/<id>/make.py`): `prop.blend` (its source) and
  `prop.glb` (its look: metres, standing on its origin, its front facing -Y). Its materials may wear the game's own
  textures by name (`build_kit.game_material`: `game_texture`), never a picture of the game's.
- `prop.json` ([schema](../schemas/prop.schema.json)): its `name`, and how it holds Link: each mesh solid as its
  bounds (the default), `"solid": false` it only draws, or `"walls"`: boxes `{"at": [x, y, z], "size": [x, y, z]}` in
  its own space (Blender's, metres) in place of its meshes' bounds (fewer boxes than its parts: `data/props/crate`, one).

A map places one with an empty `prop = "<id>"` (`map_kit.prop(name, id, at, turn, scale)`, or the "Longshot campaign"
asset library's Props, dragged in: the catalog submod's, [game/campaign-tools/catalog/docs/catalog.md](../../../campaign-tools/catalog/docs/catalog.md)), turned and sized as the empty. Its export (`game/mods/campaign-maps/tools/props.py`, from
`export_map`) draws the prop's meshes as the map's own look where it stands (a `presence`, `lens` or `room` on the
empty passed on to them: a piece's file, a room's), its walls in `map.glb`; the empty itself is no node of the map. A
prop changed is in every map at its next export (`make.py` or `export_map`). In Blender, the catalog submod's "Show" draws each
prop under its empty (`game/mods/campaign-maps/tools/catalog_preview.py`: never saved nor exported, as the catalog's models); without the
catalog submod a map's props are placed at its export all the same. `game/mods/campaign-maps/tools/test_props.py` checks it
(`blender -b --factory-startup --python game/mods/campaign-maps/tools/test_props.py`): it is Flame of Hope's check, over its own
`data/props/crate` and with the catalog submod beside the maps (it imports its tools); in another campaign, name one
of your props in it.

In Flame of Hope (an example): the first is `data/props/crate` (a Goron supply crate), two by Emberfall's stall; the
decorations its maps build inline (`build_kit` in their `make.py`: the well, the stall, the altar) move into props
one by one in the maps' last pass.

