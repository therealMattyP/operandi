## What's new

- An AI connected through the MCP Bridge can now point at a button on your screen when you ask where something is, and play you a lesson it wrote, for example about a tool it just built. The lesson runs in a practice scene, says that AI wrote it, and isn't kept.

## Build log

- Bridge tools `help_point` and `lesson` (play, status, stop), branch lessons-over-mcp. `commands/mcp_help.rs`, checks in `tips_window/lesson_outside.rs`: only commands that change the scene as an undo step, no files or scripts, then the same rehearsal as our own lessons. A kit's own Python runs on its own time, so a lesson can point at such a command but not show it yet.
