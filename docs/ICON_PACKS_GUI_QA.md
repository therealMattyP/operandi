# Icon packs: GUI check

Branch `icon-packs`. Use the QA app with its own data folder
(`OPERANDI_DEV_DATA`).

1. Preferences > Defaults > UI shows **Icon Pack: Built-in**, then
   **Open Icon Packs Folder** and **New Pack from Built-in Icons**. No
   **Reload Icon Pack** button yet.
2. Press **New Pack from Built-in Icons**. Icon Pack now reads **My Icons**;
   every icon looks the same as before (toolbox, mode bar, Items list,
   timeline), and **Reload Icon Pack** appears.
3. Press **Open Icon Packs Folder**: the file manager shows `Icon Packs`
   with `My Icons` in it (PNGs and SVGs named after icons, plus README.txt).
4. Replace `eye.svg` with any other picture saved as `eye.png` (delete the
   SVG), and replace `play.png` with a picture that isn't square. Press
   **Reload Icon Pack**: the Items list eyes show the new picture; Play shows
   the new one fitted, not stretched.
5. Put a text file renamed `render.png` in the pack and reload: Render keeps
   its built-in icon (no blank button).
6. Quit and reopen: the pack is still in use. Rename the pack folder, reopen:
   built-in icons, and the status bar says the pack wasn't found.
7. **Reset Panel** on Defaults > UI goes back to **Built-in**.
8. Switch between packs and Built-in at 100% and 200% Interface Scale: icons
   stay crisp and switch at once.
