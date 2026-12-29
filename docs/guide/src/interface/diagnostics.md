<!-- help-ids: operandi.window.diagnostics ; template: panel ; since: 0.1.2 -->
# The Diagnostics window

**Window > Diagnostics** shows what your copy of Operandi is running on and its recent log: which graphics card it picked, how much graphics memory it's using, warnings and status messages. It's the first place to look when something seems off, and the quickest way to give a bug report the details it needs.

## What it shows

- **The top lines**: the Operandi version, your operating system, the graphics card and driver, the console setting (see below), the interface font and scale, and where the program file is.
- **Log**: the last 1000 lines Operandi has logged since it started, newest at the bottom, each with the time of day (UTC). The list follows new lines as they arrive; scroll up to read older ones.

## Copy the details

- Click **Copy All** to copy everything in the window. Paste it into a bug report or a message.
- To copy only part of the log, drag across the lines you want and press **Ctrl+C**.

You don't need this for **Help > Report Bug** or a crash report: both already include the version, your system, your graphics card and the last lines of the log.

## The console window on Windows

On Windows, Operandi doesn't open a black console window next to the app. The lines it used to print there are in the **Log** instead.

If you still want the console, for example to watch the log while you reproduce a crash, start Operandi with `--console`:

1. Open **Command Prompt** or **PowerShell** in the folder that holds `Operandi.exe`.
2. Type `.\Operandi.exe --console` and press **Enter**. The log prints into that window. In Command Prompt the prompt comes back at once while Operandi keeps running; that is normal.

A shortcut works too: add `--console` after the program path in the shortcut's **Target** box. Operandi then opens a console window of its own. That window has no close button, because closing a console window would quit Operandi without asking to save; it goes away when you quit Operandi.

### Log files

While the console is hidden, what it would have shown is also written to a log file, one per launch. They're in the **logs** folder inside Operandi's data folder (`%LOCALAPPDATA%\Operandi-milestone1\logs` for a downloaded build), named by the date and time Operandi started. The newest five are kept.

### When Operandi won't start

If Operandi stops before its window opens, Windows shows an **Operandi couldn't start** box with the reason and where the crash report and log file were saved. Attach both to your bug report.

On macOS and Linux, the log prints to the terminal when you start Operandi from one, as before.

## Related

- [Window menu](../menus/window.md)
- [Help menu](../menus/help.md)
