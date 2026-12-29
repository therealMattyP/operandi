<!-- help-ids: operandi.pbview.layout ; template: panel ; since: 0.1.0 -->
# Preset Browser layouts

The Preset Browser (F6) shows your folders in one of two layouts: a folder
tree on the left with the contents beside it, or folders as big tiles that
fill the whole browser.

## Parts of the footer

All at the bottom right of the browser:

1. **Thumbnail size**: the slider sets how big the tiles are.
2. **Vertical**, **Horizontal** and **List**: how each file is shown.
3. **Folder Tiles**: the layout toggle. Lit, folders are tiles across the
   whole browser; unlit, the folder tree is on the left.
4. **Options** (the gear): sorting, **Show only usable files**, texture set
   resolution, **Also write MaterialX for material presets**, **Online
   Libraries** and **Refresh**.

## Common tasks

### Browse folders as tiles

1. Click **Folder Tiles** in the footer. The tree goes away and the
   contents use the whole browser.
2. The folders inside the one you're in come first, each a tile with its
   name on top. Double-click one to open it.
3. To go back up, double-click the **(parent)** tile with the up arrow.
   It comes first in any folder below the top. The folder you left stays
   highlighted.
4. To jump further, open the drop-down at the top left. It lists the
   folders from the top of this one down to where you are, then your other
   top-level folders, then **(add path…)** to add a new one.

Right-click a folder tile for the same menu as the tree's folders: new
folder, save here, show in the file manager and refresh. You can also drag
selected items or a material onto a folder tile to save them there.

A search shows its matches from every folder below, so the folder tiles
step aside until you clear it.

Click **Folder Tiles** again to bring the tree back. The browser remembers
the layout you left it in.

### Open it in a viewport zone

Open the **Lower Viewport** (or another zone) and click the **Preset
Browser** icon, a folder with a gold ball, in the zone's row of icons. In a
zone the browser starts on **Folder Tiles**, because there is room for
them. The zone keeps its own layout: switch it to the tree there and the
browser in a side column stays as it was, and the other way round.

### Change online library settings from the browser

Open **Options** (the gear) and point at **Online Libraries**. It holds the
same settings as **Preferences > Defaults > Application > Online
Libraries**: turn **Poly Haven** or **ambientCG** on or off, pick the
**Download Resolution** and **Catalogue Refresh**, and show or clear the
cache. A change in either place shows in both, because they're one
setting.

## For scripts

`operandi.pbview.layout layout:tree|folders` sets the layout (`0` and `1`
work too, and always will). With no `layout:` it switches to the other
one, and `layout:?` answers with the current one. It acts on the browser
you last looked at: the one in a zone if that's where it was last shown.

## Related

- [Online libraries](online-libraries.md)
- [How materials are saved](how-materials-are-saved.md)
