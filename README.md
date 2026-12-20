# Operandi

Operandi is a free, open-source 3D polygon modeler written in Rust (egui and
wgpu), with rendering by [Cycles](https://www.cycles-renderer.org). If you've used
Modo, it should feel familiar, but Operandi is its own program, written
from scratch. [docs/ABOUT.md](docs/ABOUT.md) tells the story.

macOS on Apple silicon comes first; Windows and Linux builds exist but
aren't validated yet. Operandi is pre-release: [docs/STATUS.md](docs/STATUS.md)
says what's built and how close each area is, and
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) maps the code.

Renders aim for a natural, physically based look: Cycles does the physics,
and the workflow stays artist-friendly. [docs/RENDERING.md](docs/RENDERING.md)
explains the goal.

## Build it

```bash
git clone https://github.com/operandi3d/Operandi.git
cd Operandi
cargo run --locked -p operandi-app
```

You need rustup, CMake and a C++ compiler (on macOS, the Xcode Command Line
Tools). The full guide for macOS, Windows and Linux, including the optional
Cycles renderer and the checks, is [docs/SETUP.md](docs/SETUP.md).

## Contribute

Read [CONTRIBUTING.md](CONTRIBUTING.md) first, including the short
[ground rules](docs/CLEAN_ROOM.md): please don't contribute anything copied
from another commercial app, or based on reverse engineering one. Be kind: see the [code of conduct](CODE_OF_CONDUCT.md). AI
agents follow [AGENTS.md](AGENTS.md).

To send a change, fork the repository and open a pull request from your
fork, with signed-off commits (`git commit -s`). Pushing straight to this
repository isn't possible. CONTRIBUTING.md has the steps under
[How to send a change](CONTRIBUTING.md#how-to-send-a-change).

Contributor docs:

- [docs/START_HERE.md](docs/START_HERE.md): a developer's way into the
  code, with a README for every area of it.
- [docs/SETUP.md](docs/SETUP.md): setting up a machine and building.
- [docs/UI_BIBLE.md](docs/UI_BIBLE.md): the UI conventions every interface
  change follows (rules UIC-nn).
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
  [docs/CODEMAP.md](docs/CODEMAP.md): where the code is, and
  [docs/DATA_MODEL.md](docs/DATA_MODEL.md): what the data looks like.
- [Code map](https://operandi3d.org/architecture): an interactive map of
  every module and file, with a plain-English line for each and what uses
  what.
- [docs/STATUS.md](docs/STATUS.md): what's built.

Found a bug or have an idea? Use **Help > Report Bug or Idea…** in the app. Security problems go through
[SECURITY.md](SECURITY.md).

## Credits

See [Operandi’s contributors](AUTHORS.md) for design guidance, implementation,
and testing credits.

## Licence

Operandi is free software under the GNU General Public License, version 3
or later ([LICENSE](LICENSE)). Contributions come in under the same
licence, except Blender-derived modules, which keep GPL-2.0-or-later; see
[CONTRIBUTING.md](CONTRIBUTING.md).

Kits can use any licence, including closed source and commercial. The kit
SDK (the Kit API headers, the Python `operandi` module's public face, the
example kits and the kit docs) is under the MIT licence
([LICENSE-SDK](LICENSE-SDK) lists the paths), and the
[Operandi Kit Exception](KIT-EXCEPTION) lets a kit that uses only the
public kit interface run with Operandi without becoming GPL. Third-party credits and licences are in
[docs/DEPENDENCIES.md](docs/DEPENDENCIES.md) and [docs/licenses](docs/licenses).
The Matcap viewport style uses Blender matcaps (CC0); thank you to the
Blender community.

Operandi is not affiliated with or endorsed by Foundry. Modo is a trademark
of The Foundry Visionmongers Ltd.
