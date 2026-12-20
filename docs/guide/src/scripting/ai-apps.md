<!-- help-ids: operandi.mcp.copySetup, operandi.mcp.bridge ; template: concept ; since: 0.1.0 -->
# Connect an AI app

An AI app that speaks the Model Context Protocol (MCP), such as Claude or
Codex, can drive the Operandi you have open: add items, run tools, take
viewport pictures and render. Setting it up takes one menu item and one
paste. You don't need Terminal or anything else installed.

## Set it up

1. Open Operandi.
2. Choose **Window > Copy MCP Setup**. This turns on **Window > MCP
   Bridge** (if it was off) and copies a short setup to the clipboard.
   The status bar says so.
3. Paste the setup into your AI app:
   - In an app with an MCP settings file (Claude's desktop app, Cursor and
     most others), paste it into that file. If the file already has an
     `mcpServers` list, add just the `operandi` entry to it.
   - Or paste it into the AI app's chat and ask it to add this MCP server
     for you.
4. Restart the AI app, then ask it to connect to Operandi.

On a Mac, move Operandi into your **Applications** folder before step 2.
An app opened straight from Downloads runs from a temporary copy that
macOS throws away, and **Copy MCP Setup** says so instead of copying.

## New builds

You set this up once. The setup points at a small helper file in your
home folder (`.operandi/bin`), and every copy of Operandi points that
helper at itself when its MCP Bridge turns on. Operandi also remembers
that you turned **Window > MCP Bridge** on, so a new build starts with it
on: open the build and your AI app talks to it.

## Good to know

- The AI app only reaches an Operandi that is open with **Window > MCP
  Bridge** ticked. While it's on, the title bar ends in **MCP**.
- The connection is local to your computer and your user account. Nothing
  on the network can reach it.
- While you're in a dialog, dragging or using a tool, the AI app's edits
  wait for you: the person at the keyboard wins.
- With two copies of Operandi open, the AI app drives the first one (the
  title bar without a number).

## Related

- [Scripting and the test bridge](README.md)
- [Window menu](../menus/window.md)
