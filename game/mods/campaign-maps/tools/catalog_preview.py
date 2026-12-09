"""The maps submod's preview in the catalog submod's show and hide (game/campaign-tools/catalog/tools/catalog.py `previews`): each
prop empty's prop drawn under it (props.py `show`), in the catalog's hidden collection, marked so a hide, a save and an
export take it away. The catalog submod knows nothing of props: it calls this file of any submod that has one; the maps
never need the catalog (a map's props are placed at its export by export_map all the same)."""

import props


def show(scene, col):
    return props.show(scene, col)
