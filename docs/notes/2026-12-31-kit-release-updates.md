## What's new

- **Preferences > Rendering** can check enabled renderer kits for updates.
  Choose **Check for Updates** or turn on **Check Daily** for a repository
  you trust. You decide when to download and install.

## Build log

- Renderer kits can name a public GitHub repository in `[kit] update_repo`.
  The host checks releases, verifies the chosen package and asks before
  replacing a kit. Tests use local packages and simulated releases.
