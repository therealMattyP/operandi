# Windows console + Diagnostics window: GUI check

Branch `windows-hide-console`. Use a Windows release or test build (not a
debug build: those keep their console on purpose).

1. Start Operandi from its icon or by double-clicking `Operandi.exe`.
   No black console window opens.
2. Window menu: the entry reads **Diagnostics** (no "…"). Pick it. A
   floating window opens with Operandi version, OS, GPU, "Console: hidden
   (start Operandi with --console to show it)", font, scale and executable.
3. Its **Log** list shows the GPU adapter lines, "GPU picked: …" and
   "Graphics memory (…)" lines the console used to show, newest at the
   bottom. Make something happen (open a scene, change a status) and the
   list follows the new lines.
4. **Copy All**, paste into Notepad: the facts, a blank line, "Log:" and
   the log lines.
5. Drag across a few log lines, Ctrl+C, paste: just those lines.
6. Close and reopen the window: it comes back where it was (UIC-183).
7. Command Prompt in the Operandi folder: `.\Operandi.exe --console`.
   The log prints into that Command Prompt; Diagnostics says "printing to
   the terminal that started Operandi".
8. A shortcut whose Target ends with ` --console`: Operandi opens its own
   console window with no close (X) button; it goes away when Operandi
   quits. Diagnostics says "shown in its own window".
9. `.\Operandi.exe --check-bundled-python` in Command Prompt still prints
   its result (when the build has Python).
10. Render with a Hydra kit renderer (Preview or F9) and make a playblast
    movie: no console windows flash up.
11. Help > Report Bug: the Environment field still lists OS and GPU, and the
    log attachment still has recent lines.
