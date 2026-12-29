<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Scripting and the test bridge

Everything you do in Operandi is a command with a name and a line of
arguments, such as `tool.set poly.bevel on`. Buttons, menus and keys run
those lines, and so can you, from a script or another program.

There are three ways in:

| Way in | What it is | Where |
|---|---|---|
| **Python scripts** | Python code that runs commands, asks questions and edits mesh data | [Python scripting](python.md) |
| **Forms** | Buttons and menu entries that run any command line, your scripts included | [Kits and extensions](kits.md) |
| **The test bridge** | Lets another program drive Operandi over a local connection, using the Model Context Protocol | **Window > MCP Bridge**; to connect an AI app, see [Connect an AI app](ai-apps.md) |

With two copies of Operandi open, each gets its own test bridge
connection. The second copy's title bar ends in **MCP 2**, the third's in
**MCP 3**, and so on, so you can tell an agent which copy to drive.

Because every way in runs the same commands, a script, a button and a
click do exactly the same thing: the same checks, the same undo steps,
the same refusals.

## Find the command for something

Do it once by hand, then look in the **Command History** panel (**F5**, at the
bottom of the right column in the Model layout; drag the line above its
command entry up to open it). Each step on its **History** tab shows the
command line it ran.

## In this section

- [For developers](developers.md): where to start if you want to write
  code for Operandi, and where the full lists are.
- [Python scripting](python.md): the Script Console, your first
  script, mesh data, animation, undo, and what scripts can't do yet.
- [Python reference](python-reference.md): every function of the
  `operandi` module, every query, and the script commands. Made from
  Operandi's own code.
- [Commands](../reference/commands.md): every command, grouped by
  area, with its arguments. Made from Operandi's own code.
- [Kits and extensions](kits.md): putting scripts on menus and buttons,
  scenes made with kits, and what isn't there yet.
