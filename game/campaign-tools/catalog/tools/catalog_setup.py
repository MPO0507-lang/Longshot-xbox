"""The game's catalog in Blender, set up once: its folder's two Asset Libraries ("Longshot game": game/Actors.blend,
Materials.blend, Maps.blend, linked; "Longshot campaign": campaign/Props.blend, Items, Enemies, NPCs, appended:
game/campaign-tools/catalog/tools/catalog_build.py), and a panel in the 3D view's sidebar
(N > Longshot) with "Show the game's models" / "Hide them" (game/mods/campaign-maps/tools/catalog.py), with the save handlers on so a
saved map never holds any of it.

Install: Edit > Preferences > Add-ons > Install from Disk > this file (game/campaign-tools/catalog/tools/catalog_setup.py), or run it
once in Blender's Text Editor. An installed copy finds the catalog submod's tools in the open map's campaign
(game/campaign-tools/catalog/tools above the map's folder): game/campaign-tools/catalog/docs/catalog.md.
The catalog is your own game's: never commit or ship it, nor a .blend that links it.
"""

import os
import sys

import bpy

bl_info = {
    "name": "Longshot game catalog",
    "author": "Longshot",
    "version": (1, 0),
    "blender": (4, 2, 0),
    "location": "View3D > Sidebar > Longshot",
    "description": "Show the game's models and textures (your own game's catalog) on a map's empties while you work",
    "category": "Import-Export",
}

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = HERE
LIBRARY = "Longshot game"
CAMPAIGN_LIBRARY = "Longshot campaign"


def _tools():
    """The catalog submod's tools: beside this file (run from the repository), else in the campaign of the open map
    (an installed copy of the add-on: game/campaign-tools/catalog/tools above the map's folder)."""
    if os.path.isfile(os.path.join(TOOLS, "catalog.py")):
        return TOOLS
    d = os.path.dirname(os.path.abspath(bpy.data.filepath)) if bpy.data.filepath else os.getcwd()
    while True:
        t = os.path.join(d, "mods", "catalog", "tools")
        if os.path.isfile(os.path.join(t, "catalog.py")):
            return t
        up = os.path.dirname(d)
        if up == d:
            return TOOLS
        d = up


def _catalog():
    tools = _tools()
    if tools not in sys.path:
        sys.path.insert(0, tools)
    import catalog

    return catalog


def _library(name, path, method):
    libs = bpy.context.preferences.filepaths.asset_libraries
    have = next((lib for lib in libs if lib.name == name), None)
    if have is None:
        bpy.ops.preferences.asset_library_add(directory=path)
        have = libs[-1]
        have.name = name
    have.path = path
    have.import_method = method
    return have


def add_library(folder):
    """The two asset libraries of a catalog: the game's (game/: linked, never appended: a map's file names the asset,
    it never holds its bytes) and the campaign's (campaign/: appended, a prop's empty a map's own to place and move)."""
    game = _library(LIBRARY, os.path.join(folder, "game"), "LINK")
    if os.path.isdir(os.path.join(folder, "campaign")):
        _library(CAMPAIGN_LIBRARY, os.path.join(folder, "campaign"), "APPEND_REUSE")
    return game


class LONGSHOT_OT_catalog_show(bpy.types.Operator):
    bl_idname = "longshot.catalog_show"
    bl_label = "Show the game's models"
    bl_description = "Each actor empty shows its game model, each game_texture material its picture (never saved)"

    def execute(self, context):
        models, worn = _catalog().show(context.scene)
        self.report({"INFO"}, f"{models} models, {worn} materials")
        return {"FINISHED"}


class LONGSHOT_OT_catalog_hide(bpy.types.Operator):
    bl_idname = "longshot.catalog_hide"
    bl_label = "Hide them"

    def execute(self, context):
        _catalog().hide(context.scene)
        return {"FINISHED"}


class LONGSHOT_OT_catalog_remove_appended(bpy.types.Operator):
    bl_idname = "longshot.catalog_remove_appended"
    bl_label = "Remove appended game assets"
    bl_description = ("Take out of this file every data-block of the game's appended or made local from the catalog: "
                      "add them again from the \"Longshot game\" library, linked")
    bl_options = {"REGISTER", "UNDO"}

    def execute(self, context):
        n = _catalog().remove_appended()
        self.report({"INFO"}, f"{n} appended game data-blocks removed: add them again linked")
        return {"FINISHED"}


class LONGSHOT_PT_catalog(bpy.types.Panel):
    bl_label = "Game catalog"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Longshot"

    def draw(self, context):
        c = _catalog()
        col = self.layout.column()
        folder = c.find()
        col.label(text=folder or "no catalog: Longshot.exe mod catalog")
        col.operator(LONGSHOT_OT_catalog_hide.bl_idname if c.shown() else LONGSHOT_OT_catalog_show.bl_idname)
        # (the game's data appended into this file: never to be saved or exported)
        found = c.appended()
        if found:
            box = self.layout.box()
            box.alert = True
            box.label(text=f"{len(found)} game data-blocks appended (never saved, export refused):", icon="ERROR")
            packed = c.packed_pictures(found)
            for kind, d in found[:12]:
                box.label(text=f"{kind[:-1]} {d.name}" + (" (packed: a save unpacks it)" if d in packed else ""))
            if len(found) > 12:
                box.label(text=f"... and {len(found) - 12} more")
            if len(packed) and any(d not in [f for _, f in found[:12]] for d in packed):
                box.label(text=f"{len(packed)} game pictures packed: a save unpacks them")
            # (what the last save held out: the game's pictures that were packed, or that the automatic pack wanted)
            if c.HELD:
                box.label(text=f"The last save kept {len(c.HELD)} game pictures out of the file:")
                for name in c.HELD[:6]:
                    box.label(text=f"image {name} (unpacked)")
            box.operator(LONGSHOT_OT_catalog_remove_appended.bl_idname, icon="TRASH")
            box.label(text="Then add them again from \"Longshot game\", linked")


CLASSES = (LONGSHOT_OT_catalog_show, LONGSHOT_OT_catalog_hide, LONGSHOT_OT_catalog_remove_appended, LONGSHOT_PT_catalog)


def register():
    for cls in CLASSES:
        bpy.utils.register_class(cls)
    c = _catalog()
    c.register()
    folder = c.find()
    if folder:
        add_library(folder)


def unregister():
    for cls in reversed(CLASSES):
        bpy.utils.unregister_class(cls)


if __name__ == "__main__":
    register()
